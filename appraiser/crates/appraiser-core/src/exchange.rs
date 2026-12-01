//! Bulk exchange for stackable items (gates BX1–BX4).

use crate::num::Num;
use crate::query::QueryError;
use serde::Serialize;
use serde_json::{json, Value};

/// Status options the exchange accepts, default first.
/// `any` by default (E2): the live book had no offers under `online`, and the CF3 rule sets
/// junk aside.
pub const EXCHANGE_STATUS: [&str; 3] = ["any", "online", "onlineleague"];
pub const DEFAULT_EXCHANGE_STATUS: &str = "any";
/// More outliers than this share of the counted offers: too thin to price (E3).
pub const MAX_OUTLIER_SHARE: f64 = 0.8;
/// Offers outside [reference / OUTLIER_FACTOR, reference × OUTLIER_FACTOR] are outliers (CF3).
pub const OUTLIER_FACTOR: f64 = 2.0;

/// One entry of the realm's `data/static` list.
#[derive(Clone, Debug, PartialEq)]
pub struct StaticEntry {
    pub id: String,
    pub text: String,
    /// The list group (`Currency`, `Fragments`, …).
    pub group: String,
}

/// `--status` for an exchange request: `securable` and `available` are refused (BX1).
pub fn parse_exchange_status(s: &str) -> Result<String, QueryError> {
    if EXCHANGE_STATUS.contains(&s) {
        Ok(s.to_string())
    } else {
        Err(QueryError::InvalidExchangeStatus(s.to_string()))
    }
}

/// Entries of a `data/static` response.
pub fn parse_static(body: &str) -> Result<Vec<StaticEntry>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let groups = v["result"]
        .as_array()
        .ok_or("static response without result")?;
    let mut out = Vec::new();
    for g in groups {
        let group = g["id"].as_str().unwrap_or("").to_string();
        for e in g["entries"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
            let (Some(id), Some(text)) = (e["id"].as_str(), e["text"].as_str()) else {
                continue;
            };
            if id == "sep" {
                continue;
            }
            out.push(StaticEntry {
                id: id.into(),
                text: text.into(),
                group: group.clone(),
            });
        }
    }
    Ok(out)
}

/// Exact match of a name on the realm's static texts (BX2).
pub fn static_id<'a>(entries: &'a [StaticEntry], name: &str) -> Option<&'a StaticEntry> {
    entries.iter().find(|e| e.text == name)
}

/// `have` default: exalted, or divine when the item itself is the exalted orb (BX2).
pub fn default_have(want: &str) -> &'static str {
    if want == "exalted" {
        "divine"
    } else {
        "exalted"
    }
}

/// The exchange request body (BX1).
pub fn build_exchange(want: &str, have: &str, status: &str) -> Value {
    json!({
        "query": { "status": { "option": status }, "have": [have], "want": [want] },
        "sort": { "have": "asc" },
        "engine": "new"
    })
}

/// The `q` of the browser link: compact `{"exchange":{…}}` (BX4).
pub fn exchange_link_query(want: &str, have: &str, status: &str) -> String {
    json!({ "exchange": { "status": { "option": status }, "have": [have], "want": [want] } })
        .to_string()
}

/// One offer: what the buyer pays and gets.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Offer {
    pub pay_amount: f64,
    pub pay_currency: String,
    pub get_amount: f64,
    pub get_currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stock: Option<f64>,
}

impl Offer {
    /// Pay ÷ get.
    pub fn ratio(&self) -> f64 {
        if self.get_amount > 0.0 {
            self.pay_amount / self.get_amount
        } else {
            f64::INFINITY
        }
    }
}

