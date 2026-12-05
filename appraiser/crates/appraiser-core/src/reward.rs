//! Remnant reward-list pricing (docs/research/2026-12-05-appraiser-remnant-pricing.md): the
//! rows read from one screenshot, matched exactly against the realm's static list, and priced
//! from the poe.ninja exchange overviews. Pure: the screenshot and the text recognition live in
//! the platform crates; nothing here reads the screen.

use crate::exchange::StaticEntry;
use crate::ninja::{self, ExchangeOverview};

/// One line the text recognition read, in pixels of the image it was given.
#[derive(Clone, Debug, PartialEq)]
pub struct OcrLine {
    pub text: String,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// One `<N>x <name>` row of the panel, in screen order.
#[derive(Clone, Debug, PartialEq)]
pub struct RawRow {
    pub qty: u32,
    pub name: String,
    /// The line as read, for Details (never logged).
    pub raw: String,
    pub top: f64,
}

/// Share of the image width a row's centre must lie in (the panel is at the left).
pub const LEFT_SHARE: f64 = 0.4;
/// At most this many exchange types are requested for one panel (review edit 3).
pub const MAX_TYPES: usize = 3;

/// Full-width digits and letters, the multiplication sign and full-width spaces to ASCII.
pub fn normalize(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{FF10}'..='\u{FF19}' | '\u{FF21}'..='\u{FF3A}' | '\u{FF41}'..='\u{FF5A}' => {
                char::from_u32(c as u32 - 0xFEE0).unwrap_or(c)
            }
            '\u{00D7}' | '\u{2715}' | '\u{2716}' => 'x',
            '\u{3000}' => ' ',
            // the typographic apostrophe of a name such as Glassblower's Bauble
            '\u{2019}' | '\u{2018}' | '\u{FF07}' => '\'',
            c => c,
        })
        .collect()
}

/// A CJK ideograph (the names of the Traditional Chinese client).
pub fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FA1F)
}

/// Characters read in the quantity's place for a digit (review edit 8).
fn quantity_digit(c: char) -> Option<char> {
    match c {
        '0'..='9' => Some(c),
        'l' | 'I' | '|' | 'i' | '!' => Some('1'),
        'O' | 'o' => Some('0'),
        _ => None,
    }
}

/// A row from one read line: `<N>x <name>`, N from 1 to 999.
pub fn parse_line(line: &str) -> Option<(u32, String)> {
    let t = normalize(line);
    let t = t.trim();
    let mut digits = String::new();
    let mut rest = t;
    for (i, c) in t.char_indices() {
        match quantity_digit(c) {
            Some(d) => digits.push(d),
            None => {
                rest = &t[i..];
                break;
            }
        }
    }
    if digits.is_empty() || digits.len() > 3 || digits.starts_with('0') {
        return None;
    }
    // a word such as "Ivory" never reads as a quantity: a real digit, or a single confusable
    let real = t.chars().take(digits.len()).any(|c| c.is_ascii_digit());
    if !real && digits.len() > 1 {
        return None;
    }
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('x').or_else(|| rest.strip_prefix('X'))?;
    let name = clean_name(rest);
    if name.is_empty() {
        return None;
    }
    let qty: u32 = digits.parse().ok()?;
    (1..=999).contains(&qty).then_some((qty, name))
}

/// Inner spaces removed from a CJK name (the engine may read `點 金 石`), runs of spaces folded
/// to one otherwise.
pub fn clean_name(s: &str) -> String {
    let s = s.trim();
    if s.chars().any(is_cjk) {
        s.chars().filter(|c| !c.is_whitespace()).collect()
    } else {
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// The rows of the lines whose centre lies left of `left_limit` pixels, top to bottom.
pub fn parse_rows(lines: &[OcrLine], left_limit: f64) -> Vec<RawRow> {
    let mut rows: Vec<RawRow> = lines
        .iter()
        .filter(|l| l.left + l.width / 2.0 < left_limit)
        .filter_map(|l| {
            parse_line(&l.text).map(|(qty, name)| RawRow {
                qty,
                name,
                raw: l.text.clone(),
                top: l.top,
            })
        })
        .collect();
    rows.sort_by(|a, b| a.top.total_cmp(&b.top));
    rows
}

/// Explicit reading confusions of the text recognition, tried only when the name as read is
/// not on the list (no fuzzy match beyond this table).
pub const NAME_CONFUSABLES: &[(&str, &str)] = &[("台金", "合金"), ("0rb", "Orb")];

/// The list entry named exactly `name`: as read, then ASCII case-insensitively, then with the
/// confusables table applied.
pub fn match_name<'a>(name: &str, entries: &'a [StaticEntry]) -> Option<&'a StaticEntry> {
    let exact = |n: &str| {
        entries.iter().find(|e| e.text == n).or_else(|| {
            n.is_ascii()
                .then(|| entries.iter().find(|e| e.text.eq_ignore_ascii_case(n)))
                .flatten()
        })
    };
    if let Some(e) = exact(name) {
        return Some(e);
    }
    let mut fixed = name.to_string();
    for (from, to) in NAME_CONFUSABLES {
        fixed = fixed.replace(from, to);
    }
    (fixed != name).then(|| exact(&fixed)).flatten()
}

