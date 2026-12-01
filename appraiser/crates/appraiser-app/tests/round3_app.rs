//! Loop round 3 (section (n)) in the app: T4 (each filter from the click to the body on the mock,
//! through the worker), C1 (closed tags), V1 absence and V3, V2 (two consecutive items).

#[path = "f1/mod.rs"]
mod f1_views;
#[path = "r3/mod.rs"]
mod r3_views;

use appraiser_app::bridge;
use appraiser_net::mock::{MockResponse, MockServer};
use f1_views::*;
use r3_views::*;
use serde_json::{json, Value};

fn searches(m: &MockServer) -> Vec<Value> {
    m.requests()
        .iter()
        .filter(|r| r.method == "POST")
        .map(|r| serde_json::from_str(&r.body).unwrap())
        .collect()
}

fn leaf(b: &Value, group: &str, name: &str) -> Value {
    b["query"]["filters"][group]["filters"][name].clone()
}

#[test]
fn t4_each_filter_from_the_click_to_the_body_on_the_wire() {
    let m = MockServer::start(|r, _| {
        if r.method == "POST" {
            MockResponse::json(200, r#"{"id":"Q","result":[],"total":0}"#)
        } else {
            MockResponse::json(200, r#"{"result":[]}"#)
        }
    });
    let mut a = with_trade("r3-t4", "en", &m);
    a.open_text(&weapon_at_100()).unwrap();
    // no cap on this base in the test pack: the item's own level
    let cap = a
        .panel()
        .unwrap()
        .search_options
        .filters
        .as_ref()
        .unwrap()
        .ilvl_cap
        .unwrap_or(100);
    let cases: Vec<(Value, &str, &str, Value)> = vec![
        (
            json!({"action": "set_filter", "name": "pdps", "on": true}),
            "equipment_filters",
            "pdps",
            Value::Null,
        ),
        (
            json!({"action": "set_filter_bound", "name": "pdps", "min": 150}),
            "equipment_filters",
            "pdps",
            json!({"min": 150}),
        ),
        (
            json!({"action": "set_filter", "name": "ilvl", "on": true}),
            "type_filters",
            "ilvl",
            json!({"min": cap}),
        ),
        (
            json!({"action": "set_filter", "name": "quality", "on": true}),
            "type_filters",
            "quality",
            json!({"min": 20}),
        ),
        (
            json!({"action": "set_filter", "name": "sockets", "on": true}),
            "equipment_filters",
            "total_augment_sockets",
            json!({"min": 2}),
        ),
        (
            json!({"action": "set_corrupted", "value": "no"}),
            "misc_filters",
            "corrupted",
            json!({"option": "false"}),
        ),
    ];
    let mut status = [
        "online",
        "any",
        "available",
        "securable",
        "onlineleague",
        "online",
        "any",
    ]
    .iter();
    for (act, g, n, want) in cases {
        bridge::act(&mut a, act.clone()).unwrap();
        // a different listing status each time, so no body repeats the worker's cache
        bridge::act(
            &mut a,
            json!({"action": "set_status", "status": status.next().unwrap()}),
        )
        .unwrap();
        bridge::act(&mut a, json!({"action": "search"})).unwrap();
        settle(&mut a);
        let body = searches(&m).pop().expect("a search on the wire");
        let got = leaf(&body, g, n);
        if want.is_null() {
            assert!(got["min"].is_number(), "{act}: {g}.{n} = {got}");
        } else {
            assert_eq!(got, want, "{act}");
        }
    }
    assert!(
        !searches(&m)
            .iter()
            .any(|b| b.to_string().contains("fractured_item")),
        "CQ5"
    );
}

#[test]
fn c1_the_new_tags_accept_nothing_but_their_closed_sets() {
    assert_eq!(bridge::COMMANDS.len(), 11);
    let mut a = offline("r3-c1", "en");
    a.open_text(&item_text("rare_weapon")).unwrap();
    for ok in [
        json!({"action": "set_filter", "name": "pdps", "on": true}),
        json!({"action": "set_filter", "name": "sockets", "on": false}),
        json!({"action": "set_filter_bound", "name": "ilvl", "min": 100}),
        json!({"action": "set_filter_bound", "name": "quality", "min": 0}),
        json!({"action": "set_filter_bound", "name": "sockets", "min": 10}),
        json!({"action": "set_filter_bound", "name": "pdps", "min": 12.5}),
        json!({"action": "set_corrupted", "value": "any"}),
        json!({"action": "set_ilvl_filter", "on": true}),
    ] {
        assert!(bridge::parse_action(&a, ok.clone()).is_ok(), "{ok}");
    }
    for bad in [
        json!({"action": "set_filter", "name": "rune_sockets", "on": true}),
        json!({"action": "set_filter", "name": "pdps", "on": "yes"}),
        json!({"action": "set_filter", "name": "pdps", "on": true, "min": 1}),
        json!({"action": "set_filter_bound", "name": "ilvl", "min": 0}),
        json!({"action": "set_filter_bound", "name": "ilvl", "min": 101}),
        json!({"action": "set_filter_bound", "name": "ilvl", "min": 80.5}),
        json!({"action": "set_filter_bound", "name": "quality", "min": 101}),
        json!({"action": "set_filter_bound", "name": "sockets", "min": 11}),
        json!({"action": "set_filter_bound", "name": "pdps", "min": -1}),
        json!({"action": "set_filter_bound", "name": "pdps", "min": "12"}),
        json!({"action": "set_filter_bound", "name": "../x", "min": 1}),
        json!({"action": "set_corrupted", "value": "maybe"}),
        json!({"action": "set_corrupted", "value": "yes", "extra": 1}),
    ] {
        assert!(bridge::parse_action(&a, bad.clone()).is_err(), "{bad}");
    }
    // a property the item does not have is refused, like a row that is not there
    assert!(bridge::parse_action(
        &a,
        json!({"action": "set_filter", "name": "ar", "on": true})
    )
    .is_err());
    assert_eq!(a.requests_sent(), 0);
}

#[test]
fn v1_v3_unticked_and_inapplicable_filters_are_absent_from_the_request() {
    let leaves = [
        ("type_filters", "quality"),
        ("equipment_filters", "total_augment_sockets"),
        ("equipment_filters", "pdps"),
        ("misc_filters", "corrupted"),
    ];
    for f in [
        "rare_weapon",
        "rare_body_armour",
        "rare_ring",
        "magic_wand",
        "unique_amulet",
        "gem",
        "currency_stack",
        "waystone",
    ] {
        let mut a = offline(&format!("r3-abs-{f}"), "en");
        a.open_text(&item_text(f)).unwrap();
        let body: Value = serde_json::from_str(&a.panel().unwrap().request_preview).unwrap();
        for (g, n) in leaves {
            assert_eq!(leaf(&body, g, n), Value::Null, "{f}: {g}.{n} by default");
        }
        // tick and untick: absent again
        for n in ["pdps", "quality", "sockets"] {
            let _ = bridge::act(
                &mut a,
                json!({"action": "set_filter", "name": n, "on": true}),
            );
            let _ = bridge::act(
                &mut a,
                json!({"action": "set_filter", "name": n, "on": false}),
            );
        }
        let body: Value = serde_json::from_str(&a.panel().unwrap().request_preview).unwrap();
        for (g, n) in leaves {
            assert_eq!(leaf(&body, g, n), Value::Null, "{f}: {g}.{n} after untick");
        }
        // round 5 WT3 (deliberate update): a waystone shows its filters (the tier row)
        if ["unique_amulet", "gem", "currency_stack"].contains(&f) {
            assert!(
                bridge::get_view(&a)["search"]["filters"].is_null(),
                "{f}: not shown"
            );
        }
    }
}

#[test]
fn v2_two_consecutive_items_start_from_the_defaults() {
    let mut a = offline("r3-v2", "en");
    a.open_text(&item_text("rare_weapon")).unwrap();
    let fresh = a.panel().unwrap().request_preview.clone();
    bridge::act(
        &mut a,
        json!({"action": "set_filter", "name": "quality", "on": true}),
    )
    .unwrap();
    bridge::act(&mut a, json!({"action": "set_corrupted", "value": "yes"})).unwrap();
    a.open_text(&item_text("rare_weapon")).unwrap();
    assert_eq!(a.panel().unwrap().request_preview, fresh);
}

#[test]
fn t5_zh_filter_labels_are_the_tw_sites_own() {
    // CI checks the tables against the recorded labels; set APPRAISER_TW_DATA to a folder with
    // the TW `data/filters` response (pathofexile.tw_filters.json) to read each entry too.
    let zh = table("zh-TW");
    let f = "pathofexile.tw_filters.json";
    let checks: &[(&str, &[&str], &str)] = &[
        (
            "物品等級",
            &["result", "1", "filters", "2", "text"],
            "filter.ilvl",
        ),
        (
            "道具品質",
            &["result", "1", "filters", "3", "text"],
            "filter.quality",
        ),
        (
            "每秒攻擊速度",
            &["result", "2", "filters", "1", "text"],
            "filter.aps",
        ),
        (
            "暴擊機率",
            &["result", "2", "filters", "2", "text"],
            "filter.crit",
        ),
        (
            "每秒傷害",
            &["result", "2", "filters", "3", "text"],
            "filter.dps",
        ),
        (
            "物理傷害",
            &["result", "2", "filters", "4", "text"],
            "filter.pdps",
        ),
        (
            "元素傷害",
            &["result", "2", "filters", "5", "text"],
            "filter.edps",
        ),
        (
            "護甲",
            &["result", "2", "filters", "7", "text"],
            "filter.ar",
        ),
        (
            "閃避",
            &["result", "2", "filters", "8", "text"],
            "filter.ev",
        ),
        (
            "能量護盾",
            &["result", "2", "filters", "9", "text"],
            "filter.es",
        ),
        (
            "格擋",
            &["result", "2", "filters", "11", "text"],
            "filter.block",
        ),
        (
            "精魂",
            &["result", "2", "filters", "12", "text"],
            "filter.spirit",
        ),
        (
            "總增幅插槽",
            &["result", "2", "filters", "14", "text"],
            "filter.sockets",
        ),
        (
            "已汙染",
            &["result", "5", "filters", "6", "text"],
            "filter.corrupted",
        ),
        (
            "是",
            &[
                "result", "5", "filters", "6", "option", "options", "1", "text",
            ],
            "opt.corrupted.yes",
        ),
        (
            "否",
            &[
                "result", "5", "filters", "6", "option", "options", "2", "text",
            ],
            "opt.corrupted.no",
        ),
        (
            "任何",
            &[
                "result", "5", "filters", "6", "option", "options", "0", "text",
            ],
            "opt.corrupted.any",
        ),
    ];
    for (term, _, key) in checks {
        assert!(
            zh[*key].contains(term),
            "{key}: {} lacks the site's {term}",
            zh[*key]
        );
    }
    let Some(dir) = std::env::var_os("APPRAISER_TW_DATA") else {
        println!("T5: APPRAISER_TW_DATA not set; table labels checked, cached entries not read");
        return;
    };
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(std::path::Path::new(&dir).join(f)).unwrap())
            .unwrap();
    for (term, path, _) in checks {
        let mut cur = &v;
        for p in *path {
            cur = match p.parse::<usize>() {
                Ok(i) => &cur[i],
                Err(_) => &cur[*p],
            };
        }
        assert_eq!(cur.as_str(), Some(*term), "{f} {}", path.join("."));
        println!("T5: {term} = {f} {}", path.join("."));
    }
}

#[test]
fn t2_flows_build() {
    for lang in LANGS {
        assert!(shown(lang).len() >= 6);
    }
}
