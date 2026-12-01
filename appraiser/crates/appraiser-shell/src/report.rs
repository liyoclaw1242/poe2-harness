//! The Report link (RP2–RP4): a GitHub issue page the user reviews and submits.

use serde_json::Value;

pub const REPORT_URL: &str = "https://github.com/liyoclaw1242/poe2-harness/issues/new";
pub const MAX_URL_LEN: usize = 7000;
pub const CUT_MARKER: &str = "[cut to fit the URL limit]";
/// Keys removed from the request JSON at any depth (case-insensitive substring).
pub const REDACTED_KEYS: [&str; 6] = [
    "account",
    "session",
    "token",
    "cookie",
    "authorization",
    "password",
];

pub fn redact(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.retain(|k, _| {
                let k = k.to_ascii_lowercase();
                !REDACTED_KEYS.iter().any(|r| k.contains(r))
            });
            m.values_mut().for_each(redact);
        }
        Value::Array(a) => a.iter_mut().for_each(redact),
        _ => {}
    }
}

/// The item text without its `Note:` section.
pub fn strip_note(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let sections: Vec<&str> = text.split("\n--------\n").collect();
    let kept: Vec<&str> = sections
        .into_iter()
        .filter(|s| !s.trim_start().starts_with("Note:") && !s.trim_start().starts_with("備註:"))
        .collect();
    kept.join("\n--------\n").trim_end().to_string()
}

/// SC2: the same, with the key skeleton of a response this version did not understand (key
/// names only, never values).
pub fn report_url_with_skeleton(
    version: &str,
    realm: &str,
    language: &str,
    item_text: &str,
    request: &Value,
    skeleton: Option<&str>,
) -> String {
    report_body_url(version, realm, language, item_text, request, skeleton)
}

pub fn report_url(
    version: &str,
    realm: &str,
    language: &str,
    item_text: &str,
    request: &Value,
) -> String {
    report_body_url(version, realm, language, item_text, request, None)
}

fn report_body_url(
    version: &str,
    realm: &str,
    language: &str,
    item_text: &str,
    request: &Value,
    skeleton: Option<&str>,
) -> String {
    use appraiser_core::link::percent_encode;
    let mut req = request.clone();
    redact(&mut req);
    let req = serde_json::to_string_pretty(&req).unwrap_or_default();
    let title = percent_encode("appraiser: price check report");
    let mut body = format!(
        "Tool version: {version}\nRealm: {realm}\nLanguage: {language}\n\nItem text:\n```\n{}\n```\n\nRequest:\n```json\n{req}\n```\n",
        strip_note(item_text)
    );
    // SC2: the key names of an answer this version did not understand; never values
    if let Some(s) = skeleton {
        body.push_str(&format!(
            "\nThe site's answer was not understood. Its key names:\n```\n{s}\n```\n"
        ));
    }
    let url_for = |b: &str| format!("{REPORT_URL}?title={title}&body={}", percent_encode(b));
    let full = url_for(&body);
    if full.len() <= MAX_URL_LEN {
        return full;
    }
    let lines: Vec<&str> = body.lines().collect();
    let (mut lo, mut hi) = (0usize, lines.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let cand = format!("{}\n{CUT_MARKER}", lines[..mid].join("\n"));
        if url_for(&cand).len() <= MAX_URL_LEN {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    url_for(&format!("{}\n{CUT_MARKER}", lines[..lo].join("\n")))
}
