//! Appraiser item compare, phase 2 (docs/research/2026-12-03-appraiser-compare-ui.md, edits 2 and
//! 4): what pasted text is (a PoB export code, a link, or anything else, which goes on to the item
//! parser), and the check-up's main socket group. The engine's `load{code}` has the last word on a
//! code; this only keeps item text, links and PoE 1 builds away from it.

use serde_json::Value;
use std::io::Read;

/// Largest XML a code may inflate to. The largest of the local export codes (130 that decode)
/// inflates to 259,636 bytes; 4 MiB is sixteen times that, and bounds what a pasted deflate
/// stream (at most 64 KB of text, which zlib's 1032:1 limit lets grow to about 66 MB) can make us
/// hold in memory.
pub const MAX_XML: usize = 4 * 1024 * 1024;

/// What a pasted text is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pasted {
    /// Not a build: item text or anything else, for the item parser as before.
    NotCode,
    /// A link (pobb.in, poe.ninja, any URL): never fetched (owner decision 5).
    Url,
    /// A code whose XML root is `<PathOfBuilding2`: the trimmed text, for the engine's `load`.
    Build(String),
    /// A Path of Exile 1 build (`<PathOfBuilding` root).
    Poe1,
    /// Shaped as a code (base64 of a zlib or gzip stream) but it does not inflate, or its XML is
    /// not a PoB build.
    Unreadable,
    /// It inflates to more than `MAX_XML`.
    TooLarge,
}

/// The characters of a share code: base64url, the standard alphabet's `+` and `/` (PoB accepts
/// both), and `=` padding.
fn code_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '/' | '=')
}

/// Text made only of share-code characters and whitespace (no item header can be in it: an
/// item's lines hold `:` and spaces).
pub fn code_shaped(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty() && t.chars().all(|c| code_char(c) || c.is_whitespace())
}

fn is_url(t: &str) -> bool {
    let l = t.to_ascii_lowercase();
    !t.contains('\n')
        && (l.starts_with("http://")
            || l.starts_with("https://")
            || l.starts_with("www.")
            || l.starts_with("pobb.in/")
            || l.starts_with("poe.ninja/"))
}

/// The item header lines of the English and Traditional Chinese clients.
fn has_item_header(t: &str) -> bool {
    t.lines().any(|l| {
        let l = l.trim_start();
        l.starts_with("Rarity:")
            || l.starts_with("Item Class:")
            || l.starts_with("稀有度")
            || l.starts_with("物品種類")
    })
}

/// The XML's root element name, after an optional byte-order mark, XML declaration, comments
/// and whitespace (PoB writes `<?xml version="1.0" encoding="UTF-8"?>` before `<PathOfBuilding2>`).
fn root_name(xml: &[u8]) -> Option<String> {
    let mut s = std::str::from_utf8(&xml[..xml.len().min(4096)])
        .or_else(|e| std::str::from_utf8(&xml[..e.valid_up_to()]))
        .ok()?;
    s = s.trim_start_matches('\u{feff}');
    loop {
        s = s.trim_start();
        if let Some(r) = s.strip_prefix("<?") {
            s = &r[r.find("?>")? + 2..];
        } else if let Some(r) = s.strip_prefix("<!--") {
            s = &r[r.find("-->")? + 3..];
        } else {
            break;
        }
    }
    let r = s.strip_prefix('<')?;
    Some(
        r.chars()
            .take_while(|c| !c.is_whitespace() && *c != '>' && *c != '/')
            .collect(),
    )
}

/// Inflates a zlib or gzip stream up to `cap` bytes: `Err(true)` past the cap, `Err(false)` when
/// it does not inflate.
fn inflate_capped(data: &[u8], cap: usize) -> Result<Vec<u8>, bool> {
    let mut out = Vec::new();
    let limit = cap as u64 + 1;
    let read = if data.starts_with(&[0x1f, 0x8b]) {
        flate2::bufread::GzDecoder::new(data)
            .take(limit)
            .read_to_end(&mut out)
    } else {
        flate2::bufread::ZlibDecoder::new(data)
            .take(limit)
            .read_to_end(&mut out)
    };
    match read {
        Ok(_) if out.len() > cap => Err(true),
        Ok(_) => Ok(out),
        Err(_) => Err(false),
    }
}

/// Edit 2: trimmed text with no item header, made only of code characters, translated (`-`→`+`,
/// `_`→`/`, whitespace removed), base64-decoded and inflated under `MAX_XML`, whose XML root is
/// `PathOfBuilding2`. Text that does not decode to a zlib or gzip stream is `NotCode`.
pub fn classify(text: &str) -> Pasted {
    classify_capped(text, MAX_XML)
}

/// `classify` with another cap (tests).
pub fn classify_capped(text: &str, cap: usize) -> Pasted {
    let t = text.trim();
    if t.is_empty() || has_item_header(t) {
        return Pasted::NotCode;
    }
    if is_url(t) {
        return Pasted::Url;
    }
    if !code_shaped(t) {
        return Pasted::NotCode;
    }
    let translated: String = t
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            c => c,
        })
        .collect();
    let raw = crate::base64::decode(translated.as_bytes());
    // a zlib header (CMF 0x78: deflate, 32 KB window) or gzip's magic bytes
    if !(raw.first() == Some(&0x78) || raw.starts_with(&[0x1f, 0x8b])) {
        return Pasted::NotCode;
    }
    match inflate_capped(&raw, cap) {
        Err(true) => Pasted::TooLarge,
        Err(false) => Pasted::Unreadable,
        Ok(xml) => match root_name(&xml).as_deref() {
            Some("PathOfBuilding2") => Pasted::Build(t.to_string()),
            Some("PathOfBuilding") => Pasted::Poe1,
            _ => Pasted::Unreadable,
        },
    }
}

