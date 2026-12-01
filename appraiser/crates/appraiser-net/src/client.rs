//! Anonymous trade2 client (gates C1–C13).

use crate::clock::Clock;
use crate::limiter::{key as limiter_key, Acquire, Gate, Verdict};
use crate::transport::{HttpRequest, HttpResponse, Method, Transport, TransportError};
use crate::USER_AGENT;
use appraiser_core::link::percent_encode;
use appraiser_core::price::Listing;
use reqwest::Url;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

/// Production host of the international realm.
pub const INTL_HOST: &str = "www.pathofexile.com";
/// Production base URL of the international realm.
pub const INTL_BASE: &str = "https://www.pathofexile.com";
/// Production host and base URL of the TW realm (RL1).
pub const TW_HOST: &str = "pathofexile.tw";
pub const TW_BASE: &str = "https://pathofexile.tw";
/// poe.ninja (N).
pub const NINJA_HOST: &str = "poe.ninja";
pub const NINJA_BASE: &str = "https://poe.ninja";
/// Production hosts the clients may talk to (C12, G2-3).
pub const ALLOWED_HOSTS: [&str; 3] = [INTL_HOST, TW_HOST, NINJA_HOST];
/// Minimum gap between two poe.ninja requests in one process (N3).
pub const NINJA_GAP_MS: u64 = 300;
/// Block after a poe.ninja 429 without `Retry-After` (N5).
pub const NINJA_DEFAULT_BLOCK_S: u64 = 600;
/// Most ids per fetch call.
pub const FETCH_CHUNK: usize = 10;
/// Most listings per `price`.
pub const MAX_LISTINGS: usize = 20;
/// Lifetime of the in-memory search cache.
pub const SEARCH_CACHE_MS: u64 = 5 * 60 * 1000;
/// Invalid (4xx) responses tolerated within `INVALID_WINDOW_MS` before refusing.
pub const MAX_INVALID: usize = 3;
pub const INVALID_WINDOW_MS: u64 = 10 * 60 * 1000;
/// QC2: a body refused as too complex is not sent again for this long.
pub const TOO_COMPLEX_REMEMBER_MS: u64 = 5 * 60 * 1000;
/// QC2: this many "too complex" answers within `INVALID_WINDOW_MS` trigger the general stop.
pub const MAX_TOO_COMPLEX: usize = 4;
/// Longest wait the client sleeps through; a longer one is returned as `RateLimited`.
pub const MAX_SLEEP_MS: u64 = 60_000;

#[derive(Clone, Debug, PartialEq)]
pub enum ApiError {
    Timeout,
    Network(String),
    RateLimited {
        retry_after_s: u64,
    },
    /// Cloudflare challenge (or an HTML page where JSON was expected).
    Challenge {
        url: String,
    },
    /// Cloudflare block page.
    Blocked {
        url: String,
    },
    Redirect {
        status: u16,
        location: Option<String>,
    },
    /// 4xx other than 429, with the site's `error.message`.
    BadRequest {
        status: u16,
        message: String,
    },
    Server {
        status: u16,
    },
    /// The client refuses to send (invalid-request limit, host not allowed, …).
    Refused(String),
    Decode(String),
    /// QC1: a 4xx whose site message says the query is too complex; never retried, not counted
    /// toward the invalid stop. `repeat` is true when the same body was refused less than five
    /// minutes ago and nothing was sent (QC2).
    TooComplex {
        message: String,
        repeat: bool,
    },
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Timeout => write!(f, "the trade site did not answer in time"),
            ApiError::Network(m) => write!(f, "network error: {m}"),
            ApiError::RateLimited { retry_after_s } => write!(
                f,
                "rate limited by the trade site; try again in {retry_after_s} s"
            ),
            ApiError::Challenge { url } => write!(
                f,
                "the trade site answered with a Cloudflare challenge ({url}); open the trade site in your browser instead"
            ),
            ApiError::Blocked { url } => write!(
                f,
                "the trade site blocked this request ({url}); open the trade site in your browser instead"
            ),
            ApiError::Redirect { status, location } => write!(
                f,
                "the trade site answered with a redirect ({status} to {}); redirects are not followed",
                location.as_deref().unwrap_or("?")
            ),
            ApiError::BadRequest { status, message } => {
                write!(f, "the trade site refused the request ({status}): {message}")
            }
            ApiError::Server { status } => write!(f, "the trade site had an error ({status})"),
            ApiError::Refused(m) => write!(f, "request not sent: {m}"),
            ApiError::Decode(m) => write!(f, "unexpected response: {m}"),
            ApiError::TooComplex { message, repeat } => {
                if *repeat {
                    write!(f, "the same search was refused as too complex less than five minutes ago, so it was not sent again")?;
                } else {
                    write!(f, "the trade site refused the search as too complex ({message})")?;
                }
                write!(f, "; untick some modifiers, prefer the pseudo totals to their separate lines, or set a modifier's mechanism back from any (each any adds a group)")
            }
        }
    }
}

