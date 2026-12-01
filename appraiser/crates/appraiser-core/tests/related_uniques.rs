//! Gates RI1, RI2, RI4 (synthetic) and UU2, UU4 (core side).

mod common;

use appraiser_core::pack::{Pack, UniqueEntry};
use appraiser_core::related::*;
use appraiser_core::uniques::*;
use appraiser_data::testpack;
use common::*;

fn u(name: &str, base: &str, source: Option<&str>) -> UniqueEntry {
    UniqueEntry {
        name: name.into(),
        base_type: base.into(),
        league: None,
        source: source.map(str::to_string),
        lines: Vec::new(),
        implicits: 0,
    }
}

fn synthetic_uniques() -> Vec<UniqueEntry> {
    vec![
        u(
            "Test Ash Plate",
            "Sacrificial Regalia",
            Some("Drops from unique{Test Warden} in normal{Test Hall}"),
        ),
        u(
            "Test Cinder Grip",
            "Sectioned Bracers",
            Some("Drops from unique{Test Warden}"),
        ),
        u("Test Band", "Sapphire Ring", None),
        u(
            "Other Band",
            "Sapphire Ring",
            Some("Drops from unique{Someone Else}"),
        ),
        u("Hollow Choir", "Gold Amulet", None),
    ]
}

const TEST_GROUPS: &[RelatedGroup] = &[RelatedGroup {
    members: &["Test Key A", "Test Key B"],
    boss: "Test Warden",
}];

#[test]
fn ri1_table_limits_and_seed() {
    assert!(GROUPS.len() <= 20);
    let g = group_for(GROUPS, "Secondary Calamity Fragment").expect("seed group");
    assert_eq!(g.boss, "Arbiter of Ash");
    assert_eq!(g.members.len(), 3);
    assert!(group_for(GROUPS, "Exalted Orb").is_none());
}

#[test]
fn ri2_drops_are_derived_from_source_lines() {
    let uniques = synthetic_uniques();
    let g = group_for(TEST_GROUPS, "Test Key B").unwrap();
    let names: Vec<&str> = drops(g.boss, &uniques)
        .iter()
        .map(|x| x.name.as_str())
        .collect();
    assert_eq!(names, vec!["Test Ash Plate", "Test Cinder Grip"]);
    assert!(drops("Nobody", &uniques).is_empty());
}

#[test]
fn uu2_uu4_candidates_on_the_base() {
    let pack: Pack = testpack::mini_pack().with_uniques(synthetic_uniques());
    let item = fixture("unique_unidentified", &pack);
    let c = candidates(&item, &pack, None, false);
    let names: Vec<&str> = c.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["Other Band", "Test Band"],
        "every unique on the base, by name"
    );
    let trade = parse_trade_items(&read("http/data_items.json")).expect("items");
    assert!(trade.iter().all(|t| !t.name.is_empty()));
    let c2 = candidates(&item, &pack, Some(&trade), false);
    let added: Vec<&Candidate> = c2.iter().filter(|x| x.from_trade_site).collect();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].name, "Trade Only Band");
    assert_eq!(c2.len(), 3);
    let tw_only = candidates(&item, &pack, Some(&trade), true);
    assert_eq!(
        tw_only.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
        vec!["Test Band", "Trade Only Band"],
        "on tw the trade list alone"
    );
}