/// Edit 4: the check-up's main group from `checkup_groups`'s answer (ascending socket-group
/// order, value > 0 only): the first among the highest value, as the harness's stable sort on
/// `-value`. `(index, skill name)`, or `None` for no group with a value above 0.
pub fn main_group(groups: &Value) -> Option<(i64, String)> {
    let mut best: Option<(f64, i64, String)> = None;
    for g in groups["groups"].as_array()? {
        let (Some(v), Some(i)) = (g["value"].as_f64(), g["index"].as_i64()) else {
            continue;
        };
        if v > 0.0 && best.as_ref().is_none_or(|(b, _, _)| v > *b) {
            best = Some((v, i, g["skill"].as_str().unwrap_or("").to_string()));
        }
    }
    best.map(|(_, i, s)| (i, s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn code_of(xml: &str, gzip: bool) -> String {
        let z = crate::zlib::deflate(xml.as_bytes(), gzip).unwrap();
        String::from_utf8(crate::base64::encode(&z))
            .unwrap()
            .replace('+', "-")
            .replace('/', "_")
    }

    const XML2: &str =
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<PathOfBuilding2>\n<Build level=\"1\"/>\n</PathOfBuilding2>";

    #[test]
    fn a_code_with_dash_and_underscore_is_a_build() {
        // find a build whose code holds both URL-safe characters
        let mut found = false;
        for n in 0..400 {
            let xml = format!("{XML2}<!-- {n} {} -->", "x?>~".repeat(n));
            let code = code_of(&xml, false);
            if code.contains('-') && code.contains('_') {
                let pasted = format!("  {code}\n");
                assert_eq!(classify(&pasted), Pasted::Build(code.clone()));
                // whitespace inside the code is removed before decoding
                let split = format!("{}\n{}", &code[..10], &code[10..]);
                assert!(matches!(classify(&split), Pasted::Build(_)));
                found = true;
                break;
            }
        }
        assert!(found);
    }

    #[test]
    fn gzip_is_accepted() {
        let code = code_of(XML2, true);
        assert_eq!(classify(&code), Pasted::Build(code.clone()));
    }

    #[test]
    fn a_poe1_build_has_its_own_outcome() {
        let code = code_of(
            "<?xml version=\"1.0\"?><PathOfBuilding><Build/></PathOfBuilding>",
            false,
        );
        assert_eq!(classify(&code), Pasted::Poe1);
    }

    #[test]
    fn a_truncated_code_is_unreadable() {
        let code = code_of(&format!("{XML2}{}", "<!-- padding -->".repeat(200)), false);
        assert_eq!(classify(&code[..code.len() / 2]), Pasted::Unreadable);
    }

    #[test]
    fn other_xml_is_unreadable_and_a_large_one_is_too_large() {
        assert_eq!(
            classify(&code_of("<html></html>", false)),
            Pasted::Unreadable
        );
        let big = format!("{XML2}<!--{}-->", "a".repeat(5000));
        assert_eq!(
            classify_capped(&code_of(&big, false), 1000),
            Pasted::TooLarge
        );
        assert!(matches!(
            classify_capped(&code_of(&big, false), 10_000),
            Pasted::Build(_)
        ));
    }

    #[test]
    fn item_text_links_and_words_are_not_codes() {
        let ring =
            "Item Class: Rings\nRarity: Rare\nStorm Coil\nRuby Ring\n--------\n+10 to Strength";
        assert_eq!(classify(ring), Pasted::NotCode);
        assert_eq!(
            classify("稀有度: 稀有\n幽暗之環\n藍玉戒指"),
            Pasted::NotCode
        );
        assert_eq!(classify("hello"), Pasted::NotCode);
        assert_eq!(classify(""), Pasted::NotCode);
        assert_eq!(classify("https://pobb.in/cbIdNpC1nKDX"), Pasted::Url);
        assert_eq!(classify(" pobb.in/cbIdNpC1nKDX "), Pasted::Url);
        assert_eq!(classify("https://poe.ninja/poe2/builds/x"), Pasted::Url);
    }

    #[test]
    fn main_group_first_of_the_highest_value() {
        let g = |v: &[(i64, f64, &str)]| json!({"groups": v.iter().map(|(i, x, s)| json!({"index": i, "value": x, "skill": s})).collect::<Vec<_>>()});
        assert_eq!(
            main_group(&g(&[
                (1, 5.0, "A"),
                (3, 9.0, "B"),
                (4, 9.0, "C"),
                (6, 2.0, "D")
            ])),
            Some((3, "B".into()))
        );
        assert_eq!(main_group(&g(&[])), None);
        assert_eq!(main_group(&g(&[(2, 0.0, "Z")])), None);
        assert_eq!(main_group(&json!({})), None);
    }
}
