#![allow(dead_code)]
//! Phase 4.3 (section (p)) in the CLI: A2/A6 (stackables by id on the exchange), U3/U4/U8, and the LS1 mock check.

use appraiser_cli::{run, Env};
use appraiser_core::pack::{Meta, SCHEMA_VERSION};
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::{ReqwestTransport, SystemClock, Transport};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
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

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn data_dir() -> String {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        let d = tmp("round1-pack");
        appraiser_data::write_pack(
            &d,
            &appraiser_data::testpack::stats(),
            &appraiser_data::testpack::mods(),
            &appraiser_data::testpack::bases(),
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

struct Out {
    code: i32,
    out: String,
    err: String,
}

fn run_with(args: &[&str], env: &Env) -> Out {
    let mut argv = vec!["appraiser".to_string()];
    argv.extend(args.iter().map(|s| s.to_string()));
    let mut input: &[u8] = b"";
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&argv, &mut input, &mut out, &mut err, env);
    Out {
        code,
        out: String::from_utf8_lossy(&out).into_owned(),
        err: String::from_utf8_lossy(&err).into_owned(),
    }
}

/// Offline: any network use fails the test.
fn offline(args: &[&str]) -> Out {
    let touched = Arc::new(AtomicBool::new(false));
    let t = touched.clone();
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let cache = tmp(&format!(
        "round1-offline-{}",
        N.fetch_add(1, Ordering::SeqCst)
    ));
    refreshed(&cache, "intl");
    refreshed(&cache, "tw");
    let mut vars = HashMap::new();
    vars.insert(
        "APPRAISER_CACHE_DIR".to_string(),
        cache.to_string_lossy().into_owned(),
    );
    let env = Env {
        vars,
        transport: Box::new(move || {
            t.store(true, Ordering::SeqCst);
            Err("network is forbidden in this test".into())
        }),
        clock: Arc::new(SystemClock),
    };
    let o = run_with(args, &env);
    assert!(!touched.load(Ordering::SeqCst), "no network: {args:?}");
    o
}

fn networked(args: &[&str], cache: &Path) -> Out {
    let mut vars = HashMap::new();
    vars.insert(
        "APPRAISER_CACHE_DIR".to_string(),
        cache.to_string_lossy().into_owned(),
    );
    let env = Env {
        vars,
        transport: Box::new(|| {
            ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10))
                .map(|t| Box::new(t) as Box<dyn Transport>)
                .map_err(|e| e.to_string())
        }),
        clock: Arc::new(SystemClock),
    };
    run_with(args, &env)
}

