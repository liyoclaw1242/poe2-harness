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
/// display unit, rounded; `None` when poe.ninja has no line for it or no rate for the unit. The
/// app no longer uses it (it prices unrounded, holdings round 2); kept for the core RP3 tests.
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
    /// `None`: no quantity was read for a cell on the list (shown as "?", never priced into a
    /// total).
    pub qty: Option<u32>,
    pub name: CellName,
    /// The cell's words as read in the panel read, for Details (never logged).
    pub raw: String,
    pub left: f64,
    pub top: f64,
    /// The quantity the panel read paired with the name, if any.
    pub panel_qty: Option<u32>,
    /// What the quantity pass read in the cell's tile (digits and confusables only).
    pub tile_text: Option<String>,
    /// Where `qty` came from.
    pub source: QtySource,
}

/// Where a cell's quantity came from (holdings round 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QtySource {
    /// The quantity pass over the cell's tile.
    Tile,
    /// The panel read (the tile gave nothing).
    Panel,
    Unknown,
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

/// The holdings cells of a read with no pixels (HP1): the name stage, then the cells without a
/// quantity pass (a name with no quantity of its own is kept, unknown, when it starts at the left
/// edge of another matched name on another row; with pixels, `holdings_cells` also asks for
/// white in its icon's corner).
pub fn parse_holdings(words: &[OcrWord], entries: &[StaticEntry]) -> Vec<HoldingCell> {
    holdings_cells(&holdings_names(words, entries), None)
}

/// One name of the panel read (holdings round 2, review edit 2): its resolved text, its first
/// line's box (prepared pixels) and the quantity the panel read paired with it.
#[derive(Clone, Debug, PartialEq)]
pub struct NameCell {
    pub name: CellName,
    /// The name's words as read (with its continuation), for Details (never logged).
    pub raw: String,
    pub left: f64,
    pub top: f64,
    /// The top of the name's last line (its own top when it has one line).
    pub last_top: f64,
    pub height: f64,
    pub panel_qty: Option<u32>,
    /// The quantity's words as read.
    pub panel_text: Option<String>,
}

/// The names of a read and the median height of the matched ones (the one `h` of review edit 5).
#[derive(Clone, Debug, PartialEq)]
pub struct NameStage {
    pub cells: Vec<NameCell>,
    pub h: f64,
}

impl NameStage {
    /// Whether `cells[i]` starts at the left edge of another matched name on another row.
    pub fn aligned(&self, i: usize) -> bool {
        let c = &self.cells[i];
        self.cells.iter().enumerate().any(|(j, o)| {
            j != i
                && matches!(o.name, CellName::Matched(_))
                && (o.left - c.left).abs() <= WRAP_LEFT * self.h
                && (o.top - c.top).abs() > SAME_LINE * self.h
        })
    }
}

