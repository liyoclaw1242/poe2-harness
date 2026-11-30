//! Unidentified-unique candidates (gates UU2–UU4).

use crate::item::Item;
use crate::pack::Pack;
use serde::Serialize;

/// A unique entry of the realm's refreshed `data/items` list.
#[derive(Clone, Debug, PartialEq)]
pub struct TradeItemEntry {
    pub name: String,
    pub base_type: String,
}

/// Unique entries (`flags.unique`) of a `data/items` response.
pub fn parse_trade_items(body: &str) -> Result<Vec<TradeItemEntry>, String> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let groups = v["result"]
        .as_array()
        .ok_or("items response without result")?;
    let mut out = Vec::new();
    for g in groups {
        for e in g["entries"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
            if e["flags"]["unique"].as_bool() != Some(true) {
                continue;
            }
            let (Some(name), Some(base)) = (e["name"].as_str(), e["type"].as_str()) else {
                continue;
            };
            out.push(TradeItemEntry {
                name: name.into(),
                base_type: base.into(),
            });
        }
    }
    Ok(out)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Candidate {
    pub name: String,
    pub base_type: String,
    /// Found only in the trade site's list, not in PoB's.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub from_trade_site: bool,
}

/// Every unique on the item's base, sorted by name. On `tw` only the trade list is used.
pub fn candidates(
    item: &Item,
    pack: &Pack,
    trade: Option<&[TradeItemEntry]>,
    tw: bool,
) -> Vec<Candidate> {
    let Some(base) = item.base_type.as_deref() else {
        return Vec::new();
    };
    let mut out: Vec<Candidate> = Vec::new();
    if !tw {
        for u in pack.uniques().iter().filter(|u| u.base_type == base) {
            if !out.iter().any(|c| c.name == u.name) {
                out.push(Candidate {
                    name: u.name.clone(),
                    base_type: base.into(),
                    from_trade_site: false,
                });
            }
        }
    }
    for t in trade.unwrap_or(&[]).iter().filter(|t| t.base_type == base) {
        if !out.iter().any(|c| c.name == t.name) {
            out.push(Candidate {
                name: t.name.clone(),
                base_type: base.into(),
                from_trade_site: !tw,
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}
