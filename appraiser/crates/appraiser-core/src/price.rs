//! Listing summary (gates S1–S3). No currency conversion in phase 1.

use crate::num::Num;
use serde::Serialize;

/// One fetched listing, reduced to what the summary may use. Account names are never kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    pub amount: Option<f64>,
    pub currency: Option<String>,
    /// `listing.indexed` as sent by the site (ISO 8601).
    pub indexed: Option<String>,
    /// KD1: the item's detail, by the allow-list; `None` when the item part is missing or
    /// malformed (KD5). In memory only (KD4).
    pub detail: Option<Box<crate::detail::ListingDetail>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CurrencySummary {
    pub currency: String,
    pub count: usize,
    pub lowest: Num,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub median: Option<Num>,
    /// `few` when fewer than 3 listings are in this currency.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ListingOut {
    pub amount: Num,
    pub currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub age_seconds: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Summary {
    pub currencies: Vec<CurrencySummary>,
    pub unpriced: usize,
    pub listings: Vec<ListingOut>,
    pub note: String,
}

/// The note every summary carries.
pub const PER_CURRENCY_NOTE: &str = "prices are per listing currency; no conversion";

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Seconds since the Unix epoch for `YYYY-MM-DDTHH:MM:SS(.fff)?(Z|±HH:MM)`.
pub fn parse_iso8601(s: &str) -> Option<i64> {
    let s = s.trim();
    let num = |a: usize, b: usize| -> Option<i64> { s.get(a..b)?.parse().ok() };
    if s.len() < 19 || s.as_bytes().get(4) != Some(&b'-') || s.as_bytes().get(10) != Some(&b'T') {
        return None;
    }
    let (y, mo, d, h, mi, se) = (
        num(0, 4)?,
        num(5, 7)?,
        num(8, 10)?,
        num(11, 13)?,
        num(14, 16)?,
        num(17, 19)?,
    );
    let mut rest = &s[19..];
    if let Some(r) = rest.strip_prefix('.') {
        let n = r.bytes().take_while(u8::is_ascii_digit).count();
        rest = &r[n..];
    }
    let offset = match rest {
        "Z" | "" => 0,
        r if r.len() == 6 && (r.starts_with('+') || r.starts_with('-')) => {
            let oh: i64 = r.get(1..3)?.parse().ok()?;
            let om: i64 = r.get(4..6)?.parse().ok()?;
            let o = oh * 3600 + om * 60;
            if r.starts_with('+') {
                o
            } else {
                -o
            }
        }
        _ => return None,
    };
    Some(days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + se - offset)
}

fn median(sorted: &[f64]) -> f64 {
    let n = sorted.len();
    if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    }
}

/// Summarises listings; `now_unix` is used for listing ages only.
pub fn summarize(listings: &[Listing], now_unix: i64) -> Summary {
    let mut unpriced = 0;
    let mut by_currency: Vec<(String, Vec<f64>)> = Vec::new();
    let mut out = Vec::new();
    for l in listings {
        let (Some(amount), Some(currency)) = (l.amount, l.currency.as_ref()) else {
            unpriced += 1;
            continue;
        };
        match by_currency.iter_mut().find(|(c, _)| c == currency) {
            Some((_, v)) => v.push(amount),
            None => by_currency.push((currency.clone(), vec![amount])),
        }
        out.push(ListingOut {
            amount: Num(amount),
            currency: currency.clone(),
            age_seconds: l
                .indexed
                .as_deref()
                .and_then(parse_iso8601)
                .map(|t| now_unix - t),
        });
    }
    let mut currencies: Vec<CurrencySummary> = by_currency
        .into_iter()
        .map(|(currency, mut v)| {
            v.sort_by(f64::total_cmp);
            let few = v.len() < 3;
            CurrencySummary {
                count: v.len(),
                lowest: Num(v[0]),
                median: if few { None } else { Some(Num(median(&v))) },
                label: if few { Some("few".into()) } else { None },
                currency,
            }
        })
        .collect();
    currencies.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.currency.cmp(&b.currency))
    });
    Summary {
        currencies,
        unpriced,
        listings: out,
        note: PER_CURRENCY_NOTE.to_string(),
    }
}