/// The name stage (review edit 2): segments, the panel read's quantities paired one to one, wrapped
/// names joined (continuations consumed before any tile is built), names matched exactly. Keeps
/// every paired name, every unpaired matched name, and unpaired unrecognised names (a tile may
/// still give them a quantity at a column's edge); in row then column order.
pub fn holdings_names(words: &[OcrWord], entries: &[StaticEntry]) -> NameStage {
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
    // 2. pairing (round-1 review edit 5): every (name, quantity) inside the window, nearest
    //    first, one to one; ties to row-then-column order
    let mut cands: Vec<(f64, usize, usize)> = Vec::new();
    for (ni, n) in names.iter().enumerate() {
        // a level line ("（等級 4）") only ever continues a name
        if parenthesised(&n.text) {
            continue;
        }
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
    // 3. names: wrapped second lines joined (round-1 review edit 6), matched on the list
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
    let mut cells: Vec<NameCell> = Vec::new();
    // paired names first (they take their continuations), then the rest in row order
    for pass in [true, false] {
        for ni in 0..names.len() {
            if consumed[ni] || name_qty[ni].is_some() != pass || parenthesised(&names[ni].text) {
                continue;
            }
            consumed[ni] = true;
            let second = continuation(ni, &consumed);
            if let Some(ci) = second {
                consumed[ci] = true;
            }
            let n = &names[ni];
            let s = second.map(|ci| &names[ci]);
            let name = resolve(n, s);
            if !pass && matches!(name, CellName::NameOnly(_)) {
                continue;
            }
            let raw = match s {
                Some(s) => format!("{} {}", n.text, s.text),
                None => n.text.clone(),
            };
            let q = name_qty[ni].map(|qi| &qtys[qi]);
            cells.push(NameCell {
                name,
                raw,
                left: n.left,
                top: n.top,
                last_top: s.map_or(n.top, |s| s.top),
                height: n.height(),
                panel_qty: q.map(|q| q.1),
                panel_text: q.map(|q| q.0.text.clone()),
            });
        }
    }
    cells.sort_by(|a, b| a.top.total_cmp(&b.top).then(a.left.total_cmp(&b.left)));
    let mut hs: Vec<f64> = cells
        .iter()
        .filter(|c| matches!(c.name, CellName::Matched(_)))
        .map(|c| c.height)
        .collect();
    hs.sort_by(f64::total_cmp);
    let h = if hs.is_empty() {
        cells.iter().map(|c| c.height).fold(1.0, f64::max)
    } else {
        hs[hs.len() / 2]
    };
    NameStage { cells, h }
}

// ---------------------------------------------------------------------------------------------
// The quantity pass (holdings round 2): one tile per name from the same captured image, white
// digits kept as black on white, all tiles in one mosaic read once more. Settings from the
// offline evaluation recorded in the spec (macOS Vision on the owner's screenshots; zh-TW).

/// A tile's crop, in name-height units `h` left of the name's left edge…
pub const TILE_LEFT: f64 = 2.6;
/// (0.2h, not the evaluation's 0.5h: a four-digit number may end 0.43h before the name, and the
/// edge band must clear its anti-aliased end; the tier mark this lets in is cut by the bottom
/// edge and dropped.)
pub const TILE_RIGHT: f64 = 0.2;
/// …and around the name's centre `c` = (first line's top + last line's top + h) / 2 (the median
/// `h`, so a descender does not move it; a wrapped name's whole height counts).
pub const TILE_TOP: f64 = 1.25;
pub const TILE_BOTTOM: f64 = 0.05;
/// Mask components shorter than this many `h` are specks (dropped).
pub const SPECK: f64 = 0.35;
/// A kept component within this many `h` (at least a pixel) of the crop's left, right or top
/// edge may be a cut number: the tile's quantity is unknown. One within it of the bottom edge is
/// the icon's tier mark (digits sit above): dropped. Anti-aliased glyph ends are not near-white,
/// so a cut digit's mask can stop just short of the edge.
pub const EDGE_NEAR: f64 = 0.1;
/// Components of a number lie at most this many `h` apart (the game's digits 0.05h–0.1h); a
/// component after a wider gap (an icon sparkle, about 0.25h–0.3h on) is dropped.
pub const LEAK_GAP: f64 = 0.25;
/// A kept component taller than this many `h` is no digit (art): the tile is unknown.
pub const MAX_GLYPH: f64 = 1.1 * DIGIT_H;
/// The tier mark starts at or below `c − TIER_TOP·h`; a component reaching the bottom band from
/// higher up is a digit joined to art (unknown), never dropped.
pub const TIER_TOP: f64 = 0.45;
/// A digit's height in `h` (13 px digits under 17 px names), and the share of it a tile's
/// tallest component must reach for the tile's quantity to count (review edit 7).
pub const DIGIT_H: f64 = 0.75;
pub const DIGIT_ACCEPT: f64 = 0.6;
/// The upscale of a tile in the mosaic (bilinear), reduced when the mosaic would not fit.
pub const TILE_SCALE: f64 = 4.0;
pub const TILES_PER_ROW: usize = 6;
pub const MAX_TILES: usize = 60;
/// The mosaic's smallest side, in pixels (the engine's floor).
pub const MOSAIC_MIN: u32 = 40;
/// Words of one tile closer than this share of their height are one token.
pub const TILE_JOIN: f64 = 0.5;
/// Each tile is drawn twice, the second copy this many glyph heights after the first's ink:
/// Windows' engine skips a lone glyph (CI runs 47757063359 and 47760455514 read "12" and "1779"
/// but no single digit, even with the copy a crop's width away), and a single digit with its copy
/// close by is two neighbouring glyphs. The two readings must agree. The slot reserves this many
/// tile heights between the copies.
pub const COPY_GAP: f64 = 0.5;

/// A near-white, low-saturation pixel: the quantity's colour, not the icon's art.
pub fn near_white(b: u8, g: u8, r: u8) -> bool {
    let (lo, hi) = (b.min(g).min(r), b.max(g).max(r));
    lo >= 185 && hi - lo <= 40
}

/// A rectangle of the capture, in its pixels (end exclusive).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileRect {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

/// The crop of a name's icon corner in the capture (review edit 4): prepared coordinates divided
/// by the read's scale (the read starts at x = 0), clamped to the capture; `None` when nothing of
/// it lies in the capture. `h` is the median name height, in prepared pixels.
pub fn tile_rect(cell: &NameCell, h: f64, scale: f64, width: u32, height: u32) -> Option<TileRect> {
    let s = if scale > 0.0 { scale } else { 1.0 };
    let c = (cell.top + cell.last_top + h) / 2.0;
    let x0 = ((cell.left - TILE_LEFT * h) / s).max(0.0);
    let x1 = ((cell.left - TILE_RIGHT * h) / s).min(f64::from(width));
    let y0 = ((c - TILE_TOP * h) / s).max(0.0);
    let y1 = ((c - TILE_BOTTOM * h) / s).min(f64::from(height));
    let r = TileRect {
        x0: x0 as u32,
        y0: y0 as u32,
        x1: x1.max(0.0) as u32,
        y1: y1.max(0.0) as u32,
    };
    (r.x1 > r.x0 && r.y1 > r.y0).then_some(r)
}

/// One tile of the quantity pass.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// The index of its name in `NameStage::cells`.
    pub cell: usize,
    pub rect: TileRect,
    /// Kept mask pixels (white components at least `SPECK` h tall).
    pub white: usize,
    /// The tallest kept component, in capture pixels.
    pub tallest: u32,
    /// Some kept component is not a speck: the cell has an icon with a number.
    pub mask_ok: bool,
    /// A kept pixel touches the crop's edge: the number may be cut (review edit 6).
    pub edge: bool,
    /// Where it lies in the mosaic (x, y, width, height), both copies; `None`: not placed
    /// (empty).
    pub slot: Option<(f64, f64, f64, f64)>,
    /// The second copy's offset from the first, and the line between the two copies' ink, in
    /// mosaic pixels (0 when not placed).
    pub copy_dx: f64,
    pub mid: f64,
}

