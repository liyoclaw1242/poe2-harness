//! Loop round 1 in the app: C1, CL1–CL3, LT1–LT3 (request counts), QC2/QC3/QC5 in the panel,
//! PC1–PC2 (the setting), X1, X2.

#[path = "f1/mod.rs"]
mod f1_views;

use appraiser_app::bridge;
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_shell::fake::FakePlatform;
use f1_views::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Duration;

const RARE: &str = "Item Class: Rings\nRarity: Rare\nSynth Loop\nSapphire Ring\n--------\nItem Level: 80\n--------\n+24% to Cold Resistance (implicit)\n--------\n+11 to Strength\n";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn table(lang: &str) -> BTreeMap<String, String> {
    let p = crate_dir().join("i18n").join(format!("{lang}.json"));
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn offline(name: &str, lang: &str) -> appraiser_app::AppState {
    app_in(
        name,
        lang,
        "intl",
        Some(L),
        &["intl"],
        no_net(),
        None,
        FakePlatform::default(),
    )
}

fn with_trade(name: &str, lang: &str, m: &MockServer) -> appraiser_app::AppState {
    app_in(
        name,
        lang,
        "intl",
        Some(L),
        &["intl"],
        real_transport(),
        Some(m.url()),
        FakePlatform::default(),
    )
}

fn searches(m: &MockServer) -> Vec<Value> {
    m.requests()
        .iter()
        .filter(|r| r.method == "POST" && r.path.contains("/api/trade2/search/"))
        .map(|r| serde_json::from_str(&r.body).unwrap())
        .collect()
}

// ---------------------------------------------------------------- C1

#[test]
fn c1_new_act_tags_are_closed_sets_and_the_command_list_stays_eleven() {
    assert_eq!(bridge::COMMANDS.len(), 11);
    let mut a = offline("c1", "en");
    a.open_text(RARE).unwrap();
    let ok = [
        json!({"action": "set_status", "status": "online"}),
        json!({"action": "set_rarity", "rarity": "magic"}),
        json!({"action": "set_price_currency", "currency": "divine"}),
        json!({"action": "select_all"}),
        json!({"action": "clear_all"}),
        json!({"action": "copy_link"}),
    ];
    for v in ok {
        assert!(bridge::parse_action(&a, v.clone()).is_ok(), "{v}");
    }
    let bad = [
        json!({"action": "set_status", "status": "everyone"}),
        json!({"action": "set_status", "status": "online", "extra": 1}),
        json!({"action": "set_rarity", "rarity": "white"}),
        json!({"action": "set_price_currency", "currency": "mirror"}),
        json!({"action": "set_price_currency"}),
        json!({"action": "select_all", "index": 1}),
        json!({"action": "copy_link", "url": "https://example.com"}),
        json!({"action": "search_as", "status": "free text"}),
        // (n) deliberate update: every equipment check now has the item-level row (IL1), so the
        // round-1 tag is accepted on a rare too; only a non-boolean is refused here
        json!({"action": "set_ilvl_filter", "on": "no"}),
    ];
    for v in bad {
        assert!(bridge::parse_action(&a, v.clone()).is_err(), "{v}");
    }
    a.open_text(&item_text("normal_base")).unwrap();
    assert!(bridge::parse_action(&a, json!({"action": "set_ilvl_filter", "on": false})).is_ok());
    assert_eq!(a.requests_sent(), 0);
}

// ---------------------------------------------------------------- V1 in the view

#[test]
fn v1_the_view_has_the_search_options_block_in_both_languages() {
    for (lang, securable, magic) in [
        ("en", "Instant Buyout", "Magic"),
        ("zh-TW", "即刻購買", "魔法"),
    ] {
        let mut a = offline(&format!("v1-{lang}"), lang);
        a.open_text(&item_text("magic_wand")).unwrap();
        let v = bridge::get_view(&a);
        let s = &v["search"];
        assert_eq!(s["status"]["value"], "securable", "{v}");
        let label = |field: &str, value: &str| {
            s[field]["options"]
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["value"] == value)
                .unwrap()["label"]
                .as_str()
                .unwrap()
                .to_string()
        };
        assert_eq!(label("status", "securable"), securable);
        assert!(
            label("rarity", "as-copied").contains(magic),
            "{}",
            label("rarity", "as-copied")
        );
        assert_eq!(s["price_currency"]["value"], "any");
        assert!(!s["title"].as_str().unwrap().is_empty());
    }
    // the TW site's words (Z4)
    let zh = table("zh-TW");
    assert_eq!(zh["opt.status.securable"], "即刻購買");
    assert_eq!(zh["opt.status.available"], "即刻購買以及面對面交易");
    assert_eq!(zh["opt.rarity.normal"], "一般");
    assert_eq!(zh["opt.rarity.magic"], "魔法");
    assert_eq!(zh["opt.rarity.rare"], "稀有");
    assert_eq!(zh["opt.rarity.nonunique"], "非傳奇道具");
}