impl std::error::Error for ApiError {}

#[derive(Clone, Debug, PartialEq)]
pub struct SearchResult {
    pub id: String,
    pub result: Vec<String>,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct League {
    pub id: String,
    pub text: String,
}

/// Told to the caller before the client sleeps.
#[derive(Clone, Debug, PartialEq)]
pub struct WaitInfo {
    pub policy: String,
    pub wait_ms: u64,
    pub reason: String,
}

type WaitHook = Box<dyn FnMut(&WaitInfo)>;
type PersistHook<G> = Box<dyn FnMut(&G, &[u64], &[(u64, u64)])>;

pub struct TradeClient<G: Gate> {
    pub(crate) base: String,
    pub(crate) host: String,
    pub(crate) loopback: bool,
    pub(crate) transport: Box<dyn Transport>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) gate: G,
    pub(crate) cache: HashMap<String, (u64, SearchResult)>,
    pub(crate) invalid: Vec<u64>,
    /// QC2: (time, body fingerprint) of recent "too complex" answers.
    pub(crate) too_complex: Vec<(u64, u64)>,
    pub(crate) on_wait: Option<WaitHook>,
    pub(crate) on_persist: Option<PersistHook<G>>,
    /// A poe.ninja client (N3, N5).
    pub(crate) ninja: bool,
    pub(crate) last_ninja: Option<u64>,
}

/// `host` or `host:port` of a URL.
fn host_port(u: &Url) -> String {
    let host = u.host_str().unwrap_or("");
    match u.port() {
        Some(p) => format!("{host}:{p}"),
        None => host.to_string(),
    }
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "[::1]")
}

/// C12: `https` to a production host, or (with `loopback_ok`) `http`/`https` to a loopback host.
pub fn url_allowed(url: &str, loopback_ok: bool) -> bool {
    let Ok(u) = Url::parse(url) else { return false };
    if !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    let Some(host) = u.host_str() else {
        return false;
    };
    match u.scheme() {
        "https" if ALLOWED_HOSTS.contains(&host) && u.port().is_none() => true,
        "http" | "https" => loopback_ok && is_loopback_host(host),
        _ => false,
    }
}

fn looks_like_html(resp: &HttpResponse) -> bool {
    resp.header("content-type")
        .is_some_and(|c| c.contains("text/html"))
        || resp.body.trim_start().starts_with('<')
}

/// B1-1: nothing is sent for an empty or blank league.
fn need_league(league: &str) -> Result<(), ApiError> {
    if league.trim().is_empty() {
        return Err(ApiError::Refused(
            "a league is needed; choose one (see `appraiser leagues`)".into(),
        ));
    }
    Ok(())
}

impl<G: Gate> TradeClient<G> {
    /// `base_url` is `INTL_BASE` in production; tests pass a loopback URL (C9).
    pub fn new(
        base_url: &str,
        transport: Box<dyn Transport>,
        clock: Arc<dyn Clock>,
        gate: G,
    ) -> Result<TradeClient<G>, ApiError> {
        Self::build(base_url, transport, clock, gate, false)
    }

