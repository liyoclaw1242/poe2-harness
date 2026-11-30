//! The test mini pack.
//!
//! Purpose: give the parser, matcher and query tests a small, fixed pack so they do not depend
//! on a generated pack. It is hand-written for the synthetic fixtures in `tests/fixtures/` and is
//! NOT a data export. Stat ids and texts are the ones the trade site's public stat list
//! publishes; the few mods and bases are typed in by hand.

use appraiser_core::num::Num;
use appraiser_core::pack::{BaseEntry, ModEntry, ModLine, Pack, SpawnWeight, StatEntry};

/// (id, text) pairs. The group is the id prefix; `type` follows it (`augment` for runes, as the
/// stat list labels them).
const STATS: &[(&str, &str)] = &[
    ("explicit.stat_3299347043", "# to maximum Life"),
    ("explicit.stat_1050105434", "# to maximum Mana"),
    ("explicit.stat_4080418644", "# to Strength"),
    ("explicit.stat_3261801346", "# to Dexterity"),
    ("explicit.stat_328541901", "# to Intelligence"),
    ("explicit.stat_3372524247", "#% to Fire Resistance"),
    ("explicit.stat_4220027924", "#% to Cold Resistance"),
    ("explicit.stat_1671376347", "#% to Lightning Resistance"),
    ("explicit.stat_2923486259", "#% to Chaos Resistance"),
    ("explicit.stat_803737631", "# to Accuracy Rating"),
    ("explicit.stat_691932474", "# to Accuracy Rating (Local)"),
    ("explicit.stat_3032590688", "Adds # to # Physical Damage to Attacks"),
    ("explicit.stat_1940865751", "Adds # to # Physical Damage"),
    ("explicit.stat_709508406", "Adds # to # Fire Damage"),
    ("explicit.stat_1509134228", "#% increased Physical Damage"),
    ("explicit.stat_681332047", "#% increased Attack Speed"),
    ("explicit.stat_210067635", "#% increased Attack Speed (Local)"),
    ("explicit.stat_518292764", "#% to Critical Hit Chance"),
    ("explicit.stat_809229260", "# to Armour"),
    ("explicit.stat_3484657501", "# to Armour (Local)"),
    ("explicit.stat_3489782002", "# to maximum Energy Shield"),
    ("explicit.stat_4052037485", "# to maximum Energy Shield (Local)"),
    ("explicit.stat_2144192055", "# to Evasion Rating"),
    ("explicit.stat_53045048", "# to Evasion Rating (Local)"),
    ("explicit.stat_2866361420", "#% increased Armour"),
    ("explicit.stat_1062208444", "#% increased Armour (Local)"),
    ("explicit.stat_2974417149", "#% increased Spell Damage"),
    ("explicit.stat_3639275092", "#% increased Attribute Requirements"),
    ("explicit.stat_1379411836", "# to all Attributes"),
    ("explicit.stat_2897413282", "# to all Attributes"),
    ("explicit.stat_2704225257", "# to Spirit"),
    ("explicit.stat_3981240776", "# to Spirit"),
    ("explicit.stat_92381065", "Monsters deal #% of Damage as Extra Fire"),
    ("explicit.stat_2777224821", "#% increased Quantity of Waystones found in Map"),
    (
        "explicit.stat_1617268696",
        "Burning Enemies you kill have a #% chance to Explode, dealing a tenth of their maximum Life as Fire Damage",
    ),
    ("explicit.stat_3917489142", "#% increased Rarity of Items found"),
    ("explicit.stat_889691035", "#% increased Attack Speed per 10 Dexterity"),
    ("explicit.stat_720908147", "#% increased Attack Speed per 20 Dexterity"),
    ("explicit.stat_680068163", "#% increased Stun Threshold"),
    ("implicit.stat_4220027924", "#% to Cold Resistance"),
    ("implicit.stat_3917489142", "#% increased Rarity of Items found"),
    ("implicit.stat_680068163", "#% increased Stun Threshold"),
    ("implicit.stat_809229260", "# to Armour"),
    ("fractured.stat_691932474", "# to Accuracy Rating (Local)"),
    ("fractured.stat_803737631", "# to Accuracy Rating"),
    ("rune.stat_3372524247", "#% to Fire Resistance"),
    ("enchant.stat_3372524247", "#% to Fire Resistance"),
    ("desecrated.stat_2923486259", "#% to Chaos Resistance"),
];

pub fn stats() -> Vec<StatEntry> {
    STATS
        .iter()
        .map(|(id, text)| {
            let group = id.split('.').next().unwrap_or("");
            StatEntry {
                id: id.to_string(),
                text: text.to_string(),
                kind: if group == "rune" {
                    "augment".into()
                } else {
                    group.into()
                },
                alt_texts: Vec::new(),
            }
        })
        .collect()
}

