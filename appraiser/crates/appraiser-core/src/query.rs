//! trade2 search request builder (gates Q1–Q9).

use crate::item::Item;
use crate::num::Num;
use crate::stats::ModKind;
use serde_json::{json, Map, Value};

/// Status options the trade site accepts for a search, in the site's order.
pub const STATUS_OPTIONS: [&str; 5] = ["available", "securable", "onlineleague", "online", "any"];
/// Default status: Instant Buyout.
pub const DEFAULT_STATUS: &str = "securable";
/// Rarity choices for a non-unique check (RR3/RR4): `as-copied` follows the item (RR1), the others are
/// the site's `type_filters.rarity` option ids.
pub const RARITY_CHOICES: [&str; 5] = ["as-copied", "normal", "magic", "rare", "nonunique"];
/// Buyout-currency choices (PC1): `any` sends no filter, the others are the site's
/// `trade_filters.filters.price.option` ids.
pub const PRICE_CURRENCIES: [&str; 5] = ["any", "exalted_divine", "exalted", "divine", "chaos"];
/// Default tolerance in percent.
pub const DEFAULT_TOLERANCE_PCT: u32 = 10;

/// Item class → trade category, written by us (Q2).
pub const CATEGORY_TABLE: &[(&str, &str)] = &[
    ("Rings", "accessory.ring"),
    ("Amulets", "accessory.amulet"),
    ("Belts", "accessory.belt"),
    ("Body Armours", "armour.chest"),
    ("Helmets", "armour.helmet"),
    ("Gloves", "armour.gloves"),
    ("Boots", "armour.boots"),
    ("Shields", "armour.shield"),
    ("Bucklers", "armour.buckler"),
    ("Foci", "armour.focus"),
    ("Quivers", "armour.quiver"),
    ("Claws", "weapon.claw"),
    ("Daggers", "weapon.dagger"),
    ("One Hand Swords", "weapon.onesword"),
    ("One Hand Axes", "weapon.oneaxe"),
    ("One Hand Maces", "weapon.onemace"),
    ("Spears", "weapon.spear"),
    ("Flails", "weapon.flail"),
    ("Two Hand Swords", "weapon.twosword"),
    ("Two Hand Axes", "weapon.twoaxe"),
    ("Two Hand Maces", "weapon.twomace"),
    ("Quarterstaves", "weapon.warstaff"),
    ("Talismans", "weapon.talisman"),
    ("Bows", "weapon.bow"),
    ("Crossbows", "weapon.crossbow"),
    ("Wands", "weapon.wand"),
    ("Sceptres", "weapon.sceptre"),
    ("Staves", "weapon.staff"),
    ("Fishing Rods", "weapon.rod"),
    ("Jewels", "jewel"),
    ("Life Flasks", "flask.life"),
    ("Mana Flasks", "flask.mana"),
    ("Charms", "flask.charm"),
    // WT1: waystones and tablets are searched by category, rarity and their filters
    ("Waystones", "map.waystone"),
    ("Tablets", "map.tablet"),
    ("Tablet", "map.tablet"),
];

/// UC1: classes that are not equipment and keep their base-type search.
pub const BASIC_CLASSES: &[&str] = &[
    "Stackable Currency",
    "Skill Gems",
    "Support Gems",
    "Uncut Skill Gems",
    "Uncut Support Gems",
    "Uncut Spirit Gems",
    "Socketable",
    "Omen",
    "Distilled Emotions",
    "Expedition Logbooks",
    "Map Fragments",
    "Pinnacle Keys",
    "Trial Coins",
];

/// Which modifiers become stat filters (Q5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModSelection {
    /// Explicit, fractured and desecrated modifiers that matched unambiguously.
    Default,
    All,
    None,
    /// 1-based indices into the item's modifier list.
    Indices(Vec<usize>),
}

/// How a modifier is searched (ME1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mechanism {
    /// The group the line was copied with (phase-1 behaviour).
    Copied,
    Explicit,
    Fractured,
    Desecrated,
    Crafted,
    Rune,
    /// Any of explicit, fractured, desecrated, crafted (a `count` group).
    Any,
}

/// Property filter names (PF1) and the `equipment_filters` id each one sends.
pub const PROPERTY_FILTERS: [&str; 10] = [
    "dps", "pdps", "edps", "aps", "crit", "ar", "ev", "es", "block", "spirit",
];

