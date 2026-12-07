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
/// Share of the game window read (the holdings spec, review edit 1): the "I have" picker ends at
/// about 56% of the width, and the left 60% keeps the Remnant's scale at 1080p, 1440p and 4K.
pub const READ_SHARE: f64 = 0.6;
/// A holdings scan may ask for every exchange type (the holdings spec, review edit 11).
pub const HOLDINGS_MAX_TYPES: usize = ninja::EXCHANGE_TYPES.len();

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
    types_up_to(groups, MAX_TYPES)
}

/// The distinct types to request, in first-seen order, at most `cap`.
pub fn types_up_to<'a>(groups: impl IntoIterator<Item = &'a str>, cap: usize) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for g in groups {
        if let Some(t) = exchange_type(g) {
            if !out.contains(&t) && out.len() < cap {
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
        let scale = prepare_scale(self.width, self.height, share, small_h, max_dim);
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

/// The scale `Image::prepare` reads a `width`×`height` capture at for the left `share`: 2 when the
/// height is under `small_h`, else 1, and never more than fits `max_dim` on either side (HP0).
pub fn prepare_scale(width: u32, height: u32, share: f64, small_h: u32, max_dim: u32) -> f64 {
    let cw = ((f64::from(width) * share).round() as u32).clamp(1, width.max(1));
    let ch = height.max(1);
    let scale = if ch < small_h { 2.0 } else { 1.0 };
    let fit = f64::from(max_dim.max(1)) / f64::from(cw.max(ch));
    if scale > fit {
        fit
    } else {
        scale
    }
}

// ---------------------------------------------------------------------------------------------
// The holdings ("I have") pricing spec (docs/research/2026-12-07-appraiser-holdings-pricing.md):
// the cells of the currency exchange's item picker, read from the recognition's word boxes.

/// One word the text recognition read, in pixels of the image it was given; `line` is the index
/// of the engine's line it belongs to (a parallel structure: `OcrLine` is unchanged, review
/// edit 3).
#[derive(Clone, Debug, PartialEq)]
pub struct OcrWord {
    pub text: String,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub line: usize,
}

impl OcrWord {
    fn right(&self) -> f64 {
        self.left + self.width
    }
    fn centre_x(&self) -> f64 {
        self.left + self.width / 2.0
    }
    fn centre_y(&self) -> f64 {
        self.top + self.height / 2.0
    }
}

/// What one read of the recognition gives: its lines and their words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OcrRead {
    pub lines: Vec<OcrLine>,
    pub words: Vec<OcrWord>,
}

/// Words joined as read: no space between two non-ASCII characters (Chinese read one word per
/// character), one space otherwise.
pub fn join_words<'a>(words: impl IntoIterator<Item = &'a OcrWord>) -> String {
    let mut out = String::new();
    for w in words {
        let wide = |c: Option<char>| c.is_some_and(|c| !c.is_ascii());
        let glued = wide(out.chars().next_back()) && wide(w.text.chars().next());
        if !out.is_empty() && !glued {
            out.push(' ');
        }
        out.push_str(w.text.trim());
    }
    out
}

/// The lines as the Remnant parser sees them (review edit 2): a line with words keeps only the
/// words whose centre lies left of `left_limit` (a wide read may join a row with text to its
/// right); a line no word of which lies left of it is dropped; a line without words is kept.
pub fn clip_lines(lines: &[OcrLine], words: &[OcrWord], left_limit: f64) -> Vec<OcrLine> {
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let mine: Vec<&OcrWord> = words.iter().filter(|w| w.line == i).collect();
        if mine.is_empty() {
            out.push(l.clone());
            continue;
        }
        let mut kept: Vec<&OcrWord> = mine
            .into_iter()
            .filter(|w| w.centre_x() < left_limit)
            .collect();
        if kept.is_empty() {
            continue;
        }
        kept.sort_by(|a, b| a.left.total_cmp(&b.left));
        let left = kept.iter().map(|w| w.left).fold(f64::MAX, f64::min);
        let top = kept.iter().map(|w| w.top).fold(f64::MAX, f64::min);
        let right = kept.iter().map(|w| w.right()).fold(f64::MIN, f64::max);
        let bottom = kept
            .iter()
            .map(|w| w.top + w.height)
            .fold(f64::MIN, f64::max);
        out.push(OcrLine {
            text: join_words(kept),
            left,
            top,
            width: right - left,
            height: bottom - top,
        });
    }
    out
}

