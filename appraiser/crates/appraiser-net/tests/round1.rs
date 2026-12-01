//! Loop round 1, QC1–QC2: "Query is too complex" on the mock (synthetic wording).

use appraiser_net::limiter::RateLimiter;
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

const TOO_COMPLEX: &str = r#"{"error":{"code":1,"message":"Query is Too Complex (synthetic)"}}"#;

fn client(m: &MockServer, clock: &FakeClock) -> TradeClient<RateLimiter> {
    let t =
        Box::new(ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10)).unwrap());
    TradeClient::new(&m.url(), t, Arc::new(clock.clone()), RateLimiter::new(1)).unwrap()
}

fn refused() -> MockServer {
    MockServer::start(|_, _| MockResponse::json(400, TOO_COMPLEX))
}

#[test]
fn qc1_too_complex_is_typed_never_retried_and_not_an_invalid_request() {
    let m = refused();
    let clock = FakeClock::new(1_764_547_200_000);
    let mut c = client(&m, &clock);
    match c.search("Standard", r#"{"a":1}"#) {
        Err(ApiError::TooComplex { message, repeat }) => {
            assert!(message.contains("Too Complex"), "{message}");
            assert!(!repeat);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(m.requests().len(), 1, "never retried");
    assert!(
        c.invalid_times().is_empty(),
        "not counted toward the invalid stop"
    );
    // the CLI and the log show what to do (QC3/QC4 wording)
    let e = c.search("Standard", r#"{"a":1}"#).unwrap_err().to_string();
    assert!(e.contains("untick some modifiers"), "{e}");
    // an ordinary 400 still counts
    let plain = MockServer::start(|_, _| {
        MockResponse::json(400, r#"{"error":{"code":2,"message":"Invalid query"}}"#)
    });
    let mut p = client(&plain, &clock);
    assert!(matches!(
        p.search("Standard", "{}"),
        Err(ApiError::BadRequest { .. })
    ));
    assert_eq!(p.invalid_times().len(), 1);
}

#[test]
fn qc2_an_unchanged_refused_body_is_not_resent_for_five_minutes() {
    let m = refused();
    let clock = FakeClock::new(1_764_547_200_000);
    let mut c = client(&m, &clock);
    let _ = c.search("Standard", r#"{"a":1}"#);
    assert_eq!(m.requests().len(), 1);
    // pressing Search again with the same selection: nothing sent, the same state
    clock.advance(60_000);
    assert!(matches!(
        c.search("Standard", r#"{"a":1}"#),
        Err(ApiError::TooComplex { repeat: true, .. })
    ));
    assert_eq!(m.requests().len(), 1);
    // a changed selection is a new request
    let _ = c.search("Standard", r#"{"a":2}"#);
    assert_eq!(m.requests().len(), 2);
    // after five minutes the first body may go again
    clock.advance(5 * 60_000);
    assert!(matches!(
        c.search("Standard", r#"{"a":1}"#),
        Err(ApiError::TooComplex { repeat: false, .. })
    ));
    assert_eq!(m.requests().len(), 3);
}

#[test]
fn qc2_four_too_complex_answers_in_ten_minutes_trigger_the_general_stop() {
    let m = refused();
    let clock = FakeClock::new(1_764_547_200_000);
    let mut c = client(&m, &clock);
    for i in 0..4 {
        clock.advance(30_000);
        let r = c.search("Standard", &format!(r#"{{"a":{i}}}"#));
        assert!(
            matches!(r, Err(ApiError::TooComplex { repeat: false, .. })),
            "{r:?}"
        );
    }
    assert_eq!(m.requests().len(), 4);
    clock.advance(30_000);
    match c.search("Standard", r#"{"b":1}"#) {
        Err(ApiError::Refused(msg)) => assert!(msg.contains("too complex"), "{msg}"),
        other => panic!("{other:?}"),
    }
    assert!(c.fetch(&["x".to_string()], "q").is_err());
    assert_eq!(m.requests().len(), 4, "the stop sends nothing");
    // ten minutes after the first answer the client works again
    clock.advance(10 * 60_000);
    let _ = c.search("Standard", r#"{"c":1}"#);
    assert_eq!(m.requests().len(), 5);
}

#[test]
fn qc2_both_guards_are_persisted_like_the_invalid_times() {
    let m = refused();
    let clock = FakeClock::new(1_764_547_200_000);
    let saved: Rc<RefCell<Vec<(u64, u64)>>> = Rc::new(RefCell::new(Vec::new()));
    let mut c = client(&m, &clock);
    let s = saved.clone();
    c.on_persist(move |_, _, marks| *s.borrow_mut() = marks.to_vec());
    let _ = c.search("Standard", r#"{"a":1}"#);
    assert_eq!(saved.borrow().len(), 1);
    // a later run restores them: the same body is still not sent
    let mut next = client(&m, &clock);
    next.set_too_complex(saved.borrow().clone());
    assert!(matches!(
        next.search("Standard", r#"{"a":1}"#),
        Err(ApiError::TooComplex { repeat: true, .. })
    ));
    assert_eq!(m.requests().len(), 1);
}
