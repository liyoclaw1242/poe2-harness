//! Gates PF1–PF4: property and item filters.

mod common;

use appraiser_core::query::*;
use appraiser_data::testpack;
use common::*;
use serde_json::Value;

#[test]
fn pf2_values_from_properties() {
    let pack = testpack::mini_pack();
    let w = fixture("rare_weapon", &pack);
    assert_eq!(property_value(&w, "pdps"), Some(190.1));
    assert_eq!(property_value(&w, "edps"), Some(38.9));
    assert_eq!(property_value(&w, "dps"), Some(229.0));
    assert_eq!(property_value(&w, "aps"), Some(1.32));
    assert_eq!(property_value(&w, "crit"), Some(6.5));
    let a = fixture("rare_body_armour", &pack);
    assert_eq!(property_value(&a, "ar"), Some(612.0));
    assert_eq!(property_value(&a, "es"), Some(171.0));
    assert_eq!(property_value(&a, "pdps"), None);
}

#[test]
fn pf1_props_names_and_notes() {
    assert_eq!(
        parse_props("pdps,es"),
        Ok(vec!["pdps".to_string(), "es".to_string()])
    );
    assert!(matches!(
        parse_props("pdps,foo"),
        Err(QueryError::InvalidProperty(_))
    ));
    let pack = testpack::mini_pack();
    let q = build_query(
        &fixture("rare_ring", &pack),
        &QueryOptions {
            props: vec!["es".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert!(q.body["query"]["filters"]
        .get("equipment_filters")
        .is_none());
    assert!(
        q.notes.iter().any(|n| n.contains("es")),
        "missing property is a note: {:?}",
        q.notes
    );
    let d = build_query(&fixture("rare_weapon", &pack), &QueryOptions::default()).unwrap();
    assert!(
        d.body["query"]["filters"]
            .get("equipment_filters")
            .is_none(),
        "default: none"
    );
}

#[test]
fn pf3_golden_with_pdps_ilvl_and_corrupted() {
    let pack = testpack::mini_pack();
    let o = QueryOptions {
        props: vec!["pdps".into()],
        ilvl_min: Some(75),
        corrupted: Some(false),
        pseudo: true,
        ..Default::default()
    };
    let q = build_query(&fixture("rare_weapon", &pack), &o).unwrap();
    let want: Value = serde_json::from_str(&read("queries/rare_weapon.props.json")).unwrap();
    assert_eq!(q.body, want);
}

#[test]
fn pf3_waystone_tier_filter() {
    let pack = testpack::mini_pack();
    let q = build_query(&fixture("waystone", &pack), &QueryOptions::default()).unwrap();
    assert_eq!(
        q.body["query"]["filters"]["map_filters"]["filters"]["map_tier"],
        serde_json::json!({"min": 15, "max": 15})
    );
}

fn no_empty(v: &Value) {
    match v {
        Value::Null => panic!("null"),
        Value::Object(m) => {
            assert!(!m.is_empty(), "empty object");
            m.values().for_each(no_empty);
        }
        Value::Array(a) => {
            assert!(!a.is_empty(), "empty array");
            a.iter().for_each(no_empty);
        }
        _ => {}
    }
}

#[test]
fn pf4_no_empty_group_for_any_combination() {
    let pack = testpack::mini_pack();
    let mut built = 0;
    for name in FIXTURES {
        let item = fixture(name, &pack);
        for props in [
            vec![],
            vec!["dps".to_string(), "ar".to_string(), "spirit".to_string()],
        ] {
            for ilvl in [None, Some(70)] {
                for corrupted in [None, Some(true)] {
                    for pseudo in [false, true] {
                        let o = QueryOptions {
                            props: props.clone(),
                            ilvl_min: ilvl,
                            corrupted,
                            pseudo,
                            ..Default::default()
                        };
                        if let Ok(q) = build_query(&item, &o) {
                            no_empty(&q.body);
                            built += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(built > 100);
    let pack2 = testpack::mini_pack();
    let q = build_query(
        &fixture("rare_ring", &pack2),
        &QueryOptions {
            corrupted: Some(true),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        q.body["query"]["filters"]["misc_filters"]["filters"]["corrupted"]["option"],
        "true"
    );
}
