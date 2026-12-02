//! Round (s) UP1, UP2: the update check. One GET of the repository's release list on
//! api.github.com, through the same transport (and kill switch) as every other request, with its
//! own limiter key, a 1 MB body cap and a 10 s timeout. It downloads nothing.

use crate::client::ApiError;
use crate::clock::Clock;
use crate::decode::{key_skeleton, SKELETON_DEPTH};
use crate::limiter::{key as limiter_key, Gate};
use crate::transport::{HttpRequest, Limits, Method, Transport, TransportError};
use crate::USER_AGENT;
use appraiser_core::version::{Version, REPO_PATH, SUMS_ASSET};
use reqwest::Url;
use serde_json::Value;
use std::time::Duration;

/// The host of the release list.
pub const API_HOST: &str = "api.github.com";
pub const API_BASE: &str = "https://api.github.com";
/// The one path asked for (UP1).
pub fn releases_path() -> String {
    format!("/repos{REPO_PATH}/releases?per_page=20")
}
/// UP1: the limiter key of the update check, apart from the trade sites and poe.ninja.
pub const POLICY: &str = "releases";
/// UP1: response cap and timeout.
pub const MAX_BODY: usize = 1024 * 1024;
pub const TIMEOUT: Duration = Duration::from_secs(10);
/// A 403 or 429 that names no time blocks the check for this long.
pub const DEFAULT_BLOCK_S: u64 = 60 * 60;
/// UP3: the release notes shown are cut to this many characters.
pub const MAX_NOTES: usize = 4000;

/// The limiter key.
pub fn key() -> String {
    limiter_key(API_HOST, POLICY)
}

/// The answer of one check.
#[derive(Clone, Debug, PartialEq)]
pub enum Fetched {
    /// 200: the list and its ETag.
    Body { body: String, etag: Option<String> },
    /// 304: unchanged since the ETag sent.
    NotModified,
}

/// A newer release this build may move to (UP2).
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub version: Version,
    /// The release body, text only, cut to `MAX_NOTES` characters.
    pub notes: String,
}

/// `https://api.github.com` exactly, or (tests) a loopback `http` base.
fn base_allowed(base: &str) -> bool {
    if base == API_BASE {
        return true;
    }
    let Ok(u) = Url::parse(base) else {
        return false;
    };
    u.scheme() == "http"
        && u.username().is_empty()
        && u.password().is_none()
        && matches!(u.host_str(), Some("127.0.0.1") | Some("[::1]"))
        && (u.path() == "/" || u.path().is_empty())
}

fn transport_error(e: TransportError) -> ApiError {
    match e {
        TransportError::Timeout => ApiError::Timeout,
        TransportError::Connect(m) | TransportError::Other(m) => ApiError::Network(m),
        e @ TransportError::NetworkDisabled(_) => ApiError::Network(e.to_string()),
    }
}

/// When a 403 or 429 lets the next check go: `retry-after` (seconds), else `x-ratelimit-reset`
/// (epoch seconds), else an hour.
pub fn blocked_until(now_ms: u64, headers: &[(String, String)]) -> u64 {
    let h = |name: &str| {
        headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .and_then(|(_, v)| v.trim().parse::<u64>().ok())
    };
    if let Some(s) = h("retry-after") {
        return now_ms + s.min(7 * 86_400) * 1000;
    }
    if let Some(reset) = h("x-ratelimit-reset") {
        let t = reset.saturating_mul(1000);
        if t > now_ms {
            return t.min(now_ms + 7 * 86_400_000);
        }
    }
    now_ms + DEFAULT_BLOCK_S * 1000
}

/// UP1: one GET of the release list. Sends nothing while the key is blocked; a 403 or 429 is a
/// failed check that blocks the key and is never retried.
pub fn fetch_releases<G: Gate>(
    transport: &dyn Transport,
    clock: &dyn Clock,
    gate: &mut G,
    base: &str,
    etag: Option<&str>,
) -> Result<Fetched, ApiError> {
    let base = base.trim_end_matches('/');
    if !base_allowed(base) {
        return Err(ApiError::Refused(format!(
            "'{base}' is not an allowed host for the update check; only {API_BASE}"
        )));
    }
    let key = key();
    let now = clock.now_ms();
    if let Some(until) = gate.blocked_until(&key, now) {
        return Err(ApiError::RateLimited {
            retry_after_s: (until - now).div_ceil(1000),
        });
    }
    let mut headers = vec![
        ("User-Agent".to_string(), USER_AGENT.to_string()),
        (
            "Accept".to_string(),
            "application/vnd.github+json".to_string(),
        ),
    ];
    if let Some(e) = etag.filter(|e| is_etag(e)) {
        headers.push(("If-None-Match".to_string(), e.to_string()));
    }
    let req = HttpRequest {
        method: Method::Get,
        url: format!("{base}{}", releases_path()),
        headers,
        body: None,
    };
    let limits = Limits {
        timeout: TIMEOUT,
        max_body: MAX_BODY,
    };
    let resp = transport
        .send_limited(&req, limits)
        .map_err(transport_error)?;
    let now = clock.now_ms();
    match resp.status {
        200 => Ok(Fetched::Body {
            etag: resp
                .header("etag")
                .filter(|e| is_etag(e))
                .map(str::to_string),
            body: resp.body,
        }),
        304 => Ok(Fetched::NotModified),
        403 | 429 => {
            let until = blocked_until(now, &resp.headers);
            gate.block(&key, until);
            Err(ApiError::RateLimited {
                retry_after_s: (until - now).div_ceil(1000),
            })
        }
        300..=399 => Err(ApiError::Redirect {
            status: resp.status,
            location: resp.header("location").map(str::to_string),
        }),
        400..=499 => Err(ApiError::BadRequest {
            status: resp.status,
            message: format!("HTTP {}", resp.status),
        }),
        s => Err(ApiError::Server { status: s }),
    }
}