    fn build(
        base_url: &str,
        transport: Box<dyn Transport>,
        clock: Arc<dyn Clock>,
        gate: G,
        ninja: bool,
    ) -> Result<TradeClient<G>, ApiError> {
        let base = base_url.trim_end_matches('/').to_string();
        let u = Url::parse(&base)
            .map_err(|_| ApiError::Refused(format!("'{base_url}' is not a URL")))?;
        let bare = u.host_str().unwrap_or("").to_string();
        let loopback = is_loopback_host(&bare);
        let own_kind = if ninja {
            bare == NINJA_HOST
        } else {
            bare == INTL_HOST || bare == TW_HOST
        };
        if !url_allowed(&base, loopback) || !(loopback || own_kind) {
            let allowed = if ninja {
                NINJA_BASE.to_string()
            } else {
                format!("{INTL_BASE} or {TW_BASE}")
            };
            return Err(ApiError::Refused(format!(
                "'{base_url}' is not an allowed host for this client; only {allowed} or a loopback address"
            )));
        }
        let host = host_port(&u);
        Ok(TradeClient {
            base,
            host,
            loopback,
            transport,
            clock,
            gate,
            cache: HashMap::new(),
            invalid: Vec::new(),
            too_complex: Vec::new(),
            on_wait: None,
            on_persist: None,
            ninja,
            last_ninja: None,
        })
    }

    pub fn on_wait(&mut self, hook: impl FnMut(&WaitInfo) + 'static) {
        self.on_wait = Some(Box::new(hook));
    }

    /// Called with the limiter, the recent invalid-request times and the recent "too complex"
    /// marks after every recorded response and before every sleep, so a caller can persist them.
    pub fn on_persist(&mut self, hook: impl FnMut(&G, &[u64], &[(u64, u64)]) + 'static) {
        self.on_persist = Some(Box::new(hook));
    }

    /// Restores invalid-request times saved by an earlier run (C6 across runs).
    pub fn set_invalid(&mut self, times: Vec<u64>) {
        self.invalid = times;
    }

    /// Restores "too complex" marks saved by an earlier run (QC2 across runs).
    pub fn set_too_complex(&mut self, marks: Vec<(u64, u64)>) {
        self.too_complex = marks;
    }

    /// (time, body fingerprint) of recent "too complex" answers.
    pub fn too_complex_marks(&self) -> &[(u64, u64)] {
        &self.too_complex
    }

    /// Invalid-request (4xx) times within the last ten minutes.
    pub fn invalid_times(&self) -> &[u64] {
        &self.invalid
    }

    pub fn gate(&self) -> &G {
        &self.gate
    }

    pub fn into_gate(self) -> G {
        self.gate
    }

    fn persist(&mut self) {
        if let Some(mut hook) = self.on_persist.take() {
            hook(&self.gate, &self.invalid, &self.too_complex);
            self.on_persist = Some(hook);
        }
    }

    /// Persists the state, then sleeps until `until`. Waits above `MAX_SLEEP_MS` are not slept:
    /// they come back as `RateLimited` so the caller does not hold the state lock for minutes.
    fn wait(&mut self, policy: &str, until: u64, reason: &str) -> Result<(), ApiError> {
        let now = self.clock.now_ms();
        if until <= now {
            return Ok(());
        }
        let wait_ms = until - now;
        self.persist();
        if wait_ms > MAX_SLEEP_MS {
            return Err(ApiError::RateLimited {
                retry_after_s: wait_ms.div_ceil(1000),
            });
        }
        let info = WaitInfo {
            policy: policy.to_string(),
            wait_ms,
            reason: reason.to_string(),
        };
        if let Some(h) = self.on_wait.as_mut() {
            h(&info);
        }
        self.clock.sleep_ms(wait_ms);
        Ok(())
    }

    /// C12 and G2-3: an allowed URL, on this client's own host.
    fn check_url(&self, url: &str) -> Result<(), ApiError> {
        let own = Url::parse(url)
            .map(|u| host_port(&u) == self.host)
            .unwrap_or(false);
        if !url_allowed(url, self.loopback) || !own {
            return Err(ApiError::Refused(format!(
                "{url} is not an allowed URL for this client"
            )));
        }
        Ok(())
    }

