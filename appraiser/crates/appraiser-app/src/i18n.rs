//! The interface's string tables (F1): `i18n/en.json` and `i18n/zh-TW.json`, flat maps from a
//! key to a text with named placeholders. One renderer for every message of the tray.

use appraiser_core::msg::Msg;
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub const LANGS: [&str; 2] = ["en", "zh-TW"];

static EN: OnceLock<BTreeMap<String, String>> = OnceLock::new();
static ZH: OnceLock<BTreeMap<String, String>> = OnceLock::new();

/// The table of a language (English for anything else).
pub fn table(lang: &str) -> &'static BTreeMap<String, String> {
    if lang == "zh-TW" {
        ZH.get_or_init(|| {
            serde_json::from_str(include_str!("../i18n/zh-TW.json")).expect("zh-TW table")
        })
    } else {
        EN.get_or_init(|| serde_json::from_str(include_str!("../i18n/en.json")).expect("en table"))
    }
}

/// `auto`, `en` or `zh-TW` with the detected language → the language in force (F1-1).
pub fn resolve(setting: &str, detected: &str) -> &'static str {
    match setting {
        "en" => "en",
        "zh-TW" => "zh-TW",
        _ if detected == "zh-TW" => "zh-TW",
        _ => "en",
    }
}

/// Renders a message; an error for a missing key or parameter (F1-5).
pub fn render(lang: &str, m: &Msg) -> Result<String, String> {
    let t = table(lang)
        .get(&m.key)
        .ok_or_else(|| format!("missing key {} ({lang})", m.key))?;
    let mut out = String::with_capacity(t.len());
    let mut rest = t.as_str();
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let r = &rest[i + 1..];
        let Some(j) = r.find('}') else {
            out.push_str(&rest[i..]);
            rest = "";
            break;
        };
        let name = &r[..j];
        let value = m
            .params
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .ok_or_else(|| format!("missing parameter {name} of {} ({lang})", m.key))?;
        match value.strip_prefix('@') {
            Some(key) => out.push_str(&render(lang, &Msg::new(key))?),
            None => out.push_str(value),
        }
        rest = &r[j + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Renders in a language, falling back to English; the error, if any, for one log line.
pub fn text(lang: &str, m: &Msg) -> (String, Option<String>) {
    match render(lang, m) {
        Ok(s) => (s, None),
        Err(e) => {
            let en = render("en", m).unwrap_or_else(|_| m.key.clone());
            (en, Some(e))
        }
    }
}

/// A key without parameters.
pub fn key(lang: &str, k: &str) -> String {
    text(lang, &Msg::new(k)).0
}
