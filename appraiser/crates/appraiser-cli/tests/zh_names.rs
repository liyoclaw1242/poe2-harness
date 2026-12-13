//! 0.4.1 (docs/research/2026-12-13-zh-unique-names-and-league-refresh.md) in the CLI: tz7, a zh
//! unique on intl named from the table beside the pack and searched by name only; and R11, with
//! no table beside the pack the modifier route is used as in 0.4.0. Offline.

use appraiser_cli::{run, Env};
use appraiser_core::pack::{Meta, SCHEMA_VERSION};
use appraiser_net::SystemClock;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn ws() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("zh041-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn pack_dir(name: &str, with_table: bool) -> PathBuf {
    let d = tmp(name);
    appraiser_data::write_pack_full(
        &d,
        &appraiser_data::testpack::stats(),
        &appraiser_data::testpack::mods(),
        &appraiser_data::testpack::bases(),
        &appraiser_data::testpack::uniques(),
        &Meta {
            schema_version: SCHEMA_VERSION,
            pob_commit: "0".repeat(40),
            generated_at: "2026-12-13T00:00:00Z".into(),
        },
    )
    .unwrap();
    if with_table {
        // as the release zip lays it out: the table in the data folder beside the pack files
        std::fs::copy(
            ws().join("tests/fixtures/zh/unique_names.json"),
            d.join("unique_names_zh_tw.json"),
        )
        .unwrap();
    }
    d
}

fn refreshed(cache: &Path, realm: &str) {
    let now_ms = appraiser_net::Clock::now_ms(&SystemClock);
    let stats: Vec<_> = if realm == "tw" {
        appraiser_data::testpack::zh_stats()
    } else {
        appraiser_data::testpack::stats()
    };
    let entries: Vec<Value> = stats
        .iter()
        .map(|s| serde_json::json!({"id": s.id, "text": s.text, "type": s.kind}))
        .collect();
    let body = serde_json::json!({"result": [{"id": "all", "label": "All", "entries": entries}]});
    appraiser_data::refresh::save(cache, realm, "stats", &body.to_string(), now_ms).unwrap();
}

struct Out {
    code: i32,
    out: String,
    err: String,
}

fn dry_run(dd: &Path, name: &str, extra: &[&str]) -> Out {
    let cache = tmp(&format!("{name}-cache"));
    refreshed(&cache, "intl");
    refreshed(&cache, "tw");
    let touched = Arc::new(AtomicBool::new(false));
    let t = touched.clone();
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
    let item = ws().join("tests/fixtures/items/zh/unique_ring_andvarius.txt");
    let argv: Vec<String> = [
        "appraiser",
        "price",
        "--dry-run",
        "--json",
        "--source",
        "trade",
        "--realm",
        "intl",
        "--league",
        "Standard",
        "--data-dir",
        &dd.to_string_lossy(),
    ]
    .iter()
    .chain(extra)
    .map(|s| s.to_string())
    .chain([item.to_string_lossy().into_owned()])
    .collect();
    let mut input: &[u8] = b"";
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&argv, &mut input, &mut out, &mut err, &env);
    assert!(!touched.load(Ordering::SeqCst), "no network");
    Out {
        code,
        out: String::from_utf8_lossy(&out).into_owned(),
        err: String::from_utf8_lossy(&err).into_owned(),
    }
}

#[test]
fn tz7_cli_dry_run_names_the_zh_ring_and_sends_its_name_only() {
    let dd = pack_dir("tz7-pack", true);
    let o = dry_run(&dd, "tz7", &[]);
    assert_eq!(o.code, 0, "{}\n{}", o.out, o.err);
    assert!(o.err.contains("named by its name: Andvarius"), "{}", o.err);
    let doc: Value = serde_json::from_str(o.out.trim()).unwrap();
    let q = &doc["request"]["query"];
    assert_eq!(q["name"], "Andvarius", "{q}");
    assert!(q.get("type").is_none(), "R2: no type: {q}");
    assert_eq!(
        q["status"]["option"], "securable",
        "the default listing type"
    );
}

#[test]
fn tz7b_without_the_table_beside_the_pack_the_modifier_route_is_used() {
    let dd = pack_dir("tz7b-pack", false);
    let o = dry_run(&dd, "tz7b", &[]);
    // F2: Andvarius and Thief's Torment tie on the modifiers: offered, nothing searched
    assert_eq!(o.code, 2, "{}\n{}", o.out, o.err);
    assert!(
        o.err.contains("choose one with --unique") && o.err.contains("Andvarius"),
        "{}",
        o.err
    );
}

#[test]
fn tz7c_unique_choosing_another_candidate_says_so_not_named_by_its_name() {
    let dd = pack_dir("tz7c-pack", true);
    let o = dry_run(&dd, "tz7c", &["--unique", "Thief's Torment"]);
    assert_eq!(o.code, 0, "{}\n{}", o.out, o.err);
    assert!(!o.err.contains("named by its name"), "{}", o.err);
    assert!(
        o.err.contains("searched as Thief's Torment") && o.err.contains("--unique"),
        "{}",
        o.err
    );
    let doc: Value = serde_json::from_str(o.out.trim()).unwrap();
    assert_eq!(doc["request"]["query"]["name"], "Thief's Torment");
}