/// The tiles and the mosaic image to read (in memory only; never logged or carried out of the
/// scan).
#[derive(Clone, Debug, PartialEq)]
pub struct Mosaic {
    pub image: Image,
    pub tiles: Vec<Tile>,
    /// The upscale used (`TILE_SCALE`, or less to fit).
    pub factor: f64,
    /// The median name height in capture pixels.
    pub h: f64,
}

/// Whether a name gets a tile: a matched name (never an uncut gem, whose silver icon and level
/// line give noise), or an unrecognised name at a column's edge (review edit 9).
fn wants_tile(stage: &NameStage, i: usize) -> bool {
    match &stage.cells[i].name {
        CellName::Matched(e) => e.group != "UncutGems",
        CellName::Unrecognised(_) => stage.aligned(i),
        CellName::NameOnly(_) => false,
    }
}

/// The mask of one crop: near-white pixels in components at least `SPECK` h tall (8-connected).
fn tile_mask(image: &Image, r: TileRect, h: f64) -> (Vec<bool>, usize, u32, bool) {
    let (w, hh) = ((r.x1 - r.x0) as usize, (r.y1 - r.y0) as usize);
    let mut white = vec![false; w * hh];
    for y in 0..hh {
        for x in 0..w {
            let i = (((r.y0 as usize + y) * image.width as usize) + r.x0 as usize + x) * 4;
            let p = &image.bgra[i..i + 3];
            white[y * w + x] = near_white(p[0], p[1], p[2]);
        }
    }
    let mut kept = vec![false; w * hh];
    let mut seen = vec![false; w * hh];
    let (mut count, mut tallest, mut edge) = (0usize, 0u32, false);
    let near = ((EDGE_NEAR * h).round() as usize).max(1);
    // components that may be digits: (left, right, top, pixels)
    let mut comps: Vec<(usize, usize, usize, Vec<usize>)> = Vec::new();
    // components dropped as tier marks: (left, right, height); a digit-height one beside the
    // number means a digit was lost (review 1)
    let mut dropped: Vec<(usize, usize, usize)> = Vec::new();
    // the first crop row of the tier zone (c − TIER_TOP·h; the crop starts at c − TILE_TOP·h)
    let tier_row = ((TILE_TOP - TIER_TOP) * h).floor() as usize;
    for start in 0..w * hh {
        if !white[start] || seen[start] {
            continue;
        }
        let mut comp = Vec::new();
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(i) = stack.pop() {
            comp.push(i);
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= hh as i64 {
                        continue;
                    }
                    let j = ny as usize * w + nx as usize;
                    if white[j] && !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        let top = comp.iter().map(|i| i / w).min().unwrap_or(0);
        let bottom = comp.iter().map(|i| i / w).max().unwrap_or(0);
        let tall = (bottom - top + 1) as u32;
        if f64::from(tall) < SPECK * h {
            continue;
        }
        let left = comp.iter().map(|i| i % w).min().unwrap_or(0);
        let right = comp.iter().map(|i| i % w).max().unwrap_or(0);
        // at most `near` columns or rows between the component and the edge
        if bottom + near + 1 >= hh {
            if top >= tier_row {
                // the tier mark, cut by the crop's bottom
                dropped.push((left, right, bottom - top + 1));
            } else {
                // reaching the bottom from the digits' rows: a digit joined to art
                edge = true;
            }
            continue;
        }
        comps.push((left, right, top, comp));
    }
    // the number is the leftmost run: components no more than `LEAK_GAP` h apart; anything after
    // a wider gap is the icon's art (a sparkle), dropped
    comps.sort_by_key(|c| c.0);
    let mut run: Option<(usize, usize)> = None;
    for (left, right, top, comp) in comps {
        if let Some((_, r)) = run {
            let gap = left.saturating_sub(r + 1);
            if gap as f64 > LEAK_GAP * h {
                break;
            }
        }
        run = Some(run.map_or((left, right), |(l, r)| (l.min(left), r.max(right))));
        let bottom = comp.iter().map(|i| i / w).max().unwrap_or(0);
        let tall = (bottom - top + 1) as u32;
        edge |= left <= near || top <= near || right + near + 1 >= w;
        // taller than any digit: art
        edge |= f64::from(tall) > MAX_GLYPH * h;
        tallest = tallest.max(tall);
        for &i in &comp {
            kept[i] = true;
            count += 1;
        }
    }
    // a digit-height component dropped inside or right after the number: a digit was lost
    if let Some((l, r)) = run {
        let reach = (LEAK_GAP * h).ceil() as usize;
        edge |= dropped.iter().any(|&(dl, dr, dh)| {
            dh as f64 >= DIGIT_ACCEPT * DIGIT_H * h && dl <= r + reach && dr + reach >= l
        });
    }
    (kept, count, tallest, edge)
}

/// The quantity pass's tiles and mosaic (H2-1): a crop per wanted name (at most `MAX_TILES`)
/// from the capture as blanked, its mask, and the non-empty ones laid out `TILES_PER_ROW` to a
/// row with gaps of one tile height, black on white, scaled up (bilinear) by `TILE_SCALE` or less
/// so that both sides fit `max_dim` (and are at least `MOSAIC_MIN`).
pub fn build_mosaic(image: &Image, stage: &NameStage, scale: f64, max_dim: u32) -> Mosaic {
    let s = if scale > 0.0 { scale } else { 1.0 };
    let h = stage.h / s;
    let mut tiles = Vec::new();
    let mut masks = Vec::new();
    for i in 0..stage.cells.len() {
        if tiles.len() >= MAX_TILES || !wants_tile(stage, i) {
            continue;
        }
        let Some(rect) = tile_rect(&stage.cells[i], stage.h, s, image.width, image.height) else {
            continue;
        };
        let (mask, white, tallest, edge) = tile_mask(image, rect, h);
        tiles.push(Tile {
            cell: i,
            rect,
            white,
            tallest,
            mask_ok: white > 0,
            edge,
            slot: None,
            copy_dx: 0.0,
            mid: 0.0,
        });
        masks.push(mask);
    }
    let placed: Vec<usize> = (0..tiles.len()).filter(|&i| tiles[i].mask_ok).collect();
    let cw = tiles
        .iter()
        .map(|t| t.rect.x1 - t.rect.x0)
        .max()
        .unwrap_or(1);
    let ch = tiles
        .iter()
        .map(|t| t.rect.y1 - t.rect.y0)
        .max()
        .unwrap_or(1);
    let cols = placed.len().clamp(1, TILES_PER_ROW);
    let rows = placed.len().div_ceil(TILES_PER_ROW).max(1);
    // size at factor 1, in tile units: margins and gaps of one tile height
    // a slot holds the tile twice, `COPY_GAP` tile heights apart
    let slot_w = |k: f64| {
        let (tw, th) = (f64::from(cw) * k, f64::from(ch) * k);
        2.0 * tw + COPY_GAP * th
    };
    let span_w = |k: f64| {
        let th = f64::from(ch) * k;
        2.0 * th + cols as f64 * slot_w(k) + (cols - 1) as f64 * th
    };
    let span_h = |k: f64| {
        let th = f64::from(ch) * k;
        2.0 * th + rows as f64 * th + (rows - 1) as f64 * th
    };
    let mut k = TILE_SCALE;
    let big = span_w(k).max(span_h(k));
    if big > f64::from(max_dim.max(MOSAIC_MIN)) {
        k *= f64::from(max_dim.max(MOSAIC_MIN)) / big;
    }
    let (th, sw) = (f64::from(ch) * k, slot_w(k));
    let mw = (span_w(k).floor() as u32).clamp(MOSAIC_MIN, max_dim.max(MOSAIC_MIN));
    let mh = (span_h(k).floor() as u32).clamp(MOSAIC_MIN, max_dim.max(MOSAIC_MIN));
    let mut out = vec![255u8; (mw * mh * 4) as usize];
    for (n, &ti) in placed.iter().enumerate() {
        let (col, row) = (n % TILES_PER_ROW, n / TILES_PER_ROW);
        let sx = th + col as f64 * (sw + th);
        let sy = th + row as f64 * (th + th);
        let t = &mut tiles[ti];
        t.slot = Some((sx, sy, sw, th));
        let (w, hh) = (
            (t.rect.x1 - t.rect.x0) as usize,
            (t.rect.y1 - t.rect.y0) as usize,
        );
        let m = &masks[ti];
        // the ink's columns: the copy follows the first copy's ink
        let cols_ink: Vec<usize> = (0..w).filter(|&x| (0..hh).any(|y| m[y * w + x])).collect();
        let (ix0, ix1) = (
            *cols_ink.first().unwrap_or(&0),
            *cols_ink.last().unwrap_or(&0),
        );
        let gap = COPY_GAP * f64::from(t.tallest) * k;
        t.copy_dx = (ix1 + 1 - ix0) as f64 * k + gap;
        t.mid = sx + (ix1 + 1) as f64 * k + gap / 2.0;
        let copy_dx = t.copy_dx;
        let at = |x: i64, y: i64| -> f64 {
            if x < 0 || y < 0 || x >= w as i64 || y >= hh as i64 {
                0.0
            } else if m[y as usize * w + x as usize] {
                1.0
            } else {
                0.0
            }
        };
        let (pw, ph) = (
            (w as f64 * k).floor() as u32,
            (hh as f64 * k).floor() as u32,
        );
        for py in 0..ph {
            for px in 0..pw {
                // bilinear over the mask, sampled at pixel centres
                let fx = (f64::from(px) + 0.5) / k - 0.5;
                let fy = (f64::from(py) + 0.5) / k - 0.5;
                let (x0, y0) = (fx.floor(), fy.floor());
                let (ax, ay) = (fx - x0, fy - y0);
                let (x0, y0) = (x0 as i64, y0 as i64);
                let v = at(x0, y0) * (1.0 - ax) * (1.0 - ay)
                    + at(x0 + 1, y0) * ax * (1.0 - ay)
                    + at(x0, y0 + 1) * (1.0 - ax) * ay
                    + at(x0 + 1, y0 + 1) * ax * ay;
                let g = (255.0 * (1.0 - v)).round() as u8;
                // the copies overlap in white only: the darker pixel wins
                for copy in [sx, sx + copy_dx] {
                    let (ox, oy) = (copy as u32 + px, sy as u32 + py);
                    if ox >= mw || oy >= mh {
                        continue;
                    }
                    let i = ((oy * mw + ox) * 4) as usize;
                    let v = out[i].min(g);
                    out[i..i + 4].copy_from_slice(&[v, v, v, 255]);
                }
            }
        }
    }
    Mosaic {
        image: Image {
            width: mw,
            height: mh,
            bgra: out,
        },
        tiles,
        factor: k,
        h,
    }
}

/// What the quantity pass read in one tile.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TileRead {
    /// The tile's leftmost word, digits and confusables only (for Details).
    pub text: Option<String>,
    /// Its quantity, when the tile passes the glyph and edge rules.
    pub qty: Option<u32>,
    /// Only one of the tile's two copies was read (review 2: against a different panel
    /// quantity it counts for nothing).
    pub single: bool,
}

