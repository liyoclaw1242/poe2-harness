//! TD1–TD7: decoding that tolerates change. Each response the tool reads has one table of the
//! fields it **requires**; everything else is optional. A missing required field is
//! `ApiError::SiteChanged`, never a panic and never a generic network error.

use crate::client::{ApiError, League, SearchResult};
use appraiser_core::exchange::Offer;
use appraiser_core::ninja::{ExchangeOverview, NinjaItem};
use appraiser_core::price::Listing;
use serde_json::Value;

/// TD1: the required fields of every response read, one row per response. Everything not listed
/// is optional: a missing or wrongly typed optional field loses only that field (TD2).
pub const REQUIRED_FIELDS: &[(&str, &[&str])] = &[
    ("search", &["id"]),
    ("fetch", &["result (a list)"]),
    ("exchange", &[]),
    ("leagues", &["result (a list)", "result[].id"]),
    // the data lists are read by `appraiser_data::refresh::usable_count`, which UL5 uses
    ("data stats", &["result (a list of groups)"]),
    ("data items", &["result (a list of groups)"]),
    ("data static", &["result (a list of groups)"]),
    ("poe.ninja item overview", &[]),
    ("poe.ninja exchange overview", &[]),
];

/// The depth of the key skeleton kept for a `SiteChanged` report and log line.
pub const SKELETON_DEPTH: usize = 6;

/// The JSON key skeleton (X2-4, CF1): key names only, hash-keyed and wide maps collapsed, no
/// values.
pub fn key_skeleton(v: &Value, depth: usize) -> String {
    if depth == 0 {
        return String::new();
    }
    match v {
        Value::Object(m) => {
            // KL: collapse a map only when it looks keyed by data: every key 16+ hex characters,
            // more than 64 keys, or a key that is long or not a plain name; otherwise list names
            let hashed = !m.is_empty()
                && m.keys()
                    .all(|k| k.len() >= 16 && k.chars().all(|c| c.is_ascii_hexdigit()));
            let data_like = m.keys().any(|k| {
                k.chars().count() > 40
                    || !k
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            });
            if hashed || m.len() > 64 || data_like {
                let inner = m
                    .values()
                    .next()
                    .map(|x| key_skeleton(x, depth - 1))
                    .unwrap_or_default();
                return if inner.is_empty() {
                    format!("{{<{} keys>}}", m.len())
                } else {
                    format!("{{<{} keys>: {inner}}}", m.len())
                };
            }
            let parts: Vec<String> = m
                .iter()
                .map(|(k, x)| {
                    let inner = key_skeleton(x, depth - 1);
                    if inner.is_empty() {
                        k.clone()
                    } else {
                        format!("{k}: {inner}")
                    }
                })
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
        Value::Array(a) => match a.iter().find(|x| x.is_object() || x.is_array()) {
            Some(first) => format!("[{}]", key_skeleton(first, depth)),
            None => String::new(),
        },
        _ => String::new(),
    }
}

/// KL2: a request path for a log line: a fetch logs how many ids it asked for, never the ids.
/// Shared by the CLI's logging transport and the tray worker's request log.
pub fn redact_fetch_ids(path: &str) -> String {
    match path.split_once("/fetch/") {
        Some((head, ids)) if !ids.is_empty() => {
            format!("{head}/fetch/<{} ids>", ids.split(',').count())
        }
        _ => path.to_string(),
    }
}

/// TD4: the typed outcome for a response this version does not understand.
pub fn site_changed(what: &str, field: &str, body: &str) -> ApiError {
    let skeleton = serde_json::from_str::<Value>(body)
        .map(|v| key_skeleton(&v, SKELETON_DEPTH))
        .unwrap_or_else(|_| "(not JSON)".into());
    ApiError::SiteChanged {
        what: what.into(),
        field: field.into(),
        skeleton,
    }
}

/// TD2: a number, or a number sent as a numeric string.
pub fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|x| x.is_finite()),
        _ => None,
    }
}

/// TD2: text, or an id sent as a number.
pub fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn json(what: &str, body: &str) -> Result<Value, ApiError> {
    serde_json::from_str(body).map_err(|_| site_changed(what, "(the body is not JSON)", body))
}

