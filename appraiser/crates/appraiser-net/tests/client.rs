//! Gates C1–C13 and S3 (fetch parsing). Every test talks to the in-process mock server.

use appraiser_net::client::{listings_from_fetch, url_allowed};
use appraiser_net::limiter::{Acquire, Gate, RateLimiter, Verdict};
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::*;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const START: u64 = 1_764_547_200_000;

fn fixture(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/http")
        .join(name);
    std::fs::read_to_string(p).unwrap()
}

fn transport() -> Box<dyn Transport> {
    Box::new(ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10)).unwrap())
}

fn client(url: &str, clock: &FakeClock) -> TradeClient<RateLimiter> {
    let c = TradeClient::new(
        url,
        transport(),
        Arc::new(clock.clone()),
        RateLimiter::new(1),
    );
    assert!(c.is_ok(), "client: {:?}", c.as_ref().err());
    c.unwrap()
}

fn limits(rule: &str, state: &str) -> Vec<(&'static str, String)> {
    vec![
        ("X-Rate-Limit-Policy", "trade-search-request-limit".into()),
        ("X-Rate-Limit-Rules", "Ip".into()),
        ("X-Rate-Limit-Ip", rule.into()),
        ("X-Rate-Limit-Ip-State", state.into()),
    ]
}

fn with(mut r: MockResponse, hs: Vec<(&'static str, String)>) -> MockResponse {
    for (k, v) in hs {
        r = r.with_header(k, &v);
    }
    r
}

const BODY: &str = r#"{"query":{"status":{"option":"securable"}},"sort":{"price":"asc"}}"#;

fn body_n(n: usize) -> String {
    format!(
        r#"{{"query":{{"status":{{"option":"securable"}},"type":"T{n}"}},"sort":{{"price":"asc"}}}}"#
    )
}

fn ids(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("id{i:02}")).collect()
}

fn fetch_body_for(path: &str) -> String {
    let list = path
        .split("/fetch/")
        .nth(1)
        .unwrap()
        .split('?')
        .next()
        .unwrap();
    let items: Vec<String> = list
        .split(',')
        .map(|id| {
            format!(
                r#"{{"id":"{id}","listing":{{"indexed":"2026-11-30T10:00:00Z","account":{{"name":"tester_one"}},"price":{{"type":"~price","amount":2,"currency":"exalted"}}}},"item":{{}}}}"#
            )
        })
        .collect();
    format!(r#"{{"result":[{}]}}"#, items.join(","))
}

fn search_and_fetch_mock(n_results: usize) -> MockServer {
    MockServer::start(move |r, _| {
        if r.method == "POST" {
            let ids: Vec<String> = ids(n_results).iter().map(|s| format!("\"{s}\"")).collect();
            MockResponse::json(
                200,
                &format!(
                    r#"{{"id":"Qid","result":[{}],"total":{n_results}}}"#,
                    ids.join(",")
                ),
            )
        } else {
            MockResponse::json(200, &fetch_body_for(&r.path))
        }
    })
}

#[test]
fn c1_exact_user_agent_accept_content_type_and_no_session_headers() {
    let mock = search_and_fetch_mock(3);
    let clock = FakeClock::new(START);
    let mut c = client(&mock.url(), &clock);
    let r = c.price("Standard", BODY, 10);
    assert!(r.is_ok(), "{r:?}");
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 2);
    let ua_prefix = format!("{}{}", "poe2-harness", "-appraiser/");
    assert_eq!(
        USER_AGENT,
        format!("{ua_prefix}{}", env!("CARGO_PKG_VERSION"))
    );
    for r in &reqs {
        assert_eq!(r.header("user-agent"), Some(USER_AGENT), "exact User-Agent");
        assert_eq!(r.header("accept"), Some("application/json"));
        assert!(r.header("cookie").is_none());
        assert!(r.header("authorization").is_none());
        assert!(!r
            .headers
            .iter()
            .any(|(k, _)| k.to_ascii_lowercase().contains("session")));
    }
    assert_eq!(reqs[0].header("content-type"), Some("application/json"));
    assert_eq!(reqs[1].header("content-type"), None);
}

