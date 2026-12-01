#![allow(dead_code)]
//! Round 5 (section (q)) in the CLI: UD5, TL3, WT6, WP2/WP4, and the LS1 mock checks of the three
//! live requests (each sends exactly one request, to the loopback mock).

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
        // as the site publishes them: a second text of an id is an entry of its own (WT2)
        appraiser_data::testpack::stats()
            .iter()
            .flat_map(|s| {
                std::iter::once(&s.text)
                    .chain(&s.alt_texts)
                    .map(|t| serde_json::json!({"id": s.id, "text": t, "type": s.kind}))
                    .collect::<Vec<_>>()
            })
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

fn args<'a>(cmd: &'a str, file: &'a str, extra: &[&'a str], dd: &'a str) -> Vec<&'a str> {
    let mut v = vec![cmd, file, "--league", "Standard", "--data-dir", dd];
    v.extend_from_slice(extra);
    v
}

/// LS1: the three live requests, against the mock first: each sends exactly one request, and the
/// body carries what the live check asks about.
#[test]
fn ls1_mock_check_each_live_request_is_exactly_one_search() {
    for (name, extra, want) in [
        (
            "waystone_rare",
            vec!["--map-filters", "map_bonus"],
            vec![
                "map.waystone",
                "\"map_tier\":{\"max\":15,\"min\":15}",
                "\"map_bonus\":{\"min\":108}",
            ],
        ),
        (
            "tablet_rare",
            vec![],
            vec![
                "map.tablet",
                "\"pseudo.pseudo_number_of_uses_remaining\",\"value\":{\"min\":5}",
            ],
        ),
        (
            "rare_unrevealed",
            vec!["--unrevealed", "--mods", "none", "--no-pseudo"],
            vec!["[{\"id\":\"pseudo.pseudo_number_of_unrevealed_prefix_mods\",\"value\":{\"min\":1}}]"],
        ),
    ] {
        let m = market();
        let url = m.url();
        let dd = data_dir();
        let cache = both_lists(&format!("r5-ls1-{name}"));
        // the third live item has one unrevealed prefix only
        let p = if name == "rare_unrevealed" {
            let f = cache.join("rare_unrevealed_prefix.txt");
            let t = std::fs::read_to_string(item(name))
                .unwrap()
                .replace("Desecrated Suffix\n", "");
            std::fs::write(&f, t).unwrap();
            f.to_string_lossy().into_owned()
        } else {
            item(name)
        };
        let mut a = args(
            "price",
            &p,
            &[
                "--search-only",
                "--source",
                "trade",
                "--base-url",
                &url,
                "--ninja-url",
                "http://127.0.0.1:9",
            ],
            &dd,
        );
        a.extend(extra.iter().copied());
        let o = run_at(&cache, &a);
        assert_eq!(o.code, 0, "{name}: {}", o.err);
        let reqs = m.requests();
        assert_eq!(reqs.len(), 1, "{name}: exactly one request: {reqs:?}");
        assert!(
            reqs[0].path.contains("/api/trade2/search/poe2/Standard"),
            "{name}"
        );
        let b: Value = serde_json::from_str(&reqs[0].body).unwrap();
        let s = serde_json::to_string(&b).unwrap();
        for w in want {
            assert!(s.contains(w), "{name}: {w} in {s}");
        }
        println!("LS1 mock {name}: {} request(s), body {s}", reqs.len());
    }
}