#[derive(Clone, Debug)]
pub struct QueryOptions {
    pub status: String,
    pub tolerance_pct: u32,
    pub mods: ModSelection,
    /// `--base`: add the base type to rare and magic queries.
    pub include_base: bool,
    /// Pseudo totals for rare and magic equipment (PS3). The library default is off so that
    /// `QueryOptions::default()` keeps phase-1 bodies; the CLI turns it on unless `--no-pseudo`.
    pub pseudo: bool,
    /// Target realm (RL3 checks).
    pub realm: Realm,
    /// Ids the target realm lists (DR3); `None` means every matched id is searchable.
    pub realm_ids: Option<std::sync::Arc<std::collections::HashSet<String>>>,
    /// Per-modifier mechanisms: `(None, m)` applies to every selected modifier, `(Some(i), m)` to
    /// the 1-based index `i` and wins over a general one.
    pub mechanisms: Vec<(Option<usize>, Mechanism)>,
    /// `--props` names (PF1).
    pub props: Vec<String>,
    /// B11-3: 1-based modifier indices whose tiers all have a single value (no allowance).
    pub fixed_values: Vec<usize>,
    /// `--ilvl-min` (PF3).
    pub ilvl_min: Option<u32>,
    /// `--corrupted yes|no` (PF3).
    pub corrupted: Option<bool>,
    /// RR3/RR4: one of [`RARITY_CHOICES`]; `as-copied` follows the item (RR1).
    pub rarity: String,
    /// RR2: the item-level minimum of a Normal equipment search (on by default).
    pub normal_ilvl: bool,
    /// PC1: one of [`PRICE_CURRENCIES`]; `any` sends nothing.
    pub price_currency: String,
    /// CQ2: `type_filters.quality.min`.
    pub quality_min: Option<u32>,
    /// CQ3: `equipment_filters.total_augment_sockets.min` (all sockets, filled or not).
    pub sockets_min: Option<u32>,
    /// PF2: a minimum typed for a ticked property, replacing the tolerance rule's.
    pub prop_mins: Vec<(String, f64)>,
    /// IL2: the base's item-level cap; RR2's Normal minimum is the smaller of level and cap.
    pub ilvl_cap: Option<u32>,
    /// B12: zh text on the international realm whose names were resolved (a unique identified,
    /// or a stackable matched by id): RL3's refusal does not apply.
    pub zh_resolved: bool,
    /// B12a: the English name of a stackable matched by id, for its base-type search.
    pub english_type: Option<String>,
    /// B12b U5: a unique not recognised: searched by `rarity: unique`, its class's category and
    /// its matched modifiers (no name, no base).
    pub unique_by_mods: bool,
    /// 0.4.1 R2: a zh unique named from the table is searched by its English name with no
    /// `type` (many names sit on more than one base).
    pub unique_name_only: bool,
    /// WT3: a waystone's tier filter (on by default).
    pub map_tier: bool,
    /// WT3: a minimum typed for the tier row (the maximum stays the copied tier).
    pub map_tier_min: Option<u32>,
    /// WP2: ticked waystone property rows: (map filter id, minimum).
    pub map_filters: Vec<(String, f64)>,
    /// WT4: a tablet's uses-remaining row (on by default when the item states its uses).
    pub uses_remaining: bool,
    /// WT4: a minimum typed for the uses row.
    pub uses_min: Option<f64>,
    /// UD2/UD5: ticked unrevealed rows: (`prefix` or `suffix`, minimum count).
    pub unrevealed: Vec<(String, f64)>,
}

/// UD2: the site's pseudo stat for unrevealed desecrated modifiers of a kind.
pub fn unrevealed_id(kind: &str) -> Option<&'static str> {
    match kind {
        "prefix" => Some("pseudo.pseudo_number_of_unrevealed_prefix_mods"),
        "suffix" => Some("pseudo.pseudo_number_of_unrevealed_suffix_mods"),
        _ => None,
    }
}