/// Offers of an exchange response; `result` may be an object keyed by listing or an array (BX3).
/// Account fields are never read.
pub fn parse_exchange_response(body: &str) -> Result<(Option<String>, Vec<Offer>), String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let id = v["id"].as_str().map(str::to_string);
    let entries: Vec<&Value> = match &v["result"] {
        Value::Object(m) => m.values().collect(),
        Value::Array(a) => a.iter().collect(),
        Value::Null => Vec::new(),
        _ => return Err("unexpected exchange result".into()),
    };
    let mut out = Vec::new();
    for e in entries {
        for o in e["listing"]["offers"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
        {
            let pay = &o["exchange"];
            let get = &o["item"];
            let (Some(pa), Some(pc), Some(ga), Some(gc)) = (
                pay["amount"].as_f64(),
                pay["currency"].as_str(),
                get["amount"].as_f64(),
                get["currency"].as_str(),
            ) else {
                continue;
            };
            out.push(Offer {
                pay_amount: pa,
                pay_currency: pc.into(),
                get_amount: ga,
                get_currency: gc.into(),
                stock: get["stock"].as_f64(),
            });
        }
    }
    Ok((id, out))
}

/// CF3: a summary that resists price fixing.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ExchangeSummary {
    /// Offers in the response.
    pub offers: usize,
    /// Offers that pass the checks (positive amounts, stock at least the get amount).
    pub counted: usize,
    /// Counted offers below half or above twice the reference: set aside, never averaged.
    pub outliers: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pay_currency: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lowest_ratio: Option<Num>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub median_ratio: Option<Num>,
    /// Stock of the offers kept (never a weight).
    pub total_stock: Num,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<Num>,
    /// `poe.ninja` or `median of counted offers`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_source: Option<String>,
    /// `few` when fewer than 3 offers remain.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// CF3. `reference` is the poe.ninja ratio for the pair (have per want) when known.
pub fn summarize_exchange(offers: &[Offer], reference: Option<f64>) -> ExchangeSummary {
    let median = |v: &mut Vec<f64>| -> Option<f64> {
        if v.is_empty() {
            return None;
        }
        v.sort_by(f64::total_cmp);
        let n = v.len();
        Some(if n % 2 == 1 {
            v[n / 2]
        } else {
            (v[n / 2 - 1] + v[n / 2]) / 2.0
        })
    };
    let counted: Vec<&Offer> = offers
        .iter()
        .filter(|o| {
            o.pay_amount > 0.0 && o.get_amount > 0.0 && o.stock.is_none_or(|s| s >= o.get_amount)
        })
        .collect();
    let (reference, source) = match reference.filter(|r| *r > 0.0) {
        Some(r) => (Some(r), Some("poe.ninja")),
        None => {
            let mut all: Vec<f64> = counted.iter().map(|o| o.ratio()).collect();
            (median(&mut all), Some("median of counted offers"))
        }
    };
    let kept: Vec<&Offer> = match reference {
        Some(r) => counted
            .iter()
            .copied()
            .filter(|o| {
                let x = o.ratio();
                x >= r / OUTLIER_FACTOR && x <= r * OUTLIER_FACTOR
            })
            .collect(),
        None => Vec::new(),
    };
    let mut ratios: Vec<f64> = kept.iter().map(|o| o.ratio()).collect();
    let few = ratios.len() < 3;
    let thin =
        !few && (counted.len() - kept.len()) as f64 > MAX_OUTLIER_SHARE * counted.len() as f64;
    let lowest = ratios
        .iter()
        .copied()
        .fold(None, |a: Option<f64>, x| Some(a.map_or(x, |a| a.min(x))));
    let med = if few || thin {
        None
    } else {
        median(&mut ratios)
    };
    ExchangeSummary {
        offers: offers.len(),
        counted: counted.len(),
        outliers: counted.len() - kept.len(),
        pay_currency: offers.first().map(|o| o.pay_currency.clone()),
        lowest_ratio: lowest.map(Num),
        median_ratio: med.map(Num),
        total_stock: Num(kept.iter().filter_map(|o| o.stock).sum()),
        reference: reference.map(Num),
        reference_source: reference.and(source).map(str::to_string),
        label: if thin {
            Some("thin".to_string())
        } else {
            (few && !offers.is_empty()).then(|| "few".to_string())
        },
    }
}