/// A tile quantity: 1–5 digits, no leading zero; in a tile, which holds nothing but the number,
/// a lone full-height `l`/`I`/`|` reads as 1 (review edit 7; 7 of 29 sampled cells were "1").
pub fn tile_quantity(text: &str) -> Option<u32> {
    let digits: String = text.chars().filter_map(quantity_digit).collect();
    if digits.is_empty() || digits.len() > 5 || digits.starts_with('0') {
        return None;
    }
    digits.parse().ok()
}

/// The mosaic read's words assigned to tiles (H2-2): a word belongs to the tile its centre lies
/// in; a word whose box reaches into two tiles makes both unknown; words between tiles are
/// nobody's; per tile only the leftmost word counts. A quantity counts only when the tile's
/// tallest kept component reaches `DIGIT_ACCEPT` of a digit's height and touches no crop edge.
pub fn read_tiles<'a>(mosaic: &Mosaic, words: &'a [OcrWord]) -> Vec<TileRead> {
    let inside = |s: (f64, f64, f64, f64), x: f64, y: f64| {
        x >= s.0 && x < s.0 + s.2 && y >= s.1 && y < s.1 + s.3
    };
    let overlaps = |s: (f64, f64, f64, f64), w: &OcrWord| {
        w.left < s.0 + s.2 && w.left + w.width > s.0 && w.top < s.1 + s.3 && w.top + w.height > s.1
    };
    let mut poisoned = vec![false; mosaic.tiles.len()];
    let mut mine: Vec<Vec<&OcrWord>> = vec![Vec::new(); mosaic.tiles.len()];
    for w in words {
        let hit: Vec<usize> = (0..mosaic.tiles.len())
            .filter(|&i| mosaic.tiles[i].slot.is_some_and(|s| overlaps(s, w)))
            .collect();
        if hit.len() > 1 {
            for i in hit {
                poisoned[i] = true;
            }
            continue;
        }
        let (cx, cy) = (w.left + w.width / 2.0, w.top + w.height / 2.0);
        if let Some(i) = (0..mosaic.tiles.len())
            .find(|&i| mosaic.tiles[i].slot.is_some_and(|s| inside(s, cx, cy)))
        {
            mine[i].push(w);
        }
    }
    // the leftmost token of a copy: its leftmost word joined with the words that follow it
    // closely on its line (the engine may split "1779" into four words; a digit leaked from the
    // icon sits further away and is dropped)
    // the token and the words it took
    let token_of = |mut ws: Vec<&'a OcrWord>| -> Option<(String, Vec<&'a OcrWord>)> {
        ws.sort_by(|a, b| a.left.total_cmp(&b.left));
        let mut it = ws.into_iter();
        let lead = it.next()?;
        let mut text = lead.text.clone();
        let mut took = vec![lead];
        let mut last = lead;
        for w in it {
            let h = last.height.max(w.height).max(1.0);
            let near = w.left - (last.left + last.width) <= TILE_JOIN * h;
            let same = (w.centre_y() - last.centre_y()).abs() <= SAME_LINE * h;
            if !(near && same) {
                break;
            }
            text.push_str(&w.text);
            took.push(w);
            last = w;
        }
        Some((text, took))
    };
    let token = |ws: Vec<&'a OcrWord>| token_of(ws).map(|t| t.0);
    let digits_of = |t: &str| -> String {
        normalize(t)
            .chars()
            .filter(|c| quantity_digit(*c).is_some())
            .collect()
    };
    // per tile: the reading both copies agree on (one word over both: the same text twice; one
    // copy read: that one; two different readings: none)
    let first: Vec<Option<(String, bool)>> = mine
        .into_iter()
        .enumerate()
        .map(|(i, ws)| {
            mosaic.tiles[i].slot?;
            let mid = mosaic.tiles[i].mid;
            let (mut a, mut b, mut over) = (Vec::new(), Vec::new(), Vec::new());
            for w in ws {
                if w.left < mid && w.left + w.width > mid {
                    over.push(w);
                } else if w.left + w.width / 2.0 < mid {
                    a.push(w);
                } else {
                    b.push(w);
                }
            }
            if !over.is_empty() {
                let mut all = a;
                all.extend(over.iter().copied());
                all.extend(b);
                // the token must take the word over the line (review 4)
                let (text, took) = token_of(all)?;
                if !took
                    .iter()
                    .any(|w| over.iter().any(|o| std::ptr::eq(*o, *w)))
                {
                    return None;
                }
                let t = digits_of(&text);
                let n = t.chars().count();
                let (l, r) = t.split_at(t.char_indices().nth(n / 2).map_or(t.len(), |x| x.0));
                return (n % 2 == 0 && l == r).then(|| (l.to_string(), false));
            }
            match (
                token(a).map(|t| digits_of(&t)),
                token(b).map(|t| digits_of(&t)),
            ) {
                (Some(x), Some(y)) => (x == y).then_some((x, false)),
                (Some(x), None) | (None, Some(x)) => Some((x, true)),
                (None, None) => None,
            }
        })
        .collect();
    let need = DIGIT_ACCEPT * DIGIT_H * mosaic.h;
    (0..mosaic.tiles.len())
        .map(|i| {
            if poisoned[i] {
                return TileRead::default();
            }
            let Some((text, single)) = first[i].clone() else {
                return TileRead::default();
            };
            let t = &mosaic.tiles[i];
            let ok = !t.edge && f64::from(t.tallest) >= need;
            TileRead {
                qty: tile_quantity(&text).filter(|_| ok),
                text: (!text.is_empty()).then_some(text),
                single,
            }
        })
        .collect()
}