impl Default for QueryOptions {
    fn default() -> Self {
        QueryOptions {
            status: DEFAULT_STATUS.to_string(),
            tolerance_pct: DEFAULT_TOLERANCE_PCT,
            mods: ModSelection::Default,
            include_base: false,
            pseudo: false,
            realm: Realm::Intl,
            realm_ids: None,
            mechanisms: Vec::new(),
            props: Vec::new(),
            fixed_values: Vec::new(),
            ilvl_min: None,
            corrupted: None,
            rarity: "as-copied".to_string(),
            normal_ilvl: true,
            price_currency: "any".to_string(),
            quality_min: None,
            sockets_min: None,
            prop_mins: Vec::new(),
            ilvl_cap: None,
            zh_resolved: false,
            english_type: None,
            unique_by_mods: false,
            unique_name_only: false,
            map_tier: true,
            map_tier_min: None,
            map_filters: Vec::new(),
            uses_remaining: true,
            uses_min: None,
            unrevealed: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryError {
    InvalidStatus(String),
    InvalidTolerance(u32),
    InvalidModSelection(String),
    ModIndexOutOfRange(usize),
    /// `tw` is accepted from phase 2.
    RealmNotYet(String),
    UnknownRealm(String),
    /// English item text on the TW realm (RL3).
    EnglishOnTw,
    /// Traditional Chinese text on `intl` where an English name would be needed (RL3).
    NeedsEnglishName(String),
    InvalidMechanism(String),
    InvalidProperty(String),
    /// `securable`/`available` on the bulk exchange (BX1).
    InvalidExchangeStatus(String),
    /// RR4: not one of [`RARITY_CHOICES`].
    InvalidRarity(String),
    /// PC4: not one of [`PRICE_CURRENCIES`].
    InvalidPriceCurrency(String),
    Unimplemented,
}

impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QueryError::InvalidStatus(s) => write!(
                f,
                "invalid status '{s}'; use one of: {}",
                STATUS_OPTIONS.join(", ")
            ),
            QueryError::InvalidTolerance(t) => write!(f, "invalid tolerance {t}; use 0..100"),
            QueryError::InvalidModSelection(s) => write!(
                f,
                "invalid --mods value '{s}'; use all, none or a comma list of 1-based indices"
            ),
            QueryError::ModIndexOutOfRange(i) => write!(f, "modifier index {i} is out of range"),
            QueryError::RealmNotYet(r) => write!(
                f,
                "realm '{r}' arrives in phase 2; phase 1 supports the international realm (intl) only"
            ),
            QueryError::UnknownRealm(r) => write!(f, "unknown realm '{r}'; use intl or tw"),
            QueryError::EnglishOnTw => write!(
                f,
                "English item text on the TW realm is refused: whether the TW site accepts English names is unverified; use a Traditional Chinese client or --realm intl"
            ),
            QueryError::NeedsEnglishName(what) => write!(
                f,
                "{what} needs the English name, which is unknown for Traditional Chinese text on the international realm; use --realm tw or an English client"
            ),
            QueryError::InvalidMechanism(m) => write!(
                f,
                "invalid --mechanism '{m}'; use copied, explicit, fractured, desecrated, crafted, rune or any, optionally as <index>=<mechanism>"
            ),
            QueryError::InvalidProperty(p) => write!(
                f,
                "invalid --props name '{p}'; use {}",
                PROPERTY_FILTERS.join(", ")
            ),
            QueryError::InvalidExchangeStatus(s) => write!(
                f,
                "status '{s}' is not offered on the bulk exchange; use online, onlineleague or any"
            ),
            QueryError::InvalidRarity(r) => write!(
                f,
                "invalid rarity '{r}'; use one of: {}",
                RARITY_CHOICES.join(", ")
            ),
            QueryError::InvalidPriceCurrency(c) => write!(
                f,
                "invalid price currency '{c}'; use one of: {}",
                PRICE_CURRENCIES.join(", ")
            ),
            QueryError::Unimplemented => write!(f, "not implemented"),
        }
    }
}

impl std::error::Error for QueryError {}

/// Realm of the request target (Q9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Realm {
    Intl,
    Tw,
}

impl Realm {
    pub fn name(self) -> &'static str {
        match self {
            Realm::Intl => "intl",
            Realm::Tw => "tw",
        }
    }
}

/// `--realm` value.
pub fn parse_realm(s: &str) -> Result<Realm, QueryError> {
    match s {
        "intl" => Ok(Realm::Intl),
        "tw" => Ok(Realm::Tw),
        _ => Err(QueryError::UnknownRealm(s.to_string())),
    }
}

/// `--status` value.
pub fn parse_status(s: &str) -> Result<String, QueryError> {
    if STATUS_OPTIONS.contains(&s) {
        Ok(s.to_string())
    } else {
        Err(QueryError::InvalidStatus(s.to_string()))
    }
}

/// RR4: a rarity choice.
pub fn parse_rarity(s: &str) -> Result<String, QueryError> {
    if RARITY_CHOICES.contains(&s) {
        Ok(s.to_string())
    } else {
        Err(QueryError::InvalidRarity(s.to_string()))
    }
}

/// PC4: a buyout-currency choice.
pub fn parse_price_currency(s: &str) -> Result<String, QueryError> {
    if PRICE_CURRENCIES.contains(&s) {
        Ok(s.to_string())
    } else {
        Err(QueryError::InvalidPriceCurrency(s.to_string()))
    }
}

/// `--mods` value: `all`, `none` or `1,3,4`.
pub fn parse_mod_selection(s: &str) -> Result<ModSelection, QueryError> {
    let t = s.trim();
    match t {
        "all" => return Ok(ModSelection::All),
        "none" => return Ok(ModSelection::None),
        _ => {}
    }
    let bad = || QueryError::InvalidModSelection(s.to_string());
    let mut out = Vec::new();
    for part in t.split(',') {
        let n: usize = part.trim().parse().map_err(|_| bad())?;
        if n == 0 {
            return Err(bad());
        }
        out.push(n);
    }
    Ok(ModSelection::Indices(out))
}

/// Bounds of one stat filter. Both `None` means presence only.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Option<Num>,
    pub max: Option<Num>,
}

