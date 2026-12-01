//! Loop round 3 in the panel model: PF1/PF2/PF4, IL1/IL2, CQ1–CQ4, V1–V3 (the model side; the
//! rendered side is in ui-tests/round3.test.js).

use appraiser_core::item::parse;
use appraiser_core::query::{build_query, QueryOptions};
use appraiser_data::testpack;
use appraiser_shell::model::*;
use serde_json::{json, Value};
use std::path::Path;

fn fixture(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/items")
            .join(format!("{name}.txt")),
    )
    .unwrap()
}

/// As the app opens a check: the pack's cap in the options.
fn session(name: &str) -> PanelSession {
    let pack = testpack::mini_pack();
    let text = fixture(name);
    let item = parse(&text, &pack).unwrap();
    let tiers = appraiser_core::tiers::infer_tiers(&item, &pack);
    let opts = QueryOptions {
        pseudo: true,
        ilvl_cap: appraiser_core::tiers::ilvl_cap(&item, &pack),
        ..Default::default()
    };
    PanelSession::new(text, item, tiers, opts, "L".into()).unwrap()
}

fn leaf(b: &Value, group: &str, name: &str) -> Value {
    b["query"]["filters"][group]["filters"][name].clone()
}

fn set(s: &mut PanelSession, name: &str, on: bool) {
    s.apply(&PanelAction::SetFilter {
        name: name.into(),
        on,
    });
}

#[test]
fn pf1_cq2_cq3_rows_exist_for_what_the_item_has_and_all_start_off() {
    let s = session("rare_weapon");
    let f = s
        .model()
        .search_options
        .filters
        .clone()
        .expect("item filters on an equipment check");
    let names: Vec<&str> = f.props.iter().map(|r| r.name.as_str()).collect();
    assert!(
        names.contains(&"pdps") && names.contains(&"aps"),
        "{names:?}"
    );
    assert!(!names.contains(&"ar"), "a weapon has no armour row");
    assert!(f.props.iter().all(|r| !r.on));
    assert_eq!(
        f.quality.as_ref().map(|r| (r.value, r.on)),
        Some((20.0, false))
    );
    assert_eq!(
        f.sockets.as_ref().map(|r| (r.value, r.on)),
        Some((2.0, false))
    );
    assert_eq!(f.ilvl.as_ref().map(|r| r.on), Some(false), "off for a rare");
    assert_eq!(f.corrupted, None, "any");
    let b = s.body_json();
    for (g, n) in [
        ("type_filters", "ilvl"),
        ("type_filters", "quality"),
        ("equipment_filters", "total_augment_sockets"),
        ("equipment_filters", "pdps"),
        ("misc_filters", "corrupted"),
    ] {
        assert_eq!(
            leaf(b, g, n),
            Value::Null,
            "nothing the user did not tick: {g}.{n}"
        );
    }
}

#[test]
fn pf2_pf4_a_ticked_property_sends_what_the_cli_sends() {
    let mut s = session("rare_weapon");
    set(&mut s, "pdps", true);
    set(&mut s, "aps", true);
    let pack = testpack::mini_pack();
    let item = parse(&fixture("rare_weapon"), &pack).unwrap();
    let cli = build_query(
        &item,
        &QueryOptions {
            pseudo: true,
            props: vec!["pdps".into(), "aps".into()],
            ilvl_cap: appraiser_core::tiers::ilvl_cap(&item, &pack),
            ..Default::default()
        },
    )
    .unwrap()
    .body;
    assert_eq!(
        s.body_json(),
        &cli,
        "the panel's body is the CLI's --props body"
    );
    // the minimum is editable like a modifier bound
    s.apply(&PanelAction::SetFilterBound {
        name: "pdps".into(),
        min: 99.5,
    });
    assert_eq!(
        leaf(s.body_json(), "equipment_filters", "pdps"),
        json!({ "min": 99.5 })
    );
    set(&mut s, "pdps", false);
    assert_eq!(
        leaf(s.body_json(), "equipment_filters", "pdps"),
        Value::Null,
        "absent when unticked"
    );
}

