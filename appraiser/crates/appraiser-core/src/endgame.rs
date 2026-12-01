//! Round 5 WT/WP: waystones and tablets. WP1 maps a copied property name to a trade-site map
//! filter; what the game calls those lines in copied text is partly assumed, so every entry
//! says where it comes from, and a line the table does not know is shown and never searched.

use crate::item::Item;
use crate::lang::Language;

/// The uses-remaining row (WT4), a target of the table besides the map filters.
pub const USES_ROW: &str = "uses_remaining";

/// The site's map filters a property line can become (`map_filters`), in the site's order.
pub const MAP_FILTERS: [&str; 8] = [
    "map_packsize",
    "map_magic_monsters",
    "map_iir",
    "map_rare_monsters",
    "map_revives",
    "map_bonus",
    "map_gold",
    "map_experience",
];

/// Where a table entry comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The site's own filter label (`data/filters`, `map_filters`) in that language.
    SiteLabel,
    /// A name the game is believed to write; unconfirmed until a real copy is checked (WP4).
    Assumed,
}

/// WP1: (language, copied property name, target, source). Chinese entries are the TW site's
/// filter labels only.
pub const PROPERTY_TABLE: &[(Language, &str, &str, Source)] = &[
    (
        Language::En,
        "Waystone Packsize",
        "map_packsize",
        Source::SiteLabel,
    ),
    (
        Language::En,
        "Monster Effectiveness",
        "map_magic_monsters",
        Source::SiteLabel,
    ),
    (Language::En, "Waystone IIR", "map_iir", Source::SiteLabel),
    (
        Language::En,
        "Monster Rarity",
        "map_rare_monsters",
        Source::SiteLabel,
    ),
    (
        Language::En,
        "Waystone Revives",
        "map_revives",
        Source::SiteLabel,
    ),
    (
        Language::En,
        "Waystone Drop Chance",
        "map_bonus",
        Source::SiteLabel,
    ),
    (Language::En, "Waystone Gold", "map_gold", Source::SiteLabel),
    (
        Language::En,
        "Waystone Experience",
        "map_experience",
        Source::SiteLabel,
    ),
    (
        Language::En,
        "Revives Available",
        "map_revives",
        Source::Assumed,
    ),
    (
        Language::En,
        "Monster Pack Size",
        "map_packsize",
        Source::Assumed,
    ),
    (Language::En, "Item Rarity", "map_iir", Source::Assumed),
    (
        Language::En,
        "Rare Monsters",
        "map_rare_monsters",
        Source::Assumed,
    ),
    (
        Language::En,
        "Magic Monsters",
        "map_magic_monsters",
        Source::Assumed,
    ),
    (Language::En, "Uses Remaining", USES_ROW, Source::Assumed),
    (
        Language::ZhTw,
        "換界石怪物群大小",
        "map_packsize",
        Source::SiteLabel,
    ),
    (
        Language::ZhTw,
        "怪物效用",
        "map_magic_monsters",
        Source::SiteLabel,
    ),
    (
        Language::ZhTw,
        "換界石物品稀有度",
        "map_iir",
        Source::SiteLabel,
    ),
    (
        Language::ZhTw,
        "怪物稀有度",
        "map_rare_monsters",
        Source::SiteLabel,
    ),
    (
        Language::ZhTw,
        "換界石復活次數",
        "map_revives",
        Source::SiteLabel,
    ),
    (
        Language::ZhTw,
        "換界石掉落機率",
        "map_bonus",
        Source::SiteLabel,
    ),
    (
        Language::ZhTw,
        "換界石金幣數量",
        "map_gold",
        Source::SiteLabel,
    ),
    (
        Language::ZhTw,
        "換界石經驗值獲取",
        "map_experience",
        Source::SiteLabel,
    ),
];

/// The table's target for a copied property name, if it has one.
pub fn target_of(lang: Language, name: &str) -> Option<&'static str> {
    PROPERTY_TABLE
        .iter()
        .find(|(l, n, _, _)| *l == lang && *n == name)
        .map(|(_, _, t, _)| *t)
}

/// WT1: a waystone or a tablet.
pub fn is_map_item(item: &Item) -> bool {
    matches!(
        item.item_class.as_deref(),
        Some("Waystones" | "Tablets" | "Tablet")
    )
}

pub fn is_waystone(item: &Item) -> bool {
    item.item_class.as_deref() == Some("Waystones")
}

pub fn is_tablet(item: &Item) -> bool {
    matches!(item.item_class.as_deref(), Some("Tablets" | "Tablet"))
}

/// One property line of a waystone or tablet, bound to a filter or not (WP2, WP3).
#[derive(Clone, Debug, PartialEq)]
pub struct BoundLine {
    pub name: String,
    pub text: String,
    pub value: Option<f64>,
    /// The map filter (or the uses row) it becomes; `None`: shown under "not used".
    pub target: Option<&'static str>,
}

/// WP2/WP3/WP4: every property line of a waystone or tablet with its binding. Lines that only
/// restate what the search already uses (tier, item level) are not property lines here.
pub fn bind(item: &Item) -> Vec<BoundLine> {
    if !is_map_item(item) {
        return Vec::new();
    }
    let lang = item.language.unwrap_or(Language::En);
    item.property_lines
        .iter()
        .map(|p| BoundLine {
            name: p.name.clone(),
            text: p.text.clone(),
            value: p.value,
            target: target_of(lang, &p.name).filter(|_| p.value.is_some()),
        })
        .collect()
}