/// Q6 as revised by B11: the **allowance** rounds down, so a tolerance worth less than one step
/// allows nothing. Integer stats: `a = floor(|v|·t)`; fractional: `a = floor(|v|·t·100)/100`;
/// `v > 0` → `min = v − a`, `v < 0` → `max = v + a`; `v = 0` or `t = 100%` → presence only;
/// `t = 0` → the value itself. Arithmetic in integer hundredths.
pub fn filter_bounds(v: f64, tolerance_pct: u32) -> Bounds {
    let t = tolerance_pct.min(100) as i64;
    if v == 0.0 || t == 100 {
        return Bounds {
            min: None,
            max: None,
        };
    }
    let vh = (v * 100.0).round() as i64;
    let integer = vh % 100 == 0;
    // |v|·t in 1/10000 of a unit
    let scaled = vh.abs() * t;
    let allowance = if integer {
        scaled.div_euclid(10_000) * 100
    } else {
        scaled.div_euclid(100)
    };
    let bound = (vh - vh.signum() * allowance) as f64 / 100.0;
    if v > 0.0 {
        Bounds {
            min: Some(Num(bound)),
            max: None,
        }
    } else {
        Bounds {
            min: None,
            max: Some(Num(bound)),
        }
    }
}

/// The bound of a value that cannot vary (B11-3): the value itself.
pub fn exact_bounds(v: f64) -> Bounds {
    filter_bounds(v, 0)
}

/// One stat filter as sent, for display.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct FilterRow {
    /// 1-based index into the item's modifiers.
    pub index: usize,
    pub id: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<Num>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<Num>,
}

/// A built request body.
#[derive(Clone, Debug)]
pub struct BuiltQuery {
    pub body: Value,
    /// A basic query: `type` only (Q4).
    pub basic: bool,
    pub filters: Vec<FilterRow>,
    /// Notes for the user, e.g. a requested modifier that cannot become a filter.
    pub notes: Vec<String>,
    /// The same notes as messages for the tray (F1-4), in the same order.
    pub messages: Vec<crate::msg::Msg>,
    /// Pseudo filters, sent first (PS3).
    pub pseudo: Vec<PseudoRow>,
    /// Modifiers absorbed into a pseudo total: (1-based index, pseudo id) (PS4).
    pub absorbed: Vec<(usize, String)>,
    /// `count` groups for `--mechanism any` (ME3).
    pub count_groups: Vec<CountGroup>,
    /// UC1: the copied class when it is not in the category table (searched without one).
    pub unknown_class: Option<String>,
    /// Property filters sent (PF1).
    pub props: Vec<PropRow>,
    /// B12a: a Traditional Chinese stackable matched by id whose English name is unknown (the
    /// international static list is not cached): the body names no item, so it must never be
    /// sent as an item search. The bulk exchange (by id) is unaffected.
    pub needs_english_name: bool,
}

/// One pseudo filter.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct PseudoRow {
    pub id: String,
    pub sum: Num,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<Num>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<Num>,
}

/// One `count` group of `--mechanism any`.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct CountGroup {
    pub index: usize,
    pub ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<Num>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<Num>,
}

/// One property filter.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct PropRow {
    pub name: String,
    pub value: Num,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<Num>,
}

impl BuiltQuery {
    /// Compact JSON with top-level keys `query`, `sort` in that order.
    pub fn to_compact(&self) -> String {
        serde_json::to_string(&self.body).unwrap_or_default()
    }
}

/// The trade category of an item class, if the table has one.
pub fn category_for_class(class: &str) -> Option<&'static str> {
    CATEGORY_TABLE
        .iter()
        .find(|(c, _)| *c == class)
        .map(|(_, cat)| *cat)
}

fn default_selected(kind: ModKind) -> bool {
    matches!(
        kind,
        ModKind::Explicit | ModKind::Fractured | ModKind::Desecrated
    )
}

/// `--mechanism` value: `<m>` or `<index>=<m>`.
pub fn parse_mechanism(s: &str) -> Result<(Option<usize>, Mechanism), QueryError> {
    let bad = || QueryError::InvalidMechanism(s.to_string());
    let (index, name) = match s.split_once('=') {
        Some((i, m)) => {
            let i: usize = i.trim().parse().map_err(|_| bad())?;
            if i == 0 {
                return Err(bad());
            }
            (Some(i), m.trim())
        }
        None => (None, s.trim()),
    };
    let m = match name {
        "copied" => Mechanism::Copied,
        "explicit" => Mechanism::Explicit,
        "fractured" => Mechanism::Fractured,
        "desecrated" => Mechanism::Desecrated,
        "crafted" => Mechanism::Crafted,
        "rune" => Mechanism::Rune,
        "any" => Mechanism::Any,
        _ => return Err(bad()),
    };
    Ok((index, m))
}

/// `--props` value: a comma list of `PROPERTY_FILTERS` names.
pub fn parse_props(s: &str) -> Result<Vec<String>, QueryError> {
    let mut out = Vec::new();
    for p in s.split(',').map(str::trim) {
        if !PROPERTY_FILTERS.contains(&p) {
            return Err(QueryError::InvalidProperty(p.to_string()));
        }
        if !out.iter().any(|x: &String| x == p) {
            out.push(p.to_string());
        }
    }
    Ok(out)
}

fn property<'a>(item: &'a Item, name: &str) -> Option<&'a crate::item::Property> {
    item.properties.iter().find(|p| p.name == name)
}

