//! poe.ninja responses (gates N1, N2, N6, N9). Parsing only; fetching and caching live in the
//! network crate and the CLI.

use crate::num::Num;
use crate::price::Listing;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// Exchange overview types (PoE2).
pub const EXCHANGE_TYPES: [&str; 14] = [
    "Currency",
    "Fragments",
    "Abyss",
    "UncutGems",
    "LineageSupportGems",
    "Essences",
    "SoulCores",
    "Idols",
    "Runes",
    "Ritual",
    "Expedition",
    "Delirium",
    "Breach",
    "Verisium",
];

/// Item overview types (PoE2).
pub const ITEM_TYPES: [&str; 7] = [
    "UniqueWeapons",
    "UniqueArmours",
    "UniqueAccessories",
    "UniqueFlasks",
    "UniqueCharms",
    "UniqueJewels",
    "UniqueTablets",
];

/// Listing counts from 1 to this are labelled low confidence (N2).
pub const LOW_CONFIDENCE_MAX: u64 = 4;

/// Accepted key names of an item-overview line, in order of preference (N2). A rename on
/// poe.ninja's side is a one-line change here.
pub struct ItemKeys {
    pub name: &'static [&'static str],
    pub base: &'static [&'static str],
    pub price: &'static [&'static str],
    pub count: &'static [&'static str],
    /// Dotted paths.
    pub change: &'static [&'static str],
}

pub const ITEM_KEYS: ItemKeys = ItemKeys {
    name: &["name"],
    base: &["baseType", "base_type", "type"],
    price: &["primaryValue", "exaltedValue", "chaosValue", "divineValue"],
    count: &["listingCount", "count", "listing_count"],
    // `sparkLine` is the live name (confirmed 2026-11-30); the others are kept as fallbacks
    change: &[
        "sparkLine.totalChange",
        "sparkline.totalChange",
        "lowConfidenceSparkline.totalChange",
    ],
};

/// One exchange line joined with its item.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NinjaLine {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Value in the primary currency.
    pub value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_volume_currency: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_volume_rate: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sparkline: Vec<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExchangeOverview {
    pub primary: Option<String>,
    pub rates: BTreeMap<String, f64>,
    pub lines: Vec<NinjaLine>,
}

/// Parses an exchange overview; bad lines are skipped, the category never fails as a whole.
/// An id that may be a string or a number.
fn id_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn round9(x: f64) -> f64 {
    (x * 1e9).round() / 1e9
}

/// TD2: a number, or a number sent as a numeric string (poe.ninja prices, rates, counts).
fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|x| x.is_finite()),
        _ => None,
    }
}

pub fn parse_exchange_overview(body: &str) -> Result<ExchangeOverview, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let mut ov = ExchangeOverview {
        primary: v["core"]["primary"].as_str().map(str::to_string),
        ..ExchangeOverview::default()
    };
    if let Some(rates) = v["core"]["rates"].as_object() {
        for (k, r) in rates {
            if let Some(r) = num(r) {
                ov.rates.insert(k.clone(), r);
            }
        }
    }
    let mut items: std::collections::HashMap<String, (Option<String>, Option<String>)> =
        std::collections::HashMap::new();
    for list in [&v["items"], &v["core"]["items"]] {
        for it in list.as_array().map(Vec::as_slice).unwrap_or(&[]) {
            if let Some(id) = id_of(&it["id"]) {
                items.entry(id).or_insert((
                    it["name"].as_str().map(str::to_string),
                    it["category"].as_str().map(str::to_string),
                ));
            }
        }
    }
    for l in v["lines"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let (Some(id), Some(value)) = (id_of(&l["id"]), num(&l["primaryValue"])) else {
            continue;
        };
        let (name, category) = items.get(&id).cloned().unwrap_or((None, None));
        ov.lines.push(NinjaLine {
            id,
            name,
            category,
            value,
            volume: num(&l["volumePrimaryValue"]),
            max_volume_currency: l["maxVolumeCurrency"].as_str().map(str::to_string),
            max_volume_rate: num(&l["maxVolumeRate"]),
            change: num(&l["sparkline"]["totalChange"]),
            sparkline: l["sparkline"]["data"]
                .as_array()
                .map(|a| a.iter().filter_map(num).collect())
                .unwrap_or_default(),
        });
    }
    Ok(ov)
}

/// One item-overview line.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NinjaItem {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_type: Option<String>,
    pub price: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<f64>,
    pub low_confidence: bool,
}

/// Parses an item overview, keeping the line with the highest count per name and base.
fn first_key<'a>(line: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| {
        let mut cur = line;
        for part in k.split('.') {
            cur = cur.get(part)?;
        }
        (!cur.is_null()).then_some(cur)
    })
}

