//! Loop round 2, section (m), in the core: UC1–UC3, UC5 (the request) and UL1–UL2 (the counts).
mod common;
use appraiser_core::query::{build_query, QueryOptions};
use appraiser_data::testpack;
use common::*;
use serde_json::{json, Value};

/// UC1's synthetic rare: an English class the category table does not know.
pub const UNKNOWN_RARE: &str = "Item Class: Brand New Things\nRarity: Rare\nOdd Thing\nNovel Base\n--------\nItem Level: 70\n--------\n+11 to Strength\n+52 to maximum Life\n";
pub const UNKNOWN_NORMAL: &str =
    "Item Class: Brand New Things\nRarity: Normal\nNovel Base\n--------\nItem Level: 33\n";

fn tf(b: &Value, k: &str) -> Value {
    b["query"]["filters"]["type_filters"]["filters"][k].clone()
}

#[test]
fn uc1_unknown_class_rare_searches_its_modifiers_without_a_category() {
    let pack = testpack::mini_pack();
    let item = parse_ok(UNKNOWN_RARE, &pack);
    let b = build_query(&item, &QueryOptions::default()).unwrap();
    assert!(!b.basic, "not a base-type-only search");
    assert_eq!(tf(&b.body, "category"), Value::Null);
    assert_eq!(tf(&b.body, "rarity"), json!({ "option": "nonunique" }));
    assert!(
        b.body["query"].get("type").is_none(),
        "no base type by default"
    );
    assert_eq!(b.filters.len(), 2, "both modifiers are stat filters");
    assert_eq!(b.unknown_class.as_deref(), Some("Brand New Things"));
    assert!(b.messages.iter().any(|m| m.key == "note.unknown_class"));
    assert!(
        b.notes.iter().any(|n| n.contains("other item kinds")),
        "{:?}",
        b.notes
    );
}

#[test]
fn uc2_the_base_tick_adds_the_copied_base_line() {
    let pack = testpack::mini_pack();
    let item = parse_ok(UNKNOWN_RARE, &pack);
    let o = QueryOptions {
        include_base: true,
        ..Default::default()
    };
    let b = build_query(&item, &o).unwrap().body;
    assert_eq!(b["query"]["type"], "Novel Base");
}

#[test]
fn uc3_unknown_class_normal_keeps_the_rr2_search() {
    let pack = testpack::mini_pack();
    let item = parse_ok(UNKNOWN_NORMAL, &pack);
    let b = build_query(&item, &QueryOptions::default()).unwrap();
    assert!(!b.basic);
    assert_eq!(b.body["query"]["type"], "Novel Base");
    assert_eq!(tf(&b.body, "rarity"), json!({ "option": "normal" }));
    assert_eq!(tf(&b.body, "ilvl"), json!({ "min": 33 }));
    assert_eq!(tf(&b.body, "category"), Value::Null);
}

#[test]
fn uc1_known_non_equipment_classes_are_unchanged() {
    // a gem and a currency keep their base-type searches (round 5 WT1: a waystone no longer)
    let pack = testpack::mini_pack();
    for f in ["gem", "currency_stack"] {
        let b = build_query(&fixture(f, &pack), &QueryOptions::default()).unwrap();
        assert!(b.basic, "{f}");
        assert_eq!(b.unknown_class, None, "{f}");
    }
}

#[test]
fn ul1_ul2_line_counts_ignore_flavour_and_trigger_the_patch_day_rule() {
    let pack = testpack::mini_pack();
    // a unique with four flavour lines: nothing counted, no note
    let unique = "Item Class: Rings\nRarity: Unique\nTest Band\nSapphire Ring\n--------\nItem Level: 70\n--------\n+24% to Cold Resistance (implicit)\n--------\n+52 to maximum Life\n--------\nA ring of old\nforged in the dark\nby hands unknown\nfor none to hold\n";
    let c = parse_ok(unique, &pack).line_counts();
    assert_eq!(c.unmatched(), 0, "{c:?}");
    assert!(!c.patch_day());
    // a rare with three of four lines unknown: the note
    let rare = "Item Class: Rings\nRarity: Rare\nGloom Loop\nSapphire Ring\n--------\nItem Level: 79\n--------\n+11 to Strength\nGrants a brand new effect\nAnother unknown power of 5\nYet another 12% novelty\n";
    let c = parse_ok(rare, &pack).line_counts();
    assert_eq!((c.understood, c.total), (1, 4), "{c:?}");
    assert!(c.patch_day());
    // one unknown line of four: counted, no note
    let one = "Item Class: Rings\nRarity: Rare\nGloom Loop\nSapphire Ring\n--------\nItem Level: 79\n--------\n+11 to Strength\n+52 to maximum Life\n+28 to maximum Mana\nGrants a brand new effect\n";
    let c = parse_ok(one, &pack).line_counts();
    assert_eq!((c.understood, c.total), (3, 4));
    assert!(!c.patch_day());
}
