//! Gates G2-3, G2-4 (client side), N3, N5, RL4, DR1 (client side), BX1 (client side).

use appraiser_net::client::{url_allowed, ALLOWED_HOSTS, NINJA_BASE, TW_BASE};
use appraiser_net::limiter::{key, Acquire, Gate, RateLimiter};
use appraiser_net::mock::{MockResponse, MockServer, RecordedRequest};
use appraiser_net::*;
use std::sync::Arc;
use std::time::Duration;

const START: u64 = 1_764_547_200_000;

fn transport() -> Box<dyn Transport> {
    Box::new(ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10)).unwrap())
}

fn trade(url: &str, clock: &FakeClock) -> TradeClient<RateLimiter> {
    TradeClient::new(
        url,
        transport(),
        Arc::new(clock.clone()),
        RateLimiter::new(1),
    )
    .expect("trade client")
}

fn ninja(url: &str, clock: &FakeClock) -> TradeClient<RateLimiter> {
    TradeClient::new_ninja(
        url,
        transport(),
        Arc::new(clock.clone()),
        RateLimiter::new(1),
    )
    .expect("ninja client")
}

fn assert_headers(r: &RecordedRequest) {
    assert_eq!(r.header("user-agent"), Some(USER_AGENT));
    assert_eq!(r.header("accept"), Some("application/json"));
    assert!(r.header("cookie").is_none() && r.header("authorization").is_none());
}

#[test]
fn g2_3_exactly_three_hosts_each_client_its_own() {
    assert_eq!(
        &ALLOWED_HOSTS[..],
        &["www.pathofexile.com", "pathofexile.tw", "poe.ninja"][..]
    );
    for ok in [
        "https://www.pathofexile.com/x",
        "https://pathofexile.tw/x",
        "https://poe.ninja/x",
    ] {
        assert!(url_allowed(ok, false), "{ok}");
    }
    for bad in [
        "https://www.pathofexile.tw/x",
        "https://api.poe.ninja/x",
        "http://poe.ninja/x",
        "https://poe.ninja.example/x",
    ] {
        assert!(!url_allowed(bad, false), "{bad}");
    }
    let clock = Arc::new(FakeClock::new(START));
    assert!(TradeClient::new(TW_BASE, transport(), clock.clone(), RateLimiter::new(1)).is_ok());
    assert!(TradeClient::new(INTL_BASE, transport(), clock.clone(), RateLimiter::new(1)).is_ok());
    assert!(
        matches!(
            TradeClient::new(NINJA_BASE, transport(), clock.clone(), RateLimiter::new(1)),
            Err(ApiError::Refused(_))
        ),
        "trade client refuses poe.ninja"
    );
    assert!(
        TradeClient::new_ninja(NINJA_BASE, transport(), clock.clone(), RateLimiter::new(1)).is_ok()
    );
    for t in [INTL_BASE, TW_BASE] {
        assert!(
            matches!(
                TradeClient::new_ninja(t, transport(), clock.clone(), RateLimiter::new(1)),
                Err(ApiError::Refused(_))
            ),
            "ninja client refuses {t}"
        );
    }
}