#[test]
fn il1_il2_item_level_row_capped_on_for_normal_off_otherwise() {
    let n = session("normal_base");
    let f = n.model().search_options.filters.clone().unwrap();
    let row = f.ilvl.clone().unwrap();
    assert!(row.on, "on for a Normal item (RR2)");
    let expect = f.ilvl_cap.map_or(15.0, |c| (c as f64).min(15.0));
    assert_eq!(row.min, expect);
    assert_eq!(
        leaf(n.body_json(), "type_filters", "ilvl")["min"].as_f64(),
        Some(expect)
    );
    let mut r = session("rare_weapon");
    set(&mut r, "ilvl", true);
    let f = r.model().search_options.filters.clone().unwrap();
    let expect = f.ilvl_cap.map_or(79.0, |c| (c as f64).min(79.0));
    assert_eq!(
        leaf(r.body_json(), "type_filters", "ilvl")["min"].as_f64(),
        Some(expect)
    );
    // a typed level is sent as typed
    r.apply(&PanelAction::SetFilterBound {
        name: "ilvl".into(),
        min: 86.0,
    });
    assert_eq!(
        leaf(r.body_json(), "type_filters", "ilvl"),
        json!({ "min": 86 })
    );
}

#[test]
fn cq1_to_cq4_corrupted_quality_sockets() {
    let mut s = session("rare_weapon");
    s.apply(&PanelAction::SetCorrupted(Some(false)));
    assert_eq!(
        leaf(s.body_json(), "misc_filters", "corrupted"),
        json!({ "option": "false" })
    );
    s.apply(&PanelAction::SetCorrupted(None));
    assert_eq!(
        leaf(s.body_json(), "misc_filters", "corrupted"),
        Value::Null
    );
    set(&mut s, "quality", true);
    assert_eq!(
        leaf(s.body_json(), "type_filters", "quality"),
        json!({ "min": 20 })
    );
    s.apply(&PanelAction::SetFilterBound {
        name: "quality".into(),
        min: 15.0,
    });
    assert_eq!(
        leaf(s.body_json(), "type_filters", "quality"),
        json!({ "min": 15 })
    );
    set(&mut s, "sockets", true);
    assert_eq!(
        leaf(s.body_json(), "equipment_filters", "total_augment_sockets"),
        json!({ "min": 2 })
    );
    // CQ4: a corrupted item gets the hint, and the row still starts off
    let pack = testpack::mini_pack();
    let text =
        fixture("rare_weapon").replace("Item Level: 79", "Item Level: 79\n--------\nCorrupted");
    let item = parse(&text, &pack).unwrap();
    assert!(item.corrupted);
    let c = PanelSession::new(text, item, Vec::new(), QueryOptions::default(), "L".into()).unwrap();
    let f = c.model().search_options.filters.clone().unwrap();
    assert!(f.item_corrupted);
    assert!(!f.sockets.unwrap().on);
    assert_eq!(f.corrupted, None, "any, whatever the item is");
}

#[test]
fn v2_controls_are_per_check_and_v3_absent_where_they_do_not_apply() {
    let mut s = session("rare_weapon");
    set(&mut s, "pdps", true);
    set(&mut s, "quality", true);
    s.apply(&PanelAction::SetCorrupted(Some(true)));
    let next = session("rare_weapon");
    assert_eq!(
        next.body(),
        session("rare_weapon").body(),
        "a new item starts from the defaults"
    );
    assert!(next
        .model()
        .search_options
        .filters
        .as_ref()
        .unwrap()
        .props
        .iter()
        .all(|r| !r.on));
    // round 5 WT3 (deliberate update): a waystone has item filters now (its tier row)
    for name in ["unique_amulet", "gem", "currency_stack"] {
        let mut s = session(name);
        assert_eq!(s.model().search_options.filters, None, "{name}");
        let before = s.body();
        set(&mut s, "quality", true);
        s.apply(&PanelAction::SetCorrupted(Some(true)));
        assert_eq!(s.body(), before, "{name}: nothing of them is sent");
    }
    let mut ex = session("rare_weapon");
    ex.set_exchange(Some(ExchangeView::default()));
    assert_eq!(ex.model().search_options.filters, None, "exchange check");
}