/// Sum of the means of the min-max pairs of a damage property.
fn damage_mean(item: &Item, name: &str) -> Option<f64> {
    let p = property(item, name)?;
    let v: Vec<f64> = p.values.iter().map(|n| n.0).collect();
    if v.len() < 2 {
        return None;
    }
    Some(
        v.chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| (c[0] + c[1]) / 2.0)
            .sum(),
    )
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// PF2: the value of a property filter from the parsed properties (damage rounded to 0.1).
pub fn property_value(item: &Item, name: &str) -> Option<f64> {
    let first = |p: &str| {
        property(item, p)
            .and_then(|x| x.values.first())
            .map(|n| n.0)
    };
    let aps = first("Attacks per Second");
    let ele = || -> Option<f64> {
        let parts: Vec<f64> = ["Fire Damage", "Cold Damage", "Lightning Damage"]
            .iter()
            .filter_map(|n| damage_mean(item, n))
            .collect();
        if parts.is_empty() {
            damage_mean(item, "Elemental Damage")
        } else {
            Some(parts.iter().sum())
        }
    };
    match name {
        "pdps" => Some(round1(damage_mean(item, "Physical Damage")? * aps?)),
        "edps" => Some(round1(ele()? * aps?)),
        "dps" => {
            let a = aps?;
            let phys = damage_mean(item, "Physical Damage");
            let e = ele();
            let chaos = damage_mean(item, "Chaos Damage");
            if phys.is_none() && e.is_none() && chaos.is_none() {
                return None;
            }
            Some(round1(
                (phys.unwrap_or(0.0) + e.unwrap_or(0.0) + chaos.unwrap_or(0.0)) * a,
            ))
        }
        "aps" => aps,
        "crit" => first("Critical Hit Chance"),
        "ar" => first("Armour"),
        "ev" => first("Evasion Rating"),
        "es" => first("Energy Shield"),
        "block" => first("Block chance"),
        "spirit" => first("Spirit"),
        _ => None,
    }
}

fn mechanism_for(opts: &QueryOptions, index: usize) -> Mechanism {
    opts.mechanisms
        .iter()
        .find(|(i, _)| *i == Some(index))
        .or_else(|| opts.mechanisms.iter().find(|(i, _)| i.is_none()))
        .map(|(_, m)| *m)
        .unwrap_or(Mechanism::Copied)
}

fn group_of(m: Mechanism) -> Option<&'static str> {
    match m {
        Mechanism::Explicit => Some("explicit"),
        Mechanism::Fractured => Some("fractured"),
        Mechanism::Desecrated => Some("desecrated"),
        Mechanism::Crafted => Some("crafted"),
        Mechanism::Rune => Some("rune"),
        Mechanism::Copied | Mechanism::Any => None,
    }
}

fn filter_json(id: &str, b: &Bounds) -> Value {
    let mut f = Map::new();
    f.insert("id".into(), json!(id));
    let mut v = Map::new();
    if let Some(m) = b.min {
        v.insert("min".into(), json!(m));
    }
    if let Some(m) = b.max {
        v.insert("max".into(), json!(m));
    }
    if !v.is_empty() {
        f.insert("value".into(), Value::Object(v));
    }
    Value::Object(f)
}