/// The poe.ninja exchange type of a static-list group; `None` for a group poe.ninja does not
/// price (no `Currency` fallback on this path, review edit 1).
pub fn exchange_type(group: &str) -> Option<&'static str> {
    ninja::EXCHANGE_TYPES.iter().copied().find(|t| *t == group)
}

/// The distinct types to request, in first-seen order, at most `MAX_TYPES`.
pub fn types_to_request<'a>(groups: impl IntoIterator<Item = &'a str>) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for g in groups {
        if let Some(t) = exchange_type(g) {
            if !out.contains(&t) && out.len() < MAX_TYPES {
                out.push(t);
            }
        }
    }
    out
}

/// One row's price: the unit and the total in `unit`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowPrice {
    pub unit: f64,
    pub total: f64,
}

/// Quantity × poe.ninja's value of the item (by the static id, then the English name), in the
/// display unit; `None` when poe.ninja has no line for it or no rate for the unit.
pub fn price_row(
    ov: &ExchangeOverview,
    id: &str,
    english: Option<&str>,
    qty: u32,
    unit: &str,
) -> Option<RowPrice> {
    let q = ninja::currency_quote_by(ov, id, english, None)?;
    let per_primary = ninja::units_per_primary(ov, unit)?;
    let one = q.rate_primary.get() * per_primary;
    Some(RowPrice {
        unit: ninja::round_unit(one, unit),
        total: ninja::round_unit(one * f64::from(qty), unit),
    })
}

/// The row with the highest total; a tie goes to the first on screen.
pub fn best_index(totals: &[Option<f64>]) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, t) in totals.iter().enumerate() {
        if let Some(t) = *t {
            if best.is_none_or(|(_, b)| t > b) {
                best = Some((i, t));
            }
        }
    }
    best.map(|(i, _)| i)
}

/// Pixels of a screenshot in memory (BGRA, top-down rows). Never written anywhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl Image {
    /// Whether every pixel has one colour (a black frame of an exclusive-fullscreen game).
    pub fn is_uniform(&self) -> bool {
        let mut px = self.bgra.chunks_exact(4);
        let Some(first) = px.next() else {
            return true;
        };
        px.all(|p| p[..3] == first[..3])
    }

    /// Paints a rectangle (image pixels, clipped) black: our own window over the game is not
    /// read (review edit 6).
    pub fn blank(&mut self, left: i64, top: i64, right: i64, bottom: i64) {
        let (w, h) = (i64::from(self.width), i64::from(self.height));
        let (l, t, r, b) = (left.max(0), top.max(0), right.min(w), bottom.min(h));
        for y in t..b {
            for x in l..r {
                let i = ((y * w + x) * 4) as usize;
                self.bgra[i..i + 3].copy_from_slice(&[0, 0, 0]);
            }
        }
    }

    /// The left `share` of the image, greyscale, doubled when its height is under `small_h`
    /// (small text reads better larger) and scaled down to fit `max_dim` on either side (a tall
    /// window is never cropped; review edit 8).
    pub fn prepare(&self, share: f64, small_h: u32, max_dim: u32) -> Image {
        let cw = ((f64::from(self.width) * share).round() as u32).clamp(1, self.width.max(1));
        let ch = self.height.max(1);
        let mut scale = if ch < small_h { 2.0 } else { 1.0 };
        let fit = f64::from(max_dim.max(1)) / f64::from(cw.max(ch));
        if scale > fit {
            scale = fit;
        }
        let ow = ((f64::from(cw) * scale).floor() as u32).max(1);
        let oh = ((f64::from(ch) * scale).floor() as u32).max(1);
        let mut out = vec![0u8; (ow * oh * 4) as usize];
        for y in 0..oh {
            for x in 0..ow {
                let sx = ((f64::from(x) / scale) as u32).min(cw - 1);
                let sy = ((f64::from(y) / scale) as u32).min(ch - 1);
                let si = ((sy * self.width + sx) * 4) as usize;
                let p = &self.bgra[si..si + 4];
                let g = ((u32::from(p[2]) * 299 + u32::from(p[1]) * 587 + u32::from(p[0]) * 114)
                    / 1000) as u8;
                let di = ((y * ow + x) * 4) as usize;
                out[di..di + 4].copy_from_slice(&[g, g, g, 255]);
            }
        }
        Image {
            width: ow,
            height: oh,
            bgra: out,
        }
    }
}
