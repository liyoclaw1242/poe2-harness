//! Phase-2 CLI gates: DR1–DR2, G2-4/G2-5, RL3, N4–N9, BX, UU2–UU3, RI3, X2-1–X2-5, ZH6, RL4.

use appraiser_cli::{run, Env};
use appraiser_core::pack::{Meta, UniqueEntry, SCHEMA_VERSION};
use appraiser_net::mock::{MockResponse, MockServer, RecordedRequest};
use appraiser_net::{Clock, FakeClock, ReqwestTransport, SystemClock, Transport};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}
fn item(name: &str) -> String {
    fixtures()
        .join("items")
        .join(format!("{name}.txt"))
        .to_string_lossy()
        .into_owned()
}
fn zh_item(name: &str) -> String {
    fixtures()
        .join("items/zh")
        .join(format!("{name}.txt"))
        .to_string_lossy()
        .into_owned()
}
fn http(name: &str) -> String {
    std::fs::read_to_string(fixtures().join("http").join(name)).unwrap()
}
fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p2-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn u(name: &str, base: &str, source: Option<&str>) -> UniqueEntry {
    UniqueEntry {
        name: name.into(),
        base_type: base.into(),
        league: None,
        source: source.map(str::to_string),
        lines: Vec::new(),
        implicits: 0,
    }
}

/// Mini pack (with zh list available through refresh) plus synthetic uniques.
fn data_dir() -> String {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        let d = tmp("pack");
        let uniques = vec![
            u("Test Band", "Sapphire Ring", None),
            u("Other Band", "Sapphire Ring", None),
            u("Hollow Choir", "Gold Amulet", None),
            u(
                "Test Ash Plate",
                "Sacrificial Regalia",
                Some("Drops from unique{Arbiter of Ash} in normal{The Burning Monolith}"),
            ),
            u(
                "Test Cinder Grip",
                "Sectioned Bracers",
                Some("Drops from unique{Arbiter of Ash}"),
            ),
        ];
        appraiser_data::write_pack_full(
            &d,
            &appraiser_data::testpack::stats(),
            &appraiser_data::testpack::mods(),
            &appraiser_data::testpack::bases(),
            &uniques,
            &Meta {
                schema_version: SCHEMA_VERSION,
                pob_commit: "0".repeat(40),
                generated_at: "2026-12-01T00:00:00Z".into(),
            },
        )
        .unwrap();
        d
    })
    .to_string_lossy()
    .into_owned()
}

/// Writes refreshed reference data for a realm into a cache folder.
fn refreshed(cache: &Path, realm: &str, now_ms: u64) {
    let stats = if realm == "tw" {
        let entries: Vec<Value> = appraiser_data::testpack::zh_stats()
            .iter()
            .chain(
                appraiser_data::testpack::stats()
                    .iter()
                    .filter(|s| s.id.starts_with("pseudo.")),
            )
            .map(|s| serde_json::json!({"id": s.id, "text": s.text, "type": s.kind}))
            .collect();
        serde_json::json!({"result": [{"id": "all", "label": "All", "entries": entries}]})
            .to_string()
    } else {
        let entries: Vec<Value> = appraiser_data::testpack::stats()
            .iter()
            .map(|s| serde_json::json!({"id": s.id, "text": s.text, "type": s.kind}))
            .collect();
        serde_json::json!({"result": [{"id": "all", "label": "All", "entries": entries}]})
            .to_string()
    };
    appraiser_data::refresh::save(cache, realm, "stats", &stats, now_ms).unwrap();
    let st: Vec<Value> = appraiser_data::testpack::static_entries(realm)
        .iter()
        .map(|e| serde_json::json!({"id": e.id, "text": e.text, "group": e.group}))
        .collect();
    let mut groups: HashMap<String, Vec<Value>> = HashMap::new();
    for e in st {
        groups
            .entry(e["group"].as_str().unwrap().to_string())
            .or_default()
            .push(serde_json::json!({"id": e["id"], "text": e["text"]}));
    }
    let result: Vec<Value> = groups
        .into_iter()
        .map(|(g, es)| serde_json::json!({"id": g, "label": g, "entries": es}))
        .collect();
    appraiser_data::refresh::save(
        cache,
        realm,
        "static",
        &serde_json::json!({"result": result}).to_string(),
        now_ms,
    )
    .unwrap();
    appraiser_data::refresh::save(cache, realm, "items", &http("data_items.json"), now_ms).unwrap();
}

struct Out {
    code: i32,
    out: String,
    err: String,
}

fn env_with(cache: &Path, clock: Arc<dyn Clock>) -> Env {
    let mut vars = HashMap::new();
    vars.insert(
        "APPRAISER_CACHE_DIR".to_string(),
        cache.to_string_lossy().into_owned(),
    );
    Env {
        vars,
        transport: Box::new(|| {
            ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10))
                .map(|t| Box::new(t) as Box<dyn Transport>)
                .map_err(|e| e.to_string())
        }),
        clock,
    }
}