    /// poe.ninja: no rate-limit headers to follow; at least 300 ms between requests, a 429 is
    /// never retried and blocks poe.ninja for `Retry-After` or ten minutes (N3, N5).
    fn execute_ninja(&mut self, policy: &str, req: HttpRequest) -> Result<HttpResponse, ApiError> {
        let key = limiter_key(&self.host, "ninja");
        let now = self.clock.now_ms();
        if let Some(until) = self.gate.blocked_until(&key, now) {
            return Err(ApiError::RateLimited {
                retry_after_s: (until - now).div_ceil(1000),
            });
        }
        if let Some(last) = self.last_ninja {
            self.wait(policy, last + NINJA_GAP_MS, "poe.ninja spacing")?;
        }
        let sent = self.transport.send(&req);
        let now = self.clock.now_ms();
        self.last_ninja = Some(now);
        let resp = sent.map_err(|e| match e {
            TransportError::Timeout => ApiError::Timeout,
            TransportError::Connect(m) | TransportError::Other(m) => ApiError::Network(m),
        })?;
        let url = req.url.clone();
        if resp
            .header("cf-mitigated")
            .is_some_and(|v| v.eq_ignore_ascii_case("challenge"))
        {
            return Err(ApiError::Challenge { url });
        }
        match resp.status {
            200..=299 if looks_like_html(&resp) => Err(ApiError::Challenge { url }),
            200..=299 => Ok(resp),
            300..=399 => Err(ApiError::Redirect {
                status: resp.status,
                location: resp.header("location").map(str::to_string),
            }),
            429 => {
                let retry_after_s = resp
                    .header("retry-after")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(NINJA_DEFAULT_BLOCK_S);
                self.gate.block(&key, now + retry_after_s * 1000);
                self.persist();
                Err(ApiError::RateLimited { retry_after_s })
            }
            403 if looks_like_html(&resp) => Err(ApiError::Blocked { url }),
            503 if looks_like_html(&resp) => Err(ApiError::Challenge { url }),
            400..=499 => Err(ApiError::BadRequest {
                status: resp.status,
                message: format!("HTTP {}", resp.status),
            }),
            s => Err(ApiError::Server { status: s }),
        }
    }

    fn request(&self, method: Method, url: String, body: Option<String>) -> HttpRequest {
        let mut headers = vec![
            ("User-Agent".to_string(), USER_AGENT.to_string()),
            ("Accept".to_string(), "application/json".to_string()),
        ];
        if method == Method::Post {
            headers.push(("Content-Type".to_string(), "application/json".to_string()));
        }
        HttpRequest {
            method,
            url,
            headers,
            body,
        }
    }