/// TD1: `id` required; `result` entries that are not text (or a number) are skipped and
/// counted; `total` may be a numeric string.
pub fn decode_search(body: &str) -> Result<SearchResult, ApiError> {
    let v = json("search", body)?;
    let Some(id) = text(&v["id"]).filter(|s| !s.is_empty()) else {
        return Err(site_changed("search", "id", body));
    };
    let total = num(&v["total"]).map(|x| x.max(0.0) as u64).unwrap_or(0);
    // a total without the list of ids would read as "N found" with nothing to show
    if total > 0 && !v["result"].is_array() {
        return Err(site_changed("search", "result", body));
    }
    let mut skipped = 0;
    let result = match &v["result"] {
        Value::Array(a) => a
            .iter()
            .filter_map(|x| {
                let t = text(x);
                if t.is_none() {
                    skipped += 1;
                }
                t
            })
            .collect(),
        _ => Vec::new(),
    };
    Ok(SearchResult {
        id,
        result,
        total,
        skipped,
        // IX: optional; only an exact `true` counts
        inexact: v["inexact"] == Value::Bool(true),
    })
}

/// KD4: the same, keeping at most `max` listings (the ids requested).
pub fn decode_fetch_capped(body: &str, max: usize) -> Result<(Vec<Listing>, usize), ApiError> {
    let (mut l, skipped) = decode_fetch_all(body)?;
    l.truncate(max);
    Ok((l, skipped))
}

/// KD4: never more listings than the 20-listing limit.
pub const MAX_FETCHED: usize = 20;

