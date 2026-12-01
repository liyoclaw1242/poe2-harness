//! Phase 4.3 (section (p)) in the tray, through production paths with the request read on the
//! mock: A2/A4/A6 (stackables by id), U3–U5/U8 (uniques by modifiers), C2, S3.

#[path = "f1/mod.rs"]
mod f1_views;

use appraiser_app::bridge;
use appraiser_net::mock::{MockResponse, MockServer};
use f1_views::*;
use serde_json::{json, Value};

fn http(name: &str) -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/http")
            .join(name),
    )
    .unwrap()
}

fn posts(m: &MockServer, part: &str) -> Vec<Value> {
    m.requests()
        .iter()
        .filter(|r| r.method == "POST" && r.path.contains(part))
        .map(|r| serde_json::from_str(&r.body).unwrap())
        .collect()
}

fn trade() -> MockServer {
    MockServer::start(|r, _| {
        if r.path.contains("/exchange/") {
            MockResponse::json(200, &http("exchange_array.json"))
        } else if r.method == "POST" {
            MockResponse::json(200, r#"{"id":"Q","result":[],"total":0}"#)
        } else {
            MockResponse::json(200, r#"{"result":[]}"#)
        }
    })
}

fn notes(a: &appraiser_app::AppState) -> String {
    bridge::get_view(a)["notes"].to_string()
}

#[test]
fn a6_a2_zh_currency_on_intl_goes_to_the_exchange_by_id() {
    let m = trade();
    let mut a = app_intl_both("p43-a6", "en", Some(m.url()), None);
    a.open_text(&zh_text("currency_stack")).unwrap();
    settle(&mut a);
    let ex = posts(&m, "/exchange/");
    assert_eq!(ex.len(), 1, "one bulk-exchange request");
    assert_eq!(
        ex[0]["query"]["want"],
        json!(["exalted"]),
        "want is the static id"
    );
    assert!(bridge::get_view(&a)["search"]["lines"]
        .to_string()
        .contains("Matched in the trade site's list"));
    // A2: the international list lacks the id: nothing is sent, and the note says why
    let m = trade();
    let name = "p43-a2";
    let mut a = app_intl_both(name, "en", Some(m.url()), None);
    let intl: Vec<Value> = appraiser_data::testpack::static_entries("intl")
        .into_iter()
        .filter(|e| e.id != "exalted")
        .map(|e| json!({"id": e.id, "text": e.text}))
        .collect();
    appraiser_data::refresh::save(
        &cache_of(name, "en"),
        "intl",
        "static",
        &json!({"result": [{"id": "Currency", "entries": intl}]}).to_string(),
        1,
    )
    .unwrap();
    a.open_text(&zh_text("currency_stack")).unwrap();
    settle(&mut a);
    assert!(posts(&m, "/exchange/").is_empty());
    assert!(
        notes(&a).contains("not tradable on this realm"),
        "{}",
        notes(&a)
    );
}

#[test]
fn a4_poe_ninja_by_id_then_by_english_name_then_none() {
    for (label, body, want) in [
        (
            "id",
            json!({"core": {"primary": "divine", "items": []}, "lines": [{"id": "exalted", "primaryValue": 0.0025}]}),
            "崇高石",
        ),
        (
            "english",
            json!({"core": {"primary": "divine", "items": [{"id": "exalted-orb", "name": "Exalted Orb"}]}, "lines": [{"id": "exalted-orb", "primaryValue": 0.0025}]}),
            "崇高石",
        ),
        (
            "none",
            json!({"core": {"primary": "divine", "items": []}, "lines": [{"id": "chaos", "primaryValue": 0.1}]}),
            "no poe.ninja",
        ),
    ] {
        let t = trade();
        let b = body.to_string();
        let n = MockServer::start(move |_, _| MockResponse::json(200, &b));
        let mut a = app_intl_both(
            &format!("p43-a4-{label}"),
            "en",
            Some(t.url()),
            Some(n.url()),
        );
        a.open_text(&zh_text("currency_stack")).unwrap();
        settle(&mut a);
        let prices = bridge::get_view(&a)["prices"].to_string();
        let ninja_line = bridge::get_view(&a)["prices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["kind"] == "ninja")
            .map(|p| p.to_string())
            .unwrap_or_default();
        match label {
            "none" => assert!(
                ninja_line.to_lowercase().contains("no") || ninja_line.contains(want),
                "{label}: {prices}"
            ),
            _ => {
                assert!(
                    ninja_line.contains(want),
                    "{label}: the copied name: {prices}"
                );
                assert!(ninja_line.contains("0.0025"), "{label}: {prices}");
            }
        }
    }
}

fn zh_amulet(lines: &str) -> String {
    let t = zh_text("unique_amulet");
    let head = &t[..t.find("增加 16%").unwrap()];
    format!("{head}{lines}\n")
}

#[test]
fn u8_u3_an_identified_zh_unique_is_searched_by_its_english_name() {
    let m = trade();
    let mut a = app_intl_both("p43-u8", "zh-TW", Some(m.url()), None);
    a.open_text(&zh_text("unique_amulet")).unwrap();
    settle(&mut a);
    let s = posts(&m, "/search/");
    assert_eq!(s.len(), 1, "a unique searches on open");
    assert_eq!(s[0]["query"]["name"], "Hollow Choir");
    assert_eq!(s[0]["query"]["type"], "Gold Amulet");
    let v = bridge::get_view(&a);
    assert!(
        v["header"].to_string().contains("空洞聖歌"),
        "the copied name stays: {}",
        v["header"]
    );
    assert!(v["search"]["zh_unique"]["text"]
        .to_string()
        .contains("Hollow Choir"));
}

#[test]
fn u4_an_offered_unique_waits_for_a_choice_then_searches_the_choice() {
    let m = trade();
    let mut a = app_intl_both("p43-u4", "en", Some(m.url()), None);
    a.open_text(&zh_amulet("+40 最大魔力")).unwrap();
    settle(&mut a);
    assert!(
        posts(&m, "/search/").is_empty(),
        "nothing until one is chosen"
    );
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    assert!(posts(&m, "/search/").is_empty(), "Search waits too");
    let choices = bridge::get_view(&a)["search"]["zh_unique"]["choices"].clone();
    let i = choices
        .as_array()
        .unwrap()
        .iter()
        .position(|c| c["text"].as_str().unwrap().contains("Hollow Choir"))
        .unwrap();
    assert!(bridge::parse_action(&a, json!({"action": "choose_unique", "index": 9})).is_err());
    assert!(bridge::parse_action(&a, json!({"action": "choose_unique", "index": "0"})).is_err());
    // the choice is searched as a unique is on open (PM2)
    bridge::act(&mut a, json!({"action": "choose_unique", "index": i})).unwrap();
    settle(&mut a);
    let s = posts(&m, "/search/");
    assert_eq!(s.len(), 1);
    assert_eq!(s[0]["query"]["name"], "Hollow Choir");
}

#[test]
fn nit_a_changed_unique_drops_the_old_listings_and_asks_poe_ninja_for_the_new_one() {
    let t = trade();
    let mut a = app_intl_both("p43-nit", "en", Some(t.url()), None);
    a.open_text(&zh_text("unique_amulet")).unwrap();
    settle(&mut a);
    let has_listings = |a: &appraiser_app::AppState| {
        bridge::get_view(a)["prices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["kind"] == "listings")
    };
    assert!(
        has_listings(&a),
        "the identified unique was searched on open"
    );
    // none of these, then back to the candidate
    for index in [1, 0] {
        bridge::act(&mut a, json!({"action": "choose_unique", "index": index})).unwrap();
        assert!(!has_listings(&a), "the old listings are gone at once");
        settle(&mut a);
    }
    // the candidate's search is the one made on open: answered from the search cache
    let s = posts(&t, "/search/");
    assert_eq!(s.len(), 2, "open, then by modifiers");
    assert!(s[1]["query"].get("name").is_none());
    assert!(has_listings(&a), "the candidate's listings are back");
    assert_eq!(
        bridge::get_view(&a)["search"]["zh_unique"]["state"],
        "chosen"
    );
    // an offered unique asks poe.ninja nothing on open; choosing one asks for its items
    let t = trade();
    let n = MockServer::start(|_, _| MockResponse::json(200, r#"{"lines":[]}"#));
    let mut a = app_intl_both("p43-nit2", "en", Some(t.url()), Some(n.url()));
    a.open_text(&zh_amulet("+40 最大魔力")).unwrap();
    settle(&mut a);
    let items = |n: &MockServer| {
        n.requests()
            .iter()
            .filter(|r| !r.path.contains("exchange"))
            .count()
    };
    assert_eq!(items(&n), 0, "nothing for an offered unique");
    bridge::act(&mut a, json!({"action": "choose_unique", "index": 0})).unwrap();
    settle(&mut a);
    assert_eq!(items(&n), 1, "poe.ninja is asked for the new choice");
}

#[test]
fn u5_a_unique_not_recognised_is_searched_by_its_modifiers() {
    let m = trade();
    let mut a = app_intl_both("p43-u5", "en", Some(m.url()), None);
    a.open_text(&zh_amulet("+18 點力量")).unwrap();
    settle(&mut a);
    let s = posts(&m, "/search/");
    assert_eq!(s.len(), 1);
    let q = &s[0]["query"];
    assert!(q.get("name").is_none() && q.get("type").is_none(), "{q}");
    assert_eq!(
        q["filters"]["type_filters"]["filters"]["rarity"]["option"],
        "unique"
    );
    assert_eq!(
        q["filters"]["type_filters"]["filters"]["category"]["option"],
        "accessory.amulet"
    );
    assert!(
        q["stats"].to_string().contains("explicit.stat_4080418644"),
        "{q}"
    );
}

#[test]
fn c2_a_zh_gem_on_intl_opens_a_clear_state_with_the_trade_site() {
    let mut a = app_intl_both("p43-c2", "en", None, None);
    a.open_text(&zh_text_or_gem()).unwrap();
    let v = bridge::get_view(&a);
    assert_eq!(v["open_site"], true, "{v}");
    bridge::act(&mut a, json!({"action": "trade"})).unwrap_or_default();
    let opened = a.opened_urls();
    assert!(
        opened
            .last()
            .is_some_and(|u| u.ends_with("/trade2/search/poe2/Test%20League")),
        "{opened:?}"
    );
}

fn zh_text_or_gem() -> String {
    "物品種類: 技能寶石\n稀有度: 寶石\n火球\n--------\n等級: 5\n--------\n物品等級: 1\n".to_string()
}

#[test]
fn s3_auto_search_off_sends_nothing_on_open_and_on_sends_one_search() {
    let rare = "Item Class: Rings\nRarity: Rare\nSynth Loop\nSapphire Ring\n--------\nItem Level: 80\n--------\n+11 to Strength\n";
    let m = trade();
    let mut a = app_intl_both("p43-s3off", "en", Some(m.url()), None);
    a.open_text(rare).unwrap();
    settle(&mut a);
    assert!(
        posts(&m, "/search/").is_empty(),
        "off: a rare waits for Search"
    );
    assert!(bridge::get_view(&a)["press_search"].is_string());
    let m = trade();
    let mut a = app_intl_both("p43-s3on", "en", Some(m.url()), None);
    bridge::set_settings(&mut a, json!({"auto_search": true})).unwrap();
    a.open_text(rare).unwrap();
    settle(&mut a);
    assert_eq!(posts(&m, "/search/").len(), 1, "on: one search at once");
    assert!(bridge::get_view(&a)["press_search"].is_null());
}

#[test]
fn fix1_no_empty_item_search_from_the_panel_when_the_english_name_is_unknown() {
    // TW lists present, the international static list absent: the owner's likely setup
    let m = trade();
    let mut a = app_in(
        "p43-f1",
        "en",
        "intl",
        Some(L),
        &["tw"],
        real_transport(),
        Some(m.url()),
        appraiser_shell::fake::FakePlatform::default(),
    );
    a.open_text(&zh_text("currency_stack")).unwrap();
    settle(&mut a);
    assert_eq!(posts(&m, "/exchange/").len(), 1, "the exchange still works");
    let v = bridge::get_view(&a);
    assert!(v["search_disabled"].is_string(), "the reason is shown: {v}");
    assert!(
        bridge::act(&mut a, json!({"action": "search"})).is_err(),
        "Search is not accepted"
    );
    assert!(bridge::act(&mut a, json!({"action": "search_as", "status": "any"})).is_err());
    // the production path behind act, and the wider-search one, send nothing either
    a.act(appraiser_shell::model::PanelAction::SearchAs("any".into()));
    a.act(appraiser_shell::model::PanelAction::Search);
    settle(&mut a);
    assert!(
        posts(&m, "/search/").is_empty(),
        "no empty item search was sent"
    );
}

#[test]
fn fix2_none_of_these_switches_an_identified_unique_to_its_modifiers() {
    let m = trade();
    let mut a = app_intl_both("p43-f2", "en", Some(m.url()), None);
    a.open_text(&zh_text("unique_amulet")).unwrap();
    settle(&mut a);
    let choices = bridge::get_view(&a)["search"]["zh_unique"]["choices"].clone();
    let last = choices.as_array().unwrap().last().unwrap().clone();
    assert!(
        last["text"]
            .as_str()
            .unwrap()
            .contains("search by its modifiers"),
        "{choices}"
    );
    bridge::act(
        &mut a,
        json!({"action": "choose_unique", "index": last["index"]}),
    )
    .unwrap();
    settle(&mut a);
    let s = posts(&m, "/search/");
    let q = &s.last().unwrap()["query"];
    assert!(q.get("name").is_none(), "{q}");
    assert_eq!(
        q["filters"]["type_filters"]["filters"]["rarity"]["option"],
        "unique"
    );
    assert_eq!(s.len(), 2, "open, then by modifiers");
    assert!(q.get("type").is_none(), "{q}");
    let z = &bridge::get_view(&a)["search"]["zh_unique"];
    assert_eq!(z["state"], "none");
    assert!(
        z["text"].as_str().unwrap().contains("not recognised"),
        "{z}"
    );
}

#[test]
fn fix2_none_of_these_is_offered_in_all_three_states() {
    for (label, text, cands) in [
        ("identified", zh_text("unique_amulet"), 1),
        ("offered", zh_amulet("+40 最大魔力"), 2),
        ("none", zh_amulet("+18 點力量"), 0),
    ] {
        let m = trade();
        let mut a = app_intl_both(&format!("p43-f2-{label}"), "en", Some(m.url()), None);
        a.open_text(&text).unwrap();
        settle(&mut a);
        let z = bridge::get_view(&a)["search"]["zh_unique"].clone();
        let ch = z["choices"].as_array().unwrap();
        assert_eq!(ch.len(), cands + 1, "{label}: {z}");
        assert_eq!(ch[cands]["index"], cands, "{label}");
        assert_eq!(ch[cands]["by_mods"], true, "{label}");
        // the closed set: one past "none of these" is refused
        assert!(
            bridge::parse_action(&a, json!({"action": "choose_unique", "index": cands + 1}))
                .is_err(),
            "{label}"
        );
        let before = posts(&m, "/search/").len();
        bridge::act(&mut a, json!({"action": "choose_unique", "index": cands})).unwrap();
        settle(&mut a);
        let s = posts(&m, "/search/");
        // in the none state the body is the one already sent (answered from the search cache)
        let want = if label == "none" { before } else { before + 1 };
        assert_eq!(s.len(), want, "{label}");
        let q = &s.last().unwrap()["query"];
        assert!(
            q.get("name").is_none() && q.get("type").is_none(),
            "{label}: {q}"
        );
        assert_eq!(
            q["filters"]["type_filters"]["filters"]["rarity"]["option"], "unique",
            "{label}"
        );
    }
}
