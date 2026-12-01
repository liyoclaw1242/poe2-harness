//! CF2: quarterstaves are their own class.

use appraiser_core::item::parse;
use appraiser_core::num::Num;
use appraiser_core::pack::{BaseEntry, ModEntry, ModLine, Pack, SpawnWeight};
use appraiser_core::tiers::{class_for_base, infer_tiers};
use appraiser_data::testpack;

fn base(name: &str, sub: Option<&str>, tags: &[&str]) -> BaseEntry {
    BaseEntry {
        name: name.into(),
        item_type: "Staff".into(),
        sub_type: sub.map(str::to_string),
        tags: tags.iter().map(|t| t.to_string()).collect(),
        implicit: None,
        level: 1,
        sig: None,
    }
}

fn str_mod(key: &str, tag: &str) -> ModEntry {
    ModEntry {
        key: key.into(),
        source: "ModItem".into(),
        affix_type: "Suffix".into(),
        affix_name: key.into(),
        group: format!("Str{tag}"),
        level: 1,
        lines: vec![ModLine {
            text: "+(9-12) to Strength".into(),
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
        trade_hashes: vec![4080418644],
    }
}

#[test]
fn cf2_quarterstaff_of_unknown_base_uses_quarterstaff_candidates_only() {
    let q = base(
        "Test Quarterstaff",
        Some("Warstaff"),
        &["default", "warstaff"],
    );
    let st = base("Test Staff", None, &["default", "staff"]);
    assert_eq!(class_for_base(&q), Some("Quarterstaves"));
    assert_eq!(class_for_base(&st), Some("Staves"));
    let mut bases = testpack::bases();
    bases.extend([q, st]);
    let pack = Pack::new(
        testpack::stats(),
        vec![
            str_mod("StrWarstaff1", "warstaff"),
            str_mod("StrStaff1", "staff"),
        ],
        bases,
    );
    let item = parse("Item Class: Quarterstaves\nRarity: Magic\nMystic Staff of the Wrestler\n--------\nItem Level: 40\n--------\n+11 to Strength\n", &pack).unwrap();
    let t = infer_tiers(&item, &pack);
    assert_eq!(t.len(), 1);
    assert!(t[0].base_unknown);
    let keys: Vec<&str> = t[0].candidates.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, vec!["StrWarstaff1"]);
}