/// Builds the search request body for an item.
pub fn build_query(item: &Item, opts: &QueryOptions) -> Result<BuiltQuery, QueryError> {
    use crate::lang::Language;
    use crate::msg::Msg;
    use crate::pseudo;
    let status = parse_status(&opts.status)?;
    let rarity_choice = parse_rarity(&opts.rarity)?;
    let price_currency = parse_price_currency(&opts.price_currency)?;
    if opts.tolerance_pct > 100 {
        return Err(QueryError::InvalidTolerance(opts.tolerance_pct));
    }
    if let ModSelection::Indices(ix) = &opts.mods {
        if let Some(bad) = ix.iter().find(|i| **i == 0 || **i > item.modifiers.len()) {
            return Err(QueryError::ModIndexOutOfRange(*bad));
        }
    }
    let zh = item.language == Some(Language::ZhTw);
    let rarity = item.rarity.as_deref().unwrap_or("");
    let class = item.item_class.as_deref().unwrap_or("");
    let category = category_for_class(class);
    let unique = rarity == "Unique";
    // RR2: a Normal item of an equipment class is searched by its base, rarity and level
    // UC1: an English class the table does not know, on an item with modifiers, is searched by
    // its modifiers without a category (the zh path already did; one rule for both now)
    let english_unknown = category.is_none()
        && item.item_class.is_some()
        && !BASIC_CLASSES.contains(&class)
        && item.waystone_tier.is_none()
        && matches!(rarity, "Rare" | "Magic" | "Normal");
    let zh_unknown = zh && item.item_class.is_none();
    let unknown_class = if english_unknown {
        Some(class.to_string())
    } else if zh_unknown && matches!(rarity, "Rare" | "Magic" | "Normal") {
        Some(item.item_class_text.clone().unwrap_or_else(|| "?".into()))
    } else {
        None
    };
    let map_item = crate::endgame::is_map_item(item);
    let normal = rarity == "Normal" && (category.is_some() || english_unknown);
    let equipment = normal
        || (matches!(rarity, "Rare" | "Magic")
            && (category.is_some() || english_unknown || zh_unknown));
    let mut notes = Vec::new();

    // RL3
    match (opts.realm, zh) {
        (Realm::Tw, false) => return Err(QueryError::EnglishOnTw),
        (Realm::Intl, true) if opts.zh_resolved || opts.unique_by_mods => {}
        (Realm::Intl, true) => {
            let what = if unique && item.unidentified {
                Some("an unidentified unique")
            } else if unique {
                Some("a unique")
            } else if !equipment {
                Some("this kind of item (currency, gem or other base-type search)")
            } else if normal {
                Some("a normal item (base-type search)")
            } else if opts.include_base {
                Some("--base")
            } else {
                None
            };
            if let Some(w) = what {
                return Err(QueryError::NeedsEnglishName(w.to_string()));
            }
        }
        _ => {}
    }
    let mut messages: Vec<Msg> = Vec::new();
    if let Some(class) = unknown_class.as_deref().filter(|_| equipment || zh_unknown) {
        notes.push(format!(
            "unknown item class '{class}': searched without a category, so results may include other item kinds"
        ));
        messages.push(Msg::new("note.unknown_class").p("class", class));
    }
    let realm_ok = |id: &str| opts.realm_ids.as_ref().is_none_or(|s| s.contains(id));

    let mut query = Map::new();
    query.insert("status".into(), json!({ "option": status }));
    let mut type_filters = Map::new();
    let mut misc_filters = Map::new();
    let mut map_filters = Map::new();
    let mut equipment_filters = Map::new();
    let mut basic = false;
    let mut needs_english_name = false;

    if unique && opts.unique_by_mods {
        // U5: rarity unique, the class's category, and the modifiers below
        type_filters.insert("rarity".into(), json!({ "option": "unique" }));
        if let Some(cat) = category {
            type_filters.insert("category".into(), json!({ "option": cat }));
        }
    } else if unique {
        if !item.unidentified {
            if let Some(n) = &item.name {
                query.insert("name".into(), json!(n));
            }
        } else {
            type_filters.insert("rarity".into(), json!({ "option": "unique" }));
        }
        if let Some(b) = item.base_type.as_ref().filter(|_| !opts.unique_name_only) {
            query.insert("type".into(), json!(b));
        }
    } else if equipment {
        if opts.include_base || normal {
            if let Some(b) = &item.base_type {
                query.insert("type".into(), json!(b));
            }
        }
        if let Some(cat) = category {
            type_filters.insert("category".into(), json!({ "option": cat }));
        }
        // RR1: the copied rarity decides (Magic → magic, Normal → normal, Rare → nonunique);
        // RR3: a choice for this check overrides it, with the site's ids
        let option = match rarity_choice.as_str() {
            "as-copied" => match rarity {
                "Magic" => "magic",
                "Normal" => "normal",
                _ => "nonunique",
            },
            other => other,
        };
        type_filters.insert("rarity".into(), json!({ "option": option }));
        if normal && opts.normal_ilvl && !map_item {
            if let Some(l) = item.item_level {
                // IL2: above the base's cap an item level buys nothing
                let min = opts.ilvl_cap.map_or(l, |c| l.min(c));
                type_filters.insert("ilvl".into(), json!({ "min": min }));
            }
        }
    } else {
        basic = true;
        needs_english_name = opts.zh_resolved && opts.english_type.is_none();
        // B12a: a stackable matched by id searches by its English name
        if let Some(b) = opts
            .english_type
            .as_ref()
            .or(item.base_type.as_ref().filter(|_| !opts.zh_resolved))
        {
            query.insert("type".into(), json!(b));
        }
        if rarity == "Gem" {
            if let Some(l) = item.gem_level {
                misc_filters.insert("gem_level".into(), json!({ "min": l }));
            }
        }
        if let Some(t) = item.waystone_tier {
            map_filters.insert("map_tier".into(), json!({ "min": t, "max": t }));
        }
    }

    // RR4: a rarity choice on a unique or a base-type search is not sent; say so
    if rarity_choice != "as-copied" && (unique || !equipment) {
        notes.push(
            "the rarity choice does not apply to this item (a unique or a base-type search); it is not sent"
                .to_string(),
        );
        messages.push(Msg::new("note.rarity_not_applied"));
    }

    // pseudo totals (PS)
    let mut pseudo_rows = Vec::new();
    let mut absorbed: Vec<(usize, String)> = Vec::new();
    if opts.pseudo && equipment && !unique {
        let mut sums: std::collections::HashMap<&str, f64> = std::collections::HashMap::new();
        for m in &item.modifiers {
            let Some(v) = m.stat.as_ref().and_then(|s| s.value) else {
                continue;
            };
            for (pid, w) in &m.pseudo {
                let key = if pseudo::ELEMENTS.contains(&pid.as_str()) {
                    pseudo::TOTAL_ELEMENTAL
                } else {
                    pseudo::EMIT_ORDER
                        .iter()
                        .find(|e| **e == pid.as_str())
                        .copied()
                        .unwrap_or("")
                };
                if !key.is_empty() {
                    *sums.entry(key).or_insert(0.0) += v.0 * w;
                }
            }
        }
        for pid in pseudo::EMIT_ORDER {
            let sum = sums.get(pid).copied().unwrap_or(0.0);
            if sum == 0.0 || !realm_ok(pid) {
                continue;
            }
            let b = filter_bounds(sum, opts.tolerance_pct);
            pseudo_rows.push(PseudoRow {
                id: pid.to_string(),
                sum: Num(sum),
                min: b.min,
                max: b.max,
            });
        }
        for (i, m) in item.modifiers.iter().enumerate() {
            let hit = m.pseudo.iter().find_map(|(pid, _)| {
                let key = if pseudo::ELEMENTS.contains(&pid.as_str()) {
                    pseudo::TOTAL_ELEMENTAL
                } else {
                    pid.as_str()
                };
                pseudo_rows
                    .iter()
                    .find(|r| r.id == key)
                    .map(|r| r.id.clone())
            });
            if let Some(pid) = hit {
                absorbed.push((i + 1, pid));
            }
        }
    }

    // stat filters (not for basic queries)
    let mut rows = Vec::new();
    let mut count_groups = Vec::new();
    if !basic {
        for (i, m) in item.modifiers.iter().enumerate() {
            let index = i + 1;
            let is_absorbed = absorbed.iter().any(|(a, _)| *a == index);
            let selected = match &opts.mods {
                ModSelection::Default => {
                    // WT3: a waystone is first of all its tier; its modifiers start unticked
                    (!unique || opts.unique_by_mods)
                        && default_selected(m.kind)
                        && !is_absorbed
                        && !crate::endgame::is_waystone(item)
                }
                ModSelection::All => true,
                ModSelection::None => false,
                ModSelection::Indices(ix) => ix.contains(&index),
            };
            if !selected {
                continue;
            }
            let Some(stat) = &m.stat else {
                if matches!(opts.mods, ModSelection::Indices(_)) {
                    if m.candidates.is_empty() {
                        notes.push(format!(
                            "modifier [{index}] has no trade stat; it is not used as a filter"
                        ));
                        messages.push(Msg::new("note.no_trade_stat").p("index", index));
                    } else {
                        let c = m.candidates.join(" | ");
                        notes.push(format!(
                            "modifier [{index}] is ambiguous ({c}); it is not used as a filter"
                        ));
                        messages.push(Msg::new("note.ambiguous").p("index", index).p("ids", c));
                    }
                }
                continue;
            };
            let bounds = match stat.value {
                // B11-3: a modifier whose tiers all have a single value gets no allowance
                Some(v) if opts.fixed_values.contains(&index) => exact_bounds(v.0),
                Some(v) => filter_bounds(v.0, opts.tolerance_pct),
                None => Bounds {
                    min: None,
                    max: None,
                },
            };
            let rest = stat.id.split_once('.').map(|(_, r)| r).unwrap_or("");
            let available =
                |id: &str| (id == stat.id || m.mech_ids.iter().any(|x| x == id)) && realm_ok(id);
            let mechanism = mechanism_for(opts, index);
            let id = match mechanism {
                Mechanism::Copied => stat.id.clone(),
                Mechanism::Any => {
                    let ids: Vec<String> = ["explicit", "fractured", "desecrated", "crafted"]
                        .iter()
                        .map(|g| format!("{g}.{rest}"))
                        .filter(|id| available(id))
                        .collect();
                    match ids.len() {
                        0 => {
                            notes.push(format!("modifier [{index}] is not searchable under any mechanism on this realm"));
                            messages.push(Msg::new("note.not_searchable_any").p("index", index));
                            continue;
                        }
                        1 => ids[0].clone(),
                        _ => {
                            count_groups.push(CountGroup {
                                index,
                                ids,
                                min: bounds.min,
                                max: bounds.max,
                            });
                            continue;
                        }
                    }
                }
                named => {
                    let g = group_of(named).unwrap_or("explicit");
                    let id = format!("{g}.{rest}");
                    if !available(&id) {
                        notes.push(format!(
                            "modifier [{index}] is not searchable as {g}; it is not sent"
                        ));
                        messages.push(
                            Msg::new("note.not_searchable_as")
                                .p("index", index)
                                .k("group", &format!("mech.{g}")),
                        );
                        continue;
                    }
                    id
                }
            };
            if !realm_ok(&id) {
                notes.push(format!(
                    "modifier [{index}] is not searchable on this realm; it is not sent"
                ));
                messages.push(Msg::new("note.not_searchable_realm").p("index", index));
                continue;
            }
            rows.push(FilterRow {
                index,
                id,
                text: m.lines.join(" "),
                min: bounds.min,
                max: bounds.max,
            });
        }
    }
    let mut groups = Vec::new();
    let mut and: Vec<Value> = pseudo_rows
        .iter()
        .map(|r| {
            filter_json(
                &r.id,
                &Bounds {
                    min: r.min,
                    max: r.max,
                },
            )
        })
        .collect();
    and.extend(rows.iter().map(|r| {
        filter_json(
            &r.id,
            &Bounds {
                min: r.min,
                max: r.max,
            },
        )
    }));
    // UD2: ticked unrevealed rows; WT4: a tablet's remaining uses (pseudo stats, `and` group)
    if equipment && !unique {
        for (kind, min) in &opts.unrevealed {
            if let Some(id) = unrevealed_id(kind).filter(|id| realm_ok(id)) {
                and.push(json!({ "id": id, "value": { "min": Num(*min) } }));
            }
        }
        if crate::endgame::is_tablet(item) && opts.uses_remaining {
            let id = crate::item::USES_REMAINING_ID;
            if let Some(u) = item.uses_remaining.filter(|_| realm_ok(id)) {
                let min = opts.uses_min.unwrap_or(f64::from(u));
                and.push(json!({ "id": id, "value": { "min": Num(min) } }));
            }
        }
    }
    if !and.is_empty() {
        groups.push(json!({ "type": "and", "filters": and }));
    }
    for g in &count_groups {
        let filters: Vec<Value> = g
            .ids
            .iter()
            .map(|id| {
                filter_json(
                    id,
                    &Bounds {
                        min: g.min,
                        max: g.max,
                    },
                )
            })
            .collect();
        groups.push(json!({ "type": "count", "value": { "min": 1 }, "filters": filters }));
    }
    if !groups.is_empty() {
        query.insert("stats".into(), Value::Array(groups));
    }

    // WT3: the waystone tier row; WP2: ticked property rows (map filters)
    if equipment && map_item {
        if let Some(t) = item.waystone_tier.filter(|_| opts.map_tier) {
            let min = opts.map_tier_min.unwrap_or(t).min(t);
            map_filters.insert("map_tier".into(), json!({ "min": min, "max": t }));
        }
        for (id, min) in &opts.map_filters {
            if crate::endgame::MAP_FILTERS.contains(&id.as_str()) {
                map_filters.insert(id.clone(), json!({ "min": Num(*min) }));
            }
        }
    }

    // property and item filters (PF)
    let mut props = Vec::new();
    for name in &opts.props {
        match property_value(item, name) {
            Some(v) => {
                let mut b = filter_bounds(v, opts.tolerance_pct);
                // PF2: a minimum typed in the panel replaces the tolerance rule's
                if let Some((_, m)) = opts.prop_mins.iter().find(|(n, _)| n == name) {
                    b.min = Some(Num(*m));
                }
                let mut f = Map::new();
                if let Some(m) = b.min {
                    f.insert("min".into(), json!(m));
                }
                if !f.is_empty() {
                    equipment_filters.insert(name.clone(), Value::Object(f));
                }
                props.push(PropRow {
                    name: name.clone(),
                    value: Num(v),
                    min: b.min,
                });
            }
            None => {
                notes.push(format!("the item has no property for --props {name}"));
                messages.push(Msg::new("note.no_property").p("name", name));
            }
        }
    }
    if let Some(l) = opts.ilvl_min {
        type_filters.insert("ilvl".into(), json!({ "min": l }));
    }
    // CQ2, CQ3: quality, and all sockets filled or not (the site's "total" socket filter)
    if let Some(q) = opts.quality_min {
        type_filters.insert("quality".into(), json!({ "min": q }));
    }
    if let Some(s) = opts.sockets_min {
        equipment_filters.insert("total_augment_sockets".into(), json!({ "min": s }));
    }
    if let Some(c) = opts.corrupted {
        misc_filters.insert(
            "corrupted".into(),
            json!({ "option": if c { "true" } else { "false" } }),
        );
    }

    // PC1: the buyout currency, absent for `any`
    let mut trade_filters = Map::new();
    if price_currency != "any" {
        trade_filters.insert("price".into(), json!({ "option": price_currency }));
    }
    let mut filters = Map::new();
    for (name, group) in [
        ("type_filters", type_filters),
        ("misc_filters", misc_filters),
        ("map_filters", map_filters),
        ("equipment_filters", equipment_filters),
        ("trade_filters", trade_filters),
    ] {
        if !group.is_empty() {
            filters.insert(name.into(), json!({ "filters": group }));
        }
    }
    if !filters.is_empty() {
        query.insert("filters".into(), Value::Object(filters));
    }
    let body = json!({ "query": query, "sort": { "price": "asc" } });
    Ok(BuiltQuery {
        body,
        basic,
        filters: rows,
        notes,
        messages,
        pseudo: pseudo_rows,
        absorbed,
        count_groups,
        props,
        unknown_class: unknown_class.filter(|_| equipment),
        needs_english_name,
    })
}