#[test]
fn c2_search_and_fetch_paths_and_fetch_count() {
    let mock = search_and_fetch_mock(25);
    let clock = FakeClock::new(START);
    let mut c = client(&mock.url(), &clock);
    let (s, listings) = c.price("Test League", BODY, 10).expect("price");
    assert_eq!((s.id.as_str(), s.total, s.result.len()), ("Qid", 25, 25));
    assert_eq!(listings.len(), 10);
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 2, "one search, one fetch");
    assert_eq!(reqs[0].method, "POST");
    assert_eq!(reqs[0].path, "/api/trade2/search/poe2/Test%20League");
    assert_eq!(reqs[0].body, BODY);
    assert_eq!(reqs[1].method, "GET");
    assert_eq!(
        reqs[1].path,
        format!("/api/trade2/fetch/{}?query=Qid", ids(10).join(","))
    );

    let mock20 = search_and_fetch_mock(25);
    let mut c = client(&mock20.url(), &clock);
    let (_, listings) = c.price("Test League", BODY, 20).expect("price");
    assert_eq!(listings.len(), 20);
    let reqs = mock20.requests();
    assert_eq!(reqs.len(), 3, "one search, two fetches");
    assert_eq!(
        reqs[2].path,
        format!("/api/trade2/fetch/{}?query=Qid", ids(20)[10..].join(","))
    );
}

struct SpyGate {
    inner: RateLimiter,
    log: Arc<Mutex<Vec<&'static str>>>,
}

impl Gate for SpyGate {
    fn acquire(&mut self, key: &str, now: u64) -> Acquire {
        self.log.lock().unwrap().push("ask");
        self.inner.acquire(key, now)
    }
    fn record(
        &mut self,
        key: &str,
        now: u64,
        status: u16,
        headers: &[(String, String)],
        attempt: u32,
    ) -> Verdict {
        self.log.lock().unwrap().push("update");
        self.inner.record(key, now, status, headers, attempt)
    }
}

struct SpyTransport {
    inner: Box<dyn Transport>,
    log: Arc<Mutex<Vec<&'static str>>>,
}

impl Transport for SpyTransport {
    fn send(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
        self.log.lock().unwrap().push("send");
        self.inner.send(req)
    }
}

#[test]
fn c3_asks_before_every_request_and_feeds_headers_back() {
    let mock = MockServer::start(|_, n| {
        with(
            MockResponse::json(200, r#"{"id":"Q","result":[],"total":0}"#),
            limits("2:4:60", &format!("{}:4:0", n + 1)),
        )
    });
    let clock = FakeClock::new(START);
    let log = Arc::new(Mutex::new(Vec::new()));
    let gate = SpyGate {
        inner: RateLimiter::new(1),
        log: log.clone(),
    };
    let t = Box::new(SpyTransport {
        inner: transport(),
        log: log.clone(),
    });
    let mut c = TradeClient::new(&mock.url(), t, Arc::new(clock.clone()), gate).expect("client");
    for i in 0..3 {
        let r = c.search("Standard", &body_n(i));
        assert!(r.is_ok(), "{r:?}");
    }
    assert!(clock.slept_ms() >= 4_000, "slept {} ms", clock.slept_ms());
    let mut calls = log.lock().unwrap().clone();
    calls.dedup();
    assert_eq!(calls, ["ask", "send", "update"].repeat(3));
}

#[test]
fn c4_429_is_retried_once_then_typed_error() {
    let mock = MockServer::start(|_, _| {
        MockResponse::json(
            429,
            r#"{"error":{"code":3,"message":"Rate limit exceeded"}}"#,
        )
        .with_header("Retry-After", "2")
    });
    let clock = FakeClock::new(START);
    let mut c = client(&mock.url(), &clock);
    let r = c.search("Standard", BODY);
    assert_eq!(r, Err(ApiError::RateLimited { retry_after_s: 2 }));
    assert_eq!(mock.requests().len(), 2, "one retry");
    assert!(clock.slept_ms() >= 2_000);

    let ok_second = MockServer::start(|_, n| {
        if n == 0 {
            MockResponse::json(429, "{}").with_header("Retry-After", "1")
        } else {
            MockResponse::json(200, &fixture("search_ring.json"))
        }
    });
    let mut c = client(&ok_second.url(), &clock);
    assert!(c.search("Standard", BODY).is_ok());
    assert_eq!(ok_second.requests().len(), 2);
}

#[test]
fn c5_challenge_and_block_are_typed_not_retried_no_cookies() {
    let clock = FakeClock::new(START);
    let mock = MockServer::start(|_, n| {
        if n == 0 {
            MockResponse::html(403, &fixture("challenge.html"))
                .with_header("cf-mitigated", "challenge")
                .with_header("Set-Cookie", "cf_test=abc; Path=/")
        } else {
            MockResponse::json(200, &fixture("search_ring.json"))
        }
    });
    let mut c = client(&mock.url(), &clock);
    let r = c.search("Standard", BODY);
    assert!(matches!(r, Err(ApiError::Challenge { .. })), "{r:?}");
    assert_eq!(mock.requests().len(), 1, "no retry");
    assert!(c.search("Standard", &body_n(1)).is_ok());
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 2);
    assert!(
        reqs[1].header("cookie").is_none(),
        "Set-Cookie is not sent back"
    );

    let blocked = MockServer::start(|_, _| MockResponse::html(403, "<html>blocked</html>"));
    let r = client(&blocked.url(), &clock).search("Standard", BODY);
    assert!(matches!(r, Err(ApiError::Blocked { .. })), "{r:?}");
    assert_eq!(blocked.requests().len(), 1);

    let unavailable = MockServer::start(|_, _| MockResponse::html(503, "<html>wait</html>"));
    let r = client(&unavailable.url(), &clock).search("Standard", BODY);
    assert!(matches!(r, Err(ApiError::Challenge { .. })), "{r:?}");

    let html_ok = MockServer::start(|_, _| MockResponse::html(200, "<!DOCTYPE html><html></html>"));
    let r = client(&html_ok.url(), &clock).search("Standard", BODY);
    assert!(matches!(r, Err(ApiError::Challenge { .. })), "{r:?}");
}

