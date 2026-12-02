//! Round 5 (section (q)) in the tray, through the production path (open_text →
//! PanelSession::initial_filters; act set_filter → PanelAction::SetFilter → build_query), with the
//! request body read on the loopback mock.

#[path = "f1/mod.rs"]
mod f1_views;

use appraiser_app::bridge;
use appraiser_net::mock::{MockResponse, MockServer};
use f1_views::*;
use serde_json::{json, Value};

fn trade() -> MockServer {
    MockServer::start(|r, _| {
        if r.method == "POST" {
            MockResponse::json(200, r#"{"id":"Q","result":[],"total":0}"#)
        } else {
            MockResponse::json(200, r#"{"result":[]}"#)
        }
    })
}

fn searches(m: &MockServer) -> Vec<Value> {
    m.requests()
        .iter()
        .filter(|r| r.method == "POST" && r.path.contains("/search/"))
        .map(|r| serde_json::from_str(&r.body).unwrap())
        .collect()
}

#[test]
fn wt_wp_a_waystone_searches_by_tier_and_the_ticked_property() {
    let m = trade();
    let mut a = app_intl_both("r5a-wt", "en", Some(m.url()), None);
    a.open_text(&item_text("waystone_rare")).unwrap();
    settle(&mut a);
    assert!(
        searches(&m).is_empty(),
        "a rare waystone waits for Search (S1)"
    );
    let rows = bridge::get_view(&a)["rows"].clone();
    assert!(
        rows.as_array()
            .unwrap()
            .iter()
            .all(|r| r["checked"] == false),
        "modifiers unticked: {rows}"
    );
    bridge::act(
        &mut a,
        json!({"action": "set_filter", "name": "map_bonus", "on": true}),
    )
    .unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    let s = searches(&m);
    assert_eq!(s.len(), 1);
    let f = &s[0]["query"]["filters"];
    assert_eq!(
        f["type_filters"]["filters"]["category"]["option"],
        "map.waystone"
    );
    assert_eq!(
        f["type_filters"]["filters"]["rarity"]["option"],
        "nonunique"
    );
    assert_eq!(
        f["map_filters"]["filters"],
        json!({"map_tier": {"min": 15, "max": 15}, "map_bonus": {"min": 108}})
    );
    assert!(s[0]["query"].get("stats").is_none());
}

#[test]
fn wt4_a_tablet_sends_its_remaining_uses() {
    let m = trade();
    let mut a = app_intl_both("r5a-tab", "en", Some(m.url()), None);
    a.open_text(&item_text("tablet_rare")).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    let s = searches(&m);
    let f = s[0]["query"]["stats"][0]["filters"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        f.contains(&json!({"id": "pseudo.pseudo_number_of_uses_remaining", "value": {"min": 5}})),
        "{f:?}"
    );
    assert_eq!(
        s[0]["query"]["filters"]["type_filters"]["filters"]["category"]["option"],
        "map.tablet"
    );
}

#[test]
fn ud2_an_unrevealed_prefix_ticked_reaches_the_request() {
    let m = trade();
    let mut a = app_intl_both("r5a-ud", "en", Some(m.url()), None);
    a.open_text(&item_text("rare_unrevealed")).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    bridge::act(
        &mut a,
        json!({"action": "set_filter", "name": "unrevealed_prefix", "on": true}),
    )
    .unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    let s = searches(&m);
    assert_eq!(s.len(), 2);
    let ids = |b: &Value| b["query"]["stats"][0]["filters"].to_string();
    assert!(!ids(&s[0]).contains("unrevealed"), "off by default");
    assert!(
        ids(&s[1])
            .contains(r#""pseudo.pseudo_number_of_unrevealed_prefix_mods","value":{"min":1}"#),
        "{}",
        ids(&s[1])
    );
    assert!(!ids(&s[1]).contains("unrevealed_suffix"));
}

#[test]
fn wt2_wp1_the_zh_twins_on_intl() {
    let m = trade();
    let mut a = app_intl_both("r5a-zh", "zh-TW", Some(m.url()), None);
    a.open_text(&zh_text("waystone_rare")).unwrap();
    bridge::act(
        &mut a,
        json!({"action": "set_filter", "name": "map_bonus", "on": true}),
    )
    .unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    // opening the next item cancels a search still in flight (by design): let the first finish
    settle(&mut a);
    a.open_text(&zh_text("tablet_magic")).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    let s = searches(&m);
    assert_eq!(s.len(), 2, "{s:?}");
    assert_eq!(
        s[0]["query"]["filters"]["map_filters"]["filters"]["map_bonus"],
        json!({"min": 108})
    );
    assert!(s[1]["query"]["stats"][0]["filters"]
        .to_string()
        .contains("pseudo.pseudo_number_of_uses_remaining"));
    assert!(s[1]["query"]["stats"][0]["filters"]
        .to_string()
        .contains("explicit.stat_3350944114"));
}