#[test]
fn g2_4_new_paths_send_the_same_headers_and_stop_on_challenge() {
    let clock = FakeClock::new(START);
    let ok = MockServer::start(|r, _| {
        if r.path.starts_with("/poe2/api/economy/exchange") {
            MockResponse::json(
                200,
                r#"{"core":{"items":[],"rates":{},"primary":"divine"},"lines":[],"items":[]}"#,
            )
        } else if r.path.starts_with("/poe2/api/economy/stash") {
            MockResponse::json(200, r#"{"lines":[]}"#)
        } else if r.path.contains("/exchange/") {
            MockResponse::json(200, r#"{"id":"X","result":{},"total":0}"#)
        } else {
            MockResponse::json(200, r#"{"result":[]}"#)
        }
    });
    let mut n = ninja(&ok.url(), &clock);
    assert!(n.ninja_exchange("Test League", "Currency").is_ok());
    assert!(n.ninja_items("Test League", "UniqueAccessories").is_ok());
    let mut t = trade(&ok.url(), &clock);
    assert!(t.exchange("Test League", "{}").is_ok());
    for kind in ["stats", "items", "static"] {
        assert!(t.data(kind).is_ok(), "{kind}");
    }
    let reqs = ok.requests();
    assert_eq!(reqs.len(), 6);
    reqs.iter().for_each(assert_headers);
    assert_eq!(
        reqs[0].path,
        "/poe2/api/economy/exchange/current/overview?league=Test%20League&type=Currency"
    );
    assert_eq!(
        reqs[1].path,
        "/poe2/api/economy/stash/current/item/overview?league=Test%20League&type=UniqueAccessories"
    );
    assert_eq!(
        (reqs[2].method.as_str(), reqs[2].path.as_str()),
        ("POST", "/api/trade2/exchange/poe2/Test%20League")
    );
    assert_eq!(reqs[2].header("content-type"), Some("application/json"));
    let paths: Vec<&str> = reqs[3..].iter().map(|r| r.path.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "/api/trade2/data/stats",
            "/api/trade2/data/items",
            "/api/trade2/data/static"
        ]
    );

    let ch = MockServer::start(|_, _| {
        MockResponse::html(403, "<html>c</html>").with_header("cf-mitigated", "challenge")
    });
    assert!(matches!(
        ninja(&ch.url(), &clock).ninja_exchange("L", "Currency"),
        Err(ApiError::Challenge { .. })
    ));
    assert!(matches!(
        trade(&ch.url(), &clock).exchange("L", "{}"),
        Err(ApiError::Challenge { .. })
    ));
    assert!(matches!(
        trade(&ch.url(), &clock).data("stats"),
        Err(ApiError::Challenge { .. })
    ));
    assert_eq!(ch.requests().len(), 3, "never retried");
}

#[test]
fn n3_at_least_300_ms_between_ninja_requests() {
    let clock = FakeClock::new(START);
    let mock = MockServer::start(|_, _| MockResponse::json(200, r#"{"lines":[]}"#));
    let mut n = ninja(&mock.url(), &clock);
    n.ninja_items("L", "UniqueAccessories").unwrap();
    n.ninja_items("L", "UniqueArmours").unwrap();
    assert!(clock.slept_ms() >= 300, "slept {}", clock.slept_ms());
    assert!(
        clock.slept_ms() < 1_000,
        "no first-contact pacing for poe.ninja: {}",
        clock.slept_ms()
    );
}

#[test]
fn n5_ninja_429_not_retried_and_blocks() {
    let clock = FakeClock::new(START);
    let mock = MockServer::start(|_, n| {
        if n == 0 {
            MockResponse::json(429, "{}").with_header("Retry-After", "30")
        } else {
            MockResponse::json(200, r#"{"lines":[]}"#)
        }
    });
    let mut n = ninja(&mock.url(), &clock);
    assert_eq!(
        n.ninja_items("L", "UniqueAccessories"),
        Err(ApiError::RateLimited { retry_after_s: 30 })
    );
    assert_eq!(mock.requests().len(), 1, "not retried");
    let host = mock.url().trim_start_matches("http://").to_string();
    assert_eq!(
        n.gate().blocked_until(&key(&host, "ninja"), START),
        Some(START + 30_000)
    );
    assert!(matches!(
        n.ninja_items("L", "UniqueArmours"),
        Err(ApiError::RateLimited { .. })
    ));
    assert_eq!(mock.requests().len(), 1, "blocked, nothing sent");
    // without Retry-After: ten minutes
    let m2 = MockServer::start(|_, _| MockResponse::json(429, "{}"));
    let mut n2 = ninja(&m2.url(), &clock);
    assert_eq!(
        n2.ninja_items("L", "UniqueAccessories"),
        Err(ApiError::RateLimited { retry_after_s: 600 })
    );
}

#[test]
fn rl4_realms_never_share_a_budget() {
    let mut l = RateLimiter::new(1);
    l.block(&key("www.pathofexile.com", "search"), START + 60_000);
    assert!(matches!(
        l.acquire(&key("www.pathofexile.com", "search"), START),
        Acquire::Wait { .. }
    ));
    assert_eq!(
        l.acquire(&key("pathofexile.tw", "search"), START),
        Acquire::Release
    );
    assert_eq!(
        l.blocked_until(&key("www.pathofexile.com", "search"), START),
        Some(START + 60_000)
    );
}
