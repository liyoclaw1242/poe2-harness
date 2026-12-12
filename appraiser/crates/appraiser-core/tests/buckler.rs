//! Round 2 (PoB 1.0 data): bucklers are `type = "Shield"` with the `buckler` tag in PoB, so the
//! base → class paths (unique identification, item-level caps) must class them as Bucklers;
//! Prospero's Coin is a base type with no class. Synthetic bases and uniques, written here.

use appraiser_core::identify::{identify_by_stats, UniqueMatch};
use appraiser_core::item::parse;
use appraiser_core::num::Num;
use appraiser_core::pack::{BaseEntry, ModEntry, ModLine, Pack, SpawnWeight, UniqueEntry};
use appraiser_core::tiers::{class_for_base, ilvl_cap, NO_CLASS_TYPES};
use appraiser_data::testpack;

fn base(name: &str, item_type: &str, sub: Option<&str>, tags: &[&str]) -> BaseEntry {
    BaseEntry {
        name: name.into(),
        item_type: item_type.into(),
        sub_type: sub.map(str::to_string),
        tags: tags.iter().map(|t| t.to_string()).collect(),
        implicit: None,
        level: 1,
        sig: None,
    }
}

fn buckler() -> BaseEntry {
    // as PoB 1.0's Leather Buckler: Evasion shield with the buckler tag
    base(
        "Test Buckler",
        "Shield",
        Some("Evasion"),
        &[
            "armour",
            "buckler",
            "default",
            "dex_armour",
            "dex_shield",
            "shield",
        ],
    )
}

fn shield() -> BaseEntry {
    base(
        "Test Tower Shield",
        "Shield",
        Some("Armour"),
        &["armour", "default", "shield", "str_armour", "str_shield"],
    )
}

#[test]
fn r2_a_buckler_tagged_shield_is_a_buckler_other_shields_stay_shields() {
    assert_eq!(class_for_base(&buckler()), Some("Bucklers"));
    assert_eq!(class_for_base(&shield()), Some("Shields"));
    // PoB 1.0's Golden Shield: no sub-type, no buckler tag
    assert_eq!(
        class_for_base(&base("Test Golden Shield", "Shield", None, &["shield"])),
        Some("Shields")
    );
}

#[test]
fn r2_prospero_coin_has_no_class_and_is_listed() {
    let coin = base("Prospero's Coin", "Prospero's Coin", None, &["default"]);
    assert_eq!(class_for_base(&coin), None);
    assert!(NO_CLASS_TYPES.contains(&"Prospero's Coin"));
}

#[test]
fn r2_a_unique_on_a_buckler_base_is_identified_as_a_buckler() {
    let mut bases = testpack::bases();
    bases.push(buckler());
    let unique = UniqueEntry {
        name: "Test Buckler Unique".into(),
        base_type: "Test Buckler".into(),
        league: None,
        source: None,
        lines: vec![
            "+(15-25) to Intelligence".into(),
            "+(30-50) to maximum Mana".into(),
            "+(20-30)% to Lightning Resistance".into(),
        ],
        implicits: 0,
    };
    let pack = Pack::new(testpack::stats(), testpack::mods(), bases).with_uniques(vec![unique]);
    assert_eq!(pack.unique_stats()[0].len(), 3, "{:?}", pack.unique_stats());
    let ids: Vec<&str> = pack.unique_stats()[0].iter().map(String::as_str).collect();
    let r = identify_by_stats("Bucklers", &ids, &pack);
    assert!(
        matches!(&r, UniqueMatch::Identified(c) if c.name == "Test Buckler Unique"),
        "{r:?}"
    );
}

#[test]
fn r2_a_buckler_of_unknown_base_takes_the_buckler_bases_item_level_cap() {
    let m = |key: &str, tag: &str, level: u32| ModEntry {
        key: key.into(),
        source: "ModItem".into(),
        affix_type: "Suffix".into(),
        affix_name: key.into(),
        group: format!("Dex{key}"),
        level,
        lines: vec![ModLine {
            text: "+(9-12) to Dexterity".into(),
            ranges: vec![[Num(9.0), Num(12.0)]],
        }],
        spawn_weights: vec![
            SpawnWeight {
                tag: tag.into(),
                weight: 1,
            },
            SpawnWeight {
                tag: "default".into(),
                weight: 0,
            },
        ],
        trade_hashes: vec![3261801346],
    };
    let mut bases = testpack::bases();
    bases.extend([buckler(), shield()]);
    let pack = Pack::new(
        testpack::stats(),
        vec![
            m("DexBuckler", "dex_shield", 33),
            m("StrShield", "str_shield", 70),
        ],
        bases,
    );
    let item = parse(
        "Item Class: Bucklers\nRarity: Magic\nUnheard Buckler of the Lynx\n--------\nItem Level: 40\n--------\n+11 to Dexterity\n",
        &pack,
    )
    .unwrap();
    assert_eq!(ilvl_cap(&item, &pack), Some(33));
}

#[test]
fn r2_an_identified_buckler_is_searched_in_the_buckler_category() {
    use appraiser_core::query::{build_query, QueryOptions};
    let mut bases = testpack::bases();
    bases.push(buckler());
    let pack = Pack::new(testpack::stats(), testpack::mods(), bases);
    let item = parse(
        "Item Class: Bucklers\nRarity: Rare\nGale Guard\nTest Buckler\n--------\nItem Level: 40\n--------\n+25 to maximum Mana\n",
        &pack,
    )
    .unwrap();
    assert_eq!(item.item_class.as_deref(), Some("Bucklers"));
    let q = build_query(&item, &QueryOptions::default()).expect("query");
    assert_eq!(
        q.body["query"]["filters"]["type_filters"]["filters"]["category"]["option"],
        "armour.buckler",
        "{}",
        q.to_compact()
    );
    // instant buyout stays the default
    assert_eq!(q.body["query"]["status"]["option"], "securable");
}