/// An ETag as GitHub sends it (`"…"` or `W/"…"`), printable and short; anything else is not
/// stored or sent.
pub fn is_etag(e: &str) -> bool {
    let inner = e.strip_prefix("W/").unwrap_or(e);
    inner.len() >= 2
        && inner.len() <= 200
        && inner.starts_with('"')
        && inner.ends_with('"')
        && inner[1..inner.len() - 1]
            .bytes()
            .all(|b| (0x21..=0x7e).contains(&b) && b != b'"')
}

/// The release notes as plain text: control characters other than line breaks dropped, cut to
/// `MAX_NOTES` characters.
pub fn notes_text(body: &str) -> String {
    let clean: String = body
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect();
    let mut out: String = clean.chars().take(MAX_NOTES).collect();
    if clean.chars().count() > MAX_NOTES {
        out.push('…');
    }
    out.trim().to_string()
}

/// One release entry, when it is usable: a parsable tag, not a draft, not a prerelease (both
/// exactly false), and both the platform's zip and `SHA256SUMS.txt` among its assets.
fn usable(r: &Value, platform: &str) -> Option<Offer> {
    let version = Version::from_tag(r.get("tag_name")?.as_str()?)?;
    if r.get("draft")?.as_bool()? || r.get("prerelease")?.as_bool()? {
        return None;
    }
    let names: Vec<&str> = r
        .get("assets")?
        .as_array()?
        .iter()
        .filter_map(|a| a.get("name").and_then(Value::as_str))
        .collect();
    let zip = version.zip_name(platform);
    if !names.contains(&zip.as_str()) || !names.contains(&SUMS_ASSET) {
        return None;
    }
    let notes = r
        .get("body")
        .and_then(Value::as_str)
        .map(notes_text)
        .unwrap_or_default();
    Some(Offer { version, notes })
}

/// UP2: the newest usable release above `current`, or none. The list must be a JSON array; a
/// malformed entry is skipped, never fatal (TD, round 2).
pub fn pick_update(
    body: &str,
    current: Version,
    platform: &str,
) -> Result<Option<Offer>, ApiError> {
    let v: Value = serde_json::from_str(body).map_err(|e| ApiError::SiteChanged {
        what: "releases".into(),
        field: format!("JSON ({e})"),
        skeleton: String::new(),
    })?;
    let Some(list) = v.as_array() else {
        return Err(ApiError::SiteChanged {
            what: "releases".into(),
            field: "(a list)".into(),
            skeleton: key_skeleton(&v, SKELETON_DEPTH),
        });
    };
    Ok(list
        .iter()
        .filter_map(|r| usable(r, platform))
        .filter(|o| o.version > current)
        .max_by_key(|o| o.version))
}

/// UP3/UP6: the page of one release, built from the parsed version only.
pub fn release_page(v: Version) -> String {
    format!("https://github.com{REPO_PATH}/releases/tag/{}", v.tag())
}

/// PD1/UP6: the releases page.
pub fn releases_page() -> String {
    format!("https://github.com{REPO_PATH}/releases")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etags() {
        for ok in ["\"abc\"", "W/\"0f-12\""] {
            assert!(is_etag(ok), "{ok}");
        }
        for bad in ["abc", "\"a b\"", "\"a\nb\"", "W/abc", "\"", ""] {
            assert!(!is_etag(bad), "{bad:?}");
        }
    }

    #[test]
    fn block_times() {
        let h = |k: &str, v: &str| vec![(k.to_string(), v.to_string())];
        assert_eq!(blocked_until(1_000, &h("Retry-After", "30")), 31_000);
        assert_eq!(
            blocked_until(1_000_000, &h("x-ratelimit-reset", "2000")),
            2_000_000
        );
        assert_eq!(
            blocked_until(5_000_000, &h("x-ratelimit-reset", "2000")),
            5_000_000 + DEFAULT_BLOCK_S * 1000,
            "a reset in the past is no time"
        );
        assert_eq!(blocked_until(0, &[]), DEFAULT_BLOCK_S * 1000);
    }

    #[test]
    fn notes_are_text_and_capped() {
        assert_eq!(notes_text("a\r\nb\u{7}c\u{1b}[0m"), "a\nbc[0m");
        let long = "x".repeat(MAX_NOTES + 10);
        assert_eq!(notes_text(&long).chars().count(), MAX_NOTES + 1);
    }
}