// ---------------------------------------------------------------- LT1, PC2: per check

#[test]
fn lt1_pc2_panel_choices_apply_to_this_check_only() {
    let mut a = offline("lt1", "en");
    bridge::set_settings(&mut a, json!({"price_currency": "exalted_divine"})).unwrap();
    a.open_text(RARE).unwrap();
    let v = bridge::get_view(&a);
    assert_eq!(v["search"]["price_currency"]["value"], "exalted_divine");
    assert_eq!(v["search"]["status"]["value"], "securable");
    bridge::act(&mut a, json!({"action": "set_status", "status": "online"})).unwrap();
    bridge::act(
        &mut a,
        json!({"action": "set_price_currency", "currency": "any"}),
    )
    .unwrap();
    bridge::act(&mut a, json!({"action": "set_rarity", "rarity": "magic"})).unwrap();
    let v = bridge::get_view(&a);
    assert_eq!(v["search"]["status"]["value"], "online");
    assert_eq!(v["search"]["price_currency"]["value"], "any");
    // the saved defaults did not move
    let s = bridge::get_settings(&a);
    assert_eq!(s["values"]["status"], "securable", "{s}");
    assert_eq!(s["values"]["price_currency"], "exalted_divine");
    // the next check starts from them again, and from the item's own rarity
    a.open_text(RARE).unwrap();
    let v = bridge::get_view(&a);
    assert_eq!(v["search"]["status"]["value"], "securable");
    assert_eq!(v["search"]["price_currency"]["value"], "exalted_divine");
    assert_eq!(v["search"]["rarity"]["value"], "as-copied");
    assert_eq!(a.requests_sent(), 0, "no request until Search");
    assert!(bridge::set_settings(&mut a, json!({"price_currency": "mirror"})).is_err());
}

#[test]
fn pc1_fresh_settings_default_to_any_and_securable() {
    let a = app_in(
        "pc1",
        "en",
        "intl",
        None,
        &["intl"],
        no_net(),
        None,
        FakePlatform::default(),
    );
    let s = bridge::get_settings(&a);
    assert_eq!(s["values"]["price_currency"], "any");
    assert_eq!(s["values"]["status"], "securable");
}

// ---------------------------------------------------------------- LT2

