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
    ("implicit.stat_4220027924", "#% to Cold Resistance"),
    ("implicit.stat_3917489142", "#% increased Rarity of Items found"),
    ("implicit.stat_809229260", "# to Armour"),
    ("fractured.stat_691932474", "# to Accuracy Rating (Local)"),
    ("fractured.stat_803737631", "# to Accuracy Rating"),
    ("desecrated.stat_803737631", "# to Accuracy Rating"),
    ("rune.stat_3372524247", "#% to Fire Resistance"),
    ("enchant.stat_3372524247", "#% to Fire Resistance"),
    ("desecrated.stat_2923486259", "#% to Chaos Resistance"),
    ("explicit.stat_2901986750", "#% to all Elemental Resistances"),
    ("explicit.stat_2915988346", "#% to Fire and Cold Resistances"),
    ("pseudo.pseudo_total_elemental_resistance", "+#% total Elemental Resistance"),
    ("pseudo.pseudo_total_chaos_resistance", "+#% total to Chaos Resistance"),
    ("pseudo.pseudo_total_life", "+# total maximum Life"),
    ("pseudo.pseudo_total_mana", "+# total maximum Mana"),
    ("pseudo.pseudo_total_strength", "+# total to Strength"),
    ("pseudo.pseudo_total_dexterity", "+# total to Dexterity"),
    ("pseudo.pseudo_total_intelligence", "+# total to Intelligence"),
    // round 5: unrevealed modifiers, tablet uses, waystone and tablet modifiers
    ("pseudo.pseudo_number_of_unrevealed_prefix_mods", "# Unrevealed Prefix Modifiers"),
    ("pseudo.pseudo_number_of_unrevealed_suffix_mods", "# Unrevealed Suffix Modifiers"),
    ("pseudo.pseudo_number_of_uses_remaining", "# uses remaining (Tablets)"),
    ("explicit.stat_3350944114", "Delirium Fog in Area dissipates #% faster"),
];

