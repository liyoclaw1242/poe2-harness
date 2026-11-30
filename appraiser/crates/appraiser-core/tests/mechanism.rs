//! Gates ME1–ME4: mechanism per modifier.

mod common;

use appraiser_core::query::*;
use appraiser_data::testpack;
use common::*;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Arc;

fn golden(name: &str) -> Value {
    serde_json::from_str(&read(&format!("queries/{name}.json"))).unwrap()
}

#[test]
fn me1_parsing() {
    assert_eq!(
        parse_mechanism("fractured"),
        Ok((None, Mechanism::Fractured))
    );
    assert_eq!(parse_mechanism("2=any"), Ok((Some(2), Mechanism::Any)));
    assert_eq!(parse_mechanism("copied"), Ok((None, Mechanism::Copied)));
    for bad in ["", "0=any", "x=any", "2=sideways", "implicit"] {
        assert!(
            matches!(parse_mechanism(bad), Err(QueryError::InvalidMechanism(_))),
            "{bad}"
        );
    }
}

#[test]
fn me4_goldens_fractured_any_three_any_one() {
    let pack = testpack::mini_pack();
    let ring = fixture("rare_ring", &pack);
    let cases = [
        (
            "rare_ring.mech_fractured.nopseudo",
            vec![(Some(2), Mechanism::Fractured)],
        ),
        (
            "rare_ring.mech_any.nopseudo",
            vec![(Some(2), Mechanism::Any)],
        ),
        (
            "rare_ring.mech_any_one.nopseudo",
            vec![(Some(3), Mechanism::Any)],
        ),
    ];
    for (g, mechanisms) in cases {
        let q = build_query(
            &ring,
            &QueryOptions {
                mechanisms,
                ..Default::default()
            },
        )
        .expect(g);
        assert_eq!(q.body, golden(g), "{g}");
    }
}

#[test]
fn me2_unavailable_group_is_not_sent() {
    let pack = testpack::mini_pack();
    let ring = fixture("rare_ring", &pack);
    let q = build_query(
        &ring,
        &QueryOptions {
            mechanisms: vec![(Some(4), Mechanism::Crafted)],
            ..Default::default()
        },
    )
    .unwrap();
    assert!(!q.to_compact().contains("3299347043"), "{}", q.to_compact());
    assert!(
        q.notes
            .iter()
            .any(|n| n.contains("[4]") && n.contains("crafted")),
        "{:?}",
        q.notes
    );
    // the realm list also limits the groups (DR3)
    let mut ids: HashSet<String> = pack.stat_ids();
    ids.remove("desecrated.stat_803737631");
    let q = build_query(
        &ring,
        &QueryOptions {
            mechanisms: vec![(Some(2), Mechanism::Any)],
            realm_ids: Some(Arc::new(ids)),
            ..Default::default()
        },
    )
    .unwrap();
    let groups = q.body["query"]["stats"].as_array().unwrap();
    assert_eq!(groups[1]["filters"].as_array().unwrap().len(), 2);
}

#[test]
fn me1_general_mechanism_applies_to_all_selected() {
    let pack = testpack::mini_pack();
    let w = fixture("rare_weapon", &pack);
    let q = build_query(
        &w,
        &QueryOptions {
            mechanisms: vec![(None, Mechanism::Explicit)],
            ..Default::default()
        },
    )
    .unwrap();
    let s = q.to_compact();
    assert!(
        s.contains("explicit.stat_691932474") && !s.contains("fractured."),
        "{s}"
    );
}
