//! Round (s) UP1, UP2, PD5, Z3: the update check against the loopback mock; nothing reaches
//! the real site.

use appraiser_core::version::Version;
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::transport::{Limits, ReqwestTransport, Transport, TransportError};
use appraiser_net::update::{
    fetch_releases, key, pick_update, release_page, releases_path, Fetched, API_BASE, MAX_BODY,
    TIMEOUT,
};
use appraiser_net::{ApiError, FakeClock, Gate, RateLimiter, USER_AGENT};
use std::time::Duration;

const NOW: u64 = 1_764_547_200_000;

fn release(tag: &str, draft: bool, pre: bool, assets: &[&str]) -> serde_json::Value {
    let assets: Vec<_> = assets
        .iter()
        .map(|n| serde_json::json!({"name": n, "browser_download_url": format!("https://github.com/x/{n}")}))
        .collect();
    serde_json::json!({"tag_name": tag, "draft": draft, "prerelease": pre, "body": "notes", "assets": assets})
}

fn assets(v: &str) -> Vec<String> {
    vec![
        format!("appraiser-{v}-windows-x64.zip"),
        "SHA256SUMS.txt".to_string(),
    ]
}

fn full(tag: &str, v: &str) -> serde_json::Value {
    let a = assets(v);
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    release(tag, false, false, &a)
}

fn transport() -> ReqwestTransport {
    ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10)).unwrap()
}

fn v(s: &str) -> Version {
    Version::parse(s).unwrap()
}

#[test]
fn up1_one_get_with_the_honest_headers_and_the_etag() {
    let m = MockServer::start(|r, _| {
        if r.header("if-none-match") == Some("W/\"abc\"") {
            MockResponse::json(304, "")
        } else {
            MockResponse::json(200, "[]").with_header("ETag", "W/\"abc\"")
        }
    });
    let clock = FakeClock::new(NOW);
    let mut gate = RateLimiter::new(1);
    let t = transport();
    let r = fetch_releases(&t, &clock, &mut gate, &m.url(), None).unwrap();
    assert_eq!(
        r,
        Fetched::Body {
            body: "[]".into(),
            etag: Some("W/\"abc\"".into())
        }
    );
    let r = fetch_releases(&t, &clock, &mut gate, &m.url(), Some("W/\"abc\"")).unwrap();
    assert_eq!(r, Fetched::NotModified);
    let reqs = m.requests();
    assert_eq!(reqs.len(), 2);
    for q in &reqs {
        assert_eq!(q.method, "GET");
        assert_eq!(
            q.path,
            "/repos/liyoclaw1242/poe2-harness/releases?per_page=20"
        );
        assert_eq!(q.path, releases_path());
        assert_eq!(q.header("user-agent"), Some(USER_AGENT));
        assert_eq!(q.header("accept"), Some("application/vnd.github+json"));
        assert!(q.header("cookie").is_none());
        assert!(q.header("authorization").is_none(), "no token");
        assert!(q.body.is_empty());
    }
    assert!(reqs[0].header("if-none-match").is_none());
    assert_eq!(TIMEOUT, Duration::from_secs(10));
    assert_eq!(MAX_BODY, 1024 * 1024);
    assert_eq!(key(), "api.github.com|releases", "its own limiter key");
}

#[test]
fn up1_403_and_429_fail_once_and_block_until_the_reset() {
    for (status, header, value, until) in [
        (429, "Retry-After", "120".to_string(), NOW + 120_000),
        (
            403,
            "X-RateLimit-Reset",
            ((NOW + 3_600_000) / 1000).to_string(),
            NOW + 3_600_000,
        ),
    ] {
        let value2 = value.clone();
        let m = MockServer::start(move |_, _| {
            MockResponse::json(status, "{}").with_header(header, &value2)
        });
        let clock = FakeClock::new(NOW);
        let mut gate = RateLimiter::new(1);
        let t = transport();
        let r = fetch_releases(&t, &clock, &mut gate, &m.url(), None);
        assert!(matches!(r, Err(ApiError::RateLimited { .. })), "{r:?}");
        assert_eq!(m.requests().len(), 1, "{status}: no retry");
        assert_eq!(gate.blocked_until(&key(), NOW), Some(until), "{status}");
        // the next attempt waits for the reset, sending nothing
        clock.set(until - 1);
        let r = fetch_releases(&t, &clock, &mut gate, &m.url(), None);
        assert!(matches!(r, Err(ApiError::RateLimited { .. })));
        assert_eq!(m.requests().len(), 1, "{status}: blocked, not sent");
        clock.set(until);
        let _ = fetch_releases(&t, &clock, &mut gate, &m.url(), None);
        assert_eq!(m.requests().len(), 2, "{status}: sent after the reset");
    }
}