/// Words of one engine line join into one segment while the gap to the next is under this many
/// line heights (review edit 4).
pub const WORD_GAP: f64 = 1.0;
/// A quantity lies left of its name's left edge by at most this many of the name's line heights
/// (spec step 4; review edit 5).
pub const QTY_MAX_LEFT: f64 = 3.0;
/// A quantity's vertical centre lies between the name's top less this many line heights and the
/// name's vertical centre (the number sits at the icon's top-left, slightly above the name).
pub const QTY_ABOVE: f64 = 1.0;
/// A wrapped name's second line starts at the first line's left edge within this many line
/// heights (review edit 6)…
pub const WRAP_LEFT: f64 = 0.5;
/// …and its top lies at most this many line heights below the first line's top.
pub const WRAP_TOP: f64 = 1.6;
/// A quantity's box may reach this share of the name's line height past the name's left edge
/// (rounding of the boxes).
const QTY_OVERLAP: f64 = 0.25;
/// Segments whose vertical centres differ by more than this share of their height are on
/// different text lines even when the engine joined them into one.
const SAME_LINE: f64 = 0.5;

/// What a cell's name is.
#[derive(Clone, Debug, PartialEq)]
pub enum CellName {
    /// Exactly on the list (after the confusables table).
    Matched(StaticEntry),
    /// A name with a parenthesised second line (an uncut gem with its level): shown, never
    /// priced as its generic first line (review edit 6).
    NameOnly(String),
    /// On no list: shown as read, never guessed.
    Unrecognised(String),
}

/// One cell of the "I have" picker.
#[derive(Clone, Debug, PartialEq)]
pub struct HoldingCell {
    /// `None`: no quantity was read beside a name on the list (shown as "1?", never priced into
    /// a total).
    pub qty: Option<u32>,
    pub name: CellName,
    /// The cell's words as read, for Details (never logged).
    pub raw: String,
    pub left: f64,
    pub top: f64,
}

