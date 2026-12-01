//! B1-1: no request without a league.

use appraiser_net::limiter::RateLimiter;
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::*;
use std::sync::Arc;
use std::time::Duration;

fn transport() -> Box<dyn Transport> {
    Box::new(ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10)).unwrap())
}

#[test]
fn b1_1_empty_league_is_refused_before_sending() {
    let m = MockServer::start(|_, _| MockResponse::json(200, "{}"));
    let clock = FakeClock::new(1_764_547_200_000);
    let mut t = TradeClient::new(
        &m.url(),
        transport(),
        Arc::new(clock.clone()),
        RateLimiter::new(1),
    )
    .unwrap();
    let mut n = TradeClient::new_ninja(&m.url(), transport(), Arc::new(clock), RateLimiter::new(1))
        .unwrap();
    for league in ["", "   ", "\t"] {
        let checks = [
            t.search(league, "{}").map(|_| ()),
            t.price(league, "{}", 10).map(|_| ()),
            t.exchange(league, "{}").map(|_| ()),
            n.ninja_exchange(league, "Currency").map(|_| ()),
            n.ninja_items(league, "UniqueRings").map(|_| ()),
        ];
        for r in checks {
            match r {
                Err(ApiError::Refused(m)) => assert!(m.contains("league"), "{m}"),
                other => panic!("{league:?}: {other:?}"),
            }
        }
    }
    assert_eq!(m.requests().len(), 0);
}
