//! Bulk exchange for stackable items (gates BX1–BX4).

use crate::num::Num;
use crate::query::QueryError;
use serde::Serialize;
use serde_json::{json, Value};

/// Status options the exchange accepts, default first.
pub const EXCHANGE_STATUS: [&str; 3] = ["online", "onlineleague", "any"];
pub const DEFAULT_EXCHANGE_STATUS: &str = "online";
/// Offers the median runs over.
pub const MEDIAN_OF: usize = 10;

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

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ExchangeSummary {
    pub count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pay_currency: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best_ratio: Option<Num>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub median_ratio: Option<Num>,
    pub total_stock: Num,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Count, best ratio, median of the cheapest 10, total stock, `few` below 3 (BX3).
pub fn summarize_exchange(offers: &[Offer]) -> ExchangeSummary {
    let mut ratios: Vec<f64> = offers
        .iter()
        .map(Offer::ratio)
        .filter(|r| r.is_finite())
        .collect();
    ratios.sort_by(f64::total_cmp);
    let few = ratios.len() < 3;
    let cheapest = &ratios[..ratios.len().min(MEDIAN_OF)];
    let median = if few || cheapest.is_empty() {
        None
    } else {
        let n = cheapest.len();
        Some(if n % 2 == 1 {
            cheapest[n / 2]
        } else {
            (cheapest[n / 2 - 1] + cheapest[n / 2]) / 2.0
        })
    };
    ExchangeSummary {
        count: offers.len(),
        pay_currency: offers.first().map(|o| o.pay_currency.clone()),
        best_ratio: ratios.first().map(|r| Num(*r)),
        median_ratio: median.map(Num),
        total_stock: Num(offers.iter().filter_map(|o| o.stock).sum()),
        label: (few && !ratios.is_empty()).then(|| "few".to_string()),
    }
}
