//! Loop round 3 (section (n)) in the CLI: IL5, CQ6, PF on the wire (T4), and the LS1 mock check.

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

fn wire(extra: &[&str]) -> (Out, Value) {
    wire_item(&item("rare_weapon"), extra)
}

fn wire_item(p: &str, extra: &[&str]) -> (Out, Value) {
    let m = MockServer::start(|r, _| {
        if r.method == "POST" {
            MockResponse::json(200, r#"{"id":"Q","result":[],"total":7}"#)
        } else {
            MockResponse::json(404, "{}")
        }
    });
    let dd = data_dir();
    let url = m.url();
    let cache = tmp(&format!(
        "round3-wire-{}",
        extra.join("_").replace(['-', '/'], "")
    ));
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
    args.extend_from_slice(extra);
    args.push(p);
    let o = networked(&args, &cache);
    let reqs = m.requests();
    assert_eq!(reqs.len(), 1, "exactly one request: {}", o.err);
    (o, serde_json::from_str(&reqs[0].body).unwrap())
}

fn leaf(b: &Value, group: &str, name: &str) -> Value {
    b["query"]["filters"][group]["filters"][name].clone()
}

#[test]
fn cq6_quality_and_sockets_minimums_on_the_wire() {
    let (o, b) = wire(&[
        "--quality-min",
        "20",
        "--sockets-min",
        "2",
        "--corrupted",
        "no",
    ]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(
        leaf(&b, "type_filters", "quality"),
        serde_json::json!({"min": 20})
    );
    assert_eq!(
        leaf(&b, "equipment_filters", "total_augment_sockets"),
        serde_json::json!({"min": 2})
    );
    assert_eq!(
        leaf(&b, "misc_filters", "corrupted"),
        serde_json::json!({"option": "false"})
    );
    assert!(!b.to_string().contains("fractured_item"));
}

#[test]
fn il5_ilvl_min_auto_uses_the_cap_and_says_so_and_a_number_stays_a_number() {
    // the rare ring at item level 100: above its base's cap in the test pack
    let d = tmp("round3-il5-item");
    let f = d.join("ring.txt");
    let text = std::fs::read_to_string(item("rare_ring"))
        .unwrap()
        .replace("Item Level: 79", "Item Level: 100");
    std::fs::write(&f, text).unwrap();
    let (o, b) = wire_item(&f.to_string_lossy(), &["--ilvl-min", "auto"]);
    assert_eq!(o.code, 0, "{}", o.err);
    let min = leaf(&b, "type_filters", "ilvl")["min"]
        .as_u64()
        .expect("an ilvl minimum");
    assert!(min < 100, "capped below the item's level: {min}");
    assert!(
        o.err.contains(&format!("note: item level >= {min} (the item is 100; no modifier on this base needs more than {min})")),
        "{}",
        o.err
    );
    let (_, b) = wire(&["--ilvl-min", "84"]);
    assert_eq!(
        leaf(&b, "type_filters", "ilvl"),
        serde_json::json!({"min": 84})
    );
}

#[test]
fn il5_auto_on_an_item_without_an_item_level_says_so() {
    let d = tmp("round3-il5-nolevel");
    let f = d.join("ring.txt");
    let text = std::fs::read_to_string(item("rare_ring"))
        .unwrap()
        .replace("Item Level: 79\n", "");
    std::fs::write(&f, text).unwrap();
    let (o, b) = wire_item(&f.to_string_lossy(), &["--ilvl-min", "auto"]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(leaf(&b, "type_filters", "ilvl").is_null());
    assert!(o.err.contains("the item has no item level"), "{}", o.err);
}

#[test]
fn pf_props_on_the_wire_and_bad_values_are_usage_errors() {
    let (_, b) = wire(&["--props", "pdps"]);
    assert!(
        leaf(&b, "equipment_filters", "pdps")["min"].is_number(),
        "{b}"
    );
    let dd = data_dir();
    let p = item("rare_weapon");
    for bad in [
        ["--ilvl-min", "0"],
        ["--ilvl-min", "high"],
        ["--quality-min", "101"],
        ["--sockets-min", "11"],
    ] {
        let o = offline(&[
            "query",
            "--league",
            "Standard",
            "--data-dir",
            &dd,
            bad[0],
            bad[1],
            &p,
        ]);
        assert_eq!(o.code, 2, "{bad:?}: {}", o.err);
    }
}

#[test]
fn ls1_mock_check_the_live_search_sends_exactly_one_request_with_both_shapes() {
    let (o, b) = wire(&[
        "--props",
        "dps",
        "--ilvl-min",
        "auto",
        "--quality-min",
        "20",
        "--sockets-min",
        "2",
    ]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(leaf(&b, "equipment_filters", "dps")["min"].is_number());
    assert!(leaf(&b, "type_filters", "quality").is_object());
    assert!(leaf(&b, "equipment_filters", "total_augment_sockets").is_object());
    assert!(o.out.contains("Search: 7 found"), "{}", o.out);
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