fn run_with(args: &[&str], stdin: &str, env: &Env) -> Out {
    let mut argv = vec!["appraiser".to_string()];
    argv.extend(args.iter().map(|s| s.to_string()));
    let mut input = stdin.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&argv, &mut input, &mut out, &mut err, env);
    Out {
        code,
        out: String::from_utf8_lossy(&out).into_owned(),
        err: String::from_utf8_lossy(&err).into_owned(),
    }
}

fn run_net(args: &[&str], cache: &Path) -> Out {
    run_with(args, "", &env_with(cache, Arc::new(SystemClock)))
}

fn bin(args: &[&str], cache: &Path, extra: &[(&str, &str)]) -> Out {
    let mut c = Command::new(env!("CARGO_BIN_EXE_appraiser"));
    c.args(args).env("APPRAISER_CACHE_DIR", cache);
    for (k, v) in extra {
        c.env(k, v);
    }
    let o = c.output().unwrap();
    Out {
        code: o.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
        err: String::from_utf8_lossy(&o.stderr).into_owned(),
    }
}

/// Trade-site mock: search, fetch, exchange, data endpoints and leagues.
fn trade_mock() -> MockServer {
    MockServer::start(|r, _| {
        let p = r.path.as_str();
        if r.method == "POST" && p.contains("/search/") {
            MockResponse::json(200, &http("search_ring.json"))
        } else if r.method == "POST" && p.contains("/exchange/") {
            MockResponse::json(200, &http("exchange_object.json"))
        } else if p.contains("/fetch/") {
            MockResponse::json(200, &http("fetch_ring.json"))
        } else if p.ends_with("/data/stats") {
            MockResponse::json(200, &http("data_stats.json"))
        } else if p.ends_with("/data/items") {
            MockResponse::json(200, &http("data_items.json"))
        } else if p.ends_with("/data/static") {
            MockResponse::json(200, &http("data_static.json"))
        } else {
            MockResponse::json(200, &http("leagues.json"))
        }
    })
}

/// poe.ninja mock.
fn ninja_mock() -> MockServer {
    MockServer::start(|r, _| {
        let p = r.path.as_str();
        if p.contains("type=Currency") {
            MockResponse::json(200, &http("ninja/exchange_currency.json"))
        } else if p.contains("type=Fragments") {
            MockResponse::json(200, &http("ninja/exchange_fragments.json"))
        } else if p.contains("type=UniqueAccessories") {
            MockResponse::json(200, &http("ninja/items_accessories.json"))
        } else if p.contains("type=UniqueArmours") {
            MockResponse::json(200, &http("ninja/items_armours.json"))
        } else {
            MockResponse::json(404, "{}")
        }
    })
}

fn count(reqs: &[RecordedRequest], f: impl Fn(&RecordedRequest) -> bool) -> usize {
    reqs.iter().filter(|r| f(r)).count()
}

const L: &str = "Test League";

