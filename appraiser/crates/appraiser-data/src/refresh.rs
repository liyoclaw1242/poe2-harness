//! Reference data refreshed from the official endpoints (gates DR1–DR4), stored under
//! `<cache>/data/<realm>/`. Nothing here talks to the network; the CLI fetches and calls `save`.

use appraiser_core::exchange::StaticEntry;
use appraiser_core::pack::StatEntry;
use appraiser_core::uniques::TradeItemEntry;
use std::path::{Path, PathBuf};

/// The three endpoints `data refresh` reads, in order.
pub const KINDS: [&str; 3] = ["stats", "items", "static"];
/// A refreshed list older than this prints a note (DR2).
pub const STALE_AFTER_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// `<cache>/data/<realm>`.
pub fn realm_dir(cache: &Path, realm: &str) -> PathBuf {
    cache.join("data").join(realm)
}

/// Stores one response with its fetch time, through a temporary name and a rename (DR4).
/// The body must be JSON.
pub fn save(
    cache: &Path,
    realm: &str,
    kind: &str,
    body: &str,
    now_ms: u64,
) -> std::io::Result<PathBuf> {
    let response: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
    let dir = realm_dir(cache, realm);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{kind}.json"));
    let tmp = dir.join(format!(".{kind}.json.tmp"));
    let text = serde_json::json!({ "fetched_at": now_ms, "response": response }).to_string();
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// The stored fetch time of a list file, if it exists and is readable (B3-2).
pub fn fetched_at(cache: &Path, realm: &str, kind: &str) -> Option<u64> {
    read_stored(cache, realm, kind)
        .ok()
        .flatten()
        .map(|(_, t)| t)
}

/// Reads a stored response: (body, fetched_at); `Err` with a warning when unreadable.
fn read_stored(
    cache: &Path,
    realm: &str,
    kind: &str,
) -> Result<Option<(serde_json::Value, u64)>, String> {
    let path = realm_dir(cache, realm).join(format!("{kind}.json"));
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let v: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("{} is unreadable ({e}); ignored", path.display()))?;
    let fetched = v["fetched_at"]
        .as_u64()
        .ok_or_else(|| format!("{} has no fetch time; ignored", path.display()))?;
    Ok(Some((v["response"].clone(), fetched)))
}

fn load_with<T>(
    cache: &Path,
    realm: &str,
    kind: &str,
    now_ms: u64,
    parse: impl Fn(&str) -> Result<T, String>,
) -> (Option<Loaded<T>>, Vec<String>) {
    match read_stored(cache, realm, kind) {
        Ok(None) => (None, Vec::new()),
        Ok(Some((body, fetched))) => match parse(&body.to_string()) {
            Ok(value) => (
                Some(Loaded {
                    value,
                    age_ms: now_ms.saturating_sub(fetched),
                }),
                Vec::new(),
            ),
            Err(e) => (
                None,
                vec![format!(
                    "refreshed {kind} for {realm} is unusable ({e}); ignored"
                )],
            ),
        },
        Err(w) => (None, vec![w]),
    }
}

/// A loaded list and its age.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded<T> {
    pub value: T,
    pub age_ms: u64,
}

/// The stat list of a `data/stats` response, duplicate ids merged into `alt_texts` (DR2, D2).
pub fn stats_from_response(body: &str) -> Result<Vec<StatEntry>, String> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let groups = v["result"]
        .as_array()
        .ok_or("stats response without result")?;
    let mut out: Vec<StatEntry> = Vec::new();
    let mut by_id: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for g in groups {
        for e in g["entries"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
            let (Some(id), Some(text)) = (e["id"].as_str(), e["text"].as_str()) else {
                continue;
            };
            let kind = e["type"].as_str().unwrap_or("").to_string();
            match by_id.get(id) {
                Some(&i) => {
                    if out[i].text != text && !out[i].alt_texts.iter().any(|t| t == text) {
                        out[i].alt_texts.push(text.to_string());
                    }
                }
                None => {
                    by_id.insert(id.to_string(), out.len());
                    out.push(StatEntry {
                        id: id.into(),
                        text: text.into(),
                        kind,
                        alt_texts: Vec::new(),
                    });
                }
            }
        }
    }
    if out.is_empty() {
        return Err("empty stat list".into());
    }
    Ok(out)
}

/// The refreshed stat list of a realm, if present and readable; warnings for unreadable files.
pub fn load_stats(
    cache: &Path,
    realm: &str,
    now_ms: u64,
) -> (Option<Loaded<Vec<StatEntry>>>, Vec<String>) {
    load_with(cache, realm, "stats", now_ms, stats_from_response)
}

/// The refreshed static list of a realm.
pub fn load_static(
    cache: &Path,
    realm: &str,
    now_ms: u64,
) -> (Option<Loaded<Vec<StaticEntry>>>, Vec<String>) {
    load_with(
        cache,
        realm,
        "static",
        now_ms,
        appraiser_core::exchange::parse_static,
    )
}

/// The refreshed unique entries of a realm's item list.
pub fn load_items(
    cache: &Path,
    realm: &str,
    now_ms: u64,
) -> (Option<Loaded<Vec<TradeItemEntry>>>, Vec<String>) {
    load_with(
        cache,
        realm,
        "items",
        now_ms,
        appraiser_core::uniques::parse_trade_items,
    )
}

/// The DR2 note for a list older than seven days.
pub fn age_note(kind: &str, realm: &str, age_ms: u64) -> Option<String> {
    (age_ms > STALE_AFTER_MS).then(|| {
        let days = age_ms / (24 * 60 * 60 * 1000);
        format!(
            "note: the refreshed {kind} list for {realm} is {days} days old; it is still used. Update it with: appraiser data refresh --realm {realm}"
        )
    })
}
