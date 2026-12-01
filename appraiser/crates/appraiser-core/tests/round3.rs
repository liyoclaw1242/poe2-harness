//! Loop round 3, section (n), in the core: IL2/IL4 (the cap), CQ2/CQ3/CQ5 (quality, sockets, no
//! fractured filter), PF2 (a typed property minimum).
mod common;
use appraiser_core::query::{build_query, QueryOptions};
use appraiser_core::tiers::{base_ilvl_cap, can_spawn, class_for_base, ilvl_cap};
use appraiser_data::testpack;
use common::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[test]
fn il4_every_base_cap_is_the_highest_spawnable_modifier_level() {
    let pack = testpack::mini_pack();
    let mut per_class: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut with_cap = 0;
    for b in pack.bases() {
        let expected = pack
            .mods()
            .iter()
            .filter(|m| matches!(m.source.as_str(), "ModItem" | "ModJewel"))
            .filter(|m| matches!(m.affix_type.as_str(), "Prefix" | "Suffix"))
            .filter(|m| can_spawn(m, &b.tags))
            .map(|m| m.level)
            .max();
        let cap = base_ilvl_cap(b, &pack);
        assert_eq!(cap, expected, "{}", b.name);
        if let Some(c) = cap {
            assert!((1..=100).contains(&c), "{}: {c}", b.name);
            with_cap += 1;
            per_class
                .entry(class_for_base(b).unwrap_or("?").to_string())
                .or_default()
                .push(c);
        }
    }
    assert!(
        with_cap > 0,
        "the test pack has bases with spawnable modifiers"
    );
    for v in per_class.values_mut() {
        v.sort();
        v.dedup();
    }
    println!("IL4 distinct caps per class (test pack): {per_class:?}");
}

#[test]
fn il2_an_item_above_its_cap_gets_the_cap_and_one_below_its_own_level() {
    let pack = testpack::mini_pack();
    // a Normal item of the first base the test pack can roll modifiers on
    let (b, class) = pack
        .bases()
        .iter()
        .find_map(|b| {
            Some((b, class_for_base(b)?)).filter(|(b, _)| base_ilvl_cap(b, &pack).is_some())
        })
        .expect("a base with spawnable modifiers");
    let item = parse_ok(
        &format!(
            "Item Class: {class}\nRarity: Normal\n{}\n--------\nItem Level: 50\n",
            b.name
        ),
        &pack,
    );
    let cap = ilvl_cap(&item, &pack).expect("a cap");
    println!("IL2 fixture: {} ({class}) cap {cap}", b.name);
    let body = |level: u32| {
        let mut i = item.clone();
        i.item_level = Some(level);
        let o = QueryOptions {
            ilvl_cap: ilvl_cap(&i, &pack),
            ..Default::default()
        };
        build_query(&i, &o).unwrap().body["query"]["filters"]["type_filters"]["filters"]["ilvl"]
            .clone()
    };
    assert_eq!(
        body(cap + 5),
        json!({ "min": cap }),
        "above the cap: the cap"
    );
    assert_eq!(
        body(cap.saturating_sub(1).max(1)),
        json!({ "min": cap.saturating_sub(1).max(1) })
    );
    // an unknown class has no cap
    let unknown = parse_ok(
        "Item Class: Brand New Things\nRarity: Normal\nNovel Base\n--------\nItem Level: 90\n",
        &pack,
    );
    assert_eq!(ilvl_cap(&unknown, &pack), None);
}

fn f(b: &Value, group: &str, name: &str) -> Value {
    b["query"]["filters"][group]["filters"][name].clone()
}

#[test]
fn cq2_cq3_quality_and_total_sockets_and_pf2_a_typed_property_minimum() {
    let pack = testpack::mini_pack();
    let item = fixture("rare_weapon", &pack);
    let o = QueryOptions {
        quality_min: Some(20),
        sockets_min: Some(2),
        props: vec!["pdps".into()],
        prop_mins: vec![("pdps".into(), 123.0)],
        ..Default::default()
    };
    let b = build_query(&item, &o).unwrap().body;
    assert_eq!(f(&b, "type_filters", "quality"), json!({ "min": 20 }));
    assert_eq!(
        f(&b, "equipment_filters", "total_augment_sockets"),
        json!({ "min": 2 })
    );
    assert_eq!(
        f(&b, "equipment_filters", "rune_sockets"),
        Value::Null,
        "not the open-sockets filter"
    );
    assert_eq!(f(&b, "equipment_filters", "pdps"), json!({ "min": 123 }));
    // none of them by default
    let d = build_query(&item, &QueryOptions::default()).unwrap().body;
    for (g, n) in [
        ("type_filters", "quality"),
        ("equipment_filters", "total_augment_sockets"),
    ] {
        assert_eq!(f(&d, g, n), Value::Null);
    }
}

#[test]
fn cq5_no_fractured_filter_is_ever_sent() {
    let pack = testpack::mini_pack();
    for name in FIXTURES {
        let item = fixture(name, &pack);
        for o in [
            QueryOptions::default(),
            QueryOptions {
                corrupted: Some(true),
                quality_min: Some(1),
                sockets_min: Some(1),
                ..Default::default()
            },
        ] {
            if let Ok(b) = build_query(&item, &o) {
                assert!(!b.body.to_string().contains("fractured_item"), "{name}");
            }
        }
    }
}