/// The cells of a read (H2-3, review edit 9): a matched name is a cell when the panel read
/// paired a quantity with it, its tile gave one, or it starts at another matched name's left
/// edge on another row and its tile has white digits (`tiles` `None`: no pixels, alignment
/// alone); an unrecognised name when either read gave it a quantity; a level-qualified name only
/// with a panel quantity. The tile's quantity wins; the panel's fills a tile that gave nothing; an
/// uncut gem is never priced from a tile. In row then column order.
pub fn holdings_cells(
    stage: &NameStage,
    tiles: Option<(&Mosaic, &[TileRead])>,
) -> Vec<HoldingCell> {
    let mut out = Vec::new();
    for (i, c) in stage.cells.iter().enumerate() {
        let tile = tiles.and_then(|(m, reads)| {
            m.tiles
                .iter()
                .position(|t| t.cell == i)
                .map(|ti| (&m.tiles[ti], reads.get(ti).cloned().unwrap_or_default()))
        });
        let uncut = matches!(&c.name, CellName::Matched(e) if e.group == "UncutGems");
        let tile_qty = tile.as_ref().and_then(|(_, r)| r.qty).filter(|_| !uncut);
        // one copy read, against a different panel quantity: neither is trusted (review 2)
        let single = tile.as_ref().is_some_and(|(_, r)| r.single);
        let clash =
            single && tile_qty.is_some() && c.panel_qty.is_some() && tile_qty != c.panel_qty;
        let (qty, source) = match (tile_qty, c.panel_qty) {
            _ if clash => (None, QtySource::Unknown),
            (Some(q), _) => (Some(q), QtySource::Tile),
            (None, Some(q)) => (Some(q), QtySource::Panel),
            (None, None) => (None, QtySource::Unknown),
        };
        let cell = match &c.name {
            CellName::Matched(_) => {
                qty.is_some()
                    || (stage.aligned(i)
                        && match tiles {
                            None => true,
                            Some(_) => tile.as_ref().is_some_and(|(t, _)| t.mask_ok),
                        })
            }
            CellName::Unrecognised(_) => qty.is_some(),
            CellName::NameOnly(_) => c.panel_qty.is_some(),
        };
        if !cell {
            continue;
        }
        let raw = match &c.panel_text {
            Some(q) => format!("{q} {}", c.raw),
            None => c.raw.clone(),
        };
        out.push(HoldingCell {
            qty,
            name: c.name.clone(),
            raw,
            left: c.left,
            top: c.top,
            panel_qty: c.panel_qty,
            tile_text: tile.and_then(|(_, r)| r.text),
            source,
        });
    }
    // row then column: a row is the cells whose tops lie within half the median height
    let tol = SAME_LINE * stage.h;
    out.sort_by(|a, b| a.top.total_cmp(&b.top));
    let mut rows: Vec<Vec<HoldingCell>> = Vec::new();
    for c in out {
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

/// The holdings panel is chosen when a matched cell has a quantity from either read (review
/// edit 3); aligned names alone never select it.
pub fn holdings_gate(cells: &[HoldingCell]) -> bool {
    cells
        .iter()
        .any(|c| c.qty.is_some() && matches!(c.name, CellName::Matched(_)))
}

/// What one press found (decided on the scan's thread; review edit 1).
#[derive(Clone, Debug, PartialEq)]
pub enum PanelRead {
    /// A Remnant row matched the list: these lines (left of the 40% limit, clipped).
    Remnant(Vec<OcrLine>),
    Holdings(Vec<HoldingCell>),
    /// Neither: the clipped lines (Remnant rows that match nothing, or none).
    Nothing(Vec<OcrLine>),
}

/// The panel of a read (round-1 review edit 7, round-2 edit 3): Remnant when one of its rows is
/// on the list; else the holdings cells, with `tiles` (the quantity pass, run by the caller on
/// the name stage) when given, if the gate passes; else nothing.
pub fn choose_panel(
    read: &OcrRead,
    left_limit: f64,
    entries: &[StaticEntry],
    tiles: impl FnOnce(&NameStage) -> Option<(Mosaic, Vec<TileRead>)>,
) -> PanelRead {
    let clipped: Vec<OcrLine> = clip_lines(&read.lines, &read.words, left_limit)
        .into_iter()
        .filter(|l| l.left + l.width / 2.0 < left_limit)
        .collect();
    let matched = parse_rows(&clipped, left_limit)
        .iter()
        .any(|r| match_name(&r.name, entries).is_some());
    if matched {
        return PanelRead::Remnant(clipped);
    }
    let stage = holdings_names(&read.words, entries);
    let pass = if stage
        .cells
        .iter()
        .any(|c| matches!(c.name, CellName::Matched(_)))
    {
        tiles(&stage)
    } else {
        None
    };
    let cells = holdings_cells(&stage, pass.as_ref().map(|(m, r)| (m, r.as_slice())));
    if holdings_gate(&cells) {
        PanelRead::Holdings(cells)
    } else {
        PanelRead::Nothing(clipped)
    }
}

/// An amount as shown on the reward and holdings paths (round-2 review edit 11): 10 and over as
/// `ninja::round_unit` shows it; under 10 with at least two significant digits (0.03, 0.42, 2.4),
/// never fewer decimals than the unit's own rule.
pub fn fmt_amount(v: f64, unit: &str) -> String {
    if !v.is_finite() || v == 0.0 {
        return "0".into();
    }
    if v.abs() >= 10.0 {
        let r = ninja::round_unit(v, unit);
        if r.abs() >= 10.0 {
            return format!("{r}");
        }
    }
    let own: i32 = if unit == "divine" { 2 } else { 1 };
    let sig2 = 1 - v.abs().log10().floor() as i32;
    let places = own.max(sig2).max(0);
    let f = 10f64.powi(places);
    let r = (v * f).round() / f;
    if r.abs() >= 10.0 && unit != "divine" {
        return format!("{}", r.round());
    }
    format!("{r}")
}