fn pack_with_uniques() -> String {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        let d = tmp("p43-pack");
        appraiser_data::write_pack_full(
            &d,
            &appraiser_data::testpack::stats(),
            &appraiser_data::testpack::mods(),
            &appraiser_data::testpack::bases(),
            &appraiser_data::testpack::uniques(),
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

fn both_lists(name: &str) -> PathBuf {
    let c = tmp(name);
    refreshed(&c, "intl");
    refreshed(&c, "tw");
    c
}

fn market() -> MockServer {
    MockServer::start(|r, _| {
        if r.path.contains("/exchange/") {
            MockResponse::json(200, &http("exchange_array.json"))
        } else if r.method == "POST" {
            MockResponse::json(200, r#"{"id":"Q","result":[],"total":0}"#)
        } else {
            MockResponse::json(404, "{}")
        }
    })
}

fn run_at(cache: &Path, args: &[&str]) -> Out {
    networked(args, cache)
}

#[test]
fn a6_ls1_mock_check_a_zh_currency_on_intl_is_one_exchange_request_by_id() {
    let m = market();
    let url = m.url();
    let dd = pack_with_uniques();
    let cache = both_lists("p43-a6");
    let p = item("zh/currency_stack");
    let o = run_at(
        &cache,
        &[
            "price",
            "--source",
            "trade",
            "--status",
            "any",
            "--league",
            "Standard",
            "--data-dir",
            &dd,
            "--base-url",
            &url,
            "--ninja-url",
            "http://127.0.0.1:9",
            &p,
        ],
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let reqs = m.requests();
    assert_eq!(reqs.len(), 1, "exactly one request: {reqs:?}");
    assert!(reqs[0].path.contains("/api/trade2/exchange/poe2/Standard"));
    let b: Value = serde_json::from_str(&reqs[0].body).unwrap();
    assert_eq!(b["query"]["want"], serde_json::json!(["exalted"]));
    assert_eq!(b["query"]["status"]["option"], "any");
    assert!(
        o.err.contains("matched in the trade site's list"),
        "{}",
        o.err
    );
}

#[test]
fn a2_the_international_list_lacking_the_id_sends_nothing() {
    let m = market();
    let url = m.url();
    let dd = pack_with_uniques();
    let cache = both_lists("p43-a2");
    let intl: Vec<Value> = appraiser_data::testpack::static_entries("intl")
        .into_iter()
        .filter(|e| e.id != "exalted")
        .map(|e| serde_json::json!({"id": e.id, "text": e.text}))
        .collect();
    appraiser_data::refresh::save(
        &cache,
        "intl",
        "static",
        &serde_json::json!({"result": [{"id": "Currency", "entries": intl}]}).to_string(),
        1,
    )
    .unwrap();
    let p = item("zh/currency_stack");
    let o = run_at(
        &cache,
        &[
            "price",
            "--source",
            "trade",
            "--status",
            "any",
            "--league",
            "Standard",
            "--data-dir",
            &dd,
            "--base-url",
            &url,
            "--ninja-url",
            "http://127.0.0.1:9",
            &p,
        ],
    );
    assert_eq!(o.code, 2, "{}", o.err);
    assert!(
        o.err.contains("not tradable on this realm's exchange"),
        "{}",
        o.err
    );
    assert!(m.requests().is_empty());
}

#[test]
fn u8_u4_a_zh_unique_on_intl_is_searched_by_its_english_name_or_chosen() {
    let m = market();
    let url = m.url();
    let dd = pack_with_uniques();
    let cache = both_lists("p43-u8");
    let p = item("zh/unique_amulet");
    let o = run_at(
        &cache,
        &[
            "price",
            "--search-only",
            "--source",
            "trade",
            "--league",
            "Standard",
            "--data-dir",
            &dd,
            "--base-url",
            &url,
            "--ninja-url",
            "http://127.0.0.1:9",
            &p,
        ],
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.err.contains("identified as Hollow Choir by"), "{}", o.err);
    let b: Value = serde_json::from_str(&m.requests()[0].body).unwrap();
    assert_eq!(
        (b["query"]["name"].as_str(), b["query"]["type"].as_str()),
        (Some("Hollow Choir"), Some("Gold Amulet"))
    );
    // offered: a usage error listing the candidates, then --unique picks one of them only
    let d = tmp("p43-u4-item");
    let f = d.join("amulet.txt");
    let t = std::fs::read_to_string(item("zh/unique_amulet")).unwrap();
    let head = &t[..t.find("增加 16%").unwrap()];
    std::fs::write(&f, format!("{head}+40 最大魔力\n")).unwrap();
    let fp = f.to_string_lossy().into_owned();
    let m2 = market();
    let url2 = m2.url();
    let o = run_at(
        &cache,
        &[
            "price",
            "--search-only",
            "--source",
            "trade",
            "--league",
            "Standard",
            "--data-dir",
            &dd,
            "--base-url",
            &url2,
            "--ninja-url",
            "http://127.0.0.1:9",
            &fp,
        ],
    );
    assert_eq!(o.code, 2, "{}", o.err);
    assert!(
        o.err.contains("Hollow Choir") && o.err.contains("Decoy Choir"),
        "{}",
        o.err
    );
    assert!(m2.requests().is_empty(), "nothing until one is chosen");
    let o = run_at(
        &cache,
        &[
            "price",
            "--search-only",
            "--source",
            "trade",
            "--league",
            "Standard",
            "--data-dir",
            &dd,
            "--base-url",
            &url2,
            "--ninja-url",
            "http://127.0.0.1:9",
            "--unique",
            "Not A Candidate",
            &fp,
        ],
    );
    assert_eq!(o.code, 2);
    let o = run_at(
        &cache,
        &[
            "price",
            "--search-only",
            "--source",
            "trade",
            "--league",
            "Standard",
            "--data-dir",
            &dd,
            "--base-url",
            &url2,
            "--ninja-url",
            "http://127.0.0.1:9",
            "--unique",
            "Decoy Choir",
            &fp,
        ],
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let b: Value = serde_json::from_str(&m2.requests()[0].body).unwrap();
    assert_eq!(b["query"]["name"], "Decoy Choir");
}

fn http(name: &str) -> String {
    std::fs::read_to_string(fixtures().join("http").join(name)).unwrap()
}

/// Reference lists for a realm in a cache folder (as phase2.rs does).
fn refreshed(cache: &Path, realm: &str) {
    let now_ms = appraiser_net::Clock::now_ms(&SystemClock);
    let entries: Vec<Value> = if realm == "tw" {
        appraiser_data::testpack::zh_stats()
            .iter()
            .chain(
                appraiser_data::testpack::stats()
                    .iter()
                    .filter(|s| s.id.starts_with("pseudo.")),
            )
            .map(|s| serde_json::json!({"id": s.id, "text": s.text, "type": s.kind}))
            .collect()
    } else {
        appraiser_data::testpack::stats()
            .iter()
            .map(|s| serde_json::json!({"id": s.id, "text": s.text, "type": s.kind}))
            .collect()
    };
    let stats = serde_json::json!({"result": [{"id": "all", "label": "All", "entries": entries}]});
    appraiser_data::refresh::save(cache, realm, "stats", &stats.to_string(), now_ms).unwrap();
    let mut groups: HashMap<String, Vec<Value>> = HashMap::new();
    for e in appraiser_data::testpack::static_entries(realm) {
        groups
            .entry(e.group.clone())
            .or_default()
            .push(serde_json::json!({"id": e.id, "text": e.text}));
    }
    let result: Vec<Value> = groups
        .into_iter()
        .map(|(g, es)| serde_json::json!({"id": g, "label": g, "entries": es}))
        .collect();
    let st = serde_json::json!({ "result": result }).to_string();
    appraiser_data::refresh::save(cache, realm, "static", &st, now_ms).unwrap();
    appraiser_data::refresh::save(cache, realm, "items", &http("data_items.json"), now_ms).unwrap();
}

#[test]
fn fix1_no_empty_item_search_from_the_cli_when_the_english_name_is_unknown() {
    let m = market();
    let url = m.url();
    let dd = pack_with_uniques();
    let cache = tmp("p43-f1-cli");
    refreshed(&cache, "tw");
    let p = item("zh/currency_stack");
    // the exchange still works
    let o = run_at(
        &cache,
        &[
            "price",
            "--source",
            "trade",
            "--status",
            "any",
            "--league",
            "Standard",
            "--data-dir",
            &dd,
            "--base-url",
            &url,
            "--ninja-url",
            "http://127.0.0.1:9",
            &p,
        ],
    );
    assert_eq!(o.code, 0, "{}", o.err);
    // an item search is refused, with the reason, and nothing is sent
    for cmd in ["query", "link"] {
        let o = run_at(
            &cache,
            &[cmd, "--league", "Standard", "--data-dir", &dd, &p],
        );
        assert_eq!(o.code, 2, "{cmd}: {}", o.out);
        assert!(o.err.contains("English name"), "{cmd}: {}", o.err);
    }
    let o = run_at(
        &cache,
        &[
            "price",
            "--search-only",
            "--source",
            "both",
            "--league",
            "Standard",
            "--data-dir",
            &dd,
            "--base-url",
            &url,
            "--ninja-url",
            "http://127.0.0.1:9",
            &p,
        ],
    );
    assert!(
        !m.requests().iter().any(|r| r.path.contains("/search/")),
        "no empty item search: {}",
        o.err
    );
}
