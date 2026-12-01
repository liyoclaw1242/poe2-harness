//! Loop round 1 in the CLI: RR4, PC4, QC4/QC5, the V2 walk on the printed filter list, and the
//! LS1 mock check (exactly one request for the live search).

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

/// `price --dry-run`: the printed text and the request body.
fn dry(name: &str, extra: &[&str]) -> (String, Value) {
    let path = item(name);
    let dd = data_dir();
    let mut args = vec![
        "price",
        "--dry-run",
        "--source",
        "trade",
        "--league",
        "Standard",
        "--data-dir",
        &dd,
    ];
    args.extend_from_slice(extra);
    args.push(&path);
    let o = offline(&args);
    assert_eq!(o.code, 0, "{name} {extra:?}: {}", o.err);
    let body_line = o
        .out
        .lines()
        .skip_while(|l| {
            !l.starts_with("Request (dry run") && !l.starts_with("Exchange request (dry run")
        })
        .nth(1)
        .unwrap_or_else(|| panic!("{name}: no request in {}", o.out));
    (o.out.clone(), serde_json::from_str(body_line).unwrap())
}

#[test]
fn rr4_rarity_flag_and_the_printed_rarity() {
    let (out, body) = dry("magic_wand", &[]);
    assert!(out.contains("  rarity: magic"), "{out}");
    assert_eq!(
        body["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"],
        "magic"
    );
    for r in ["normal", "magic", "rare", "nonunique"] {
        let (out, body) = dry("magic_wand", &["--rarity", r]);
        assert!(out.contains(&format!("  rarity: {r}")), "{out}");
        assert_eq!(
            body["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"],
            r
        );
    }
    let dd = data_dir();
    let p = item("magic_wand");
    let bad = offline(&[
        "query",
        "--league",
        "Standard",
        "--data-dir",
        &dd,
        "--rarity",
        "white",
        &p,
    ]);
    assert_eq!(bad.code, 2, "{}", bad.err);
    assert!(bad.err.contains("invalid rarity"), "{}", bad.err);
}

#[test]
fn pc4_price_currency_flag() {
    let (out, body) = dry("rare_ring", &[]);
    assert!(out.contains("  buyout currency: any (no filter)"), "{out}");
    assert!(body["query"]["filters"].get("trade_filters").is_none());
    let (out, body) = dry("rare_ring", &["--price-currency", "exalted_divine"]);
    assert!(out.contains("  buyout currency: exalted_divine"), "{out}");
    assert_eq!(
        body["query"]["filters"]["trade_filters"]["filters"]["price"]["option"],
        "exalted_divine"
    );
    let dd = data_dir();
    let p = item("rare_ring");
    let bad = offline(&[
        "query",
        "--league",
        "Standard",
        "--data-dir",
        &dd,
        "--price-currency",
        "mirror",
        &p,
    ]);
    assert_eq!(bad.code, 2);
}

/// Every leaf of a request as (path, value).
fn leaves(v: &Value, path: &str, out: &mut Vec<(String, Value)>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                leaves(x, &format!("{path}.{k}"), out);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                leaves(x, &format!("{path}.{i}"), out);
            }
        }
        _ => out.push((path.trim_start_matches('.').to_string(), v.clone())),
    }
}

fn num(v: &Value) -> String {
    let f = v.as_f64().unwrap();
    if f.fract() == 0.0 {
        format!("{}", f as i64)
    } else {
        format!("{f}")
    }
}

/// The lines of one printed section (`Search options:`, `Filters:`, …), without its header.
fn section<'a>(out: &'a str, header: &str) -> Vec<&'a str> {
    out.lines()
        .skip_while(|l| *l != header)
        .skip(1)
        .take_while(|l| l.starts_with("  "))
        .collect()
}

