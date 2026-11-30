//! Gates R1–R10: rate limiter as a pure state machine.

use appraiser_net::limiter::{key, Acquire, RateLimiter, Verdict, WindowView};
use std::path::Path;

fn h(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn policy(rule: &str, state: &str) -> Vec<(String, String)> {
    h(&[
        ("X-Rate-Limit-Policy", "trade-search-request-limit"),
        ("X-Rate-Limit-Rules", "Ip"),
        ("X-Rate-Limit-Ip", rule),
        ("X-Rate-Limit-Ip-State", state),
    ])
}

const K: &str = "www.pathofexile.com|search";

/// One request at `t`, answered at `t` with the given headers.
fn hit(l: &mut RateLimiter, t: u64, headers: &[(String, String)]) {
    assert_eq!(l.acquire(K, t), Acquire::Release, "release at {t}");
    assert_eq!(l.record(K, t, 200, headers, 0), Verdict::Done);
}

#[test]
fn r1_parses_policy_rules_windows_case_insensitively() {
    let mut l = RateLimiter::new(1);
    let headers = h(&[
        ("x-rate-limit-policy", "trade-search-request-limit"),
        ("X-RATE-LIMIT-RULES", "Ip,Account"),
        ("X-Rate-Limit-Ip", "8:10:60,15:60:120,60:300:1800"),
        ("x-rate-limit-ip-state", "1:10:0,1:60:0,1:300:0"),
        ("X-Rate-Limit-Account", "3:5:60"),
        ("X-Rate-Limit-Account-State", "1:5:0"),
    ]);
    assert_eq!(l.update_from_headers(K, 1000, &headers), Ok(()));
    let w = l.windows(K);
    let want = vec![
        WindowView {
            rule: "Ip".into(),
            max_hits: 8,
            period_s: 10,
            penalty_s: 60,
        },
        WindowView {
            rule: "Ip".into(),
            max_hits: 15,
            period_s: 60,
            penalty_s: 120,
        },
        WindowView {
            rule: "Ip".into(),
            max_hits: 60,
            period_s: 300,
            penalty_s: 1800,
        },
        WindowView {
            rule: "Account".into(),
            max_hits: 3,
            period_s: 5,
            penalty_s: 60,
        },
    ];
    assert_eq!(w, want);
    let bad = policy("8:10", "1:10:0");
    assert!(
        l.update_from_headers(K, 2000, &bad).is_err(),
        "malformed triple is an error"
    );
    assert_eq!(l.windows(K), want, "previous policy stays in force");
}

#[test]
fn r2_margin_holds_back_one_request_but_never_reduces_to_zero() {
    let mut l = RateLimiter::new(1);
    hit(&mut l, 0, &policy("8:10:60", "1:10:0"));
    for i in 1..7u64 {
        hit(
            &mut l,
            i * 100,
            &policy("8:10:60", &format!("{}:10:0", i + 1)),
        );
    }
    assert_eq!(
        l.acquire(K, 700),
        Acquire::Wait { until_ms: 11_000 },
        "8th held"
    );
    assert_eq!(l.acquire(K, 11_000), Acquire::Release);

    let mut one = RateLimiter::new(1);
    hit(&mut one, 0, &policy("1:10:60", "1:10:0"));
    assert_eq!(one.acquire(K, 500), Acquire::Wait { until_ms: 11_000 });
    assert_eq!(one.acquire(K, 11_000), Acquire::Release, "limit 1 stays 1");
}

#[test]
fn r3_first_contact_one_at_a_time_and_five_second_pace() {
    let mut l = RateLimiter::new(1);
    assert_eq!(l.acquire(K, 0), Acquire::Release);
    assert_eq!(
        l.acquire(K, 10),
        Acquire::AwaitResponse,
        "held until the first response"
    );
    assert_eq!(l.next_release(K, 10), None);
    assert_eq!(l.record(K, 50, 200, &[], 0), Verdict::Done);
    assert_eq!(
        l.acquire(K, 100),
        Acquire::Wait { until_ms: 5_000 },
        "no headers yet"
    );
    assert_eq!(l.acquire(K, 5_000), Acquire::Release);
}

#[test]
fn r4_next_release_is_oldest_plus_window_plus_one_second() {
    let mut l = RateLimiter::new(1);
    hit(&mut l, 0, &policy("2:4:60", "1:4:0"));
    assert_eq!(l.next_release(K, 1_000), Some(5_000));
    assert_eq!(l.acquire(K, 1_000), Acquire::Wait { until_ms: 5_000 });
    assert_eq!(
        l.acquire(K, 5_000),
        Acquire::Release,
        "exactly one released"
    );
    assert!(matches!(l.acquire(K, 5_000), Acquire::Wait { .. }));
}

fn used(l: &RateLimiter, t: u64) -> u32 {
    l.remaining(K, t)[0].used
}

#[test]
fn r5_server_count_above_ours_replaces_it_lower_one_ignored_in_flight() {
    let mut l = RateLimiter::new(1);
    hit(&mut l, 0, &policy("10:60:60", "1:60:0"));
    assert_eq!(used(&l, 0), 1);
    assert_eq!(l.acquire(K, 100), Acquire::Release);
    l.record(K, 100, 200, &policy("10:60:60", "5:60:0"), 0);
    assert_eq!(used(&l, 100), 5, "server ahead of us");
    assert_eq!(l.acquire(K, 200), Acquire::Release);
    assert_eq!(l.acquire(K, 300), Acquire::Release);
    assert_eq!(used(&l, 300), 7);
    l.record(K, 400, 200, &policy("10:60:60", "3:60:0"), 0);
    assert_eq!(
        used(&l, 400),
        7,
        "lower count ignored while a request is in flight"
    );
}

#[test]
fn r6_penalty_blocks_for_its_seconds_from_response_time() {
    let mut l = RateLimiter::new(1);
    assert_eq!(l.acquire(K, 0), Acquire::Release);
    l.record(K, 1_000, 200, &policy("8:10:60", "1:10:30"), 0);
    assert_eq!(l.next_release(K, 1_000), Some(31_000));
    assert_eq!(l.acquire(K, 30_999), Acquire::Wait { until_ms: 31_000 });
    assert_eq!(l.acquire(K, 31_000), Acquire::Release);
}

#[test]
fn r7_429_waits_retry_after_or_sixty_then_gives_up() {
    let mut l = RateLimiter::new(1);
    assert_eq!(l.acquire(K, 0), Acquire::Release);
    let v = l.record(K, 1_000, 429, &h(&[("Retry-After", "7")]), 0);
    assert_eq!(v, Verdict::RetryAt(8_000));
    assert_eq!(l.next_release(K, 1_000), Some(8_000));
    assert_eq!(l.acquire(K, 8_000), Acquire::Release);
    let v2 = l.record(K, 8_100, 429, &[], 1);
    assert_eq!(v2, Verdict::RateLimited { retry_after_s: 60 });
    assert_eq!(l.next_release(K, 8_100), Some(68_100));
}

#[test]
fn r8_policies_and_hosts_do_not_share_state() {
    let mut l = RateLimiter::new(1);
    hit(&mut l, 0, &policy("1:60:60", "1:60:0"));
    assert!(matches!(l.acquire(K, 100), Acquire::Wait { .. }));
    let fetch = key("www.pathofexile.com", "fetch");
    let other_host = key("127.0.0.1", "search");
    assert_eq!(l.acquire(&fetch, 100), Acquire::Release);
    assert_eq!(l.acquire(&other_host, 100), Acquire::Release);
    assert_eq!(K, key("www.pathofexile.com", "search"));
}

#[test]
fn r9_persisted_state_waits_exactly_like_the_original() {
    let mut a = RateLimiter::new(1);
    hit(&mut a, 0, &policy("3:10:60", "1:10:0"));
    hit(&mut a, 1_000, &policy("3:10:60", "2:10:0"));
    let json = a.to_json();
    let mut b = RateLimiter::from_json(&json).expect("loads");
    for t in [1_000, 5_000, 10_999, 11_000, 12_000] {
        assert_eq!(a.next_release(K, t), b.next_release(K, t), "at {t}");
    }
    assert_eq!(a.acquire(K, 2_000), b.acquire(K, 2_000));
    assert_eq!(b.acquire(K, 2_000), Acquire::Wait { until_ms: 11_000 });

    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("r9");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("limiter.json");
    a.save(&file).unwrap();
    let (c, warn) = RateLimiter::load(&file);
    assert!(warn.is_none());
    assert_eq!(c.next_release(K, 3_000), a.next_release(K, 3_000));
    std::fs::write(&file, "{not json").unwrap();
    let (mut d, warn) = RateLimiter::load(&file);
    assert!(warn.is_some(), "corrupt file gives a warning");
    assert_eq!(d.acquire(K, 0), Acquire::Release);
    assert_eq!(
        d.acquire(K, 1),
        Acquire::AwaitResponse,
        "no policy known, not no limit"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn r10_inspection_has_no_side_effects() {
    let mut l = RateLimiter::new(1);
    hit(&mut l, 0, &policy("3:10:60", "1:10:0"));
    let before = l.to_json();
    assert!(!before.is_empty());
    let r = l.remaining(K, 500);
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].limit, r[0].used, r[0].remaining), (2, 1, 1));
    assert_eq!(l.next_release(K, 500), Some(500));
    assert_eq!(l.to_json(), before);
}
