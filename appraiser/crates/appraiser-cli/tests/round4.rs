#![allow(dead_code)]
//! Loop round 4 (section (o)) in the CLI: XR7 (`--detail N`, `--json`), the KD3 canary, IX, KL2.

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

fn canary_fetch() -> String {
    let mut v: Value = serde_json::from_str(&http("fetch_detail.json")).unwrap();
    for e in v["result"].as_array_mut().unwrap() {
        e["id"] = serde_json::json!("CANARY-listing-id");
        e["listing"]["account"] =
            serde_json::json!({"name": "CANARY-account", "lastCharacterName": "CANARY-char"});
        e["listing"]["whisper"] = serde_json::json!("CANARY-whisper");
        e["listing"]["stash"] = serde_json::json!({"name": "CANARY-stash"});
        e["listing"]["fee"] = serde_json::json!("CANARY-fee");
        e["listing"]["method"] = serde_json::json!("CANARY-method");
        if e["item"].is_object() {
            e["item"]["note"] = serde_json::json!("CANARY-note");
            e["item"]["id"] = serde_json::json!("CANARY-item-id");
            e["item"]["icon"] = serde_json::json!("CANARY-icon");
            e["item"]["extra"] = serde_json::json!({"deep": "CANARY-extra"});
            e["item"]["league"] = serde_json::json!("CANARY-league");
            e["item"]["realm"] = serde_json::json!("CANARY-realm");
            if let Some(m) = e["item"]["explicitMods"]
                .as_array_mut()
                .and_then(|a| a.first_mut())
            {
                m["mods"][0]["name"] = serde_json::json!("CANARY-affix");
            }
        }
    }
    v.to_string()
}

fn market(fetch: String, inexact: bool) -> MockServer {
    MockServer::start(move |r, _| {
        if r.method == "POST" {
            MockResponse::json(200, &serde_json::json!({"id": "Q", "result": ["CANARY-id-1", "CANARY-id-2", "CANARY-id-3", "CANARY-id-4"], "total": 4, "inexact": inexact}).to_string())
        } else {
            MockResponse::json(200, &fetch)
        }
    })
}

fn price(m: &MockServer, extra: &[&str], name: &str) -> Out {
    let dd = data_dir();
    let url = m.url();
    let p = item("rare_ring");
    let cache = tmp(&format!("round4-{name}"));
    let mut args = vec![
        "price",
        "--source",
        "trade",
        "--mods",
        "none",
        "--no-pseudo",
        "--listings",
        "4",
        "--league",
        "Standard",
        "--data-dir",
        &dd,
        "--base-url",
        &url,
        "--ninja-url",
        "http://127.0.0.1:9",
    ];
    args.extend_from_slice(extra);
    args.push(&p);
    networked(&args, &cache)
}

#[test]
fn xr7_detail_n_prints_the_block_for_that_listing() {
    let m = market(http("fetch_detail.json"), false);
    let o = price(&m, &["--detail", "2"], "detail");
    assert_eq!(o.code, 0, "{}", o.err);
    for want in [
        "Synthetic Loop 2",
        "item level 81",
        "corrupted",
        "sockets 2",
        "Quality: +20%",
        "fractured:",
        "Adds 3 to 7 Physical Damage to Attacks [P6] needs level 14",
        "rune:",
    ] {
        assert!(o.out.contains(want), "{want}:\n{}", o.out);
    }
    assert!(!o.out.contains("[Physical]"), "markup reduced");
    assert_eq!(m.requests().len(), 2, "one search, one fetch");
    let none = price(&m, &["--detail", "3"], "detail3");
    assert!(none.out.contains("no detail"), "{}", none.out);
}

#[test]
fn xr7_json_carries_the_kept_structure_for_every_listing_and_ix() {
    let m = market(http("fetch_detail.json"), true);
    let o = price(&m, &["--json"], "json");
    assert_eq!(o.code, 0, "{}", o.err);
    let v: Value = serde_json::from_str(o.out.lines().last().unwrap()).unwrap();
    let details = v["details"].as_array().expect("details");
    assert_eq!(details.len(), 4);
    assert_eq!(details[0]["mods"][1]["tier"], "P2");
    assert!(
        details[0]["mods"][1].get("stat").is_none(),
        "stat ids stay in memory (XR3), never in --json"
    );
    assert!(details[2].is_null(), "no detail for the malformed item");
    assert_eq!(v["inexact"], true);
    let m = market(http("fetch_detail.json"), false);
    let o = price(&m, &["--json"], "json2");
    let v: Value = serde_json::from_str(o.out.lines().last().unwrap()).unwrap();
    assert!(v.get("inexact").is_none(), "nothing when not inexact");
    let o = price(&market(http("fetch_detail.json"), true), &[], "ixtext");
    assert!(
        o.err.contains("inexact") || o.out.contains("inexact"),
        "{}{}",
        o.out,
        o.err
    );
}

#[test]
fn xr7_detail_strips_control_characters_from_site_text() {
    let mut v: Value = serde_json::from_str(&http("fetch_detail.json")).unwrap();
    v["result"][0]["item"]["name"] = serde_json::json!("Evil\u{1b}[31mRed\u{7}Bell");
    let m = market(v.to_string(), false);
    let o = price(&m, &["--detail", "1"], "ctrl");
    assert!(o.out.contains("Evil[31mRedBell"), "{}", o.out);
    assert!(!o.out.contains('\u{1b}') && !o.out.contains('\u{7}'));
}

#[test]
fn kd3_the_cli_output_carries_no_canary() {
    for (name, extra) in [
        ("c1", vec!["--detail", "1"]),
        ("c2", vec!["--json"]),
        ("c3", vec!["--detail", "2", "--json"]),
    ] {
        let m = market(canary_fetch(), false);
        let o = price(&m, &extra, name);
        assert_eq!(o.code, 0, "{}", o.err);
        assert!(
            !o.out.contains("CANARY") && !o.err.contains("CANARY"),
            "{name}: {}{}",
            o.out,
            o.err
        );
        let mut files = Vec::new();
        fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    walk(&e.path(), out)
                } else {
                    out.push(e.path())
                }
            }
        }
        walk(&tmp_path(&format!("round4-{name}")), &mut files);
        for f in files {
            assert!(
                !String::from_utf8_lossy(&std::fs::read(&f).unwrap()).contains("CANARY"),
                "{}",
                f.display()
            );
        }
    }
}

fn tmp_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
}

#[test]
fn kl2_the_fetch_log_line_prints_a_count_not_the_ids() {
    let m = market(http("fetch_detail.json"), false);
    let dd = data_dir();
    let url = m.url();
    let cache = tmp("round4-kl2");
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_appraiser"))
        .args([
            "price",
            "--source",
            "trade",
            "--mods",
            "none",
            "--no-pseudo",
            "--listings",
            "4",
            "--league",
            "Standard",
            "--data-dir",
            &dd,
            "--base-url",
            &url,
            "--ninja-url",
            "http://127.0.0.1:9",
            &item("rare_ring"),
        ])
        .env("APPRAISER_CACHE_DIR", &cache)
        .env("APPRAISER_HTTP_LOG", "2")
        .env("APPRAISER_HTTP_LOG_DEPTH", "8")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("/api/trade2/fetch/<4 ids>"), "{err}");
    assert!(!err.contains("CANARY-id"), "{err}");
    // KL: the item's keys are listed by name
    assert!(
        err.contains("explicitMods") && err.contains("typeLine"),
        "{err}"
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