pub fn parse_item_overview(body: &str) -> Result<Vec<NinjaItem>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let k = &ITEM_KEYS;
    let mut out: Vec<NinjaItem> = Vec::new();
    for l in v["lines"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let (Some(name), Some(price)) = (
            first_key(l, k.name).and_then(Value::as_str),
            first_key(l, k.price).and_then(num),
        ) else {
            continue;
        };
        let count = first_key(l, k.count)
            .and_then(num)
            .filter(|c| *c >= 0.0)
            .map(|c| c as u64);
        let item = NinjaItem {
            name: name.to_string(),
            base_type: first_key(l, k.base)
                .and_then(Value::as_str)
                .map(str::to_string),
            price,
            count,
            change: first_key(l, k.change).and_then(num),
            low_confidence: count.is_some_and(|c| (1..=LOW_CONFIDENCE_MAX).contains(&c)),
        };
        match out
            .iter_mut()
            .find(|o| o.name == item.name && o.base_type == item.base_type)
        {
            Some(existing) => {
                if item.count.unwrap_or(0) > existing.count.unwrap_or(0) {
                    *existing = item;
                }
            }
            None => out.push(item),
        }
    }
    Ok(out)
}

/// The primary currency an overview's prices are in (`core.primary`, live in both overviews).
pub fn overview_primary(body: &str) -> Option<String> {
    let v: Value = serde_json::from_str(body).ok()?;
    v["core"]["primary"].as_str().map(str::to_string)
}

/// The unique item-overview type of an item class (N3).
pub fn item_type_for_class(class: &str) -> Option<&'static str> {
    const WEAPONS: &[&str] = &[
        "Claws",
        "Daggers",
        "Wands",
        "One Hand Swords",
        "One Hand Axes",
        "One Hand Maces",
        "Sceptres",
        "Spears",
        "Flails",
        "Bows",
        "Staves",
        "Two Hand Swords",
        "Two Hand Axes",
        "Two Hand Maces",
        "Quarterstaves",
        "Crossbows",
        "Talismans",
        "Fishing Rods",
    ];
    const ARMOURS: &[&str] = &[
        "Body Armours",
        "Helmets",
        "Gloves",
        "Boots",
        "Shields",
        "Bucklers",
        "Foci",
        "Quivers",
    ];
    if WEAPONS.contains(&class) {
        Some("UniqueWeapons")
    } else if ARMOURS.contains(&class) {
        Some("UniqueArmours")
    } else {
        match class {
            "Rings" | "Amulets" | "Belts" => Some("UniqueAccessories"),
            "Life Flasks" | "Mana Flasks" => Some("UniqueFlasks"),
            "Charms" => Some("UniqueCharms"),
            "Jewels" => Some("UniqueJewels"),
            "Tablet" | "Tablets" => Some("UniqueTablets"),
            _ => None,
        }
    }
}

/// The exchange type of a stackable item from its static-list group, else `Currency` (N3).
pub fn exchange_type_for(static_group: Option<&str>) -> &'static str {
    static_group
        .and_then(|g| EXCHANGE_TYPES.iter().find(|t| **t == g).copied())
        .unwrap_or("Currency")
}

/// N6: what is shown for a currency item.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CurrencyQuote {
    pub id: String,
    pub primary: String,
    pub rate_primary: Num,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate_exalted: Option<Num>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change_pct: Option<Num>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sparkline: Vec<Num>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<Num>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack_total_primary: Option<Num>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack_total_exalted: Option<Num>,
}

/// Primary-currency units per exalted: through poe.ninja's own exalted line when present (so
/// an exalted listing converts to exactly itself), else the core rate. Corrected after the live
/// run showed the two can differ slightly.
fn exalted_per_primary(ov: &ExchangeOverview) -> Option<f64> {
    ov.lines
        .iter()
        .find(|l| l.id == "exalted" && l.value > 0.0)
        .map(|l| 1.0 / l.value)
        .or_else(|| ov.rates.get("exalted").copied())
}

/// Finds the line for an item by its name (or id) and quotes it.
/// B12a A4: by the static id first; when poe.ninja has no line under it, by the English name
/// (the international static list's text for the same id).
pub fn currency_quote_by(
    ov: &ExchangeOverview,
    id: &str,
    english: Option<&str>,
    stack: Option<u32>,
) -> Option<CurrencyQuote> {
    if ov.lines.iter().any(|l| l.id == id) {
        return currency_quote(ov, id, stack);
    }
    english.and_then(|n| currency_quote(ov, n, stack))
}

pub fn currency_quote(
    ov: &ExchangeOverview,
    name: &str,
    stack: Option<u32>,
) -> Option<CurrencyQuote> {
    let line = ov
        .lines
        .iter()
        .find(|l| l.name.as_deref() == Some(name))
        .or_else(|| ov.lines.iter().find(|l| l.id == name))?;
    let ex = exalted_per_primary(ov);
    let rate_ex = ex.map(|r| round9(line.value * r));
    let stack = stack.map(f64::from);
    Some(CurrencyQuote {
        id: line.id.clone(),
        primary: ov.primary.clone().unwrap_or_else(|| "divine".into()),
        rate_primary: Num(line.value),
        rate_exalted: rate_ex.map(Num),
        change_pct: line.change.map(Num),
        sparkline: line.sparkline.iter().map(|x| Num(*x)).collect(),
        volume: line.volume.map(Num),
        stack_total_primary: stack.map(|s| Num(round9(line.value * s))),
        stack_total_exalted: stack.and_then(|s| rate_ex.map(|r| Num(round9(r * s)))),
    })
}