#[test]
fn lt2_empty_instant_buyout_offers_one_search_and_never_runs_it_itself() {
    let m = MockServer::start(|r, _| {
        if r.method == "POST" {
            MockResponse::json(200, r#"{"id":"Empty1","result":[],"total":0}"#)
        } else {
            MockResponse::json(200, r#"{"result":[]}"#)
        }
    });
    let mut a = with_trade("lt2", "en", &m);
    a.open_text(RARE).unwrap();
    settle(&mut a);
    assert_eq!(searches(&m).len(), 0, "a rare waits for Search");
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    assert_eq!(searches(&m).len(), 1);
    let v = bridge::get_view(&a);
    assert_eq!(v["offer_available"], true, "{v}");
    assert!(
        v["result_status"]
            .as_str()
            .unwrap()
            .contains("Instant Buyout"),
        "{v}"
    );
    // no automatic fallback, however long we wait
    std::thread::sleep(Duration::from_millis(300));
    settle(&mut a);
    assert_eq!(searches(&m).len(), 1, "zero requests until the press");
    bridge::act(
        &mut a,
        json!({"action": "search_as", "status": "available"}),
    )
    .unwrap();
    settle(&mut a);
    let s = searches(&m);
    assert_eq!(s.len(), 2, "one after it");
    assert_eq!(s[1]["query"]["status"]["option"], "available");
    let v = bridge::get_view(&a);
    assert_eq!(v["offer_available"], false);
    assert!(v["result_status"]
        .as_str()
        .unwrap()
        .contains("Instant Buyout and In Person"));
}

// ---------------------------------------------------------------- QC in the panel

#[test]
fn qc2_qc3_qc5_too_complex_in_the_panel() {
    for lang in LANGS {
        let m = MockServer::start(|r, _| {
            if r.method == "POST" {
                MockResponse::json(
                    400,
                    r#"{"error":{"code":1,"message":"Query is too complex (synthetic)"}}"#,
                )
            } else {
                MockResponse::json(404, "{}")
            }
        });
        let mut a = with_trade(&format!("qc-{lang}"), lang, &m);
        a.open_text(RARE).unwrap();
        let rows_before = bridge::get_view(&a)["rows"].clone();
        bridge::act(&mut a, json!({"action": "search"})).unwrap();
        settle(&mut a);
        let v = bridge::get_view(&a);
        let err = v["error"].as_str().expect("an error state").to_string();
        let t = table(lang);
        assert_eq!(err, t["err.too_complex"], "{lang}");
        assert_eq!(v["rows"], rows_before, "nothing unticked for the user");
        assert!(
            v["trade_link"]
                .as_str()
                .unwrap()
                .contains("/trade2/search/poe2/"),
            "QC5: the Trade link is offered"
        );
        assert_eq!(searches(&m).len(), 1);
        // Search again without a change: nothing sent, the same state
        bridge::act(&mut a, json!({"action": "search"})).unwrap();
        settle(&mut a);
        assert_eq!(searches(&m).len(), 1, "{lang}");
        let v = bridge::get_view(&a);
        assert_eq!(v["error"].as_str().unwrap(), t["err.too_complex_repeat"]);
        // a changed search is sent (this ring's lines all sit in the totals, so "clear all"
        // would leave the body as it is; another listing type does change it)
        bridge::act(&mut a, json!({"action": "set_status", "status": "online"})).unwrap();
        bridge::act(&mut a, json!({"action": "search"})).unwrap();
        settle(&mut a);
        assert_eq!(searches(&m).len(), 2, "{}", bridge::get_view(&a));
    }
    let en = table("en");
    for k in ["untick", "totals"] {
        assert!(en["err.too_complex"].to_lowercase().contains(k), "{k}");
    }
    // the panel has no mechanism control, so its advice does not name one (the CLI's does)
    for lang in LANGS {
        let t = table(lang);
        for k in ["err.too_complex", "err.too_complex_repeat"] {
            assert!(
                !t[k].contains("mechanism") && !t[k].contains("機制"),
                "{lang} {k}"
            );
        }
    }
}

// ---------------------------------------------------------------- CL

#[test]
fn cl1_cl2_copy_link_puts_the_trade_url_on_the_clipboard() {
    let mut a = offline("cl1", "en");
    a.open_text(RARE).unwrap();
    let link = bridge::get_view(&a)["trade_link"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!link.is_empty());
    let v = bridge::act(&mut a, json!({"action": "copy_link"})).unwrap();
    assert_eq!(a.copied_links(), vec![link.clone()]);
    assert!(
        v["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == "Link copied."),
        "{v}"
    );
    assert!(a.opened_urls().is_empty(), "nothing is opened");
    assert_eq!(a.requests_sent(), 0, "no request");
    let logged = a.log_lines(None, "");
    assert!(logged.iter().any(|l| l.contains("link copied")));
    assert!(
        !logged.iter().any(|l| l.contains(&link)),
        "the log has no URL"
    );
    // during a capture: refused with a message
    a.set_capture_busy(true);
    let v = bridge::act(&mut a, json!({"action": "copy_link"})).unwrap();
    a.set_capture_busy(false);
    assert_eq!(a.copied_links().len(), 1);
    assert_eq!(v["message"], table("en")["msg.copy_busy"]);
}

#[test]
fn cl3_no_link_without_a_league() {
    let mut a = app_in(
        "cl3",
        "en",
        "intl",
        None,
        &["intl"],
        no_net(),
        None,
        FakePlatform::default(),
    );
    a.open_text(RARE).unwrap();
    let v = bridge::get_view(&a);
    assert_eq!(v["trade_link"], "", "the control is absent, like Trade");
    assert!(bridge::act(&mut a, json!({"action": "copy_link"})).is_err());
    assert!(a.copied_links().is_empty());
}

// ---------------------------------------------------------------- X1

#[test]
fn x1_no_tray_string_mentions_a_command_line_flag() {
    for lang in LANGS {
        for (k, v) in table(lang) {
            assert!(!v.contains("--"), "{lang} {k}: {v}");
        }
    }
    assert!(table("en")["note.no_property"].contains("{name}"));
}

// ---------------------------------------------------------------- X2

fn real_config_dir() -> Option<PathBuf> {
    let vars: HashMap<String, String> = std::env::vars().collect();
    appraiser_shell::settings::config_dir(&vars)
}

fn stamp(p: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

#[test]
fn x2_self_test_runs_write_to_a_temporary_folder_only() {
    // every test that runs `--self-test` points the settings folder at a temporary one
    for f in std::fs::read_dir(crate_dir().join("tests")).unwrap() {
        let p = f.unwrap().path();
        if p.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let src = std::fs::read_to_string(&p).unwrap();
        for (i, _) in src.match_indices(".arg(\"--self-test\")") {
            let near = &src[i.saturating_sub(300)..(i + 300).min(src.len())];
            for var in ["\"HOME\"", "\"APPDATA\"", "\"XDG_CONFIG_HOME\""] {
                assert!(
                    near.contains(var),
                    "{}: --self-test without {var}",
                    p.display()
                );
            }
        }
    }
    // and a run leaves the real settings folder untouched
    let real = real_config_dir().map(|d| d.join("self-test.txt"));
    let before = real.as_deref().and_then(stamp);
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join("x2-home");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_appraiser-tray"))
        .arg("--self-test")
        .env("HOME", &home)
        .env("APPDATA", &home)
        .env("XDG_CONFIG_HOME", &home)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(
        real.as_deref().and_then(stamp),
        before,
        "real settings folder touched"
    );
    let vars: HashMap<String, String> = [
        ("HOME", &home),
        ("APPDATA", &home),
        ("XDG_CONFIG_HOME", &home),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned()))
    .collect();
    let tmpdir = appraiser_shell::settings::config_dir(&vars).unwrap();
    assert!(tmpdir.join("self-test.txt").exists());
}

// ---------------------------------------------------------------- review fixes (round 1)

/// A table text with its placeholders filled; a value `@key` is that key's text (as `Msg::k`).
fn r(t: &BTreeMap<String, String>, key: &str, params: &[(&str, String)]) -> String {
    let mut s = t.get(key).unwrap_or_else(|| panic!("no key {key}")).clone();
    for (k, v) in params {
        let v = match v.strip_prefix('@') {
            Some(k2) => t[k2].clone(),
            None => v.clone(),
        };
        s = s.replace(&format!("{{{k}}}"), &v);
    }
    s
}

fn fmtn(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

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

/// V2 on the rendered view (`get_view`): every leaf of every request the panel can send is stated
/// by the Search options block, a row or a total, in the active language. Returns the first leaf
/// that is not.
fn view_unstated(a: &appraiser_app::AppState, lang: &str) -> Option<String> {
    let t = table(lang);
    let v = bridge::get_view(a);
    let m = a.panel().expect("a panel");
    let s = &v["search"];
    let lines: Vec<String> = s["lines"]
        .as_array()
        .map(|l| l.iter().map(|x| x.as_str().unwrap().to_string()).collect())
        .unwrap_or_default();
    let has = |x: &str| lines.iter().any(|l| l == x);
    let body: Value = serde_json::from_str(&m.request_preview).unwrap();
    let mut all = Vec::new();
    leaves(&body, "", &mut all);
    for (path, val) in &all {
        let st = val.as_str().map(str::to_string).unwrap_or_default();
        let num = val.as_f64().map(fmtn).unwrap_or_default();
        let p: Vec<&str> = path.split('.').collect();
        let ok = match p.as_slice() {
            ["sort", "price"] => true,
            ["query", "status", "option"] => {
                if s["status"].is_object() {
                    s["status"]["value"] == st.as_str()
                } else {
                    has(&r(
                        &t,
                        "search.status_line",
                        &[("status", format!("@{}", bridge::status_key(&st)))],
                    ))
                }
            }
            ["query", "filters", "type_filters", "filters", "rarity", "option"] => {
                let key = format!("@{}", bridge::search_rarity_key(&st));
                if s["rarity"].is_object() {
                    let value = s["rarity"]["value"].as_str().unwrap();
                    let sel = s["rarity"]["options"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|o| o["value"] == value)
                        .unwrap();
                    if value == "as-copied" {
                        sel["label"] == r(&t, "opt.rarity.as_copied", &[("rarity", key)]).as_str()
                    } else {
                        value == st
                    }
                } else {
                    has(&r(&t, "search.rarity_line", &[("rarity", key)]))
                }
            }
            ["query", "filters", "type_filters", "filters", "category", "option"] => {
                let shown = m.class_text.clone().unwrap_or(st.clone());
                has(&r(&t, "search.category", &[("category", shown)]))
            }
            ["query", "name"] => has(&r(&t, "search.name", &[("name", st.clone())])),
            ["query", "type"] => has(&r(&t, "search.base_type", &[("base", st.clone())])),
            ["query", "filters", "type_filters", "filters", "ilvl", "min"] => {
                s["ilvl"]["on"] == true
                    && s["ilvl"]["text"] == r(&t, "search.ilvl", &[("level", num.clone())]).as_str()
            }
            ["query", "filters", "misc_filters", "filters", "gem_level", "min"] => {
                has(&r(&t, "search.gem_level", &[("level", num.clone())]))
            }
            ["query", "filters", "misc_filters", "filters", "corrupted", "option"] => {
                has(&t[if st == "true" {
                    "search.corrupted_yes"
                } else {
                    "search.corrupted_no"
                }])
            }
            // round 5: the tier row states the tier (min in its field, max its value)
            ["query", "filters", "map_filters", "filters", "map_tier", k @ ("min" | "max")]
                if s["filters"]["map_tier"].is_object() =>
            {
                let r = &s["filters"]["map_tier"];
                r["on"] == true
                    && if *k == "min" {
                        r["min"].as_f64() == val.as_f64()
                    } else {
                        r["value"].as_str() == Some(num.as_str())
                    }
            }
            ["query", "filters", "map_filters", "filters", "map_tier", "min" | "max"] => {
                let mt = &body["query"]["filters"]["map_filters"]["filters"]["map_tier"];
                let (a1, b1) = (mt["min"].as_f64(), mt["max"].as_f64());
                let range = match (a1, b1) {
                    (Some(x), Some(y)) if x == y => fmtn(x),
                    (x, y) => format!(
                        "{}–{}",
                        x.map(fmtn).unwrap_or_default(),
                        y.map(fmtn).unwrap_or_default()
                    ),
                };
                has(&r(&t, "search.map_tier", &[("range", range)]))
            }
            // round 5 WP2: a ticked waystone property row, by its filter name and minimum
            ["query", "filters", "map_filters", "filters", id, "min"] if *id != "map_tier" => s
                ["filters"]["map_props"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|r| r["name"] == *id && r["on"] == true && r["min"].as_f64() == val.as_f64()),
            ["query", "filters", "trade_filters", "filters", "price", "option"] => {
                s["price_currency"]["value"] == st.as_str()
            }
            ["query", "stats", g, rest @ ..] => {
                let gi: usize = g.parse().unwrap();
                let group = &body["query"]["stats"][gi];
                let count = group["type"] == "count";
                let ids: Vec<String> = group["filters"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| f["id"].as_str().unwrap().to_string())
                    .collect();
                let count_line = |extra: &str| {
                    lines
                        .iter()
                        .any(|l| ids.iter().all(|i| l.contains(i.as_str())) && l.contains(extra))
                };
                match rest {
                    ["type"] => !count || count_line(""),
                    ["value", "min"] => count && count_line(""),
                    ["filters", fi, leaf @ ..] => {
                        let fi: usize = fi.parse().unwrap();
                        let id = ids[fi].as_str();
                        if count {
                            match leaf {
                                ["id"] => count_line(""),
                                ["value", "min" | "max"] => count_line(&num),
                                _ => false,
                            }
                        } else {
                            let row = v["rows"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .find(|x| x["checked"] == true && x["stat_id"] == id);
                            let pseudo = v["pseudo"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .find(|x| x["id"] == id);
                            // round 5 UD2/WT4: an unrevealed or uses row of the item filters
                            let fname = if id.contains("unrevealed_prefix") {
                                "unrevealed_prefix"
                            } else if id.contains("unrevealed_suffix") {
                                "unrevealed_suffix"
                            } else if id.contains("uses_remaining") {
                                "uses_remaining"
                            } else {
                                ""
                            };
                            let frow = s["filters"]["unrevealed"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .chain(std::iter::once(&s["filters"]["uses"]))
                                .find(|r| {
                                    !fname.is_empty() && r["name"] == fname && r["on"] == true
                                })
                                .cloned();
                            if let Some(fr) = frow {
                                match leaf {
                                    ["id"] => continue,
                                    ["value", "min"] if fr["min"].as_f64() == val.as_f64() => {
                                        continue
                                    }
                                    _ => return Some(format!("{path} = {val}")),
                                }
                            }
                            match (row, pseudo, leaf) {
                                (Some(_), _, ["id"]) | (_, Some(_), ["id"]) => true,
                                (Some(x), _, ["value", k @ ("min" | "max")]) => {
                                    x[*k].as_f64() == val.as_f64()
                                }
                                (None, Some(x), ["value", "min" | "max"]) => {
                                    x["text"].as_str().unwrap().contains(&num)
                                }
                                _ => false,
                            }
                        }
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        if !ok {
            return Some(format!("{path} = {val}"));
        }
    }
    // the exchange request of an exchange check (LT4, fix 1)
    if let Some(ex) = a.exchange_request() {
        let q = &ex["query"];
        let line = r(
            &t,
            "search.exchange",
            &[
                ("want", q["want"][0].as_str().unwrap().to_string()),
                ("have", q["have"][0].as_str().unwrap().to_string()),
                (
                    "status",
                    format!(
                        "@{}",
                        bridge::status_key(q["status"]["option"].as_str().unwrap())
                    ),
                ),
            ],
        );
        let mut all = Vec::new();
        leaves(&ex, "", &mut all);
        for (path, val) in all {
            let ok = match path.as_str() {
                // the order of the offers and the API version, not constraints
                "sort.have" | "engine" => true,
                "query.status.option" | "query.have.0" | "query.want.0" => has(&line),
                _ => false,
            };
            if !ok {
                return Some(format!("exchange {path} = {val}"));
            }
        }
    }
    None
}

fn walk_actions(a: &mut appraiser_app::AppState, lang: &str, label: &str) {
    if let Some(leaf) = view_unstated(a, lang) {
        panic!("{label} ({lang}) defaults: {leaf}");
    }
    let tries = [
        json!({"action": "select_all"}),
        json!({"action": "set_status", "status": "online"}),
        json!({"action": "set_price_currency", "currency": "divine"}),
        json!({"action": "set_rarity", "rarity": "nonunique"}),
        json!({"action": "set_rarity", "rarity": "normal"}),
        json!({"action": "set_ilvl_filter", "on": false}),
        json!({"action": "clear_all"}),
    ];
    for act in tries {
        if bridge::act(a, act.clone()).is_ok() {
            if let Some(leaf) = view_unstated(a, lang) {
                panic!("{label} ({lang}) after {act}: {leaf}");
            }
        }
    }
}

const EN_FIXTURES: [&str; 15] = [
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
    "advanced_rare",
    "advanced_unique",
    "crlf_and_note",
];

const ZH_FIXTURES: [&str; 8] = [
    "rare_ring",
    "rare_body_armour",
    "rare_weapon",
    "magic_wand",
    "unique_amulet",
    "unique_unidentified",
    "currency_stack",
    "advanced_rare",
];

fn tw_app(name: &str, lang: &str) -> appraiser_app::AppState {
    app_in(
        name,
        lang,
        "tw",
        Some(TW_L),
        &["tw"],
        no_net(),
        None,
        FakePlatform::default(),
    )
}

#[test]
fn v2_every_request_leaf_is_stated_in_the_rendered_view() {
    let mut walked = 0;
    for lang in LANGS {
        let mut a = offline(&format!("vw-{lang}"), lang);
        for f in EN_FIXTURES {
            if a.open_text(&item_text(f)).is_err()
                || a.panel().is_none_or(|m| m.request_preview.is_empty())
            {
                continue;
            }
            walk_actions(&mut a, lang, f);
            walked += 1;
        }
        let mut tw = tw_app(&format!("vwtw-{lang}"), lang);
        for f in ZH_FIXTURES {
            if tw.open_text(&zh_text(f)).is_err()
                || tw.panel().is_none_or(|m| m.request_preview.is_empty())
            {
                continue;
            }
            walk_actions(&mut tw, lang, &format!("zh/{f}"));
            walked += 1;
        }
    }
    assert!(walked >= 40, "{walked}");
}

#[test]
fn lt4_a_tw_currency_check_states_both_requests() {
    for lang in LANGS {
        let t = table(lang);
        let mut a = tw_app(&format!("ex-{lang}"), lang);
        a.open_text(&zh_text("currency_stack")).unwrap();
        let ex = a
            .exchange_request()
            .expect("an exchange request was planned");
        let v = bridge::get_view(&a);
        let s = &v["search"];
        assert!(
            s["status"].is_null() && s["price_currency"].is_null(),
            "{s}"
        );
        let lines: Vec<&str> = s["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap())
            .collect();
        // the item search Search would send: its listing type as a plain line
        assert!(
            lines.contains(
                &r(
                    &t,
                    "search.status_line",
                    &[("status", "@opt.status.securable".into())]
                )
                .as_str()
            ),
            "{lines:?}"
        );
        // the exchange request: have, want and its own listing type
        assert_eq!(ex["query"]["status"]["option"], "any");
        assert!(
            lines
                .iter()
                .any(|l| l.contains(ex["query"]["want"][0].as_str().unwrap())
                    && l.contains(ex["query"]["have"][0].as_str().unwrap())),
            "{lines:?}"
        );
        assert_eq!(view_unstated(&a, lang), None);
    }
}

#[test]
fn rr3_the_as_copied_label_names_the_copied_rarity_after_a_choice() {
    let mut a = offline("ascopied", "en");
    a.open_text(&item_text("magic_wand")).unwrap();
    bridge::act(&mut a, json!({"action": "set_rarity", "rarity": "rare"})).unwrap();
    let v = bridge::get_view(&a);
    let o = v["search"]["rarity"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["value"] == "as-copied")
        .unwrap()
        .clone();
    assert_eq!(o["label"], "As copied: Magic");
    assert_eq!(v["search"]["rarity"]["value"], "rare");
}

#[test]
fn cl1_copied_note_is_cleared_by_a_change_and_shown_again_by_each_copy() {
    let mut a = offline("clnote", "en");
    a.open_text(RARE).unwrap();
    let has_note = |v: &Value| {
        v["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == "Link copied.")
    };
    let v = bridge::act(&mut a, json!({"action": "copy_link"})).unwrap();
    assert!(has_note(&v));
    let v = bridge::act(&mut a, json!({"action": "set_status", "status": "online"})).unwrap();
    assert!(!has_note(&v), "cleared by the selection change");
    let v = bridge::act(&mut a, json!({"action": "copy_link"})).unwrap();
    assert!(has_note(&v), "shown again");
    for _ in 0..40 {
        bridge::act(&mut a, json!({"action": "copy_link"})).unwrap();
    }
    assert!(
        a.copied_links().len() <= 16,
        "bounded: {}",
        a.copied_links().len()
    );
}

/// Round 5 WP5, UD2, WT4: every new row ticked and unticked, in both languages, and each time
/// every request leaf is stated by a row; an unbound property line never makes a leaf.
#[test]
fn r5_wp5_ud2_wt4_rows_and_request_leaves_appear_together() {
    for lang in LANGS {
        let mut a = offline(&format!("r5w-{lang}"), lang);
        a.open_text(&item_text("waystone_rare")).unwrap();
        assert_eq!(view_unstated(&a, lang), None, "waystone defaults ({lang})");
        let mf = |a: &appraiser_app::AppState| -> Vec<String> {
            let b: Value = serde_json::from_str(&a.panel().unwrap().request_preview).unwrap();
            b["query"]["filters"]["map_filters"]["filters"]
                .as_object()
                .map(|o| o.keys().cloned().collect())
                .unwrap_or_default()
        };
        assert_eq!(
            mf(&a),
            vec!["map_tier".to_string()],
            "only the tier at first"
        );
        for name in appraiser_core::endgame::MAP_FILTERS {
            bridge::act(
                &mut a,
                json!({"action": "set_filter", "name": name, "on": true}),
            )
            .unwrap();
            assert_eq!(view_unstated(&a, lang), None, "{name} ticked ({lang})");
        }
        let mut got = mf(&a);
        got.sort();
        let mut want: Vec<String> = appraiser_core::endgame::MAP_FILTERS
            .iter()
            .map(|s| s.to_string())
            .collect();
        want.push("map_tier".into());
        want.sort();
        assert_eq!(got, want);
        // the unbound line is shown and never sent
        let preview = a.panel().unwrap().request_preview.clone();
        assert!(
            !preview.contains("Quantity") && !preview.contains("item_quantity"),
            "{preview}"
        );
        let v = bridge::get_view(&a);
        assert_eq!(
            v["search"]["filters"]["unbound"]["lines"],
            json!(["Item Quantity: +32% (augmented)"])
        );
        bridge::act(
            &mut a,
            json!({"action": "set_filter", "name": "map_tier", "on": false}),
        )
        .unwrap();
        assert_eq!(view_unstated(&a, lang), None);
        assert!(!mf(&a).contains(&"map_tier".to_string()));
        // a name outside the closed set, or one the item has no row for, is refused
        assert!(bridge::act(
            &mut a,
            json!({"action": "set_filter", "name": "item_quantity", "on": true})
        )
        .is_err());
        assert!(bridge::act(
            &mut a,
            json!({"action": "set_filter", "name": "uses_remaining", "on": true})
        )
        .is_err());

        a.open_text(&item_text("tablet_rare")).unwrap();
        assert_eq!(view_unstated(&a, lang), None, "tablet defaults ({lang})");
        bridge::act(
            &mut a,
            json!({"action": "set_filter_bound", "name": "uses_remaining", "min": 3}),
        )
        .unwrap();
        assert!(a
            .panel()
            .unwrap()
            .request_preview
            .contains(r#""pseudo.pseudo_number_of_uses_remaining","value":{"min":3}"#));
        assert_eq!(view_unstated(&a, lang), None);
        bridge::act(
            &mut a,
            json!({"action": "set_filter", "name": "uses_remaining", "on": false}),
        )
        .unwrap();
        assert!(!a
            .panel()
            .unwrap()
            .request_preview
            .contains("uses_remaining"));
        assert_eq!(view_unstated(&a, lang), None);

        a.open_text(&item_text("rare_unrevealed")).unwrap();
        assert!(
            !a.panel().unwrap().request_preview.contains("unrevealed"),
            "off by default"
        );
        for k in ["unrevealed_prefix", "unrevealed_suffix"] {
            bridge::act(
                &mut a,
                json!({"action": "set_filter", "name": k, "on": true}),
            )
            .unwrap();
            assert!(a.panel().unwrap().request_preview.contains(k), "{k}");
            assert_eq!(view_unstated(&a, lang), None, "{k} ({lang})");
        }
        for k in ["unrevealed_prefix", "unrevealed_suffix"] {
            bridge::act(
                &mut a,
                json!({"action": "set_filter", "name": k, "on": false}),
            )
            .unwrap();
            assert!(!a.panel().unwrap().request_preview.contains(k), "{k}");
        }
    }
}

/// Round 5 C1: the accepted row names are a closed set.
#[test]
fn r5_c1_the_filter_names_are_a_closed_set() {
    let mut names = appraiser_shell::model::filter_names();
    names.sort();
    let mut want = vec![
        "dps",
        "pdps",
        "edps",
        "aps",
        "crit",
        "ar",
        "ev",
        "es",
        "block",
        "spirit",
        "ilvl",
        "quality",
        "sockets",
        "map_tier",
        "map_packsize",
        "map_magic_monsters",
        "map_iir",
        "map_rare_monsters",
        "map_revives",
        "map_bonus",
        "map_gold",
        "map_experience",
        "uses_remaining",
        "unrevealed_prefix",
        "unrevealed_suffix",
    ];
    want.sort();
    assert_eq!(names, want);
    let mut a = offline("r5-c1", "en");
    a.open_text(&item_text("waystone_rare")).unwrap();
    for bad in ["map_tier ", "MAP_BONUS", "map_ultimatum", "free text"] {
        assert!(
            bridge::act(
                &mut a,
                json!({"action": "set_filter", "name": bad, "on": true})
            )
            .is_err(),
            "{bad}"
        );
    }
    assert_eq!(bridge::COMMANDS.len(), 11);
}
