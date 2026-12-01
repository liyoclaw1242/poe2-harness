//! KD1, KD4, TX2: the detail of a fetched listing, kept by an allow-list. Only the fields named
//! here are ever kept; the decoder builds this from named fields and never copies objects.

use serde::Serialize;

/// KD4: at most this many lines (properties and modifiers) per listing.
pub const MAX_DETAIL_LINES: usize = 60;
/// KD4: at most this many characters per line; longer lines end with [`CUT_MARK`].
pub const MAX_LINE_CHARS: usize = 300;
pub const CUT_MARK: &str = " …";

/// KD1: the modifier kinds kept, in the order the detail block shows them, with the fetch
/// response's field for each.
pub const MOD_KINDS: [(&str, &str); 7] = [
    ("implicit", "implicitMods"),
    ("rune", "runeMods"),
    ("enchant", "enchantMods"),
    ("fractured", "fracturedMods"),
    ("explicit", "explicitMods"),
    ("desecrated", "desecratedMods"),
    ("crafted", "craftedMods"),
];

/// One property line: name and displayed value, as the site sends them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct DetailProperty {
    pub name: String,
    pub value: String,
}

/// One modifier line.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct DetailMod {
    /// One of [`MOD_KINDS`]' kinds.
    pub kind: String,
    pub text: String,
    /// The tier tag as the site gives it (e.g. `P1`, `S3`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    /// The modifier's required level, when sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    /// The trade stat id of the line, when sent in its usual shape: XR3's mark only. Kept in
    /// memory and never serialised (the stricter choice: not in `--json` either).
    #[serde(skip)]
    pub stat: Option<String>,
}

/// KD1: everything kept from a listing's item part.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ListingDetail {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rarity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_level: Option<u32>,
    pub corrupted: bool,
    /// `false` for an unidentified item.
    pub identified: bool,
    pub mirrored: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sockets: Option<u32>,
    pub properties: Vec<DetailProperty>,
    pub mods: Vec<DetailMod>,
    /// KD4: lines were dropped or shortened.
    pub cut: bool,
}

/// TX2: `[Key|Shown words]` becomes `Shown words`, `[Key]` becomes `Key`; unbalanced or nested
/// brackets are left as they are.
pub fn strip_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let close = after.find(']');
        let nested = after.find('[');
        match close {
            // balanced and not nested: `[Key|Shown]` or `[Key]`
            Some(c) if nested.is_none_or(|n| n > c) => {
                out.push_str(&rest[..open]);
                let inner = &after[..c];
                out.push_str(inner.split_once('|').map_or(inner, |(_, shown)| shown));
                rest = &after[c + 1..];
            }
            // unbalanced or nested: left as it is
            _ => {
                out.push_str(&rest[..open + 1]);
                rest = after;
                if nested.is_some_and(|n| close.is_some_and(|c| n < c)) {
                    // keep everything up to the outer close as it is
                    if let Some(end) = outer_close(after) {
                        out.push_str(&after[..=end]);
                        rest = &after[end + 1..];
                    }
                }
            }
        }
    }
    out.push_str(rest);
    out
}

/// The index of the `]` closing an outer bracket whose content starts at `s`.
fn outer_close(s: &str) -> Option<usize> {
    let mut depth = 1;
    for (i, c) in s.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// KD4: a line cut to [`MAX_LINE_CHARS`] with the mark; `true` when it was cut.
pub fn bound_line(s: &str) -> (String, bool) {
    if s.chars().count() <= MAX_LINE_CHARS {
        return (s.to_string(), false);
    }
    let mut t: String = s.chars().take(MAX_LINE_CHARS).collect();
    t.push_str(CUT_MARK);
    (t, true)
}