    /// Sends one request through the limiter, with the C5/C6/C11 classification.
    fn execute(&mut self, policy: &str, req: HttpRequest) -> Result<HttpResponse, ApiError> {
        let now = self.clock.now_ms();
        self.invalid.retain(|t| t + INVALID_WINDOW_MS > now);
        if self.invalid.len() >= MAX_INVALID {
            return Err(ApiError::Refused(format!(
                "{MAX_INVALID} invalid requests within ten minutes; the client stops to protect access to the trade site"
            )));
        }
        self.too_complex
            .retain(|(t, _)| t + INVALID_WINDOW_MS > now);
        if self.too_complex.len() >= MAX_TOO_COMPLEX {
            return Err(ApiError::Refused(format!(
                "{MAX_TOO_COMPLEX} searches refused as too complex within ten minutes; the client stops to protect access to the trade site"
            )));
        }
        let print = fingerprint(&req.url, req.body.as_deref());
        if req.body.is_some()
            && self
                .too_complex
                .iter()
                .any(|(t, f)| *f == print && t + TOO_COMPLEX_REMEMBER_MS > now)
        {
            return Err(ApiError::TooComplex {
                message: String::new(),
                repeat: true,
            });
        }
        self.check_url(&req.url)?;
        if self.ninja {
            return self.execute_ninja(policy, req);
        }
        let key = limiter_key(&self.host, policy);
        let mut attempt = 0;
        loop {
            loop {
                let now = self.clock.now_ms();
                match self.gate.acquire(&key, now) {
                    Acquire::Release => break,
                    Acquire::Wait { until_ms } => self.wait(policy, until_ms, "rate limit")?,
                    Acquire::AwaitResponse => {
                        return Err(ApiError::Refused("waiting for an earlier response".into()))
                    }
                }
            }
            let sent = self.transport.send(&req);
            let now = self.clock.now_ms();
            let resp = match sent {
                Ok(r) => r,
                Err(e) => {
                    self.gate.record(&key, now, 0, &[], attempt);
                    self.persist();
                    return Err(match e {
                        TransportError::Timeout => ApiError::Timeout,
                        TransportError::Connect(m) | TransportError::Other(m) => {
                            ApiError::Network(m)
                        }
                    });
                }
            };
            let verdict = self
                .gate
                .record(&key, now, resp.status, &resp.headers, attempt);
            self.persist();
            let url = req.url.clone();
            if resp
                .header("cf-mitigated")
                .is_some_and(|v| v.eq_ignore_ascii_case("challenge"))
            {
                return Err(ApiError::Challenge { url });
            }
            match resp.status {
                200..=299 => {
                    if looks_like_html(&resp) {
                        return Err(ApiError::Challenge { url });
                    }
                    return Ok(resp);
                }
                300..=399 => {
                    return Err(ApiError::Redirect {
                        status: resp.status,
                        location: resp.header("location").map(str::to_string),
                    })
                }
                429 => match verdict {
                    Verdict::RetryAt(t) if attempt == 0 => {
                        self.wait(policy, t, "Retry-After")?;
                        attempt += 1;
                        continue;
                    }
                    Verdict::RateLimited { retry_after_s } => {
                        return Err(ApiError::RateLimited { retry_after_s })
                    }
                    _ => {
                        let retry_after_s = resp
                            .header("retry-after")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(crate::limiter::DEFAULT_RETRY_AFTER_S);
                        return Err(ApiError::RateLimited { retry_after_s });
                    }
                },
                403 if looks_like_html(&resp) => return Err(ApiError::Blocked { url }),
                503 if looks_like_html(&resp) => return Err(ApiError::Challenge { url }),
                400..=499 => {
                    let message = serde_json::from_str::<Value>(&resp.body)
                        .ok()
                        .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
                        .unwrap_or_else(|| format!("HTTP {}", resp.status));
                    if message.to_lowercase().contains("too complex") {
                        self.too_complex.push((now, print));
                        self.persist();
                        return Err(ApiError::TooComplex {
                            message,
                            repeat: false,
                        });
                    }
                    self.invalid.push(now);
                    self.persist();
                    return Err(ApiError::BadRequest {
                        status: resp.status,
                        message,
                    });
                }
                s => return Err(ApiError::Server { status: s }),
            }
        }
    }

