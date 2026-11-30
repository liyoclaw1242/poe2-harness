//! trade2 search request builder (gates Q1–Q9).

use crate::item::Item;
use crate::num::Num;
use crate::stats::ModKind;
use serde_json::{json, Map, Value};

/// Status options the trade site accepts for a search, in the site's order.
pub const STATUS_OPTIONS: [&str; 5] = ["available", "securable", "onlineleague", "online", "any"];
/// Default status: Instant Buyout.
pub const DEFAULT_STATUS: &str = "securable";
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

#[derive(Clone, Debug)]
pub struct QueryOptions {
    pub status: String,
    pub tolerance_pct: u32,
    pub mods: ModSelection,
    /// `--base`: add the base type to rare and magic queries.
    pub include_base: bool,
}

impl Default for QueryOptions {
    fn default() -> Self {
        QueryOptions {
            status: DEFAULT_STATUS.to_string(),
            tolerance_pct: DEFAULT_TOLERANCE_PCT,
            mods: ModSelection::Default,
            include_base: false,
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
            QueryError::UnknownRealm(r) => write!(f, "unknown realm '{r}'; phase 1 accepts intl"),
        }
    }
}

impl std::error::Error for QueryError {}

/// Realm of the request target (Q9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Realm {
    Intl,
}

/// `--realm` value.
pub fn parse_realm(s: &str) -> Result<Realm, QueryError> {
    match s {
        "intl" => Ok(Realm::Intl),
        "tw" => Err(QueryError::RealmNotYet(s.to_string())),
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

/// Q6: value range for a value `v` and a tolerance in percent.
pub fn filter_bounds(v: f64, tolerance_pct: u32) -> Bounds {
    let none = Bounds {
        min: None,
        max: None,
    };
    let t = tolerance_pct.min(100) as i64;
    if v == 0.0 || t == 100 {
        return none;
    }
    if t == 0 {
        return if v > 0.0 {
            Bounds {
                min: Some(Num(v)),
                max: None,
            }
        } else {
            Bounds {
                min: None,
                max: Some(Num(v)),
            }
        };
    }
    // integer hundredths so binary floating point cannot move a bound
    let vh = (v * 100.0).round() as i64;
    let integer = vh % 100 == 0;
    let scaled = vh * (100 - t); // value * (1 - t) in 1/10000
    if v > 0.0 {
        let b = if integer {
            (scaled.div_euclid(10_000).max(1) * 100) as f64 / 100.0
        } else {
            scaled.div_euclid(100).max(1) as f64 / 100.0
        };
        Bounds {
            min: Some(Num(b)),
            max: None,
        }
    } else {
        let ceil = |a: i64, d: i64| -((-a).div_euclid(d));
        let b = if integer {
            (ceil(scaled, 10_000).min(-1) * 100) as f64 / 100.0
        } else {
            ceil(scaled, 100).min(-1) as f64 / 100.0
        };
        Bounds {
            min: None,
            max: Some(Num(b)),
        }
    }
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

/// Builds the search request body for an item.
pub fn build_query(item: &Item, opts: &QueryOptions) -> Result<BuiltQuery, QueryError> {
    let status = parse_status(&opts.status)?;
    if opts.tolerance_pct > 100 {
        return Err(QueryError::InvalidTolerance(opts.tolerance_pct));
    }
    if let ModSelection::Indices(ix) = &opts.mods {
        if let Some(bad) = ix.iter().find(|i| **i == 0 || **i > item.modifiers.len()) {
            return Err(QueryError::ModIndexOutOfRange(*bad));
        }
    }
    let rarity = item.rarity.as_deref().unwrap_or("");
    let class = item.item_class.as_deref().unwrap_or("");
    let category = category_for_class(class);
    let unique = rarity == "Unique";
    let equipment = matches!(rarity, "Rare" | "Magic") && category.is_some();

    let mut query = Map::new();
    query.insert("status".into(), json!({ "option": status }));
    let mut type_filters = Map::new();
    let mut misc_filters = Map::new();
    let mut basic = false;

    if unique {
        if !item.unidentified {
            if let Some(n) = &item.name {
                query.insert("name".into(), json!(n));
            }
        } else {
            type_filters.insert("rarity".into(), json!({ "option": "unique" }));
        }
        if let Some(b) = &item.base_type {
            query.insert("type".into(), json!(b));
        }
    } else if equipment {
        if opts.include_base {
            if let Some(b) = &item.base_type {
                query.insert("type".into(), json!(b));
            }
        }
        if let Some(cat) = category {
            type_filters.insert("category".into(), json!({ "option": cat }));
        }
        type_filters.insert("rarity".into(), json!({ "option": "nonunique" }));
    } else {
        basic = true;
        if let Some(b) = &item.base_type {
            query.insert("type".into(), json!(b));
        }
        if rarity == "Gem" {
            if let Some(l) = item.gem_level {
                misc_filters.insert("gem_level".into(), json!({ "min": l }));
            }
        }
    }

    // stat filters (not for basic queries)
    let mut rows = Vec::new();
    let mut notes = Vec::new();
    if !basic {
        for (i, m) in item.modifiers.iter().enumerate() {
            let index = i + 1;
            let selected = match &opts.mods {
                ModSelection::Default => !unique && default_selected(m.kind),
                ModSelection::All => true,
                ModSelection::None => false,
                ModSelection::Indices(ix) => ix.contains(&index),
            };
            if !selected {
                continue;
            }
            let Some(stat) = &m.stat else {
                if matches!(opts.mods, ModSelection::Indices(_)) {
                    notes.push(if m.candidates.is_empty() {
                        format!("modifier [{index}] has no trade stat; it is not used as a filter")
                    } else {
                        format!(
                            "modifier [{index}] is ambiguous ({}); it is not used as a filter",
                            m.candidates.join(" | ")
                        )
                    });
                }
                continue;
            };
            let bounds = match stat.value {
                Some(v) => filter_bounds(v.0, opts.tolerance_pct),
                None => Bounds {
                    min: None,
                    max: None,
                },
            };
            rows.push(FilterRow {
                index,
                id: stat.id.clone(),
                text: m.lines.join(" "),
                min: bounds.min,
                max: bounds.max,
            });
        }
    }
    if !rows.is_empty() {
        let filters: Vec<Value> = rows
            .iter()
            .map(|r| {
                let mut f = Map::new();
                f.insert("id".into(), json!(r.id));
                let mut v = Map::new();
                if let Some(m) = r.min {
                    v.insert("min".into(), json!(m));
                }
                if let Some(m) = r.max {
                    v.insert("max".into(), json!(m));
                }
                if !v.is_empty() {
                    f.insert("value".into(), Value::Object(v));
                }
                Value::Object(f)
            })
            .collect();
        query.insert(
            "stats".into(),
            json!([{ "type": "and", "filters": filters }]),
        );
    }
    let mut filters = Map::new();
    if !type_filters.is_empty() {
        filters.insert("type_filters".into(), json!({ "filters": type_filters }));
    }
    if !misc_filters.is_empty() {
        filters.insert("misc_filters".into(), json!({ "filters": misc_filters }));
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
    })
}