#[test]
fn up1_the_body_is_capped_while_it_streams() {
    let m = MockServer::start(|_, _| MockResponse::json(200, &"x".repeat(MAX_BODY + 1)));
    let clock = FakeClock::new(NOW);
    let mut gate = RateLimiter::new(1);
    let r = fetch_releases(&transport(), &clock, &mut gate, &m.url(), None);
    assert!(
        matches!(&r, Err(ApiError::Network(e)) if e.contains("larger than")),
        "{r:?}"
    );
    // the real transport refuses one byte over a cap, and keeps an answer at the cap
    let small = Limits {
        timeout: TIMEOUT,
        max_body: 10,
    };
    let m = MockServer::start(|r, _| {
        MockResponse::json(
            200,
            if r.path == "/a" {
                "0123456789"
            } else {
                "0123456789x"
            },
        )
    });
    let req = |p: &str| appraiser_net::HttpRequest {
        method: appraiser_net::Method::Get,
        url: format!("{}{p}", m.url()),
        headers: vec![],
        body: None,
    };
    assert_eq!(
        transport().send_limited(&req("/a"), small).unwrap().body,
        "0123456789"
    );
    assert!(matches!(
        transport().send_limited(&req("/b"), small),
        Err(TransportError::Other(_))
    ));
}

#[test]
fn up1_only_api_github_com_or_loopback() {
    let clock = FakeClock::new(NOW);
    let mut gate = RateLimiter::new(1);
    let userinfo = format!("https://user{}api.github.com", '@');
    for bad in [
        userinfo.as_str(),
        "https://api.github.com.evil.example",
        "https://evil.example",
        "http://api.github.com",
        "http://10.0.0.1:80",
    ] {
        let r = fetch_releases(&transport(), &clock, &mut gate, bad, None);
        assert!(matches!(r, Err(ApiError::Refused(_))), "{bad}: {r:?}");
    }
}

/// Z3: the real host goes through the kill switch like every request.
#[test]
fn z3_the_kill_switch_refuses_the_real_host() {
    let clock = FakeClock::new(NOW);
    let mut gate = RateLimiter::new(1);
    let t = transport();
    let start = std::time::Instant::now();
    let r = fetch_releases(&t, &clock, &mut gate, API_BASE, None);
    match r {
        Err(ApiError::Network(m)) => assert!(m.contains("switched off"), "{m}"),
        other => panic!("{other:?}"),
    }
    assert!(start.elapsed().as_millis() < 100);
}

#[test]
fn up2_picks_the_newest_usable_release_above_the_running_one() {
    let list = serde_json::json!([
        full("appraiser-v0.1.0", "0.1.0"),
        full("appraiser-v0.3.0", "0.3.0"),
        full("appraiser-v0.2.0", "0.2.0"),
        full("harness-v9.0.0", "9.0.0"),
    ]);
    let o = pick_update(&list.to_string(), v("0.1.0"), "windows-x64")
        .unwrap()
        .unwrap();
    assert_eq!(o.version, v("0.3.0"));
    assert_eq!(o.notes, "notes");
    assert_eq!(
        pick_update(&list.to_string(), v("0.3.0"), "windows-x64").unwrap(),
        None,
        "nothing above the running version"
    );
    assert_eq!(
        pick_update(&list.to_string(), v("0.1.0"), "linux-arm").unwrap(),
        None,
        "no zip for this platform"
    );
}

/// UP2, PD5: drafts and prereleases (a withdrawn release) are ignored; so are releases without
/// the zip or the checksum file, and malformed entries are skipped, never fatal.
#[test]
fn up2_pd5_withdrawn_incomplete_and_malformed_releases_are_skipped() {
    let a = assets("0.9.0");
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let list = serde_json::json!([
        release("appraiser-v0.9.0", false, true, &a),
        release("appraiser-v0.9.0", true, false, &a),
        release("appraiser-v0.8.0", false, false, &["appraiser-0.8.0-windows-x64.zip"]),
        release("appraiser-v0.7.0", false, false, &["SHA256SUMS.txt"]),
        release("appraiser-v0.6.0", false, false, &["appraiser-0.5.0-windows-x64.zip", "SHA256SUMS.txt"]),
        {"tag_name": "appraiser-v0.5.5", "assets": []},
        {"tag_name": "appraiser-v0.5.4", "draft": "false", "prerelease": false, "assets": a},
        {"tag_name": 7, "draft": false, "prerelease": false},
        {"tag_name": "appraiser-v1.0.0-rc.1", "draft": false, "prerelease": false, "assets": a},
        {"tag_name": "appraiser-v../../evil", "draft": false, "prerelease": false, "assets": a},
        null,
        "text",
        full("appraiser-v0.2.0", "0.2.0"),
    ]);
    let o = pick_update(&list.to_string(), v("0.1.0"), "windows-x64").unwrap();
    assert_eq!(o.map(|o| o.version), Some(v("0.2.0")));
    for bad in ["{}", "{\"message\":\"Not Found\"}", "not json"] {
        assert!(
            matches!(
                pick_update(bad, v("0.1.0"), "windows-x64"),
                Err(ApiError::SiteChanged { .. })
            ),
            "{bad}"
        );
    }
}

/// UP3/Z4: the page opened is built from the parsed version, never taken from the response.
#[test]
fn up3_the_release_page_comes_from_the_parsed_version() {
    let mut r = full("appraiser-v0.2.0", "0.2.0");
    r["html_url"] = serde_json::json!("https://evil.example/");
    let o = pick_update(
        &serde_json::json!([r]).to_string(),
        v("0.1.0"),
        "windows-x64",
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        release_page(o.version),
        "https://github.com/liyoclaw1242/poe2-harness/releases/tag/appraiser-v0.2.0"
    );
}