    /// `POST /api/trade2/search/poe2/{league}`.
    pub fn search(&mut self, league: &str, body: &str) -> Result<SearchResult, ApiError> {
        need_league(league)?;
        let cache_key = format!("{}|{league}|{body}", self.base);
        let now = self.clock.now_ms();
        if let Some((t, r)) = self.cache.get(&cache_key) {
            if now < t + SEARCH_CACHE_MS {
                return Ok(r.clone());
            }
        }
        let url = format!(
            "{}/api/trade2/search/poe2/{}",
            self.base,
            percent_encode(league)
        );
        let req = self.request(Method::Post, url, Some(body.to_string()));
        let resp = self.execute("search", req)?;
        let v: Value =
            serde_json::from_str(&resp.body).map_err(|e| ApiError::Decode(e.to_string()))?;
        let id = v["id"]
            .as_str()
            .ok_or_else(|| ApiError::Decode("search response without id".into()))?;
        let result = v["result"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let r = SearchResult {
            id: id.to_string(),
            result,
            total: v["total"].as_u64().unwrap_or(0),
        };
        self.cache.insert(cache_key, (now, r.clone()));
        Ok(r)
    }

    /// `GET /api/trade2/fetch/{ids}?query={id}`, in chunks of 10.
    pub fn fetch(&mut self, ids: &[String], query_id: &str) -> Result<Vec<Listing>, ApiError> {
        let mut out = Vec::new();
        for chunk in ids.chunks(FETCH_CHUNK) {
            let joined: Vec<String> = chunk.iter().map(|i| percent_encode(i)).collect();
            let url = format!(
                "{}/api/trade2/fetch/{}?query={}",
                self.base,
                joined.join(","),
                percent_encode(query_id)
            );
            let req = self.request(Method::Get, url, None);
            let resp = self.execute("fetch", req)?;
            out.extend(listings_from_fetch(&resp.body)?);
        }
        Ok(out)
    }

    /// One search, then fetches for the first `n` results (at most 20). No fetch on zero results.
    pub fn price(
        &mut self,
        league: &str,
        body: &str,
        n: usize,
    ) -> Result<(SearchResult, Vec<Listing>), ApiError> {
        need_league(league)?;
        let s = self.search(league, body)?;
        let take = n.clamp(1, MAX_LISTINGS).min(s.result.len());
        let listings = if take == 0 {
            Vec::new()
        } else {
            self.fetch(&s.result[..take], &s.id)?
        };
        Ok((s, listings))
    }

    /// A poe.ninja client: 429 is never retried and blocks poe.ninja for `Retry-After` (or ten
    /// minutes); at least 300 ms between two requests (N3, N5).
    pub fn new_ninja(
        base_url: &str,
        transport: Box<dyn Transport>,
        clock: Arc<dyn Clock>,
        gate: G,
    ) -> Result<TradeClient<G>, ApiError> {
        Self::build(base_url, transport, clock, gate, true)
    }

    /// `POST /api/trade2/exchange/poe2/{league}`, policy `exchange` (BX1). Returns the raw body.
    pub fn exchange(&mut self, league: &str, body: &str) -> Result<String, ApiError> {
        need_league(league)?;
        let url = format!(
            "{}/api/trade2/exchange/poe2/{}",
            self.base,
            percent_encode(league)
        );
        let req = self.request(Method::Post, url, Some(body.to_string()));
        Ok(self.execute("exchange", req)?.body)
    }

    /// `GET /api/trade2/data/{kind}` for `stats`, `items` or `static`, each under its own policy
    /// label (DR1). Returns the raw body.
    pub fn data(&mut self, kind: &str) -> Result<String, ApiError> {
        if !["stats", "items", "static"].contains(&kind) {
            return Err(ApiError::Refused(format!("unknown data endpoint {kind}")));
        }
        let url = format!("{}/api/trade2/data/{kind}", self.base);
        let req = self.request(Method::Get, url, None);
        Ok(self.execute(&format!("data-{kind}"), req)?.body)
    }

    /// `GET /poe2/api/economy/exchange/current/overview?league=&type=` (N). Raw body.
    pub fn ninja_exchange(&mut self, league: &str, kind: &str) -> Result<String, ApiError> {
        need_league(league)?;
        let url = format!(
            "{}/poe2/api/economy/exchange/current/overview?league={}&type={}",
            self.base,
            percent_encode(league),
            percent_encode(kind)
        );
        let req = self.request(Method::Get, url, None);
        Ok(self.execute("ninja", req)?.body)
    }

    /// `GET /poe2/api/economy/stash/current/item/overview?league=&type=` (N). Raw body.
    pub fn ninja_items(&mut self, league: &str, kind: &str) -> Result<String, ApiError> {
        need_league(league)?;
        let url = format!(
            "{}/poe2/api/economy/stash/current/item/overview?league={}&type={}",
            self.base,
            percent_encode(league),
            percent_encode(kind)
        );
        let req = self.request(Method::Get, url, None);
        Ok(self.execute("ninja", req)?.body)
    }

    /// `GET /api/trade2/data/leagues`.
    pub fn leagues(&mut self) -> Result<Vec<League>, ApiError> {
        let url = format!("{}/api/trade2/data/leagues", self.base);
        let req = self.request(Method::Get, url, None);
        let resp = self.execute("leagues", req)?;
        let v: Value =
            serde_json::from_str(&resp.body).map_err(|e| ApiError::Decode(e.to_string()))?;
        Ok(v["result"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|l| {
                        let id = l["id"].as_str()?.to_string();
                        let text = l["text"].as_str().unwrap_or(&id).to_string();
                        Some(League { id, text })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }
}

/// Reduces a fetch response to listings, dropping every account field (S3).
pub fn listings_from_fetch(body: &str) -> Result<Vec<Listing>, ApiError> {
    let v: Value = serde_json::from_str(body).map_err(|e| ApiError::Decode(e.to_string()))?;
    let arr = v["result"]
        .as_array()
        .ok_or_else(|| ApiError::Decode("fetch response without result".into()))?;
    Ok(arr
        .iter()
        .filter(|e| !e.is_null())
        .map(|e| {
            let listing = &e["listing"];
            let price = &listing["price"];
            Listing {
                amount: price["amount"].as_f64(),
                currency: price["currency"].as_str().map(str::to_string),
                indexed: listing["indexed"].as_str().map(str::to_string),
            }
        })
        .collect())
}

/// QC2: a stable 64-bit FNV-1a fingerprint of a request's URL and body (stable across runs, unlike
/// the standard hasher, so a persisted mark still matches).
fn fingerprint(url: &str, body: Option<&str>) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in url
        .bytes()
        .chain(std::iter::once(0u8))
        .chain(body.unwrap_or("").bytes())
    {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FakeClock;
    use crate::limiter::RateLimiter;
    use std::sync::Mutex;

    struct Recording(Arc<Mutex<usize>>);
    impl Transport for Recording {
        fn send(&self, _req: &HttpRequest) -> Result<HttpResponse, TransportError> {
            *self.0.lock().unwrap() += 1;
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: "{}".into(),
            })
        }
    }

    /// C12: the allow-list runs on every request, not only on the base URL.
    #[test]
    fn c12_every_request_url_is_checked() {
        let sent = Arc::new(Mutex::new(0));
        let mut c = TradeClient::new(
            INTL_BASE,
            Box::new(Recording(sent.clone())),
            Arc::new(FakeClock::new(1)),
            RateLimiter::new(1),
        )
        .unwrap();
        for url in [
            "https://example.net/api/trade2/data/leagues",
            "http://www.pathofexile.com/api/trade2/data/leagues",
            "http://127.0.0.1:8080/api",
        ] {
            let req = c.request(Method::Get, url.to_string(), None);
            let r = c.execute("leagues", req);
            assert!(matches!(r, Err(ApiError::Refused(_))), "{url}: {r:?}");
        }
        assert_eq!(*sent.lock().unwrap(), 0, "nothing sent");
        let ok = c.request(
            Method::Get,
            format!("{INTL_BASE}/api/trade2/data/leagues"),
            None,
        );
        assert!(c.execute("leagues", ok).is_ok());
        assert_eq!(*sent.lock().unwrap(), 1);
    }

    /// G2-3: a client reaches only its own host, even among the allowed ones.
    #[test]
    fn g2_3_client_reaches_only_its_own_host() {
        let sent = Arc::new(Mutex::new(0));
        let mut c = TradeClient::new(
            INTL_BASE,
            Box::new(Recording(sent.clone())),
            Arc::new(FakeClock::new(1)),
            RateLimiter::new(1),
        )
        .unwrap();
        for url in [
            "https://pathofexile.tw/api/trade2/data/leagues",
            "https://poe.ninja/poe2/api/x",
        ] {
            let req = c.request(Method::Get, url.to_string(), None);
            assert!(
                matches!(c.execute("leagues", req), Err(ApiError::Refused(_))),
                "{url}"
            );
        }
        assert_eq!(*sent.lock().unwrap(), 0);
        assert!(url_allowed(
            "https://pathofexile.tw/api/trade2/data/leagues",
            false
        ));
    }
}