#[test]
fn c6_other_4xx_not_retried_three_in_ten_minutes_refuse() {
    let mock = MockServer::start(|_, _| MockResponse::json(400, &fixture("error_400.json")));
    let clock = FakeClock::new(START);
    let mut c = client(&mock.url(), &clock);
    let r = c.search("Standard", &body_n(0));
    assert_eq!(
        r,
        Err(ApiError::BadRequest {
            status: 400,
            message: "Invalid query (synthetic)".into()
        })
    );
    assert_eq!(mock.requests().len(), 1, "not retried");
    let _ = c.search("Standard", &body_n(1));
    clock.advance(11 * 60 * 1000);
    let _ = c.search("Standard", &body_n(2));
    assert_eq!(
        mock.requests().len(),
        3,
        "the first one aged out of the ten-minute window"
    );
    let _ = c.search("Standard", &body_n(3));
    let _ = c.search("Standard", &body_n(4));
    assert_eq!(
        mock.requests().len(),
        5,
        "three invalid responses within ten minutes so far"
    );
    let refused = c.search("Standard", &body_n(5));
    assert!(matches!(refused, Err(ApiError::Refused(_))), "{refused:?}");
    assert!(refused.unwrap_err().to_string().contains("invalid"));
    assert_eq!(mock.requests().len(), 5, "refused before sending");
}

