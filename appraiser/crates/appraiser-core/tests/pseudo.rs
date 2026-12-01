//! Gates PS1–PS7: pseudo totals.

mod common;

use appraiser_core::pseudo::*;
use appraiser_core::query::*;
use appraiser_data::testpack;
use common::*;

fn on() -> QueryOptions {
    QueryOptions {
        pseudo: true,
        ..Default::default()
    }
}

#[test]
fn ps7_elemental_total_absorption_and_two_element_lines() {
    let pack = testpack::mini_pack();
    let text = "Item Class: Rings\nRarity: Rare\nTest\nSapphire Ring\n--------\nItem Level: 80\n--------\n+24% to Cold Resistance (implicit)\n--------\n+31% to Fire Resistance\n+18% to Lightning Resistance\n+10% to all Elemental Resistances\n";
    let q = build_query(&parse_ok(text, &pack), &on()).expect("query");
    let el = q
        .pseudo
        .iter()
        .find(|p| p.id == TOTAL_ELEMENTAL)
        .expect("elemental total");
    assert_eq!(el.sum.0, 103.0);
    // B11-4 (deliberate update): 103 @10% has an allowance of 10
    assert_eq!(el.min.map(|m| m.0), Some(93.0));
    let absorbed: Vec<usize> = q.absorbed.iter().map(|(i, _)| *i).collect();
    assert_eq!(absorbed, vec![1, 2, 3, 4]);
    assert!(
        q.filters.is_empty(),
        "absorbed lines are not sent on their own"
    );
    let two = "Item Class: Rings\nRarity: Rare\nTest\nSapphire Ring\n--------\nItem Level: 80\n--------\n+12% to Fire and Cold Resistances\n";
    let q2 = build_query(&parse_ok(two, &pack), &on()).unwrap();
    assert_eq!(q2.pseudo[0].sum.0, 24.0, "counts once per element it names");
}

#[test]
fn ps1_every_kind_contributes_local_never() {
    let pack = testpack::mini_pack();
    let q = build_query(&fixture("rare_body_armour", &pack), &on()).unwrap();
    let el = q.pseudo.iter().find(|p| p.id == TOTAL_ELEMENTAL).unwrap();
    assert_eq!(el.sum.0, 47.0, "rune fire 12 + cold 35");
    assert!(
        q.pseudo.iter().all(|p| !p.id.contains("armour")),
        "local defences never contribute"
    );
}

#[test]
fn ps3_ps5_order_and_where_pseudo_applies() {
    let pack = testpack::mini_pack();
    let q = build_query(&fixture("rare_body_armour", &pack), &on()).unwrap();
    let ids: Vec<&str> = q.pseudo.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, vec![TOTAL_ELEMENTAL, TOTAL_CHAOS, TOTAL_STR]);
    let first = q.body["query"]["stats"][0]["filters"][0]["id"]
        .as_str()
        .unwrap();
    assert_eq!(
        first, TOTAL_ELEMENTAL,
        "pseudo filters go first in the and group"
    );
    for name in [
        "unique_amulet",
        "currency_stack",
        "gem",
        "waystone",
        "unique_unidentified",
    ] {
        let u = build_query(&fixture(name, &pack), &on()).unwrap();
        assert!(u.pseudo.is_empty(), "{name} gets no pseudo filters");
    }
}

#[test]
fn ps4_selecting_an_absorbed_modifier_sends_it_too() {
    let pack = testpack::mini_pack();
    let ring = fixture("rare_ring", &pack);
    let q = build_query(
        &ring,
        &QueryOptions {
            mods: ModSelection::Indices(vec![4]),
            ..on()
        },
    )
    .unwrap();
    let s = q.to_compact();
    assert!(
        s.contains("pseudo.pseudo_total_life") && s.contains("explicit.stat_3299347043"),
        "{s}"
    );
}

#[test]
fn ps6_no_pseudo_equals_phase_one_and_pseudo_goldens() {
    let pack = testpack::mini_pack();
    for name in FIXTURES {
        let item = fixture(name, &pack);
        let off = build_query(
            &item,
            &QueryOptions {
                pseudo: false,
                ..Default::default()
            },
        )
        .unwrap();
        let golden = fixtures_dir()
            .join("queries")
            .join(format!("{name}.default.nopseudo.json"));
        if golden.is_file() {
            let want: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(golden).unwrap()).unwrap();
            assert_eq!(off.body, want, "{name} --no-pseudo");
        }
        let golden_on = fixtures_dir()
            .join("queries")
            .join(format!("{name}.default.json"));
        if golden_on.is_file() {
            let want: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(golden_on).unwrap()).unwrap();
            let got = build_query(&item, &on()).unwrap();
            assert_eq!(got.body, want, "{name} pseudo on");
        }
    }
}

#[test]
fn ps1_table_never_invents_ids() {
    let pack = testpack::mini_pack();
    // "# to Dexterity and Intelligence" is not in the mini pack: nothing breaks, nothing invented
    let q = build_query(&fixture("jewel", &pack), &on()).unwrap();
    assert_eq!(q.pseudo.len(), 1);
    assert_eq!(q.pseudo[0].id, TOTAL_STR);
}
