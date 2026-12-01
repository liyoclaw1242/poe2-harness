//! Client languages and their strings (gates RL2, ZH1–ZH6).
//!
//! The Traditional Chinese client strings below are facts of the game client that no official
//! endpoint publishes. They were taken, and only these, from Exiled Exchange 2's `cmn-Hant`
//! client strings (MIT; see NOTICE.md), keyed by our own names. The increased/reduced and
//! more/less words and the "to" of two-value lines come from the TW trade site's own stat list,
//! and the item-class names from the TW site's `data/filters` category labels (both official).

use serde::{Deserialize, Serialize};

/// Language of a copied item text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "en")]
    En,
    #[serde(rename = "zh-TW")]
    ZhTw,
}

/// The strings the parser reads, per language. Keys on the right are the canonical English ones
/// used by the rest of the code.
pub struct ClientStrings {
    pub item_class: &'static str,
    pub rarity: &'static str,
    /// Copied rarity word → canonical English word.
    pub rarities: &'static [(&'static str, &'static str)],
    pub corrupted: &'static str,
    pub unidentified: &'static str,
    pub mirrored: &'static str,
    pub note: &'static str,
    /// Heading of the old multi-line requirements block, if the client has one.
    pub requirements_block: Option<&'static str>,
    /// Requirement words: level, str, dex, int.
    pub req_words: [&'static str; 4],
    /// Copied `Key:` → canonical English key.
    pub data_keys: &'static [(&'static str, &'static str)],
    /// Advanced-copy header words → canonical affix type.
    pub header_words: &'static [(&'static str, &'static str)],
    /// The word after the affix type in an advanced header ("Modifier"; none in zh).
    pub header_modifier_word: Option<&'static str>,
    /// Tier and rank labels in advanced headers, up to the number.
    pub tier_labels: [&'static str; 2],
    /// Word pairs swapped for M2 / ZH4.
    pub word_pairs: [(&'static str, &'static str); 2],
    /// Joins the two numbers of a two-value line in a lookup key (M4).
    pub two_value_join: &'static str,
    /// UD1: the lines of an unrevealed desecrated prefix and suffix.
    pub unrevealed: [&'static str; 2],
}

const EN_DATA_KEYS: &[(&str, &str)] = &[
    ("Quality", "Quality"),
    ("Armour", "Armour"),
    ("Evasion Rating", "Evasion Rating"),
    ("Energy Shield", "Energy Shield"),
    ("Ward", "Ward"),
    ("Block chance", "Block chance"),
    ("Physical Damage", "Physical Damage"),
    ("Fire Damage", "Fire Damage"),
    ("Cold Damage", "Cold Damage"),
    ("Lightning Damage", "Lightning Damage"),
    ("Chaos Damage", "Chaos Damage"),
    ("Elemental Damage", "Elemental Damage"),
    ("Critical Hit Chance", "Critical Hit Chance"),
    ("Attacks per Second", "Attacks per Second"),
    ("Reload Time", "Reload Time"),
    ("Spirit", "Spirit"),
    ("Level", "Level"),
    ("Stack Size", "Stack Size"),
    ("Item Level", "Item Level"),
    ("Requires", "Requires"),
    ("Str", "Str"),
    ("Dex", "Dex"),
    ("Int", "Int"),
    ("Sockets", "Sockets"),
    ("Waystone Tier", "Waystone Tier"),
    ("Item Quantity", "Item Quantity"),
    ("Item Rarity", "Item Rarity"),
    ("Monster Pack Size", "Monster Pack Size"),
    ("Monster Level", "Monster Level"),
    ("Area Level", "Area Level"),
    ("Revives Available", "Revives Available"),
    ("Cost", "Cost"),
    ("Mana Cost", "Mana Cost"),
    ("Cast Time", "Cast Time"),
    ("Cooldown Time", "Cooldown Time"),
    ("Charm Slots", "Charm Slots"),
    ("Limited to", "Limited to"),
    ("Radius", "Radius"),
    ("Weapon Range", "Weapon Range"),
    ("Reservation", "Reservation"),
    ("Lasts", "Lasts"),
    ("Recovers", "Recovers"),
    ("Consumes", "Consumes"),
    ("Currently has", "Currently has"),
];

pub const EN: ClientStrings = ClientStrings {
    item_class: "Item Class:",
    rarity: "Rarity:",
    rarities: &[
        ("Normal", "Normal"),
        ("Magic", "Magic"),
        ("Rare", "Rare"),
        ("Unique", "Unique"),
        ("Gem", "Gem"),
        ("Currency", "Currency"),
    ],
    corrupted: "Corrupted",
    unidentified: "Unidentified",
    mirrored: "Mirrored",
    note: "Note:",
    requirements_block: Some("Requirements:"),
    req_words: ["Level", "Str", "Dex", "Int"],
    data_keys: EN_DATA_KEYS,
    header_words: &[],
    header_modifier_word: Some("Modifier"),
    tier_labels: ["(Tier: ", "(Rank: "],
    word_pairs: [("increased", "reduced"), ("more", "less")],
    two_value_join: "# to #",
    unrevealed: ["Desecrated Prefix", "Desecrated Suffix"],
};

/// Traditional Chinese client strings (Exiled Exchange 2 `cmn-Hant`, MIT), except
/// `word_pairs` and `two_value_join`, read off the TW trade site's stat list.
pub const ZH_TW: ClientStrings = ClientStrings {
    item_class: "物品種類:",
    rarity: "稀有度:",
    rarities: &[
        ("中", "Normal"),
        ("魔法", "Magic"),
        ("稀有", "Rare"),
        ("傳奇", "Unique"),
        ("寶石", "Gem"),
        ("通貨", "Currency"),
    ],
    corrupted: "已汙染",
    unidentified: "未鑑定",
    mirrored: "已複製",
    note: "備註:",
    requirements_block: None,
    req_words: ["等級", "力量", "敏捷", "智慧"],
    data_keys: &[
        ("品質", "Quality"),
        ("護甲值", "Armour"),
        ("閃避值", "Evasion Rating"),
        ("能量護盾", "Energy Shield"),
        ("格擋機率", "Block chance"),
        ("物理傷害", "Physical Damage"),
        ("火焰傷害", "Fire Damage"),
        ("冰冷傷害", "Cold Damage"),
        ("閃電傷害", "Lightning Damage"),
        ("元素傷害", "Elemental Damage"),
        ("暴擊率", "Critical Hit Chance"),
        ("每秒攻擊次數", "Attacks per Second"),
        ("重新裝填時間", "Reload Time"),
        ("精魂", "Spirit"),
        ("等級", "Level"),
        ("堆疊數量", "Stack Size"),
        ("物品等級", "Item Level"),
        ("需求", "Requires"),
        ("插槽", "Sockets"),
        ("換界石階級", "Waystone Tier"),
        ("護符欄位", "Charm Slots"),
        ("賦予技能", "Grants Skill"),
        ("區域等級", "Area Level"),
    ],
    header_words: &[
        ("前綴", "Prefix"),
        ("後綴", "Suffix"),
        ("固定詞綴", "Implicit"),
        ("傳奇詞綴", "Unique"),
        ("附魔", "Enchant"),
        ("已工藝", "Crafted"),
        ("已破裂", "Fractured"),
        ("已褻瀆", "Desecrated"),
    ],
    header_modifier_word: None,
    tier_labels: ["(階層：", "(階級："],
    word_pairs: [("增加", "減少"), ("更多", "更少")],
    two_value_join: "#至#",
    unrevealed: ["褻瀆前綴", "褻瀆後綴"],
};

/// Line suffixes naming the modifier kind. The clients copy them in English in every language
/// (as Exiled Exchange 2's parser also assumes), so the zh table uses the same strings.
pub const MARKERS: [(&str, crate::stats::ModKind); 6] = [
    (" (implicit)", crate::stats::ModKind::Implicit),
    (" (rune)", crate::stats::ModKind::Rune),
    (" (enchant)", crate::stats::ModKind::Enchant),
    (" (fractured)", crate::stats::ModKind::Fractured),
    (" (desecrated)", crate::stats::ModKind::Desecrated),
    (" (crafted)", crate::stats::ModKind::Crafted),
];

impl Language {
    pub fn strings(self) -> &'static ClientStrings {
        match self {
            Language::En => &EN,
            Language::ZhTw => &ZH_TW,
        }
    }
}

/// Canonical English item classes the code knows (the class table's right-hand side).
pub const CANONICAL_CLASSES: &[&str] = &[
    "Rings",
    "Amulets",
    "Belts",
    "Body Armours",
    "Helmets",
    "Gloves",
    "Boots",
    "Shields",
    "Bucklers",
    "Foci",
    "Quivers",
    "Claws",
    "Daggers",
    "One Hand Swords",
    "One Hand Axes",
    "One Hand Maces",
    "Spears",
    "Flails",
    "Two Hand Swords",
    "Two Hand Axes",
    "Two Hand Maces",
    "Quarterstaves",
    "Talismans",
    "Bows",
    "Crossbows",
    "Wands",
    "Sceptres",
    "Staves",
    "Fishing Rods",
    "Jewels",
    "Life Flasks",
    "Mana Flasks",
    "Charms",
    "Stackable Currency",
    "Skill Gems",
    "Support Gems",
    "Waystones",
    "Tablets",
];

/// zh item class → canonical English class, from the TW site's `data/filters` category labels
/// matched by category id. Classes whose label is not a plain class name (jewels, currency)
/// are left out; such items get `item_class: null` and a note (ZH6).
pub const ZH_CLASSES: &[(&str, &str)] = &[
    ("戒指", "Rings"),
    ("項鍊", "Amulets"),
    ("腰帶", "Belts"),
    ("胸甲", "Body Armours"),
    ("頭盔", "Helmets"),
    ("手套", "Gloves"),
    ("鞋子", "Boots"),
    ("盾", "Shields"),
    ("輕盾", "Bucklers"),
    ("法器", "Foci"),
    ("箭袋", "Quivers"),
    ("爪", "Claws"),
    ("匕首", "Daggers"),
    ("單手劍", "One Hand Swords"),
    ("單手斧", "One Hand Axes"),
    ("單手錘", "One Hand Maces"),
    ("長鋒", "Spears"),
    ("鏈錘", "Flails"),
    ("雙手劍", "Two Hand Swords"),
    ("雙手斧", "Two Hand Axes"),
    ("雙手錘", "Two Hand Maces"),
    ("細杖", "Quarterstaves"),
    ("魔符", "Talismans"),
    ("弓", "Bows"),
    ("十字弓", "Crossbows"),
    ("法杖", "Wands"),
    ("權杖", "Sceptres"),
    ("長杖", "Staves"),
    ("釣竿", "Fishing Rods"),
    ("生命藥劑", "Life Flasks"),
    ("魔力藥劑", "Mana Flasks"),
    ("護符", "Charms"),
    ("技能寶石", "Skill Gems"),
    ("輔助寶石", "Support Gems"),
    ("換界石", "Waystones"),
    ("碑牌", "Tablets"),
];

/// Detects the language from the `Rarity:` key of the header section (RL2).
pub fn detect(text: &str) -> Option<Language> {
    let header = text.split("--------").next().unwrap_or("");
    [Language::En, Language::ZhTw].into_iter().find(|l| {
        header
            .lines()
            .any(|line| line.trim().starts_with(l.strings().rarity))
    })
}

/// Canonical English class for a copied class string in the given language.
pub fn canonical_class(lang: Language, text: &str) -> Option<&'static str> {
    match lang {
        Language::En => CANONICAL_CLASSES.iter().find(|c| **c == text).copied(),
        Language::ZhTw => ZH_CLASSES.iter().find(|(z, _)| *z == text).map(|(_, c)| *c),
    }
}