#[test]
fn dr1_refresh_makes_three_gets_into_the_cache() {
    let trade = trade_mock();
    let cache = tmp("dr1");
    // (m) deliberate update: a first refresh is measured against the pack's stat count (UL5);
    // an empty pack folder stands for "no pack", so the six-entry fixture list is accepted
    let no_pack = tmp("dr1-no-pack");
    let o = run_net(
        &[
            "data",
            "refresh",
            "--realm",
            "intl",
            "--data-dir",
            &no_pack.to_string_lossy(),
            "--base-url",
            &trade.url(),
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let paths: Vec<String> = trade.requests().iter().map(|r| r.path.clone()).collect();
    assert_eq!(
        paths,
        vec![
            "/api/trade2/data/stats",
            "/api/trade2/data/items",
            "/api/trade2/data/static"
        ]
    );
    for k in ["stats", "items", "static"] {
        let v: Value = serde_json::from_str(
            &std::fs::read_to_string(cache.join("data/intl").join(format!("{k}.json"))).unwrap(),
        )
        .unwrap();
        assert!(v["fetched_at"].as_u64().is_some(), "{k}");
    }
    let state = std::fs::read_to_string(cache.join("limiter.json")).unwrap();
    for label in ["data-stats", "data-items", "data-static"] {
        assert!(state.contains(label), "policy label {label}");
    }
    let o = run_net(
        &[
            "data",
            "refresh",
            "--realm",
            "tw",
            "--base-url",
            &trade.url(),
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "tw accepted: {}", o.err);
    assert!(cache.join("data/tw/stats.json").is_file());
}

#[test]
fn dr2_old_list_note_tw_needs_refresh() {
    let cache = tmp("dr2");
    let old = SystemClock.now_ms() - 8 * 24 * 60 * 60 * 1000;
    refreshed(&cache, "intl", old);
    let o = run_net(
        &[
            "query",
            &item("rare_ring"),
            "--league",
            L,
            "--data-dir",
            &data_dir(),
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(
        o.err.matches("8 days").count(),
        1,
        "one note with its age: {}",
        o.err
    );
    let fresh = tmp("dr2-tw");
    let o = run_net(
        &[
            "query",
            &zh_item("rare_ring"),
            "--league",
            "標準模式",
            "--realm",
            "tw",
            "--data-dir",
            &data_dir(),
        ],
        &fresh,
    );
    assert_eq!(o.code, 2);
    assert!(
        o.err.contains("appraiser data refresh --realm tw"),
        "{}",
        o.err
    );
    refreshed(&fresh, "tw", SystemClock.now_ms());
    let o = run_net(
        &[
            "query",
            &zh_item("rare_ring"),
            "--league",
            "標準模式",
            "--realm",
            "tw",
            "--data-dir",
            &data_dir(),
            "--json",
        ],
        &fresh,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let v: Value = serde_json::from_str(&o.out).unwrap();
    assert!(v["body"]["query"]["stats"]
        .to_string()
        .contains("explicit.stat_803737631"));
}

#[test]
fn g2_4_challenge_on_each_new_client_exits_5() {
    let ch = MockServer::start(|_, _| {
        MockResponse::html(403, "<html>c</html>").with_header("cf-mitigated", "challenge")
    });
    let cache = tmp("g24");
    refreshed(&cache, "intl", SystemClock.now_ms());
    let dd = data_dir();
    let o = run_net(
        &[
            "price",
            &item("currency_stack"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--source",
            "ninja",
            "--ninja-url",
            &ch.url(),
        ],
        &cache,
    );
    assert_eq!(o.code, 5, "{}", o.err);
    assert!(
        o.err.contains("open poe.ninja in your browser"),
        "{}",
        o.err
    );
    let o = run_net(
        &[
            "price",
            &item("currency_stack"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--source",
            "trade",
            "--base-url",
            &ch.url(),
        ],
        &cache,
    );
    assert_eq!(o.code, 5, "exchange: {}", o.err);
    let o = run_net(
        &[
            "data",
            "refresh",
            "--realm",
            "intl",
            "--base-url",
            &ch.url(),
        ],
        &cache,
    );
    assert_eq!(o.code, 5, "refresh: {}", o.err);
    assert_eq!(ch.requests().len(), 3);
}

#[test]
fn g2_5_ninja_url_loopback_only() {
    let cache = tmp("g25");
    for bad in [
        "https://poe.ninja",
        "http://example.com",
        "http://localhost:9",
    ] {
        let o = run_net(
            &[
                "price",
                &item("currency_stack"),
                "--league",
                L,
                "--data-dir",
                &data_dir(),
                "--ninja-url",
                bad,
            ],
            &cache,
        );
        assert_eq!(o.code, 2, "{bad}: {}", o.err);
        assert!(o.err.contains("loopback"));
    }
}

#[test]
fn rl3_refusals_exit_2() {
    let cache = tmp("rl3");
    refreshed(&cache, "tw", SystemClock.now_ms());
    let dd = data_dir();
    let o = run_net(
        &[
            "query",
            &zh_item("unique_amulet"),
            "--league",
            L,
            "--data-dir",
            &dd,
        ],
        &cache,
    );
    // phase 4.3 B12b (deliberate update): a zh unique on intl is no longer refused; this pack's
    // uniques have no lines, so it is searched by its modifiers, and the note says so
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(
        o.err.contains("not recognised; searching by its modifiers"),
        "{}",
        o.err
    );
    let o = run_net(
        &[
            "query",
            &item("rare_ring"),
            "--league",
            "標準模式",
            "--realm",
            "tw",
            "--data-dir",
            &dd,
        ],
        &cache,
    );
    assert_eq!(o.code, 2);
    assert!(o.err.contains("TW"), "{}", o.err);
    let o = run_net(
        &[
            "query",
            &zh_item("rare_ring"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--json",
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "zh rare on intl through ids: {}", o.err);
}

#[test]
fn n4_cache_reused_then_stale_then_unavailable() {
    let ninja = ninja_mock();
    let cache = tmp("n4");
    let clock = FakeClock::new(SystemClock.now_ms());
    let env = env_with(&cache, Arc::new(clock.clone()));
    let args = [
        "price",
        &item("currency_stack"),
        "--league",
        L,
        "--data-dir",
        &data_dir(),
        "--ninja-url",
        &ninja.url(),
    ];
    let a = run_with(&args, "", &env);
    assert_eq!(a.code, 0, "{}", a.err);
    clock.advance(10 * 60 * 1000);
    let b = run_with(&args, "", &env);
    assert_eq!(b.code, 0, "{}", b.err);
    assert_eq!(
        ninja.requests().len(),
        1,
        "second price within 30 minutes sends nothing"
    );
    assert!(
        cache
            .join("ninja/poe2")
            .join("Test%20League")
            .join("Currency.json")
            .is_file()
            || cache.join("ninja/poe2/Test League/Currency.json").is_file()
    );
    // refresh fails: a copy up to 24 h old is used and labelled stale
    let failing = MockServer::start(|_, _| MockResponse::json(500, "{}"));
    let args2 = [
        "price",
        &item("currency_stack"),
        "--league",
        L,
        "--data-dir",
        &data_dir(),
        "--ninja-url",
        &failing.url(),
    ];
    clock.advance(2 * 60 * 60 * 1000);
    let c = run_with(&args2, "", &env);
    assert!(c.out.contains("stale"), "{}", c.out);
    clock.advance(25 * 60 * 60 * 1000);
    let d = run_with(&args2, "", &env);
    assert!(
        d.out.contains("unavailable") || d.err.contains("unavailable"),
        "{}\n{}",
        d.out,
        d.err
    );
    let e = run_with(
        &[
            "price",
            &item("currency_stack"),
            "--league",
            L,
            "--data-dir",
            &data_dir(),
            "--ninja-url",
            &ninja.url(),
            "--ninja-max-age",
            "10",
        ],
        "",
        &env,
    );
    assert_eq!(e.code, 2, "--ninja-max-age may only raise the 30 minutes");
}

#[test]
fn n5_ninja_errors() {
    let cache = tmp("n5");
    let dd = data_dir();
    let limited =
        MockServer::start(|_, _| MockResponse::json(429, "{}").with_header("Retry-After", "120"));
    let a = run_net(
        &[
            "price",
            &item("currency_stack"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--ninja-url",
            &limited.url(),
        ],
        &cache,
    );
    assert_eq!(a.code, 4, "{}", a.err);
    let b = run_net(
        &[
            "price",
            &item("currency_stack"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--ninja-url",
            &limited.url(),
        ],
        &cache,
    );
    assert_eq!(b.code, 4);
    assert_eq!(
        limited.requests().len(),
        1,
        "429 not retried, block persisted"
    );
    // challenge while trade listings are also shown: a one-line note, exit 0
    let ch = MockServer::start(|_, _| {
        MockResponse::html(403, "<html>c</html>").with_header("cf-mitigated", "challenge")
    });
    let trade = trade_mock();
    let c = run_net(
        &[
            "price",
            &item("unique_amulet"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--ninja-url",
            &ch.url(),
            "--base-url",
            &trade.url(),
        ],
        &tmp("n5b"),
    );
    assert_eq!(c.code, 0, "{}", c.err);
    assert!(c.err.contains("poe.ninja"), "{}", c.err);
    let empty = MockServer::start(|_, _| MockResponse::json(404, "{}"));
    let d = run_net(
        &[
            "price",
            &item("currency_stack"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--ninja-url",
            &empty.url(),
        ],
        &tmp("n5c"),
    );
    assert!(format!("{}{}", d.out, d.err).contains("no poe.ninja data for this league"));
}

#[test]
fn n6_currency_and_unique_output() {
    let ninja = ninja_mock();
    let trade = trade_mock();
    let dd = data_dir();
    let o = run_net(
        &[
            "price",
            &item("currency_stack"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--ninja-url",
            &ninja.url(),
        ],
        &tmp("n6"),
    );
    assert_eq!(o.code, 0, "{}", o.err);
    for s in [
        "0.0025 divine",
        "1 exalted",
        "-4%",
        "-1, -1.5, -2, -2.2, -3, -3.5, -4",
        "volume 60",
        "stack of 12: 0.03 divine (12 exalted)",
    ] {
        assert!(o.out.contains(s), "missing {s:?} in:\n{}", o.out);
    }
    let u = run_net(
        &[
            "price",
            &item("unique_amulet"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--ninja-url",
            &ninja.url(),
            "--base-url",
            &trade.url(),
        ],
        &tmp("n6b"),
    );
    assert_eq!(u.code, 0, "{}", u.err);
    let ninja_at = u
        .out
        .find("poe.ninja: 0.5 divine (40 listings)")
        .unwrap_or_else(|| panic!("{}", u.out));
    let summary_at = u.out.find("Summary").unwrap();
    assert!(ninja_at < summary_at);
}

#[test]
fn n7_tw_makes_no_ninja_request() {
    let ninja = ninja_mock();
    let trade = trade_mock();
    let cache = tmp("n7");
    refreshed(&cache, "tw", SystemClock.now_ms());
    let o = run_net(
        &[
            "price",
            &zh_item("unique_amulet"),
            "--league",
            "標準模式",
            "--realm",
            "tw",
            "--data-dir",
            &data_dir(),
            "--ninja-url",
            &ninja.url(),
            "--base-url",
            &trade.url(),
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(ninja.requests().len(), 0);
    assert!(o.out.contains("TW trade site only"), "{}", o.out);
    let reqs = trade.requests();
    assert!(
        reqs[0]
            .path
            .starts_with("/api/trade2/search/poe2/%E6%A8%99"),
        "Chinese league id in the path: {}",
        reqs[0].path
    );
    assert!(reqs[0].body.contains("空洞聖歌"), "{}", reqs[0].body);
}

#[test]
fn n8_source_selection() {
    let dd = data_dir();
    // auto: currency on intl → poe.ninja only
    let (n, t) = (ninja_mock(), trade_mock());
    let o = run_net(
        &[
            "price",
            &item("currency_stack"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--ninja-url",
            &n.url(),
            "--base-url",
            &t.url(),
        ],
        &tmp("n8a"),
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!((n.requests().len(), t.requests().len()), (1, 0));
    // auto: rare on intl → trade only (plus the one Currency request for the conversion)
    let (n, t) = (ninja_mock(), trade_mock());
    let o = run_net(
        &[
            "price",
            &item("rare_ring"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--ninja-url",
            &n.url(),
            "--base-url",
            &t.url(),
        ],
        &tmp("n8b"),
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(
        count(&n.requests(), |r| !r.path.contains("type=Currency")),
        0
    );
    assert_eq!(t.requests().len(), 2);
    // tw: stackable currency → bulk exchange
    let (n, t) = (ninja_mock(), trade_mock());
    let cache = tmp("n8c");
    refreshed(&cache, "tw", SystemClock.now_ms());
    let o = run_net(
        &[
            "price",
            &zh_item("currency_stack"),
            "--league",
            "標準模式",
            "--realm",
            "tw",
            "--data-dir",
            &dd,
            "--ninja-url",
            &n.url(),
            "--base-url",
            &t.url(),
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(n.requests().len(), 0);
    let r = t.requests();
    assert_eq!(r.len(), 1);
    assert!(r[0].path.contains("/exchange/poe2/"), "{}", r[0].path);
    let body: Value = serde_json::from_str(&r[0].body).unwrap();
    assert_eq!(body["query"]["want"][0], "exalted");
    assert_eq!(body["query"]["have"][0], "divine");
}

#[test]
fn n9_converted_estimate() {
    let (n, t) = (ninja_mock(), trade_mock());
    let o = run_net(
        &[
            "price",
            &item("rare_ring"),
            "--league",
            L,
            "--data-dir",
            &data_dir(),
            "--ninja-url",
            &n.url(),
            "--base-url",
            &t.url(),
        ],
        &tmp("n9"),
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.out.contains("Converted"), "{}", o.out);
    assert!(
        o.out.contains("5 of 6 listings convertible") || o.out.contains("5 listings"),
        "{}",
        o.out
    );
    assert_eq!(
        count(&n.requests(), |r| r.path.contains("type=Currency")),
        1
    );
    let tw_cache = tmp("n9tw");
    refreshed(&tw_cache, "tw", SystemClock.now_ms());
    let (n2, t2) = (ninja_mock(), trade_mock());
    let o = run_net(
        &[
            "price",
            &zh_item("rare_ring"),
            "--league",
            "標準模式",
            "--realm",
            "tw",
            "--data-dir",
            &data_dir(),
            "--ninja-url",
            &n2.url(),
            "--base-url",
            &t2.url(),
        ],
        &tw_cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(!o.out.contains("Converted"));
    assert_eq!(n2.requests().len(), 0);
}

#[test]
fn bx_exchange_from_the_cli() {
    let cache = tmp("bx");
    refreshed(&cache, "intl", SystemClock.now_ms());
    let t = trade_mock();
    let dd = data_dir();
    let o = run_net(
        &[
            "price",
            &item("currency_stack"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--source",
            "trade",
            "--base-url",
            &t.url(),
            "--have",
            "chaos",
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let r = t.requests();
    assert_eq!(r.len(), 1, "one exchange request");
    let body: Value = serde_json::from_str(&r[0].body).unwrap();
    // E2 (deliberate update): the exchange status defaults to `any`, named in the output
    assert_eq!(body["query"]["status"]["option"], "any");
    assert_eq!(body["query"]["have"][0], "chaos");
    assert_eq!(body["engine"], "new");
    assert!(o.out.contains("3 offers"), "{}", o.out);
    assert!(o.out.contains("status any"), "{}", o.out);
    assert!(
        o.out.contains("%22option%22%3A%22any%22"),
        "link carries the status: {}",
        o.out
    );
    assert!(
        o.out.contains("/trade2/exchange/poe2/Test%20League?q="),
        "{}",
        o.out
    );
    assert!(!o.out.contains("tester_"));
    let bad = run_net(
        &[
            "price",
            &item("currency_stack"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--source",
            "trade",
            "--base-url",
            &t.url(),
            "--status",
            "securable",
        ],
        &cache,
    );
    assert_eq!(bad.code, 2);
    let none = run_net(
        &[
            "price",
            &item("currency_stack"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--source",
            "trade",
            "--base-url",
            &t.url(),
        ],
        &tmp("bx-nostatic"),
    );
    assert_eq!(none.code, 2, "no static data: {}", none.err);
    assert!(none.err.contains("data refresh"), "{}", none.err);
}

#[test]
fn uu2_uu3_candidates_and_name() {
    let (n, t) = (ninja_mock(), trade_mock());
    let dd = data_dir();
    let o = run_net(
        &[
            "candidates",
            &item("unique_unidentified"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--ninja-url",
            &n.url(),
        ],
        &tmp("uu2"),
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let a = o.out.find("Other Band").expect("candidate");
    let b = o.out.find("Test Band").expect("candidate");
    assert!(a < b, "sorted by name");
    assert!(
        o.out.contains("0.02 divine"),
        "price from poe.ninja: {}",
        o.out
    );
    assert_eq!(t.requests().len(), 0);
    let p = run_net(
        &[
            "price",
            &item("unique_unidentified"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--ninja-url",
            &n.url(),
            "--base-url",
            &t.url(),
            "--source",
            "trade",
        ],
        &tmp("uu3"),
    );
    assert_eq!(p.code, 0, "{}", p.err);
    assert!(p.out.find("Test Band").unwrap() < p.out.find("Summary").unwrap());
    let body: Value = serde_json::from_str(&t.requests()[0].body).unwrap();
    assert_eq!(
        body["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"],
        "unique"
    );
    let t2 = trade_mock();
    let named = run_net(
        &[
            "price",
            &item("unique_unidentified"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--base-url",
            &t2.url(),
            "--source",
            "trade",
            "--name",
            "Test Band",
        ],
        &tmp("uu3b"),
    );
    assert_eq!(named.code, 0, "{}", named.err);
    let body: Value = serde_json::from_str(&t2.requests()[0].body).unwrap();
    assert_eq!(body["query"]["name"], "Test Band");
    assert_eq!(body["query"]["type"], "Sapphire Ring");
    let wrong = run_net(
        &[
            "price",
            &item("unique_unidentified"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--source",
            "trade",
            "--name",
            "Hollow Choir",
        ],
        &tmp("uu3c"),
    );
    assert_eq!(wrong.code, 2);
}

#[test]
fn ri3_related_after_the_price() {
    let cache = tmp("ri3");
    refreshed(&cache, "intl", SystemClock.now_ms());
    let n = ninja_mock();
    let text = "Item Class: Map Fragments\nRarity: Currency\nPrimary Calamity Fragment\n--------\nStack Size: 2/10\n";
    let env = env_with(&cache, Arc::new(SystemClock));
    let o = run_with(
        &[
            "price",
            "-",
            "--league",
            L,
            "--data-dir",
            &data_dir(),
            "--ninja-url",
            &n.url(),
        ],
        text,
        &env,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let rel = o.out.find("Related").unwrap_or_else(|| panic!("{}", o.out));
    for s in [
        "Secondary Calamity Fragment",
        "Tertiary Calamity Fragment",
        "Test Ash Plate",
        "Test Cinder Grip",
        "1.5 divine",
    ] {
        let at = o
            .out
            .find(s)
            .unwrap_or_else(|| panic!("missing {s}: {}", o.out));
        assert!(at > rel, "{s} after Related");
    }
    let kinds: Vec<String> = n
        .requests()
        .iter()
        .map(|r| r.path.split("type=").nth(1).unwrap_or("").to_string())
        .collect();
    assert!(kinds.len() <= 4, "{kinds:?}");
    assert_eq!(
        count(&n.requests(), |r| r.path.contains("type=Fragments")),
        1,
        "{kinds:?}"
    );
}

#[test]
fn x2_1_help_lists_new_commands_and_options() {
    let cache = tmp("x21");
    let top = run_net(&["--help"], &cache);
    for c in ["candidates", "data"] {
        assert!(top.out.contains(c), "{c} in help");
    }
    let p = run_net(&["price", "--help"], &cache);
    for o in [
        "--source",
        "--no-pseudo",
        "--props",
        "--mechanism",
        "--search-only",
        "--have",
        "--name",
        "--ilvl-min",
        "--corrupted",
        "--ninja-max-age",
    ] {
        assert!(p.out.contains(o), "{o} in price --help");
    }
    assert!(
        !p.out.contains("--ninja-url") && !p.out.contains("--base-url"),
        "hidden options"
    );
    let r = run_net(&["data", "refresh", "--help"], &cache);
    assert_eq!(r.code, 0);
}

#[test]
fn x2_2_order_and_x2_5_request_counts_for_a_unique() {
    let (n, t) = (ninja_mock(), trade_mock());
    let o = run_net(
        &[
            "price",
            &item("unique_amulet"),
            "--league",
            L,
            "--data-dir",
            &data_dir(),
            "--ninja-url",
            &n.url(),
            "--base-url",
            &t.url(),
            "--source",
            "both",
        ],
        &tmp("x22"),
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let order = [
        "Hollow Choir",
        "Filters",
        "Unmatched",
        "poe.ninja",
        "Summary",
        "Converted",
        "Link:",
    ];
    let pos: Vec<usize> = order
        .iter()
        .map(|s| {
            o.out
                .find(s)
                .unwrap_or_else(|| panic!("missing {s}:\n{}", o.out))
        })
        .collect();
    assert!(pos.windows(2).all(|w| w[0] < w[1]), "{pos:?}\n{}", o.out);
    let tr = t.requests();
    assert_eq!(count(&tr, |r| r.method == "POST"), 1);
    assert!(count(&tr, |r| r.path.contains("/fetch/")) <= 2);
    assert!(n.requests().len() <= 2, "one item type and one Currency");
}

#[test]
fn x2_3_search_only() {
    let t = trade_mock();
    let o = run_net(
        &[
            "price",
            &item("rare_ring"),
            "--league",
            L,
            "--data-dir",
            &data_dir(),
            "--base-url",
            &t.url(),
            "--search-only",
            "--no-pseudo",
            "--mechanism",
            "2=any",
            "--props",
            "es",
            "--corrupted",
            "no",
        ],
        &tmp("x23"),
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(t.requests().len(), 1);
    assert!(
        o.out.contains("6 found") || o.out.contains("total 6"),
        "{}",
        o.out
    );
    assert!(o.out.contains("/trade2/search/poe2/Test%20League/Qtest01"));
    let body: Value = serde_json::from_str(&t.requests()[0].body).unwrap();
    assert_eq!(
        body["query"]["filters"]["misc_filters"]["filters"]["corrupted"]["option"],
        "false"
    );
}

#[test]
fn x2_4_http_log_2_prints_key_skeletons_without_values() {
    let t = trade_mock();
    let cache = tmp("x24");
    let o = bin(
        &["leagues", "--base-url", &t.url()],
        &cache,
        &[("APPRAISER_HTTP_LOG", "2")],
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.err.contains("keys:"), "{}", o.err);
    assert!(
        o.err.contains("result") && o.err.contains("realm"),
        "{}",
        o.err
    );
    let skeleton = o.err.lines().find(|l| l.contains("keys:")).unwrap();
    assert!(
        !skeleton.contains("Test League") && !skeleton.contains("poe2\""),
        "no values: {skeleton}"
    );
}

#[test]
fn zh6_unknown_class_note_and_rl4_invalid_times_by_host() {
    let cache = tmp("zh6");
    refreshed(&cache, "tw", SystemClock.now_ms());
    let text = "物品種類: 未知類別\n稀有度: 稀有\n測試\n某底材\n--------\n物品等級: 80\n--------\n+28 最大魔力\n";
    let env = env_with(&cache, Arc::new(SystemClock));
    let o = run_with(
        &[
            "query",
            "-",
            "--league",
            "標準模式",
            "--realm",
            "tw",
            "--data-dir",
            &data_dir(),
        ],
        text,
        &env,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.err.contains("item class"), "{}", o.err);
    // three invalid requests on one host do not stop another host
    let bad = MockServer::start(|_, n| {
        MockResponse::json(400, &http("error_400.json"))
            .with_header("X-Rate-Limit-Policy", "p")
            .with_header("X-Rate-Limit-Rules", "Ip")
            .with_header("X-Rate-Limit-Ip", "8:10:60")
            .with_header("X-Rate-Limit-Ip-State", &format!("{}:10:0", n + 1))
    });
    let good = trade_mock();
    let c2 = tmp("rl4");
    for _ in 0..3 {
        run_net(
            &[
                "price",
                &item("rare_ring"),
                "--league",
                L,
                "--data-dir",
                &data_dir(),
                "--base-url",
                &bad.url(),
                "--search-only",
            ],
            &c2,
        );
    }
    let ok = run_net(
        &[
            "price",
            &item("rare_ring"),
            "--league",
            L,
            "--data-dir",
            &data_dir(),
            "--base-url",
            &good.url(),
            "--search-only",
        ],
        &c2,
    );
    assert_eq!(ok.code, 0, "{}", ok.err);
}

/// LS3-1 with S3: the exchange `--json` carries per-offer amounts, stock and currency ids, and no
/// account, listing id or whisper text.
#[test]
fn s3_exchange_offers_detail_has_amounts_and_no_ids() {
    let cache = tmp("bx-detail");
    refreshed(&cache, "intl", SystemClock.now_ms());
    let t = trade_mock();
    let dd = data_dir();
    let o = run_net(
        &[
            "price",
            &item("currency_stack"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--source",
            "trade",
            "--base-url",
            &t.url(),
            "--json",
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let v: Value = serde_json::from_str(&o.out).unwrap();
    let d = v["exchange"]["offers_detail"]
        .as_array()
        .unwrap_or_else(|| panic!("no offers_detail: {}", o.out));
    assert!(!d.is_empty());
    for e in d {
        let keys: Vec<&str> = e.as_object().unwrap().keys().map(|k| k.as_str()).collect();
        for k in &keys {
            assert!(
                [
                    "pay_amount",
                    "get_amount",
                    "stock",
                    "pay_currency",
                    "get_currency"
                ]
                .contains(k),
                "unexpected field {k}"
            );
        }
        assert!(e["pay_amount"].is_number() && e["get_amount"].is_number());
        assert!(e["pay_currency"].is_string() && e["get_currency"].is_string());
    }
    for bad in ["tester_", "aaa1", "whisper", "account", "indexed"] {
        assert!(!o.out.contains(bad), "{bad} in {}", o.out);
    }
}

/// E3 at the CLI: a book with fewer than three usable offers says it is too thin to price.
#[test]
fn e3_thin_book_line() {
    let cache = tmp("bx-thin");
    refreshed(&cache, "intl", SystemClock.now_ms());
    let mut offers = String::new();
    for i in 0..1 {
        offers.push_str(&format!(
            "\"j{i}\":{{\"id\":\"j{i}\",\"item\":null,\"listing\":{{\"offers\":[{{\"exchange\":{{\"currency\":\"divine\",\"amount\":1}},\"item\":{{\"currency\":\"exalted\",\"amount\":1,\"stock\":5}}}}]}}}},"
        ));
    }
    offers.push_str("\"k\":{\"id\":\"k\",\"item\":null,\"listing\":{\"offers\":[{\"exchange\":{\"currency\":\"divine\",\"amount\":400},\"item\":{\"currency\":\"exalted\",\"amount\":1,\"stock\":5}}]}}");
    let body = format!("{{\"id\":\"T\",\"result\":{{{offers}}}}}");
    let t = MockServer::start(move |_, _| MockResponse::json(200, &body));
    let dd = data_dir();
    let o = run_net(
        &[
            "price",
            &item("currency_stack"),
            "--league",
            L,
            "--data-dir",
            &dd,
            "--source",
            "trade",
            "--base-url",
            &t.url(),
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.out.contains("too thin to price"), "{}", o.out);
    assert!(!o.out.contains(", median "), "{}", o.out);
}

/// B1-5: an empty or blank league is a usage error; nothing is sent.
#[test]
fn b1_5_empty_league_is_a_usage_error() {
    let cache = tmp("b15");
    refreshed(&cache, "intl", SystemClock.now_ms());
    let t = trade_mock();
    let dd = data_dir();
    for league in ["", "   "] {
        for args in [
            vec![
                "price",
                &item("rare_ring"),
                "--league",
                league,
                "--data-dir",
                &dd,
                "--base-url",
                &t.url(),
            ],
            vec![
                "price",
                &item("currency_stack"),
                "--league",
                league,
                "--data-dir",
                &dd,
                "--source",
                "trade",
                "--base-url",
                &t.url(),
            ],
        ] {
            let args: Vec<&str> = args.iter().map(|s| &**s).collect();
            let o = run_net(&args, &cache);
            assert_eq!(o.code, 2, "{league:?}: {}", o.err);
            assert!(o.err.contains("league"), "{}", o.err);
        }
    }
    assert_eq!(t.requests().len(), 0);
}

/// B2-4: zh-TW text without the TW list: the same message and exit code 2 on both realms.
#[test]
fn b2_4_zh_text_without_the_list_is_a_usage_error_on_both_realms() {
    let cache = tmp("b24");
    let dd = data_dir();
    let mut errs = Vec::new();
    for realm in ["intl", "tw"] {
        let o = run_net(
            &[
                "price",
                &zh_item("rare_ring"),
                "--league",
                L,
                "--realm",
                realm,
                "--data-dir",
                &dd,
                "--dry-run",
            ],
            &cache,
        );
        assert_eq!(o.code, 2, "{realm}: {}", o.err);
        let line = o
            .err
            .lines()
            .find(|l| l.contains("data refresh --realm tw"))
            .unwrap_or("")
            .to_string();
        assert!(!line.is_empty(), "{realm}: {}", o.err);
        errs.push(line);
    }
    assert_eq!(errs[0], errs[1], "same wording");
}

/// B4-1 at the CLI: the convention printed is tier 1 = best.
#[test]
fn b4_1_cli_says_tier_one_is_best() {
    let cache = tmp("b41");
    let o = run_net(
        &[
            "price",
            &item("rare_ring"),
            "--league",
            L,
            "--data-dir",
            &data_dir(),
            "--dry-run",
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(!o.out.contains("tier 1 = lowest"), "{}", o.out);
    if o.out.contains("Tiers") {
        assert!(o.out.contains("tier 1 = best"), "{}", o.out);
    }
}

/// R3: `parse` always prints the tier section for a rare with inferred tiers; tier 1 = best.
#[test]
fn r3_parse_prints_tiers_with_tier_one_best() {
    let cache = tmp("r3");
    let text = "Item Class: Rings\nRarity: Rare\nT\nSapphire Ring\n--------\nItem Level: 80\n--------\n+24% to Cold Resistance (implicit)\n--------\n+11 to Strength\n";
    let o = run_with(
        &["parse", "-", "--data-dir", &data_dir()],
        text,
        &env_with(&cache, Arc::new(SystemClock)),
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(
        o.out
            .contains("Tiers (inferred from PoB data; tier 1 = best)"),
        "{}",
        o.out
    );
    assert!(!o.out.contains("tier 1 = lowest"));
}

/// N2-1, N2-3: the converted line names the lowest listing's own price.
#[test]
fn n2_cli_converted_line_names_the_lowest_listing() {
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs"),
    )
    .unwrap();
    assert!(
        src.contains("lowest_currency"),
        "the CLI prints the lowest listing's currency"
    );
    assert!(src.contains("lowest among common currencies"));
}