/// V2 on the CLI: every request leaf has a printed line that states it, in its own section.
fn walk_cli(name: &str, extra: &[&str]) {
    let (out, body) = dry(name, extra);
    let opts = section(&out, "Search options:");
    let filters = section(&out, "Filters:");
    let exch = section(&out, "Exchange options:");
    let in_opts = |needle: &str| opts.contains(&needle);
    let mut all = Vec::new();
    leaves(&body, "", &mut all);
    if body.get("engine").is_some() {
        // the bulk exchange is what is sent: its own options, and no item-search options
        assert!(
            opts.is_empty(),
            "{name}: item-search options printed for an exchange:\n{out}"
        );
        for (path, v) in &all {
            let s = v.as_str().unwrap_or_default();
            let ok = match path.as_str() {
                "sort.have" | "engine" => true,
                "query.status.option" => exch.contains(&format!("  listing status: {s}").as_str()),
                "query.have.0" => exch.contains(&format!("  have: {s}").as_str()),
                "query.want.0" => exch.contains(&format!("  want: {s}").as_str()),
                _ => false,
            };
            assert!(
                ok,
                "{name} {extra:?}: exchange leaf {path} = {v} not printed:\n{out}"
            );
        }
        return;
    }
    for (path, v) in &all {
        let s = v
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| v.to_string());
        let p: Vec<&str> = path.split('.').collect();
        let ok = match p.as_slice() {
            ["sort", "price"] => true, // the listing order, not a filter (see the hand-off)
            ["query", "status", "option"] => in_opts(&format!("  listing status: {s}")),
            ["query", "name"] => in_opts(&format!("  name: {s}")),
            ["query", "type"] => in_opts(&format!("  base type: {s}")),
            ["query", "filters", "type_filters", "filters", "category", "option"] => {
                in_opts(&format!("  category: {s}"))
            }
            ["query", "filters", "type_filters", "filters", "rarity", "option"] => {
                in_opts(&format!("  rarity: {s}"))
            }
            ["query", "filters", "type_filters", "filters", "ilvl", "min"] => {
                in_opts(&format!("  item level: min {}", num(v)))
            }
            ["query", "filters", "misc_filters", "filters", "gem_level", "min"] => {
                in_opts(&format!("  gem level: min {}", num(v)))
            }
            ["query", "filters", "misc_filters", "filters", "corrupted", "option"] => {
                in_opts(&format!("  corrupted: {s}"))
            }
            ["query", "filters", "map_filters", "filters", "map_tier", k @ ("min" | "max")] => {
                opts.iter().any(|l| {
                    l.starts_with("  waystone tier:") && l.contains(&format!("{k} {}", num(v)))
                })
            }
            ["query", "filters", "equipment_filters", "filters", prop, k @ ("min" | "max")] => {
                filters.iter().any(|l| {
                    l.starts_with(&format!("  [property] {prop} "))
                        && l.contains(&format!("{k} {}", num(v)))
                })
            }
            ["query", "filters", "trade_filters", "filters", "price", "option"] => {
                in_opts(&format!("  buyout currency: {s}"))
            }
            ["query", "stats", g, rest @ ..] => {
                let gi: usize = g.parse().unwrap();
                let group = &body["query"]["stats"][gi];
                let count = group["type"] == "count";
                let ids: Vec<&str> = group["filters"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| f["id"].as_str().unwrap())
                    .collect();
                // a count group is one "any of" line naming all its ids
                let any_line = |extra: &str| {
                    filters.iter().any(|l| {
                        l.contains("] any of ")
                            && ids.iter().all(|i| l.contains(i))
                            && l.contains(extra)
                    })
                };
                // a plain stat filter is its own "[n]" or "[pseudo]" line in the Filters section
                let own_line = |id: &str, extra: &str| {
                    filters.iter().any(|l| {
                        (l.starts_with("  [pseudo] ") || l.trim_start().starts_with('['))
                            && !l.contains("] any of ")
                            && l.split_whitespace().any(|w| w == id)
                            && l.contains(extra)
                    })
                };
                match rest {
                    ["type"] => !count || any_line(""),
                    ["value", "min"] => count && any_line(""),
                    ["filters", fi, leaf @ ..] => {
                        let id = ids[fi.parse::<usize>().unwrap()];
                        match (count, leaf) {
                            (true, ["id"]) => any_line(""),
                            (true, ["value", k @ ("min" | "max")]) => {
                                any_line(&format!("{k} {}", num(v)))
                            }
                            (false, ["id"]) => own_line(id, ""),
                            (false, ["value", k @ ("min" | "max")]) => {
                                own_line(id, &format!("{k} {}", num(v)))
                            }
                            _ => false,
                        }
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        assert!(
            ok,
            "{name} {extra:?}: request leaf {path} = {v} is not in the printed list:\n{out}"
        );
    }
}

const WALK_FIXTURES: [&str; 21] = [
    "rare_ring",
    "rare_body_armour",
    "rare_weapon",
    "magic_wand",
    "normal_base",
    "unique_amulet",
    "unique_unidentified",
    "rare_desecrated",
    "jewel",
    "currency_stack",
    "gem",
    "waystone",
    "crlf_and_note",
    "zh/rare_ring",
    "zh/rare_body_armour",
    "zh/rare_weapon",
    "zh/magic_wand",
    "zh/unique_amulet",
    "zh/unique_unidentified",
    "zh/currency_stack",
    "zh/advanced_rare",
];

#[test]
fn v2_every_request_leaf_is_in_the_cli_filter_list() {
    let mut variants: Vec<Vec<&str>> = vec![vec![]];
    for s in ["available", "securable", "onlineleague", "online", "any"] {
        variants.push(vec!["--status", s]);
    }
    for r in ["normal", "magic", "rare", "nonunique"] {
        variants.push(vec!["--rarity", r]);
    }
    for c in ["exalted_divine", "exalted", "divine", "chaos"] {
        variants.push(vec!["--price-currency", c]);
    }
    variants.push(vec!["--mods", "all"]);
    variants.push(vec!["--mechanism", "any"]);
    variants.push(vec!["--ilvl-min", "70", "--corrupted", "no"]);
    for name in WALK_FIXTURES {
        let tw: &[&str] = if name.starts_with("zh/") {
            &["--realm", "tw"]
        } else {
            &[]
        };
        for v in &variants {
            // the exchange takes only its own statuses
            let exchange = name.ends_with("currency_stack");
            if exchange
                && v.first() == Some(&"--status")
                && !["online", "onlineleague", "any"].contains(&v[1])
            {
                continue;
            }
            let args: Vec<&str> = tw.iter().chain(v.iter()).copied().collect();
            walk_cli(name, &args);
        }
    }
    walk_cli("rare_weapon", &["--props", "pdps,aps"]);
}

#[test]
fn bx_exchange_flags_that_do_not_apply_are_warned_about() {
    let dd = data_dir();
    let p = item("currency_stack");
    for (flag, value) in [("--price-currency", "divine"), ("--rarity", "rare")] {
        let o = offline(&[
            "price",
            "--dry-run",
            "--source",
            "trade",
            "--league",
            "Standard",
            "--data-dir",
            &dd,
            flag,
            value,
            &p,
        ]);
        assert_eq!(o.code, 0, "{}", o.err);
        assert!(
            o.err.contains(&format!(
                "warning: {flag} does not apply to the bulk exchange"
            )),
            "{}",
            o.err
        );
        assert!(!o.out.contains("buyout currency"), "{}", o.out);
    }
    let u = item("unique_amulet");
    let o = offline(&[
        "query",
        "--league",
        "Standard",
        "--data-dir",
        &dd,
        "--rarity",
        "rare",
        &u,
    ]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(
        o.err.contains("note: the rarity choice does not apply"),
        "{}",
        o.err
    );
}

fn too_complex_server() -> MockServer {
    MockServer::start(|r, _| {
        if r.method == "POST" {
            MockResponse::json(
                400,
                r#"{"error":{"code":1,"message":"Query is too complex (synthetic)"}}"#,
            )
        } else {
            MockResponse::json(404, "{}")
        }
    })
}

#[test]
fn qc4_qc5_too_complex_exits_4_with_the_advice_and_the_link() {
    let m = too_complex_server();
    let cache = tmp("round1-qc4");
    let dd = data_dir();
    let url = m.url();
    let p = item("rare_ring");
    let o = networked(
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
            &url,
            &p,
        ],
        &cache,
    );
    assert_eq!(o.code, 4, "{}", o.err);
    assert!(o.err.contains("too complex"), "{}", o.err);
    assert!(o.err.contains("untick some modifiers"), "{}", o.err);
    assert!(o.err.contains("prefer the pseudo totals"), "{}", o.err);
    assert!(
        o.err.contains("/trade2/search/poe2/Standard?q="),
        "QC5: {}",
        o.err
    );
    assert_eq!(m.requests().len(), 1, "never retried");
    // QC2 across runs: the unchanged search is not sent again
    let again = networked(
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
            &url,
            &p,
        ],
        &cache,
    );
    assert_eq!(again.code, 4);
    assert!(again.err.contains("not sent again"), "{}", again.err);
    assert_eq!(m.requests().len(), 1);
}

#[test]
fn ls1_mock_check_the_live_search_sends_exactly_one_request() {
    let m = MockServer::start(|r, _| {
        if r.method == "POST" {
            MockResponse::json(200, r#"{"id":"Synth1","result":["a","b"],"total":2}"#)
        } else {
            MockResponse::json(404, "{}")
        }
    });
    let cache = tmp("round1-ls1");
    let dd = data_dir();
    let url = m.url();
    let p = item("magic_wand");
    let o = networked(
        &[
            "price",
            "--search-only",
            "--source",
            "trade",
            "--price-currency",
            "exalted_divine",
            "--league",
            "Standard",
            "--data-dir",
            &dd,
            "--base-url",
            &url,
            "--ninja-url",
            &url,
            &p,
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let reqs = m.requests();
    assert_eq!(reqs.len(), 1, "exactly one request: {reqs:?}");
    let body: Value = serde_json::from_str(&reqs[0].body).unwrap();
    let f = &body["query"]["filters"];
    assert_eq!(f["type_filters"]["filters"]["rarity"]["option"], "magic");
    assert_eq!(
        f["trade_filters"]["filters"]["price"]["option"],
        "exalted_divine"
    );
    assert!(reqs[0].header("cookie").is_none() && reqs[0].header("authorization").is_none());
    assert!(o.out.contains("Search: 2 found"), "{}", o.out);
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
