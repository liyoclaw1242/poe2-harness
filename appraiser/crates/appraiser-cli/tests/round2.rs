//! Loop round 2 (section (m)) in the CLI: UC1/UC4/UC5, SC6, UL5.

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

const UNKNOWN_RARE: &str = "Item Class: Brand New Things\nRarity: Rare\nOdd Thing\nNovel Base\n--------\nItem Level: 70\n--------\n+11 to Strength\n+52 to maximum Life\n";

fn item_file(name: &str, text: &str) -> String {
    let d = tmp(&format!("round2-item-{name}"));
    let p = d.join("item.txt");
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

#[test]
fn uc1_uc5_the_unknown_class_request_and_note() {
    let dd = data_dir();
    let f = item_file("uc", UNKNOWN_RARE);
    let o = offline(&["query", "--league", "Standard", "--data-dir", &dd, &f]);
    assert_eq!(o.code, 0, "{}", o.err);
    let body: Value = serde_json::from_str(o.out.lines().next().unwrap()).unwrap();
    let tf = &body["query"]["filters"]["type_filters"]["filters"];
    assert!(tf.get("category").is_none(), "{body}");
    assert_eq!(tf["rarity"]["option"], "nonunique");
    assert_eq!(
        body["query"]["stats"][0]["filters"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
    assert!(
        o.err
            .contains("note: unknown item class 'Brand New Things'"),
        "{}",
        o.err
    );
    assert!(o.err.contains("other item kinds"), "{}", o.err);
    // --base unchanged: adds the copied base line
    let b = offline(&[
        "query",
        "--league",
        "Standard",
        "--data-dir",
        &dd,
        "--base",
        &f,
    ]);
    assert!(b.out.contains("\"type\":\"Novel Base\""), "{}", b.out);
}

#[test]
fn uc4_tiers_say_unknown_for_the_class() {
    let dd = data_dir();
    let f = item_file("uc4", UNKNOWN_RARE);
    let o = offline(&["parse", "--data-dir", &dd, &f]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(
        o.out
            .contains("Tiers: unknown for item class 'Brand New Things'"),
        "{}",
        o.out
    );
}

fn changed_site() -> MockServer {
    MockServer::start(|r, _| {
        if r.method == "POST" {
            MockResponse::json(200, r#"{"surprise":{"deep":"value-123"}}"#)
        } else {
            MockResponse::json(404, "{}")
        }
    })
}

#[test]
fn sc6_site_changed_exits_4_with_the_message_and_json_carries_the_skeleton() {
    let dd = data_dir();
    let p = item("rare_ring");
    for json_mode in [false, true] {
        let m = changed_site();
        let url = m.url();
        let cache = tmp(&format!("round2-sc6-{json_mode}"));
        let mut args = vec![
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
            &url,
        ];
        if json_mode {
            args.push("--json");
        }
        args.push(&p);
        let o = networked(&args, &cache);
        assert_eq!(o.code, 4, "{}", o.err);
        assert!(o.err.contains("does not understand"), "{}", o.err);
        assert!(!o.out.contains("value-123") && !o.err.contains("value-123"));
        if json_mode {
            let v: Value = serde_json::from_str(o.out.lines().last().unwrap()).unwrap();
            assert_eq!(v["site_changed"]["what"], "search");
            assert_eq!(v["site_changed"]["field"], "id");
            assert_eq!(v["site_changed"]["skeleton"], "{surprise: {deep}}");
        }
        assert_eq!(m.requests().len(), 1, "no retry");
    }
}

#[test]
fn ul5_a_broken_first_refresh_is_rejected_against_the_pack_count() {
    let dd = data_dir();
    let m = MockServer::start(|r, _| {
        if r.path.ends_with("/data/stats") {
            MockResponse::json(
                200,
                r#"{"result":[{"id":"all","entries":[{"id":"explicit.stat_1","text":"+# to Strength"}]}]}"#,
            )
        } else if r.path.ends_with("/data/items") {
            MockResponse::json(200, &http("data_items.json"))
        } else {
            MockResponse::json(200, &http("data_static.json"))
        }
    });
    let cache = tmp("round2-ul5");
    let url = m.url();
    let o = networked(
        &[
            "data",
            "refresh",
            "--realm",
            "intl",
            "--data-dir",
            &dd,
            "--base-url",
            &url,
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.err.contains("warning: stats rejected"), "{}", o.err);
    assert!(
        o.err.contains("the previous list stays in use"),
        "{}",
        o.err
    );
    assert!(cache.join("data/intl/stats.json.rejected").is_file());
    assert!(
        !cache.join("data/intl/stats.json").exists(),
        "the broken list is not used"
    );
    assert!(
        cache.join("data/intl/items.json").is_file(),
        "the others are saved"
    );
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