/// N9: listings converted to the primary currency.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Converted {
    pub count: usize,
    pub skipped: usize,
    pub lowest_exalted: Num,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub median_exalted: Option<Num>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lowest_divine: Option<Num>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub median_divine: Option<Num>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// N2-1: the lowest listing's own price.
    pub lowest_amount: Num,
    pub lowest_currency: String,
    /// N2-2: the lowest among currencies with at least 3 listings, when the lowest is a stray.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub common_lowest: Option<CommonLowest>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CommonLowest {
    pub exalted: Num,
    pub amount: Num,
    pub currency: String,
}

/// Converts listing prices through the exchange `Currency` overview. `None` when nothing converts.
fn median(sorted: &[f64]) -> f64 {
    let n = sorted.len();
    if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    }
}

pub fn convert(listings: &[Listing], ov: &ExchangeOverview) -> Option<Converted> {
    let ex = exalted_per_primary(ov)?;
    let primary = ov.primary.as_deref().unwrap_or("divine");
    // (value in the primary currency, the listing's own amount and currency)
    let mut values: Vec<(f64, f64, String)> = Vec::new();
    let mut skipped = 0;
    for l in listings {
        let (Some(a), Some(c)) = (l.amount, l.currency.as_deref()) else {
            continue;
        };
        let rate = ov
            .lines
            .iter()
            .find(|x| x.id == c)
            .map(|x| x.value)
            .or((c == primary).then_some(1.0));
        match rate {
            Some(r) => values.push((a * r, a, c.to_string())),
            None => skipped += 1,
        }
    }
    if values.is_empty() {
        return None;
    }
    values.sort_by(|a, b| a.0.total_cmp(&b.0));
    let few = values.len() < 3;
    let (lowest, lowest_amount, lowest_currency) = values[0].clone();
    let sorted: Vec<f64> = values.iter().map(|v| v.0).collect();
    let med = (!few).then(|| median(&sorted));
    // N2-2: when the cheapest listing's currency is a stray, the lowest among common currencies
    let count = |c: &str| values.iter().filter(|v| v.2 == c).count();
    let common_lowest = (count(&lowest_currency) < 3)
        .then(|| values.iter().find(|v| count(&v.2) >= 3))
        .flatten()
        .map(|v| CommonLowest {
            exalted: Num(round9(v.0 * ex)),
            amount: Num(round9(v.1)),
            currency: v.2.clone(),
        });
    Some(Converted {
        count: values.len(),
        skipped,
        lowest_exalted: Num(round9(lowest * ex)),
        median_exalted: med.map(|m| Num(round9(m * ex))),
        lowest_divine: (lowest >= 1.0).then(|| Num(round9(lowest))),
        median_divine: med.filter(|m| *m >= 1.0).map(|m| Num(round9(m))),
        label: few.then(|| "few".to_string()),
        lowest_amount: Num(round9(lowest_amount)),
        lowest_currency,
        common_lowest,
    })
}

/// The three units the tray can show prices in (owner's addition to 4.2).
pub const DISPLAY_UNITS: [&str; 3] = ["chaos", "exalted", "divine"];

/// How many of one unit one primary-currency unit is worth, from the overview only (no guess):
/// the primary itself is 1; otherwise the unit's line (its value is in the primary currency),
/// else the overview's `rates`.
pub fn units_per_primary(ov: &ExchangeOverview, unit: &str) -> Option<f64> {
    let primary = ov.primary.as_deref().unwrap_or("divine");
    if unit == primary {
        return Some(1.0);
    }
    ov.lines
        .iter()
        .find(|l| l.id == unit && l.value > 0.0)
        .map(|l| 1.0 / l.value)
        .or_else(|| ov.rates.get(unit).copied().filter(|r| *r > 0.0))
}

/// A price in a currency converted to a unit, through the primary currency; `None` without
/// a rate for either.
pub fn convert_to(amount: f64, currency: &str, ov: &ExchangeOverview, unit: &str) -> Option<f64> {
    let primary = ov.primary.as_deref().unwrap_or("divine");
    let in_primary = if currency == primary {
        amount
    } else {
        amount
            * ov.lines
                .iter()
                .find(|l| l.id == currency && l.value > 0.0)?
                .value
    };
    Some(in_primary * units_per_primary(ov, unit)?)
}

/// Display precision per unit: divine to 2 decimals; exalted and chaos to whole numbers from 10
/// up and to 1 decimal below.
pub fn round_unit(v: f64, unit: &str) -> f64 {
    let places = match unit {
        "divine" => 2,
        _ if v.abs() >= 10.0 => 0,
        _ => 1,
    };
    let f = 10f64.powi(places);
    (v * f).round() / f
}