/// Second texts the stat list gives for an id (WT2: "… in Area" and "… in Map").
const ALT_TEXTS: &[(&str, &str)] = &[(
    "explicit.stat_3350944114",
    "Delirium Fog in Map dissipates #% faster",
)];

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
                alt_texts: ALT_TEXTS
                    .iter()
                    .filter(|(i, _)| i == id)
                    .map(|(_, t)| t.to_string())
                    .collect(),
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
        sub_type: None,
        tags: tags.iter().map(|t| t.to_string()).collect(),
        implicit: implicit.map(str::to_string),
        level,
        sig: None,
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
        // 0.4.1 R7: the rings of F2 (Andvarius and Thief's Torment share a line)
        base(
            "Gold Ring",
            "Ring",
            &["default", "ring"],
            Some("(6-15)% increased Rarity of Items found"),
            20,
        ),
        base(
            "Emerald Ring",
            "Ring",
            &["default", "ring"],
            Some("+(120-160) to Accuracy Rating"),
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

/// B12b test uniques: the phase-2 amulet twin with its lines, a ring, and a decoy amulet that
/// shares one line with it (synthetic; written for these tests); 0.4.1 adds two rings.
pub fn uniques() -> Vec<appraiser_core::pack::UniqueEntry> {
    let u = |name: &str, base: &str, implicits: usize, lines: &[&str]| {
        appraiser_core::pack::UniqueEntry {
            name: name.into(),
            base_type: base.into(),
            league: None,
            source: None,
            lines: lines.iter().map(|l| l.to_string()).collect(),
            implicits,
        }
    };
    vec![
        u(
            "Hollow Choir",
            "Gold Amulet",
            1,
            &[
                "(12-20)% increased Rarity of Items found",
                "+(15-25) to Intelligence",
                "+(30-50) to maximum Mana",
                "+(20-30)% to Lightning Resistance",
            ],
        ),
        u(
            "Decoy Choir",
            "Gold Amulet",
            0,
            &["+(30-50) to maximum Mana", "+(40-60) to maximum Life"],
        ),
        u(
            "Test Band",
            "Sapphire Ring",
            0,
            &["+(40-60) to maximum Life"],
        ),
        // 0.4.1 R7: the owner's report (F2): a zh Andvarius ties with Thief's Torment on its
        // modifiers; lines as the 1.0 pack's uniques.json gives them
        u(
            "Andvarius",
            "Gold Ring",
            1,
            &[
                "(6-15)% increased Rarity of Items found",
                "(50-70)% increased Rarity of Items found",
                "+10 to Dexterity",
                "-20% to all Elemental Resistances",
            ],
        ),
        u(
            "Thief's Torment",
            "Emerald Ring",
            1,
            &[
                "+(120-160) to Accuracy Rating",
                "(30-40)% increased Rarity of Items found",
                "+(10-15)% to all Elemental Resistances",
                "Gain 25 Life per Enemy Hit with Attacks",
                "Can't use other Rings",
                "Gain 15 Mana per Enemy Hit with Attacks",
                "50% reduced Duration of Curses on you",
            ],
        ),
    ]
}

/// The mini pack with [`uniques`].
pub fn mini_pack_with_uniques() -> Pack {
    mini_pack().with_uniques(uniques())
}

/// Traditional Chinese stat list for the zh fixtures: ids and texts as the TW site's public stat
/// list publishes them (at most 70 entries). Hand-written, not a data export.
const ZH_STATS: &[(&str, &str)] = &[
    ("implicit.stat_4220027924", "#%冰冷抗性"),
    ("implicit.stat_3917489142", "增加#%找到的物品稀有度"),
    ("explicit.stat_803737631", "#命中值"),
    ("explicit.stat_691932474", "#命中值 (部分)"),
    ("explicit.stat_3032590688", "攻擊附加#至#物理傷害"),
    ("explicit.stat_3299347043", "#最大生命"),
    ("explicit.stat_1050105434", "#最大魔力"),
    ("explicit.stat_4080418644", "#點力量"),
    ("explicit.stat_3372524247", "#%火焰抗性"),
    ("explicit.stat_1671376347", "#%閃電抗性"),
    ("rune.stat_3372524247", "#%火焰抗性"),
    ("explicit.stat_3484657501", "#護甲值 (部分)"),
    ("explicit.stat_809229260", "#護甲值"),
    ("explicit.stat_4052037485", "#最大能量護盾 (部分)"),
    ("explicit.stat_3489782002", "#最大能量護盾"),
    ("explicit.stat_1062208444", "增加#%護甲值 (部分)"),
    ("explicit.stat_2866361420", "增加#%護甲值"),
    ("explicit.stat_4220027924", "#%冰冷抗性"),
    ("explicit.stat_2923486259", "#%混沌抗性"),
    ("fractured.stat_691932474", "#命中值 (部分)"),
    ("fractured.stat_803737631", "#命中值"),
    ("explicit.stat_1509134228", "增加#%物理傷害"),
    ("explicit.stat_1940865751", "附加#至#物理傷害"),
    ("explicit.stat_709508406", "附加#至#火焰傷害"),
    ("explicit.stat_210067635", "增加#%攻擊速度 (部分)"),
    ("explicit.stat_681332047", "增加#%攻擊速度"),
    ("explicit.stat_518292764", "#%暴擊率"),
    ("explicit.stat_2974417149", "增加#%法術傷害"),
    ("explicit.stat_328541901", "#點智慧"),
    (
        "explicit.stat_1617268696",
        "你擊殺的燃燒敵人有#%機率爆炸，造成等同於其最大生命十分之一的火焰傷害",
    ),
    ("explicit.stat_3639275092", "增加#%能力值需求"),
    ("explicit.stat_644456512", "減少#%藥劑充能使用"),
    ("explicit.stat_1379411836", "#點全部能力值"),
    ("explicit.stat_2897413282", "#點全部能力值"),
    (
        "pseudo.pseudo_number_of_unrevealed_prefix_mods",
        "#未揭露前綴",
    ),
    (
        "pseudo.pseudo_number_of_unrevealed_suffix_mods",
        "#未揭露後綴",
    ),
    (
        "pseudo.pseudo_number_of_uses_remaining",
        "# 次剩餘使用次數（碑牌）",
    ),
    ("explicit.stat_2777224821", "增加#%地圖內找到的換界石數量"),
    (
        "explicit.stat_92381065",
        "怪物造成等同於傷害#%的額外火焰傷害",
    ),
    ("explicit.stat_3350944114", "增加#%地圖內的譫妄迷霧消散速度"),
];

pub fn zh_stats() -> Vec<StatEntry> {
    ZH_STATS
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

/// The mini pack with the zh list loaded.
pub fn mini_pack_zh() -> Pack {
    mini_pack().with_zh_stats(zh_stats())
}

/// Mini static table (at most 40 entries): (realm, group, id, text), texts as each realm's
/// public `data/static` list publishes them.
pub const STATIC: &[(&str, &str, &str, &str)] = &[
    ("intl", "Currency", "chaos", "Chaos Orb"),
    ("intl", "Currency", "exalted", "Exalted Orb"),
    ("intl", "Currency", "divine", "Divine Orb"),
    ("intl", "Currency", "regal", "Regal Orb"),
    ("intl", "Currency", "alch", "Orb of Alchemy"),
    // the Remnant reward panel (docs/research/2026-12-05-appraiser-remnant-pricing.md, phase 0)
    ("intl", "Currency", "bauble", "Glassblower's Bauble"),
    ("intl", "Verisium", "cyclonic-alloy", "Cyclonic Alloy"),
    ("intl", "Verisium", "expansive-alloy", "Expansive Alloy"),
    (
        "intl",
        "Fragments",
        "primary-calamity-fragment",
        "Primary Calamity Fragment",
    ),
    (
        "intl",
        "Fragments",
        "secondary-calamity-fragment",
        "Secondary Calamity Fragment",
    ),
    (
        "intl",
        "Fragments",
        "tertiary-calamity-fragment",
        "Tertiary Calamity Fragment",
    ),
    (
        "intl",
        "Essences",
        "essence-of-the-body",
        "Essence of the Body",
    ),
    // the holdings ("I have") picker (docs/research/2026-12-07-appraiser-holdings-pricing.md, HP3)
    ("intl", "Currency", "aug", "Orb of Augmentation"),
    ("intl", "Verisium", "runic-alloy", "Runic Alloy"),
    ("intl", "Verisium", "verisium", "Verisium"),
    (
        "intl",
        "Runes",
        "lady-hestras-rune-of-winter",
        "Lady Hestra's Rune of Winter",
    ),
    (
        "intl",
        "Ritual",
        "omen-of-refreshment",
        "Omen of Refreshment",
    ),
    (
        "intl",
        "Vaal",
        "xopecs-soul-core-of-power",
        "Xopec's Soul Core of Power",
    ),
    ("tw", "Currency", "chaos", "混沌石"),
    ("tw", "Currency", "exalted", "崇高石"),
    ("tw", "Currency", "divine", "神聖石"),
    ("tw", "Currency", "regal", "富豪石"),
    ("tw", "Currency", "alch", "點金石"),
    ("tw", "Currency", "bauble", "玻璃彈珠"),
    ("tw", "Verisium", "cyclonic-alloy", "氣旋合金"),
    ("tw", "Verisium", "expansive-alloy", "延展合金"),
    (
        "tw",
        "Fragments",
        "primary-calamity-fragment",
        "第一災厄碎片",
    ),
    // the holdings picker (HP3)
    ("tw", "Currency", "aug", "增幅石"),
    ("tw", "Verisium", "runic-alloy", "符文合金"),
    ("tw", "Verisium", "verisium", "維里西姆"),
    (
        "tw",
        "Runes",
        "lady-hestras-rune-of-winter",
        "赫絲緹菈女士的寒冬符文",
    ),
    ("tw", "Ritual", "omen-of-refreshment", "刷新之兆"),
    ("tw", "Vaal", "soul-core-of-tacati", "特卡蒂靈魂核心"),
    ("tw", "Essences", "essence-of-the-body", "肉體精髓"),
    ("tw", "Abyss", "preserved-jawbone", "保存良好的顎骨"),
    // the list's own entry for the uncut skill gems: a level-qualified cell is never priced as it
    ("tw", "UncutGems", "sep", "未切割的技能寶石"),
];

/// The mini static table of one realm.
pub fn static_entries(realm: &str) -> Vec<appraiser_core::exchange::StaticEntry> {
    STATIC
        .iter()
        .filter(|(r, ..)| *r == realm)
        .map(|(_, g, id, text)| appraiser_core::exchange::StaticEntry {
            id: id.to_string(),
            text: text.to_string(),
            group: g.to_string(),
        })
        .collect()
}