fn line(text: &str, ranges: &[[f64; 2]]) -> ModLine {
    ModLine {
        text: text.to_string(),
        ranges: ranges.iter().map(|r| [Num(r[0]), Num(r[1])]).collect(),
    }
}

fn weights(tags: &[(&str, i64)]) -> Vec<SpawnWeight> {
    tags.iter()
        .map(|(t, w)| SpawnWeight {
            tag: t.to_string(),
            weight: *w,
        })
        .collect()
}

pub fn mods() -> Vec<ModEntry> {
    let strength = |key: &str, name: &str, level: u32, lo: f64, hi: f64| ModEntry {
        key: key.into(),
        source: "ModItem".into(),
        affix_type: "Suffix".into(),
        affix_name: name.into(),
        group: "Strength".into(),
        level,
        lines: vec![line(&format!("+({lo}-{hi}) to Strength"), &[[lo, hi]])],
        spawn_weights: weights(&[("ring", 1), ("amulet", 1), ("default", 0)]),
        trade_hashes: vec![4080418644],
    };
    vec![
        strength("Strength1", "of the Brute", 1, 5.0, 8.0),
        strength("Strength2", "of the Wrestler", 11, 9.0, 12.0),
        strength("Strength3", "of the Bear", 22, 13.0, 16.0),
        ModEntry {
            key: "AllAttributes1".into(),
            source: "ModItem".into(),
            affix_type: "Suffix".into(),
            affix_name: "of the Clouds".into(),
            group: "AllAttributes".into(),
            level: 1,
            lines: vec![line("+(2-4) to all Attributes", &[[2.0, 4.0]])],
            spawn_weights: weights(&[("amulet", 1), ("default", 0)]),
            trade_hashes: vec![1379411836],
        },
        ModEntry {
            key: "IncreasedLife1".into(),
            source: "ModItem".into(),
            affix_type: "Prefix".into(),
            affix_name: "Hale".into(),
            group: "IncreasedLife".into(),
            level: 1,
            lines: vec![line("+(10-19) to maximum Life", &[[10.0, 19.0]])],
            spawn_weights: weights(&[("ring", 1), ("body_armour", 1), ("default", 0)]),
            trade_hashes: vec![3299347043],
        },
    ]
}

fn base(
    name: &str,
    item_type: &str,
    tags: &[&str],
    implicit: Option<&str>,
    level: u32,
) -> BaseEntry {
    BaseEntry {
        name: name.into(),
        item_type: item_type.into(),
        tags: tags.iter().map(|t| t.to_string()).collect(),
        implicit: implicit.map(str::to_string),
        level,
    }
}

pub fn bases() -> Vec<BaseEntry> {
    vec![
        base(
            "Iron Ring",
            "Ring",
            &["default", "ring"],
            Some("Adds 1 to 4 Physical Damage to Attacks"),
            0,
        ),
        base(
            "Sapphire Ring",
            "Ring",
            &["default", "ring"],
            Some("+(20-30)% to Cold Resistance"),
            0,
        ),
        base(
            "Sapphire",
            "Jewel",
            &["default", "intjewel", "jewel"],
            None,
            0,
        ),
        base("Ruby", "Jewel", &["default", "jewel", "strjewel"], None, 0),
        base(
            "Withered Wand",
            "Wand",
            &["default", "onehand", "wand"],
            None,
            0,
        ),
        base(
            "Gold Amulet",
            "Amulet",
            &["amulet", "default"],
            Some("(12-20)% increased Rarity of Items found"),
            35,
        ),
        base(
            "Sacrificial Regalia",
            "Body Armour",
            &["armour", "body_armour", "default", "str_dex_int_armour"],
            None,
            65,
        ),
        base(
            "Temple Maul",
            "Two Hand Mace",
            &["default", "mace", "two_hand_weapon", "twohand", "weapon"],
            None,
            28,
        ),
        base(
            "Iron Greaves",
            "Boots",
            &["armour", "boots", "default", "str_armour"],
            None,
            11,
        ),
        base(
            "Sectioned Bracers",
            "Gloves",
            &["armour", "default", "dex_armour", "gloves"],
            None,
            60,
        ),
        base(
            "Plate Belt",
            "Belt",
            &["belt", "default"],
            Some("+(140-180) to Armour\nHas (1-3) Charm Slot"),
            24,
        ),
    ]
}

/// The mini pack, indexed.
pub fn mini_pack() -> Pack {
    Pack::new(stats(), mods(), bases())
}