/// KD3/KD4: a trade stat id only in its usual shape (`kind.stat_123`) and length; anything else
/// is dropped rather than kept.
fn stat_id(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    let ok = s.len() <= 64
        && matches!(s.split_once('.'), Some((k, id))
            if !k.is_empty() && !id.is_empty()
                && k.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    ok.then(|| s.to_string())
}

/// TD1: `result` required as a list. An entry that is not an object is skipped and counted; a
/// listing without a readable price is unpriced (TD2).
pub fn decode_fetch(body: &str) -> Result<(Vec<Listing>, usize), ApiError> {
    decode_fetch_capped(body, MAX_FETCHED)
}

fn decode_fetch_all(body: &str) -> Result<(Vec<Listing>, usize), ApiError> {
    let v = json("fetch", body)?;
    let Some(arr) = v["result"].as_array() else {
        return Err(site_changed("fetch", "result", body));
    };
    let mut skipped = 0;
    let mut out = Vec::new();
    for e in arr {
        // the site sends null for an item delisted since the search: not unreadable
        if e.is_null() {
            continue;
        }
        if !e.is_object() {
            skipped += 1;
            continue;
        }
        let listing = &e["listing"];
        let price = &listing["price"];
        out.push(Listing {
            amount: num(&price["amount"]),
            currency: text(&price["currency"]),
            indexed: listing["indexed"].as_str().map(str::to_string),
            // KD1/KD2: the item's detail by the allow-list; the listing part gives only price
            // and time (account, whisper, stash, ids and notes are never read)
            detail: item_detail(&e["item"]).map(Box::new),
        });
    }
    Ok((out, skipped))
}

/// KD1, KD4, KD5, TX2: the detail of one fetched item, built from named fields only (never by
/// copying an object). `None` when the item part is missing or not an object.
pub fn item_detail(item: &Value) -> Option<appraiser_core::detail::ListingDetail> {
    use appraiser_core::detail::{
        bound_line, strip_markup, DetailMod, DetailProperty, ListingDetail, MAX_DETAIL_LINES,
        MOD_KINDS,
    };
    if !item.is_object() {
        return None;
    }
    let mut cut = false;
    let mut line = |s: &str| {
        // KD4: cut the input to a small multiple of the limit before reducing markup, so a
        // pathological run of brackets costs no more than a short line
        let head: String = s
            .chars()
            .take(4 * appraiser_core::detail::MAX_LINE_CHARS)
            .collect();
        let (t, c) = bound_line(&strip_markup(&head));
        cut |= c || head.len() < s.len();
        t
    };
    let flag = |k: &str| item[k] == Value::Bool(true);
    let mut d = ListingDetail {
        name: text(&item["name"])
            .filter(|s| !s.is_empty())
            .map(|s| line(&s)),
        base_type: text(&item["baseType"])
            .or_else(|| text(&item["typeLine"]))
            .map(|s| line(&s)),
        rarity: text(&item["rarity"]).map(|s| line(&s)),
        item_level: num(&item["ilvl"]).filter(|l| *l >= 0.0).map(|l| l as u32),
        corrupted: flag("corrupted"),
        identified: item["identified"] != Value::Bool(false),
        mirrored: flag("mirrored"),
        sockets: item["sockets"].as_array().map(|a| a.len() as u32),
        ..ListingDetail::default()
    };
    for p in item["properties"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
    {
        let Some(name) = text(&p["name"]) else {
            continue;
        };
        let value = p["values"][0][0]
            .as_str()
            .map(str::to_string)
            .unwrap_or_default();
        d.properties.push(DetailProperty {
            name: line(&name),
            value: line(&value),
        });
    }
    for (kind, field) in MOD_KINDS {
        for m in item[field].as_array().map(Vec::as_slice).unwrap_or(&[]) {
            // a line is plain text, or an object with its text, stat id and tier detail
            let (raw, stat, tier, level) = match m {
                Value::String(s) => (Some(s.clone()), None, None, None),
                Value::Object(_) => (
                    text(&m["description"]),
                    stat_id(&m["hash"]),
                    text(&m["mods"][0]["tier"]).filter(|t| !t.is_empty()),
                    num(&m["mods"][0]["level"])
                        .filter(|l| *l >= 0.0)
                        .map(|l| l as u32),
                ),
                _ => (None, None, None, None),
            };
            let Some(raw) = raw else {
                continue;
            };
            d.mods.push(DetailMod {
                kind: kind.to_string(),
                text: line(&raw),
                tier: tier.map(|t| line(&t)),
                level,
                stat,
            });
        }
    }
    // KD4: at most MAX_DETAIL_LINES lines, properties first
    let room = MAX_DETAIL_LINES.saturating_sub(d.properties.len().min(MAX_DETAIL_LINES));
    if d.properties.len() > MAX_DETAIL_LINES {
        d.properties.truncate(MAX_DETAIL_LINES);
        cut = true;
    }
    if d.mods.len() > room {
        d.mods.truncate(room);
        cut = true;
    }
    d.cut = cut;
    Some(d)
}

/// TD1: `result` required as a list; an entry without an `id` is skipped and counted.
pub fn decode_leagues(body: &str) -> Result<(Vec<League>, usize), ApiError> {
    let v = json("leagues", body)?;
    let Some(arr) = v["result"].as_array() else {
        return Err(site_changed("leagues", "result", body));
    };
    let mut skipped = 0;
    let mut out = Vec::new();
    for l in arr {
        match text(&l["id"]) {
            Some(id) => {
                let t = text(&l["text"]).unwrap_or_else(|| id.clone());
                out.push(League { id, text: t });
            }
            None => skipped += 1,
        }
    }
    if out.is_empty() && !arr.is_empty() {
        return Err(site_changed("leagues", "result[].id", body));
    }
    Ok((out, skipped))
}

/// Nothing required: an answer in another shape gives no offers.
pub fn decode_exchange(body: &str) -> Result<(Option<String>, Vec<Offer>), ApiError> {
    let v = json("exchange", body)?;
    let id = text(&v["id"]);
    let entries: Vec<&Value> = match &v["result"] {
        Value::Object(m) => m.values().collect(),
        Value::Array(a) => a.iter().collect(),
        _ => Vec::new(),
    };
    let mut out = Vec::new();
    for e in entries {
        for o in e["listing"]["offers"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
        {
            let (pay, get) = (&o["exchange"], &o["item"]);
            let (Some(pa), Some(pc), Some(ga), Some(gc)) = (
                num(&pay["amount"]),
                text(&pay["currency"]),
                num(&get["amount"]),
                text(&get["currency"]),
            ) else {
                continue;
            };
            out.push(Offer {
                pay_amount: pa,
                pay_currency: pc,
                get_amount: ga,
                get_currency: gc,
                stock: num(&get["stock"]),
            });
        }
    }
    Ok((id, out))
}

/// Nothing required: a missing list is an empty one.
pub fn decode_ninja_items(body: &str) -> Result<Vec<NinjaItem>, ApiError> {
    let _ = json("poe.ninja item overview", body)?;
    Ok(appraiser_core::ninja::parse_item_overview(body).unwrap_or_default())
}

/// Nothing required: missing rates are no rates.
pub fn decode_ninja_exchange(body: &str) -> Result<ExchangeOverview, ApiError> {
    let _ = json("poe.ninja exchange overview", body)?;
    Ok(appraiser_core::ninja::parse_exchange_overview(body).unwrap_or_default())
}