#[test]
fn c7_timeout_is_typed_and_within_configured_time() {
    let mock = MockServer::start(|_, _| MockResponse::hang());
    let clock = FakeClock::new(START);
    let t =
        Box::new(ReqwestTransport::new(Duration::from_secs(1), Duration::from_secs(1)).unwrap());
    let mut c =
        TradeClient::new(&mock.url(), t, Arc::new(clock), RateLimiter::new(1)).expect("client");
    let started = Instant::now();
    let r = c.search("Standard", BODY);
    assert_eq!(r, Err(ApiError::Timeout));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn c8_zero_results_is_normal_and_fetches_nothing() {
    let mock = MockServer::start(|_, _| MockResponse::json(200, &fixture("search_empty.json")));
    let clock = FakeClock::new(START);
    let (s, listings) = client(&mock.url(), &clock)
        .price("Standard", BODY, 10)
        .expect("ok");
    assert_eq!(s.total, 0);
    assert!(listings.is_empty());
    assert_eq!(mock.requests().len(), 1);
}

#[test]
fn c9_base_url_injectable_production_constant() {
    assert_eq!(INTL_BASE, "https://www.pathofexile.com");
    let clock = Arc::new(FakeClock::new(START));
    assert!(TradeClient::new(
        "http://127.0.0.1:9",
        transport(),
        clock.clone(),
        RateLimiter::new(1)
    )
    .is_ok());
    assert!(TradeClient::new(INTL_BASE, transport(), clock.clone(), RateLimiter::new(1)).is_ok());
    for bad in [
        "http://example.com",
        "https://example.com",
        "ftp://127.0.0.1",
        "not a url",
        "http://localhost:9",
    ] {
        let r = TradeClient::new(bad, transport(), clock.clone(), RateLimiter::new(1));
        assert!(matches!(r, Err(ApiError::Refused(_))), "{bad}");
    }
}

#[test]
fn c10_identical_search_within_five_minutes_served_from_memory() {
    let mock = MockServer::start(|_, _| MockResponse::json(200, &fixture("search_ring.json")));
    let clock = FakeClock::new(START);
    let mut c = client(&mock.url(), &clock);
    let a = c.search("Standard", BODY).expect("first");
    let b = c.search("Standard", BODY).expect("second");
    assert_eq!(a, b);
    assert_eq!(mock.requests().len(), 1, "one POST");
    clock.advance(5 * 60 * 1000 + 1);
    c.search("Standard", BODY).expect("third");
    assert_eq!(mock.requests().len(), 2, "cache expired");
}

#[test]
fn c11_redirects_are_never_followed() {
    let clock = FakeClock::new(START);
    let same = MockServer::start(|_, _| {
        MockResponse::json(302, "{}").with_header("Location", "/elsewhere")
    });
    let r = client(&same.url(), &clock).search("Standard", BODY);
    assert_eq!(
        r,
        Err(ApiError::Redirect {
            status: 302,
            location: Some("/elsewhere".into())
        })
    );
    assert_eq!(
        same.requests().len(),
        1,
        "the second location gets no request"
    );

    let target = MockServer::start(|_, _| MockResponse::json(200, &fixture("search_ring.json")));
    let loc = format!("{}/api/trade2/search/poe2/Standard", target.url());
    let other =
        MockServer::start(move |_, _| MockResponse::json(302, "{}").with_header("Location", &loc));
    let r = client(&other.url(), &clock).search("Standard", BODY);
    assert!(
        matches!(r, Err(ApiError::Redirect { status: 302, .. })),
        "{r:?}"
    );
    assert_eq!(target.requests().len(), 0, "other host never contacted");
}

struct Canned(Arc<Mutex<Vec<String>>>);
impl Transport for Canned {
    fn send(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
        self.0.lock().unwrap().push(req.url.clone());
        Ok(HttpResponse {
            status: 200,
            headers: vec![],
            body: fixture("search_ring.json"),
        })
    }
}

#[test]
fn c12_allow_list_checked_on_every_request() {
    assert!(url_allowed(
        "https://www.pathofexile.com/api/trade2/data/leagues",
        false
    ));
    assert!(!url_allowed(
        "http://www.pathofexile.com/api/trade2/data/leagues",
        false
    ));
    assert!(!url_allowed(
        "https://pathofexile.com.example.net/api",
        false
    ));
    assert!(!url_allowed(
        &format!("https://www.pathofexile.com{}example.net/api", '@'),
        false
    ));
    assert!(
        !url_allowed("http://127.0.0.1:8080/api", false),
        "loopback only when overridden"
    );
    assert!(url_allowed("http://127.0.0.1:8080/api", true));
    assert!(
        !url_allowed("http://localhost:8080/api", true),
        "loopback is 127.0.0.1 and [::1] only"
    );
    assert!(url_allowed("http://[::1]:8080/api", true));
    assert!(!url_allowed("http://10.0.0.1/api", true));
    let sent = Arc::new(Mutex::new(Vec::new()));
    let clock = FakeClock::new(START);
    let mut c = TradeClient::new(
        INTL_BASE,
        Box::new(Canned(sent.clone())),
        Arc::new(clock),
        RateLimiter::new(1),
    )
    .expect("client");
    c.search("Standard", BODY).expect("search");
    c.search("Stand/../../evil", &body_n(1))
        .expect("league is one encoded path segment");
    let urls = sent.lock().unwrap().clone();
    assert_eq!(
        urls[0],
        "https://www.pathofexile.com/api/trade2/search/poe2/Standard"
    );
    assert!(
        urls[1].starts_with("https://www.pathofexile.com/api/trade2/search/poe2/Stand%2F"),
        "{}",
        urls[1]
    );
}

#[test]
fn s3_fetch_parsing_keeps_price_currency_age_only() {
    let listings = listings_from_fetch(&fixture("fetch_ring.json")).expect("parses");
    assert_eq!(listings.len(), 6);
    assert_eq!(listings[0].amount, Some(3.0));
    assert_eq!(listings[0].currency.as_deref(), Some("exalted"));
    assert_eq!(listings[0].indexed.as_deref(), Some("2026-11-30T10:00:00Z"));
    assert_eq!(listings[5].amount, None);
    assert!(!format!("{listings:?}").contains("tester"));
}

#[test]
fn long_waits_are_returned_not_slept() {
    let mock =
        MockServer::start(|_, _| MockResponse::json(429, "{}").with_header("Retry-After", "120"));
    let clock = FakeClock::new(START);
    let mut c = client(&mock.url(), &clock);
    assert_eq!(
        c.search("Standard", BODY),
        Err(ApiError::RateLimited { retry_after_s: 120 })
    );
    assert_eq!(clock.slept_ms(), 0, "no sleep above 60 s");
    assert_eq!(mock.requests().len(), 1, "no retry");
    clock.advance(10_000);
    assert_eq!(
        c.search("Standard", &body_n(1)),
        Err(ApiError::RateLimited { retry_after_s: 110 })
    );
    assert_eq!(mock.requests().len(), 1, "still blocked, nothing sent");
}