/// A run of words of one engine line.
#[derive(Clone, Debug)]
struct Segment {
    text: String,
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Segment {
    fn of(words: &[&OcrWord]) -> Segment {
        Segment {
            text: join_words(words.iter().copied()),
            left: words.iter().map(|w| w.left).fold(f64::MAX, f64::min),
            top: words.iter().map(|w| w.top).fold(f64::MAX, f64::min),
            right: words.iter().map(|w| w.right()).fold(f64::MIN, f64::max),
            bottom: words
                .iter()
                .map(|w| w.top + w.height)
                .fold(f64::MIN, f64::max),
        }
    }
    fn height(&self) -> f64 {
        (self.bottom - self.top).max(1.0)
    }
    fn centre_y(&self) -> f64 {
        (self.top + self.bottom) / 2.0
    }
}

/// Every character of a word is a digit or a digit's confusable.
fn digit_like(w: &OcrWord) -> bool {
    let t = normalize(w.text.trim());
    !t.is_empty() && t.chars().all(|c| quantity_digit(c).is_some())
}

/// A quantity from a run of digit-like words: 1 to 5 digits, no leading zero, at least one real
/// digit (a lone `l`, `I` or `O` from icon art is never a quantity; review edit 4).
fn quantity_of(words: &[&OcrWord]) -> Option<u32> {
    let t: String = words.iter().map(|w| normalize(w.text.trim())).collect();
    let digits: String = t.chars().filter_map(quantity_digit).collect();
    if digits.is_empty() || digits.len() > 5 || digits.starts_with('0') {
        return None;
    }
    if !t.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Text that can be a name: a letter or ideograph that is not a digit's confusable.
fn name_like(text: &str) -> bool {
    text.chars()
        .any(|c| c.is_alphabetic() && quantity_digit(c).is_none())
}

fn parenthesised(text: &str) -> bool {
    text.trim_start().starts_with(['(', '（'])
}

/// The holdings cells of a read (HP1): quantities paired one to one with the names right of them
/// and slightly below, names matched exactly on `entries` (wrapped names joined), in row then
/// column order. Headers and other text carry no quantity and drop out; a quantity with no name
/// beside it is ignored; a name on the list with no quantity is kept with an unknown quantity
/// only when it starts at the left edge of a column of paired cells (a cell clipped at the
/// scroll edge; a centred section header never does).
pub fn parse_holdings(words: &[OcrWord], entries: &[StaticEntry]) -> Vec<HoldingCell> {
    // 1. segments of each engine line: split at wide gaps and at a change of text line; a
    //    leading run of digit-like words is the quantity, the rest the name
    let mut by_line: std::collections::BTreeMap<usize, Vec<&OcrWord>> = Default::default();
    for w in words.iter().filter(|w| !w.text.trim().is_empty()) {
        by_line.entry(w.line).or_default().push(w);
    }
    let mut qtys: Vec<(Segment, u32)> = Vec::new();
    let mut names: Vec<Segment> = Vec::new();
    for ws in by_line.values_mut() {
        ws.sort_by(|a, b| a.left.total_cmp(&b.left));
        let mut runs: Vec<Vec<&OcrWord>> = Vec::new();
        for w in ws.iter().copied() {
            let split = runs.last().and_then(|r| r.last()).is_none_or(|p| {
                let h = p.height.max(w.height).max(1.0);
                w.left - p.right() > WORD_GAP * h
                    || (w.centre_y() - p.centre_y()).abs() > SAME_LINE * h
            });
            if split {
                runs.push(vec![w]);
            } else if let Some(r) = runs.last_mut() {
                r.push(w);
            }
        }
        for run in runs {
            let lead = run.iter().take_while(|w| digit_like(w)).count();
            if lead == run.len() {
                if let Some(q) = quantity_of(&run) {
                    qtys.push((Segment::of(&run), q));
                }
                continue;
            }
            let rest = &run[lead..];
            if lead > 0 {
                if let Some(q) = quantity_of(&run[..lead]) {
                    qtys.push((Segment::of(&run[..lead]), q));
                } else {
                    // no quantity: the digits stay part of the name
                    let seg = Segment::of(&run);
                    if name_like(&seg.text) {
                        names.push(seg);
                    }
                    continue;
                }
            }
            let seg = Segment::of(rest);
            if name_like(&seg.text) {
                names.push(seg);
            }
        }
    }
    names.sort_by(|a, b| a.top.total_cmp(&b.top).then(a.left.total_cmp(&b.left)));
    // 2. pairing (review edit 5): every (name, quantity) inside the window, nearest first, one
    //    to one; ties to row-then-column order
    let mut cands: Vec<(f64, usize, usize)> = Vec::new();
    for (ni, n) in names.iter().enumerate() {
        let h = n.height();
        for (qi, (q, _)) in qtys.iter().enumerate() {
            let qc = q.centre_y();
            let left_ok =
                q.right <= n.left + QTY_OVERLAP * h && n.left - q.right <= QTY_MAX_LEFT * h;
            let up_ok = qc >= n.top - QTY_ABOVE * h && qc <= n.centre_y();
            if left_ok && up_ok {
                let dx = (n.left - q.right).max(0.0);
                let dy = n.centre_y() - qc;
                cands.push(((dx * dx + dy * dy).sqrt(), ni, qi));
            }
        }
    }
    cands.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut name_qty: Vec<Option<usize>> = vec![None; names.len()];
    let mut used = vec![false; qtys.len()];
    for (_, ni, qi) in cands {
        if name_qty[ni].is_none() && !used[qi] {
            name_qty[ni] = Some(qi);
            used[qi] = true;
        }
    }
    // 3. names: wrapped second lines joined (review edit 6), matched on the list
    let mut consumed = vec![false; names.len()];
    let continuation = |ni: usize, consumed: &[bool]| -> Option<usize> {
        let n = &names[ni];
        let h = n.height();
        (0..names.len())
            .filter(|&ci| ci != ni && !consumed[ci] && name_qty[ci].is_none())
            .filter(|&ci| {
                let c = &names[ci];
                (c.left - n.left).abs() <= WRAP_LEFT * h
                    && c.top > n.top
                    && c.top - n.top <= WRAP_TOP * h
            })
            .min_by(|&a, &b| names[a].top.total_cmp(&names[b].top))
    };
    let resolve = |first: &Segment, second: Option<&Segment>| -> CellName {
        let one = clean_name(&first.text);
        if let Some(s) = second {
            let joined = clean_name(&format!("{} {}", first.text, s.text));
            if parenthesised(&s.text) {
                return CellName::NameOnly(joined);
            }
            if let Some(e) = match_name(&joined, entries) {
                return CellName::Matched(e.clone());
            }
            if let Some(e) = match_name(&one, entries) {
                return CellName::Matched(e.clone());
            }
            return CellName::Unrecognised(joined);
        }
        match match_name(&one, entries) {
            Some(e) => CellName::Matched(e.clone()),
            None => CellName::Unrecognised(one),
        }
    };
    let mut cells: Vec<HoldingCell> = Vec::new();
    let mut paired_lefts: Vec<(f64, f64)> = Vec::new();
    for ni in 0..names.len() {
        let Some(qi) = name_qty[ni] else { continue };
        consumed[ni] = true;
        let second = continuation(ni, &consumed);
        if let Some(ci) = second {
            consumed[ci] = true;
        }
        let n = &names[ni];
        let s = second.map(|ci| &names[ci]);
        let (q, qty) = &qtys[qi];
        let raw = match s {
            Some(s) => format!("{} {} {}", q.text, n.text, s.text),
            None => format!("{} {}", q.text, n.text),
        };
        paired_lefts.push((n.left, n.height()));
        cells.push(HoldingCell {
            qty: Some(*qty),
            name: resolve(n, s),
            raw,
            left: n.left,
            top: n.top,
        });
    }
    // 4. names on the list with no quantity, at a column's left edge
    for ni in 0..names.len() {
        if consumed[ni] {
            continue;
        }
        let n = &names[ni];
        let aligned = paired_lefts
            .iter()
            .any(|(l, h)| (n.left - l).abs() <= WRAP_LEFT * h.max(n.height()));
        if !aligned {
            continue;
        }
        let second = continuation(ni, &consumed);
        let s = second.map(|ci| &names[ci]);
        if let CellName::Matched(e) = resolve(n, s) {
            consumed[ni] = true;
            if let Some(ci) = second {
                consumed[ci] = true;
            }
            let raw = match s {
                Some(s) => format!("{} {}", n.text, s.text),
                None => n.text.clone(),
            };
            cells.push(HoldingCell {
                qty: None,
                name: CellName::Matched(e),
                raw,
                left: n.left,
                top: n.top,
            });
        }
    }
    // 5. row then column: a row is the cells whose tops lie within half a line height (of the
    //    paired cells: a tall heading elsewhere does not widen it)
    cells.sort_by(|a, b| a.top.total_cmp(&b.top));
    let tol = SAME_LINE * paired_lefts.iter().map(|(_, h)| *h).fold(1.0, f64::max);
    let mut rows: Vec<Vec<HoldingCell>> = Vec::new();
    for c in cells {
        match rows.last_mut() {
            Some(r) if (c.top - r[0].top).abs() <= tol => r.push(c),
            _ => rows.push(vec![c]),
        }
    }
    rows.into_iter()
        .flat_map(|mut r| {
            r.sort_by(|a, b| a.left.total_cmp(&b.left));
            r
        })
        .collect()
}
