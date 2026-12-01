//! Loop round 2 (section (m)) in the app: C1, LG1–LG3, UL2 (parse again after an update), UL4,
//! UL5, SC2–SC3, and a sanity pass over the T2 flows (their rendering is checked in Node).

#[path = "f1/mod.rs"]
mod f1_views;
#[path = "r2/mod.rs"]
mod r2_views;

use appraiser_app::bridge;
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_shell::fake::FakePlatform;
use f1_views::*;
use r2_views::*;
use serde_json::{json, Value};
use std::path::Path;

fn http(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/http")
            .join(name),
    )
    .unwrap()
}

fn trade_app(name: &str, league: Option<&str>, m: &MockServer) -> appraiser_app::AppState {
    app_in(
        name,
        "en",
        "intl",
        league,
        &["intl"],
        real_transport(),
        Some(m.url()),
        FakePlatform::default(),
    )
}

#[test]
fn c1_set_base_is_a_closed_set_and_the_command_list_stays_eleven() {
    assert_eq!(bridge::COMMANDS.len(), 11);
    let mut a = app_in(
        "r2c1",
        "en",
        "intl",
        Some(L),
        &["intl"],
        no_net(),
        None,
        FakePlatform::default(),
    );
    a.open_text(UNKNOWN_RARE).unwrap();
    assert!(bridge::parse_action(&a, json!({"action": "set_base", "on": true})).is_ok());
    for bad in [
        json!({"action": "set_base", "on": "yes"}),
        json!({"action": "set_base"}),
        json!({"action": "set_base", "on": true, "type": "Novel Base"}),
    ] {
        assert!(bridge::parse_action(&a, bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(a.requests_sent(), 0);
}

#[test]
fn lg1_lg3_a_failed_league_fetch_blocks_nothing_and_empties_nothing() {
    for (label, resp) in [
        ("500", MockResponse::json(500, "{}")),
        ("site changed", MockResponse::json(200, r#"{"leagues":[]}"#)),
        (
            "challenge",
            MockResponse::html(403, "<html>Just a moment...</html>")
                .with_header("cf-mitigated", "challenge"),
        ),
    ] {
        let ok = MockResponse::json(200, &http("leagues.json"));
        let m = MockServer::start(move |_, n| if n == 0 { ok.clone() } else { resp.clone() });
        let mut a = trade_app(&format!("r2lg1-{}", label.replace(' ', "")), Some(L), &m);
        a.refresh_leagues();
        settle(&mut a);
        let stored = a.stored_leagues("intl");
        assert!(!stored.is_empty(), "{label}: first fetch stored");
        a.refresh_leagues();
        settle(&mut a);
        assert_eq!(a.stored_leagues("intl"), stored, "{label}: LG3 kept");
        let s = bridge::get_settings(&a);
        assert!(s["leagues_error"].is_string(), "{label}: {s}");
        // every non-network function still works
        a.open_text(RARE).unwrap();
        assert!(a.panel().is_some_and(|p| !p.rows.is_empty()));
        assert!(bridge::act(&mut a, json!({"action": "copy_link"})).is_ok());
    }
}

#[test]
fn lg2_a_typed_league_is_validated_and_reaches_the_site_percent_encoded() {
    let m = MockServer::start(|r, _| {
        if r.method == "POST" {
            MockResponse::json(200, r#"{"id":"Q","result":[],"total":0}"#)
        } else {
            MockResponse::json(500, "{}")
        }
    });
    let mut a = trade_app("r2lg2", None, &m);
    let set = |a: &mut appraiser_app::AppState, l: &str| {
        bridge::set_settings(a, json!({"leagues": {"intl": l}}))
    };
    assert!(set(&mut a, &"x".repeat(65)).is_err(), "too long");
    assert!(
        set(&mut a, "..").is_err(),
        "a dot segment would change the request path"
    );
    assert!(set(&mut a, "a\u{202E}b").is_err(), "a bidi override");
    assert!(set(&mut a, "bad\u{7}league").is_err(), "control character");
    assert!(set(&mut a, "\u{1b}[31m").is_err(), "an escape sequence");
    set(&mut a, "  Dawn of the Hunt 標準  ").unwrap();
    assert_eq!(
        bridge::get_settings(&a)["values"]["leagues"]["intl"],
        "Dawn of the Hunt 標準",
        "trimmed"
    );
    a.open_text(RARE).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    let post = m
        .requests()
        .into_iter()
        .find(|r| r.method == "POST")
        .expect("a search");
    assert_eq!(
        post.path,
        "/api/trade2/search/poe2/Dawn%20of%20the%20Hunt%20%E6%A8%99%E6%BA%96"
    );
}

#[test]
fn lg2_once_a_list_is_stored_the_chooser_rules_return() {
    let m = MockServer::start(|_, _| MockResponse::json(200, &http("leagues.json")));
    let mut a = trade_app("r2lg2b", None, &m);
    a.refresh_leagues();
    settle(&mut a);
    assert_eq!(bridge::get_settings(&a)["league_typed"], false);
    assert!(bridge::set_settings(&mut a, json!({"leagues": {"intl": "Hand Typed"}})).is_err());
}

fn stats_body(extra: &[(&str, &str)]) -> String {
    let mut entries: Vec<Value> = appraiser_data::testpack::stats()
        .iter()
        .map(|s| json!({"id": s.id, "text": s.text, "type": s.kind}))
        .collect();
    for (id, text) in extra {
        entries.push(json!({"id": id, "text": text, "type": "explicit"}));
    }
    json!({"result": [{"id": "all", "label": "All", "entries": entries}]}).to_string()
}

#[test]
fn ul2_ul4_update_the_lists_on_intl_then_the_item_is_parsed_again() {
    let stats = stats_body(&[
        ("explicit.stat_900001", "Grants a brand new effect"),
        ("explicit.stat_900002", "Another unknown power of #"),
        ("explicit.stat_900003", "Yet another #% novelty"),
    ]);
    let m = MockServer::start(move |r, _| {
        if r.path.ends_with("/data/stats") {
            MockResponse::json(200, &stats)
        } else if r.path.ends_with("/data/items") {
            MockResponse::json(200, &http("data_items.json"))
        } else {
            MockResponse::json(200, &http("data_static.json"))
        }
    });
    let mut a = trade_app("r2ul2", Some(L), &m);
    a.open_text(MOSTLY_UNKNOWN).unwrap();
    assert!(a.panel().unwrap().patch_day.is_some());
    assert_eq!(m.requests().len(), 0, "nothing until pressed");
    bridge::act(&mut a, json!({"action": "refresh_data", "realm": "intl"})).unwrap();
    settle(&mut a);
    assert_eq!(m.requests().len(), 3, "three requests, only when pressed");
    let p = a.panel().unwrap();
    assert!(p.patch_day.is_none(), "parsed again: {:?}", p.lines);
    assert!(p.unmatched.is_empty(), "{:?}", p.unmatched);
}

#[test]
fn ul5_a_broken_download_is_rejected_and_said_so() {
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
    let mut a = trade_app("r2ul5", Some(L), &m);
    a.open_text(RARE).unwrap();
    bridge::act(&mut a, json!({"action": "refresh_data", "realm": "intl"})).unwrap();
    settle(&mut a);
    let v = bridge::get_view(&a);
    let t = table("en");
    assert_eq!(
        v["message"],
        r(&t, "msg.list_rejected", &[("list", "@list.stats".into())]),
        "{v}"
    );
    assert!(a.log_lines(None, "").iter().any(|l| l.contains("rejected")));
}

#[test]
fn sc2_sc3_the_report_and_the_log_carry_the_skeleton_once() {
    let m =
        MockServer::start(|_, _| MockResponse::json(200, r#"{"surprise":{"deep":"value-123"}}"#));
    let mut a = trade_app("r2sc3", Some(L), &m);
    a.open_text(RARE).unwrap();
    for st in ["online", "any"] {
        bridge::act(&mut a, json!({"action": "set_status", "status": st})).unwrap();
        bridge::act(&mut a, json!({"action": "search"})).unwrap();
        settle(&mut a);
    }
    let lines: Vec<String> = a
        .log_lines(None, "")
        .into_iter()
        .filter(|l| l.contains("{surprise: {deep}}"))
        .collect();
    assert_eq!(lines.len(), 1, "once per distinct skeleton: {lines:?}");
    assert!(!lines[0].contains("value-123"));
    bridge::act(&mut a, json!({"action": "report"})).unwrap();
    let url = a.opened_urls().pop().expect("report opened");
    assert!(url.contains("surprise"), "{url}");
    assert!(!url.contains("value-123"));
}

#[test]
fn t2_flows_build_and_name_their_texts() {
    // the Node test renders these; here, every expected text is at least in the view data
    for lang in LANGS {
        for s in shown(lang).into_iter().filter(|s| s.kind == "panel") {
            // labels the page looks up itself (S(...)) are checked in Node only
            let own = table(lang);
            let blob = s.view.to_string();
            for t in s.texts.iter().filter(|t| **t != own["btn.update_lists"]) {
                let needle = serde_json::to_string(t).unwrap();
                let needle = &needle[1..needle.len() - 1];
                assert!(blob.contains(needle), "{} ({lang}): {t}\n{blob}", s.name);
            }
        }
    }
}

#[test]
fn sc5_the_newer_version_line_counts_per_kind_of_response() {
    // two unreadable searches, then an unreadable fetch: no kind has three in a row
    let m = MockServer::start(|r, _| {
        if r.method == "POST" {
            if r.body.contains("\"online\"") || r.body.contains("\"any\"") {
                MockResponse::json(200, r#"{"surprise":1}"#)
            } else {
                MockResponse::json(200, r#"{"id":"Q","result":["a"],"total":1}"#)
            }
        } else {
            MockResponse::json(200, r#"{"results":[]}"#)
        }
    });
    let mut a = trade_app("r2sc5k", Some(L), &m);
    a.open_text(RARE).unwrap();
    for st in ["online", "any"] {
        bridge::act(&mut a, json!({"action": "set_status", "status": st})).unwrap();
        bridge::act(&mut a, json!({"action": "search"})).unwrap();
        settle(&mut a);
    }
    assert!(!a.panel().unwrap().newer_version);
    // the next searches read fine but their fetches do not: fetch's own run starts at one
    for st in ["available", "securable"] {
        bridge::act(&mut a, json!({"action": "set_status", "status": st})).unwrap();
        bridge::act(&mut a, json!({"action": "search"})).unwrap();
        settle(&mut a);
    }
    assert!(
        !a.panel().unwrap().newer_version,
        "two fetches and two searches are not three of one kind"
    );
}

#[test]
fn ul3_the_data_line_is_read_once_not_on_every_view() {
    let mut a = app_in(
        "r2ul3c",
        "en",
        "intl",
        Some(L),
        &["intl"],
        no_net(),
        None,
        FakePlatform::default(),
    );
    let first = a.data_line();
    assert!(first.contains("pack x (00000000)"), "{first}");
    // the facts are kept: rewriting the cache's list does not change the line until a refresh
    let cache = Path::new(env!("CARGO_TARGET_TMPDIR")).join("f1-r2ul3c-en-cache");
    appraiser_data::refresh::save(&cache, "intl", "stats", r#"{"result":[]}"#, 0).unwrap();
    assert_eq!(a.data_line(), first);
    let _ = &mut a;
}

#[test]
fn t4_zh_terms_are_the_tw_sites_own_words() {
    // Each term the tables take from the TW trade site, with the TW data file and the entry it
    // was checked against. CI checks the tables against these recorded terms. The full check
    // also reads each entry from the site's own lists: set APPRAISER_TW_DATA to a folder holding
    // the TW `data/` responses that `appraiser data refresh --realm tw` downloads, saved as
    // pathofexile.tw_filters.json and pathofexile.tw_static.json.
    let zh = table("zh-TW");
    type Check = (
        &'static str,
        &'static str,
        &'static [&'static str],
        &'static [&'static str],
    );
    let f = "pathofexile.tw_filters.json";
    let st = "pathofexile.tw_static.json";
    let checks: Vec<Check> = vec![
        (
            "即刻購買",
            f,
            &[
                "result", "0", "filters", "0", "option", "options", "1", "text",
            ],
            &["opt.status.securable"],
        ),
        (
            "即刻購買以及面對面交易",
            f,
            &[
                "result", "0", "filters", "0", "option", "options", "0", "text",
            ],
            &["opt.status.available"],
        ),
        (
            "面對面交易(聯盟在線)",
            f,
            &[
                "result", "0", "filters", "0", "option", "options", "2", "text",
            ],
            &["opt.status.onlineleague"],
        ),
        (
            "面對面交易(在線)",
            f,
            &[
                "result", "0", "filters", "0", "option", "options", "3", "text",
            ],
            &["opt.status.online"],
        ),
        (
            "任何",
            f,
            &[
                "result", "0", "filters", "0", "option", "options", "4", "text",
            ],
            &["opt.status.any"],
        ),
        (
            "一般",
            f,
            &[
                "result", "1", "filters", "1", "option", "options", "1", "text",
            ],
            &["opt.rarity.normal"],
        ),
        (
            "魔法",
            f,
            &[
                "result", "1", "filters", "1", "option", "options", "2", "text",
            ],
            &["opt.rarity.magic"],
        ),
        (
            "稀有",
            f,
            &[
                "result", "1", "filters", "1", "option", "options", "3", "text",
            ],
            &["opt.rarity.rare"],
        ),
        (
            "傳奇",
            f,
            &[
                "result", "1", "filters", "1", "option", "options", "4", "text",
            ],
            &["opt.rarity.unique"],
        ),
        (
            "非傳奇道具",
            f,
            &[
                "result", "1", "filters", "1", "option", "options", "6", "text",
            ],
            &["opt.rarity.nonunique"],
        ),
        (
            "物品等級",
            f,
            &["result", "1", "filters", "2", "text"],
            &["search.ilvl"],
        ),
        (
            "換界石階級",
            f,
            &["result", "4", "filters", "0", "text"],
            &["search.map_tier"],
        ),
        (
            "寶石等級",
            f,
            &["result", "5", "filters", "0", "text"],
            &["search.gem_level"],
        ),
        (
            "已汙染",
            f,
            &["result", "5", "filters", "6", "text"],
            &["search.corrupted_yes"],
        ),
        (
            "直購價",
            f,
            &["result", "6", "filters", "5", "text"],
            &["search.price_currency", "set.price_currency"],
        ),
        (
            "崇高石或神聖石",
            f,
            &[
                "result", "6", "filters", "5", "option", "options", "1", "text",
            ],
            &["opt.price_currency.exalted_divine"],
        ),
        (
            "崇高石",
            st,
            &["result", "0", "entries", "16", "text"],
            &["opt.price_currency.exalted", "unit.exalted"],
        ),
        (
            "神聖石",
            st,
            &["result", "0", "entries", "19", "text"],
            &["opt.price_currency.divine", "unit.divine"],
        ),
        (
            "混沌石",
            st,
            &["result", "0", "entries", "9", "text"],
            &["opt.price_currency.chaos", "unit.chaos"],
        ),
        ("通貨", st, &["result", "0", "label"], &["list.static"]),
    ];
    for (term, _, _, keys) in &checks {
        for k in *keys {
            assert!(
                zh[*k].contains(term),
                "{k}: {} lacks the site's {term}",
                zh[*k]
            );
        }
    }
    let Some(dir) = std::env::var_os("APPRAISER_TW_DATA") else {
        println!("T4: APPRAISER_TW_DATA not set; table terms checked, cached entries not read");
        return;
    };
    for (term, file, path, _) in &checks {
        let text = std::fs::read_to_string(Path::new(&dir).join(file)).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        let mut cur = &v;
        for p in *path {
            cur = match p.parse::<usize>() {
                Ok(i) => &cur[i],
                Err(_) => &cur[*p],
            };
        }
        assert_eq!(cur.as_str(), Some(*term), "{file} {}", path.join("."));
        println!("T4: {term} = {file} {}", path.join("."));
    }
}