#[test]
fn wt6_the_cli_builds_the_golden_requests() {
    let dd = data_dir();
    for name in [
        "waystone_magic",
        "waystone_rare",
        "tablet_magic",
        "tablet_rare",
    ] {
        let p = item(name);
        let o = offline(&args("link", &p, &[], &dd));
        assert_eq!(o.code, 0, "{name}: {}", o.err);
        let link = o.out.trim();
        let q = &link[link.find("?q=").unwrap() + 3..];
        let got: Value =
            serde_json::from_str(&appraiser_core::link::percent_decode(q).unwrap()).unwrap();
        let want: Value = serde_json::from_str(
            &std::fs::read_to_string(fixtures().join(format!("queries/{name}.default.json")))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn ud5_tl3_wp2_the_filter_list_and_tier_lines() {
    let dd = data_dir();
    let p = item("rare_unrevealed");
    let o = offline(&args("price", &p, &["--dry-run"], &dd));
    assert!(
        !o.out.contains("unrevealed_prefix"),
        "off by default: {}",
        o.out
    );
    let o = offline(&args("price", &p, &["--dry-run", "--unrevealed"], &dd));
    assert!(
        o.out
            .contains("[filter] pseudo.pseudo_number_of_unrevealed_prefix_mods  min 1"),
        "{}",
        o.out
    );
    assert!(
        o.out
            .contains("[filter] pseudo.pseudo_number_of_unrevealed_suffix_mods  min 1"),
        "{}",
        o.out
    );
    // TL3: the tier section names the item level each candidate needs
    let r = item("rare_ring");
    let o = offline(&["parse", &r, "--data-dir", &dd]);
    assert!(
        o.out
            .contains("\"of the Wrestler\" needs item level 11, tier 2 of 3"),
        "{}",
        o.out
    );
    // WP2: a named map filter from its bound line; a closed set of names
    let w = item("waystone_rare");
    let o = offline(&args(
        "price",
        &w,
        &["--dry-run", "--map-filters", "map_bonus,map_revives"],
        &dd,
    ));
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(
        o.out.contains("[filter] map_bonus  min 108")
            && o.out.contains("[filter] map_revives  min 3")
            && o.out
                .contains("Not used in the search:\n  Item Quantity: +32% (augmented)"),
        "{}",
        o.out
    );
    let o = offline(&args(
        "price",
        &w,
        &["--dry-run", "--map-filters", "item_quantity"],
        &dd,
    ));
    assert_eq!(o.code, 2, "{}", o.err);
    let o = offline(&args(
        "price",
        &item("waystone_magic"),
        &["--dry-run", "--map-filters", "map_gold"],
        &dd,
    ));
    assert!(
        o.err
            .contains("no copied property line is bound to map_gold"),
        "{}",
        o.err
    );
}

#[test]
fn wp4_check_dir_reports_each_property_line_and_its_binding() {
    let dd = data_dir();
    let dir = tmp("r5-check-dir");
    for n in ["waystone_rare", "tablet_magic", "tablet_rare"] {
        std::fs::copy(item(n), dir.join(format!("{n}.txt"))).unwrap();
    }
    let o = offline(&[
        "parse",
        "--check-dir",
        &dir.to_string_lossy(),
        "--data-dir",
        &dd,
    ]);
    assert_eq!(o.code, 0, "{}", o.err);
    for want in [
        "  property: Waystone Drop Chance: +120% (augmented)  bound to map_bonus",
        "  property: Revives Available: 3  bound to map_revives",
        "  property: Item Quantity: +32% (augmented)  not bound",
        "  uses remaining: 8",
        "  property: Uses Remaining: 5  bound to uses_remaining",
    ] {
        assert!(o.out.contains(want), "{want}\n{}", o.out);
    }
}

#[test]
fn wt4_no_uses_turns_the_uses_filter_off() {
    let dd = data_dir();
    let p = item("tablet_rare");
    let on = offline(&args("price", &p, &["--dry-run"], &dd));
    assert!(
        on.out
            .contains("[filter] pseudo.pseudo_number_of_uses_remaining  min 5"),
        "{}",
        on.out
    );
    let off = offline(&args("price", &p, &["--dry-run", "--no-uses"], &dd));
    assert_eq!(off.code, 0, "{}", off.err);
    assert!(!off.out.contains("uses_remaining"), "{}", off.out);
}
