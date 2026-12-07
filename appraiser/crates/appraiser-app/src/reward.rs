//! The Remnant reward-list result (docs/research/2026-12-05-appraiser-remnant-pricing.md) and the
//! "I have" holdings result (docs/research/2026-12-07-appraiser-holdings-pricing.md): the rows
//! read from one screenshot, their match on the realm's static list and their poe.ninja prices,
//! and what the spirit says about them. Pure: no window, no screen, no network here.

use crate::i18n;
use appraiser_core::exchange::StaticEntry;
use appraiser_core::msg::Msg;
use appraiser_core::ninja::{self, ExchangeOverview};
use appraiser_core::reward::{
    self as core, CellName, OcrLine, OcrRead, OcrWord, PanelRead, QtySource, RowPrice,
};
use appraiser_shell::spirit::Look;
use serde_json::{json, Value};

/// How long the text recognition may take before the scan is given up (review edit 8).
pub const READ_TIMEOUT_MS: u64 = 3_000;

/// What became of one row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowState {
    /// The name is on no list: shown as read, never guessed.
    Unrecognised,
    /// poe.ninja does not price the item's group.
    NoType,
    /// More types on the panel than one scan asks for (review edit 3).
    NoPriceYet,
    /// The realm has no poe.ninja prices (the Taiwan realm).
    NoRealm,
    /// No league is chosen, so nothing is asked of poe.ninja.
    NoLeague,
    Pending,
    Priced(RowPrice),
    /// poe.ninja failed for its type: asked again on the next merged press.
    Failed,
    /// poe.ninja answered without a line for it, or failed.
    NoPrice,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// `None`: a holdings cell whose quantity was not read (shown as "?", never in a total).
    pub qty: Option<u32>,
    /// Where the quantity came from (the quantity pass, the panel read).
    pub source: QtySource,
    /// This press's reads of the quantity for Details: the panel read's, the quantity pass's text
    /// (digits only).
    pub reads: Option<(Option<u32>, Option<String>)>,
    /// The name as read (cleaned), or the list's text once matched.
    pub name: String,
    pub raw: String,
    /// (static id, English name, exchange type) once matched.
    pub item: Option<(String, Option<String>, Option<&'static str>)>,
    pub state: RowState,
    /// poe.ninja's value of one, unrounded, in the display unit (a merged quantity is priced
    /// again from it).
    pub each: Option<f64>,
}

impl Row {
    /// The quantity as shown: `?` when it was not read.
    pub fn qty_text(&self) -> String {
        match self.qty {
            Some(q) => q.to_string(),
            None => "?".into(),
        }
    }
    /// The key a merged press matches on: the static id, or the text of a row on no list.
    fn key(&self) -> String {
        match &self.item {
            Some((id, ..)) => format!("id:{id}"),
            None => format!("text:{}", self.name),
        }
    }
    /// The total that counts: a priced row with a known quantity.
    fn counted(&self) -> Option<f64> {
        match (self.state, self.qty) {
            (RowState::Priced(p), Some(_)) => Some(p.total),
            _ => None,
        }
    }
}

/// Which panel a read found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    /// The Runes of Aldur remnant list (`<N>x <name>` rows at the left).
    Remnant,
    /// The currency exchange's "I have" picker (a grid of cells).
    Holdings,
}

/// At most this many rows show in the holdings bubble; the rest are in Details.
pub const HOLDINGS_BUBBLE_ROWS: usize = 12;

/// Whether the rows can be priced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prices {
    Priced,
    /// The realm has no poe.ninja prices (the Taiwan realm).
    NoRealm,
    /// No league is chosen.
    NoLeague,
}

/// What the scan reports.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Scanning,
    /// An error sentence (a `spirit.line.reward.*` key, or the error frame).
    Failed(Msg),
    Read,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reward {
    pub session: u64,
    pub status: Status,
    pub rows: Vec<Row>,
    /// The lines as read, for Details (never logged).
    pub raw: Vec<String>,
    /// The types asked of poe.ninja for these rows.
    pub types: Vec<&'static str>,
    /// Part of the read area lay under the spirit's own window and was blanked.
    pub occluded: bool,
    pub unit: String,
    pub panel: Panel,
    /// Holdings reads merged into this list (the holdings spec, review edit 8).
    pub presses: u32,
    /// What the list was read and priced for (realm, league, language, unit): a press with
    /// another context starts afresh.
    pub context: String,
    /// Rows the last read found (for the log: a count only).
    pub read_rows: usize,
    /// Types asked of poe.ninja under this session and not answered yet.
    pub in_flight: Vec<&'static str>,
    /// The last read's word boxes, kept only in a smoke build (the CI decoy's synthetic text,
    /// for the report); always empty in the product.
    pub smoke_words: Vec<OcrWord>,
    pub smoke_tiles: Vec<String>,
}

impl Reward {
    pub fn scanning(session: u64, unit: &str) -> Reward {
        Reward {
            session,
            status: Status::Scanning,
            rows: Vec::new(),
            raw: Vec::new(),
            types: Vec::new(),
            occluded: false,
            unit: unit.to_string(),
            panel: Panel::Remnant,
            presses: 0,
            context: String::new(),
            read_rows: 0,
            in_flight: Vec::new(),
            smoke_words: Vec::new(),
            smoke_tiles: Vec::new(),
        }
    }

    /// A failed press keeps the holdings list on show (review edit 8).
    pub fn fail(&mut self, m: Msg) {
        self.status = Status::Failed(m);
    }

    /// Carries the holdings list of the previous press into this one (review edit 8): its rows,
    /// raw text and press count. Returns the types still waiting for poe.ninja; nothing is in
    /// flight under this session yet: they are asked again once the read says which panel it is
    /// (`read_scan`), or at once when the press fails (`ask_pending`), answered from the cache
    /// once fetched. The occluded note is about each press's own read.
    pub fn carry(&mut self, prev: Reward) -> Vec<&'static str> {
        if prev.panel != Panel::Holdings || prev.rows.is_empty() {
            return Vec::new();
        }
        let pending = prev.pending_types();
        self.panel = Panel::Holdings;
        self.rows = prev.rows;
        self.raw = prev.raw;
        self.presses = prev.presses;
        self.types.clear();
        self.in_flight.clear();
        pending
    }

    /// The pending types not in flight under this session (at most every exchange type), now
    /// counted as in flight: the caller asks poe.ninja for them.
    pub fn ask_pending(&mut self) -> Vec<&'static str> {
        let wanted: Vec<&str> = self
            .pending_types()
            .into_iter()
            .filter(|k| !self.in_flight.contains(k))
            .collect();
        let new = core::types_up_to(wanted, core::HOLDINGS_MAX_TYPES);
        for k in &new {
            self.in_flight.push(k);
            if !self.types.contains(k) {
                self.types.push(k);
            }
        }
        new
    }

    /// The exchange types rows still wait for.
    pub fn pending_types(&self) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = Vec::new();
        for r in &self.rows {
            if r.state == RowState::Pending {
                if let Some(k) = r.item.as_ref().and_then(|i| i.2) {
                    if !out.contains(&k) {
                        out.push(k);
                    }
                }
            }
        }
        out
    }

    /// One read (the holdings spec, review edit 7): the Remnant list when one of its rows is on
    /// the list; else the holdings cells when one is paired and matched (merged into a carried
    /// list); else the Remnant's unrecognised rows; else nothing ("none"; a carried list stays).
    /// Returns the exchange types to ask poe.ninja for now.
    pub fn read_scan(
        &mut self,
        read: &OcrRead,
        left_limit: f64,
        entries: &[StaticEntry],
        intl: &[StaticEntry],
        prices: Prices,
    ) -> Vec<&'static str> {
        // no pixels here: the panel read alone (the scan adds the quantity pass)
        let panel = core::choose_panel(read, left_limit, entries, |_| None);
        self.apply(panel, entries, intl, prices)
    }

    /// The scan's decision (round-2 review edit 1, made on the scan's thread): a Remnant list
    /// replaces anything; holdings cells merge into a carried list; nothing found keeps a carried
    /// list ("none"), else shows the Remnant's unrecognised rows or "none" as before. Returns the
    /// exchange types to ask poe.ninja for now.
    pub fn apply(
        &mut self,
        panel: PanelRead,
        entries: &[StaticEntry],
        intl: &[StaticEntry],
        prices: Prices,
    ) -> Vec<&'static str> {
        let clipped = match panel {
            PanelRead::Holdings(cells) => return self.read_holdings(&cells, intl, prices),
            PanelRead::Remnant(lines) => lines,
            PanelRead::Nothing(lines) => {
                // only a Remnant row on the list replaces a carried holdings list: a chat line
                // or an unknown `N x` line does not
                if self.panel == Panel::Holdings && !self.rows.is_empty() {
                    self.read_rows = 0;
                    self.status = Status::Failed(Msg::new("spirit.line.reward.none"));
                    return self.ask_pending();
                }
                lines
            }
        };
        self.panel = Panel::Remnant;
        self.presses = 1;
        self.read(&clipped, f64::INFINITY, entries, intl, prices);
        self.read_rows = self.rows.len();
        self.in_flight = self.types.clone();
        if prices == Prices::Priced {
            self.types.clone()
        } else {
            Vec::new()
        }
    }

    /// The holdings cells of one read, merged into the rows on show: the same item keeps the
    /// latest known quantity (an unknown never overwrites a known one), new items are added.
    fn read_holdings(
        &mut self,
        cells: &[core::HoldingCell],
        intl: &[StaticEntry],
        prices: Prices,
    ) -> Vec<&'static str> {
        if self.panel != Panel::Holdings {
            self.rows.clear();
            self.types.clear();
            self.in_flight.clear();
            self.presses = 0;
        }
        // a type that failed is asked again on this press
        if prices == Prices::Priced {
            for r in &mut self.rows {
                if r.state == RowState::Failed {
                    r.state = RowState::Pending;
                }
            }
        }
        self.panel = Panel::Holdings;
        self.presses += 1;
        self.read_rows = cells.len();
        for r in &mut self.rows {
            r.reads = None;
        }
        for c in cells {
            let (name, item, state) = match &c.name {
                CellName::Matched(e) => {
                    let english = intl.iter().find(|i| i.id == e.id).map(|i| i.text.clone());
                    let kind = core::exchange_type(&e.group);
                    let state = match prices {
                        Prices::NoRealm => RowState::NoRealm,
                        Prices::NoLeague => RowState::NoLeague,
                        Prices::Priced if kind.is_none() => RowState::NoType,
                        Prices::Priced => RowState::Pending,
                    };
                    (e.text.clone(), Some((e.id.clone(), english, kind)), state)
                }
                // shown with its level, never priced as its generic first line (review edit 6)
                CellName::NameOnly(n) => (n.clone(), None, RowState::NoType),
                CellName::Unrecognised(n) => (n.clone(), None, RowState::Unrecognised),
            };
            let row = Row {
                qty: c.qty,
                source: c.source,
                reads: (c.panel_qty.is_some() || c.tile_text.is_some())
                    .then(|| (c.panel_qty, c.tile_text.clone())),
                name,
                raw: c.raw.clone(),
                item,
                state,
                each: None,
            };
            match self.rows.iter_mut().find(|r| r.key() == row.key()) {
                Some(old) => {
                    // Details' reads are this press's (review edit 15)
                    old.reads = row.reads.clone();
                    if let Some(q) = row.qty {
                        old.qty = Some(q);
                        old.source = row.source;
                        old.raw = row.raw.clone();
                        if let (RowState::Priced(_), Some(each)) = (old.state, old.each) {
                            old.state = RowState::Priced(RowPrice {
                                unit: each,
                                total: each * f64::from(q),
                            });
                        }
                    }
                }
                None => self.rows.push(row),
            }
        }
        // Details: each row's text as last read
        self.raw = self.rows.iter().map(|r| r.raw.clone()).collect();
        self.status = Status::Read;
        if prices != Prices::Priced {
            return Vec::new();
        }
        self.ask_pending()
    }

    /// The rows of the read lines, matched on `entries` (the static list of the language read);
    /// `intl` gives the English name of a matched id.
    pub fn read(
        &mut self,
        lines: &[OcrLine],
        left_limit: f64,
        entries: &[StaticEntry],
        intl: &[StaticEntry],
        prices: Prices,
    ) {
        let priced = prices == Prices::Priced;
        self.raw = lines.iter().map(|l| l.text.clone()).collect();
        let raw = core::parse_rows(lines, left_limit);
        let mut groups: Vec<String> = Vec::new();
        self.rows = raw
            .into_iter()
            .map(|r| match core::match_name(&r.name, entries) {
                None => Row {
                    source: QtySource::Panel,
                    reads: None,
                    qty: Some(r.qty),
                    name: r.name,
                    raw: r.raw,
                    item: None,
                    state: RowState::Unrecognised,
                    each: None,
                },
                Some(e) => {
                    let english = intl.iter().find(|i| i.id == e.id).map(|i| i.text.clone());
                    let kind = core::exchange_type(&e.group);
                    groups.push(e.group.clone());
                    Row {
                        source: QtySource::Panel,
                        reads: None,
                        qty: Some(r.qty),
                        each: None,
                        name: e.text.clone(),
                        raw: r.raw,
                        item: Some((e.id.clone(), english, kind)),
                        state: if prices == Prices::NoRealm {
                            RowState::NoRealm
                        } else if prices == Prices::NoLeague {
                            RowState::NoLeague
                        } else if kind.is_none() {
                            RowState::NoType
                        } else {
                            RowState::Pending
                        },
                    }
                }
            })
            .collect();
        self.types = if priced {
            core::types_to_request(groups.iter().map(String::as_str))
        } else {
            Vec::new()
        };
        for r in &mut self.rows {
            if r.state == RowState::Pending {
                let kind = r.item.as_ref().and_then(|i| i.2);
                if !kind.is_some_and(|k| self.types.contains(&k)) {
                    r.state = RowState::NoPriceYet;
                }
            }
        }
        self.status = Status::Read;
    }

    /// poe.ninja's overview of one type arrived: its rows are priced (or have no price).
    pub fn overview(&mut self, kind: &str, ov: &ExchangeOverview) {
        self.in_flight.retain(|k| *k != kind);
        let unit = self.unit.clone();
        for r in &mut self.rows {
            let Some((id, english, Some(k))) = &r.item else {
                continue;
            };
            if *k != kind || r.state != RowState::Pending {
                continue;
            }
            // unrounded (round-2 review edit 11): rounded only when shown; an unknown quantity
            // is priced as one (shown, never in a total)
            let qty = r.qty.unwrap_or(1);
            r.each = each_of(ov, id, english.as_deref(), &unit);
            r.state = match r.each {
                Some(each) => RowState::Priced(RowPrice {
                    unit: each,
                    total: each * f64::from(qty),
                }),
                None => RowState::NoPrice,
            };
        }
    }

    /// poe.ninja failed for one type: its rows have no price.
    pub fn type_failed(&mut self, kind: &str) {
        self.in_flight.retain(|k| *k != kind);
        for r in &mut self.rows {
            if r.state == RowState::Pending && r.item.as_ref().and_then(|i| i.2) == Some(kind) {
                r.state = RowState::Failed;
            }
        }
    }

    pub fn pending(&self) -> bool {
        self.status == Status::Scanning || self.rows.iter().any(|r| r.state == RowState::Pending)
    }

    /// The row with the highest total (a tie: the first on screen; a holdings row with an
    /// unknown quantity never).
    pub fn best(&self) -> Option<usize> {
        let totals: Vec<Option<f64>> = self
            .rows
            .iter()
            .map(|r| match (self.panel, r.state) {
                (Panel::Holdings, _) => r.counted(),
                (Panel::Remnant, RowState::Priced(p)) => Some(p.total),
                _ => None,
            })
            .collect();
        core::best_index(&totals)
    }

    /// The holdings rows in the bubble's order (D3): priced rows with a known quantity by total,
    /// highest first; then priced rows of unknown quantity; then the rest, unrecognised last.
    pub fn holdings_order(&self) -> Vec<usize> {
        let rank = |r: &Row| match (r.state, r.qty) {
            (RowState::Priced(_), Some(_)) => 0,
            (RowState::Priced(_), None) => 1,
            (RowState::Unrecognised, _) => 3,
            _ => 2,
        };
        let mut idx: Vec<usize> = (0..self.rows.len()).collect();
        idx.sort_by(|&a, &b| {
            let (ra, rb) = (&self.rows[a], &self.rows[b]);
            rank(ra).cmp(&rank(rb)).then(
                rb.counted()
                    .unwrap_or(0.0)
                    .total_cmp(&ra.counted().unwrap_or(0.0)),
            )
        });
        idx
    }

    /// The sum of the holdings totals that count, unrounded (rounded only when shown).
    pub fn holdings_total(&self) -> Option<f64> {
        let ts: Vec<f64> = self.rows.iter().filter_map(Row::counted).collect();
        (!ts.is_empty()).then(|| ts.iter().sum())
    }

    /// The spirit's look and sentence (RP4; the holdings spec's `spirit.line.holdings.*`).
    pub fn decide(&self, lang: &str) -> (Look, Msg) {
        if self.panel == Panel::Holdings && self.status == Status::Read {
            return self.decide_holdings(lang);
        }
        match &self.status {
            Status::Scanning => (Look::Busy, Msg::new("spirit.line.reward.scanning")),
            Status::Failed(m) => (Look::Attention, m.clone()),
            Status::Read if self.rows.is_empty() => {
                (Look::Attention, Msg::new("spirit.line.reward.none"))
            }
            Status::Read if self.pending() => (
                Look::Busy,
                Msg::new("spirit.line.reward.pricing").p("count", self.rows.len()),
            ),
            Status::Read => match self.best() {
                Some(i) => {
                    let r = &self.rows[i];
                    let RowState::Priced(p) = r.state else {
                        unreachable!("best is a priced row")
                    };
                    (
                        Look::Idle,
                        Msg::new("spirit.line.reward.summary")
                            .p("count", self.rows.len())
                            .p("qty", r.qty_text())
                            .p("name", &r.name)
                            .p("value", value(lang, p.total, &self.unit)),
                    )
                }
                None => (
                    Look::Attention,
                    Msg::new("spirit.line.reward.unpriced").p("count", self.rows.len()),
                ),
            },
        }
    }

    fn decide_holdings(&self, lang: &str) -> (Look, Msg) {
        if self.rows.is_empty() {
            return (Look::Attention, Msg::new("spirit.line.reward.none"));
        }
        if self.pending() {
            return (
                Look::Busy,
                Msg::new("spirit.line.holdings.pricing").p("count", self.rows.len()),
            );
        }
        match (self.best(), self.holdings_total()) {
            (Some(i), Some(total)) => {
                let r = &self.rows[i];
                let best = r.counted().unwrap_or_default();
                let key = if self.presses > 1 {
                    "spirit.line.holdings.summary_merged"
                } else {
                    "spirit.line.holdings.summary"
                };
                (
                    Look::Idle,
                    Msg::new(key)
                        .p("presses", self.presses)
                        .p("count", self.rows.len())
                        .p("total", value(lang, total, &self.unit))
                        .p("name", &r.name)
                        .p("value", value(lang, best, &self.unit)),
                )
            }
            _ => (
                Look::Attention,
                Msg::new("spirit.line.holdings.unpriced").p("count", self.rows.len()),
            ),
        }
    }

    /// The bubble's list: `{qty}x {name}` and its total or state (RP3); a Remnant list in screen
    /// order, a holdings list by total with at most `HOLDINGS_BUBBLE_ROWS` rows (D3).
    pub fn view_json(&self, lang: &str) -> Value {
        let best = self.best();
        let order: Vec<usize> = match self.panel {
            Panel::Remnant => (0..self.rows.len()).collect(),
            Panel::Holdings => self.holdings_order(),
        };
        let shown = match self.panel {
            Panel::Remnant => order.len(),
            Panel::Holdings => order.len().min(HOLDINGS_BUBBLE_ROWS),
        };
        let rows: Vec<Value> = order[..shown]
            .iter()
            .map(|&i| {
                let r = &self.rows[i];
                json!({
                    "text": format!("{}x {}", r.qty_text(), r.name),
                    "value": row_value(lang, r, &self.unit),
                    "best": Some(i) == best,
                })
            })
            .collect();
        let holdings = self.panel == Panel::Holdings;
        json!({
            "rows": rows,
            "occluded": self.occluded.then(|| i18n::key(lang, "reward.occluded")),
            "total": self
                .holdings_total()
                .filter(|_| holdings)
                .map(|t| i18n::text(lang, &Msg::new("holdings.total").p("total", value(lang, t, &self.unit))).0),
            "more": (holdings && order.len() > shown).then(|| {
                i18n::text(lang, &Msg::new("holdings.more").p("count", order.len() - shown)).0
            }),
        })
    }

    /// Details: one line per row with the unit price, then the lines as read (review edit 9); a
    /// holdings list in the bubble's order, every row.
    pub fn detail_notes(&self, lang: &str) -> Vec<Msg> {
        let order: Vec<usize> = match self.panel {
            Panel::Remnant => (0..self.rows.len()).collect(),
            Panel::Holdings => self.holdings_order(),
        };
        let mut out: Vec<Msg> = order
            .into_iter()
            .map(|i| &self.rows[i])
            .map(|r| match (r.state, r.qty) {
                (RowState::Priced(p), None) => Msg::new("holdings.detail_unknown")
                    .p("name", &r.name)
                    .p("each", value(lang, p.unit, &self.unit)),
                (RowState::Priced(p), Some(_)) => Msg::new("reward.detail_row")
                    .p("qty", r.qty_text())
                    .p("name", &r.name)
                    .p("each", value(lang, p.unit, &self.unit))
                    .p("total", value(lang, p.total, &self.unit)),
                _ => Msg::new("reward.detail_state")
                    .p("qty", r.qty_text())
                    .p("name", &r.name)
                    .p("state", row_value(lang, r, &self.unit)),
            })
            .collect();
        // the quantity pass's reading beside the panel read's (round 2), this press only
        for r in &self.rows {
            match &r.reads {
                Some((Some(p), Some(t))) if core::tile_quantity(t) != Some(*p) => out.push(
                    Msg::new("holdings.detail_both")
                        .p("name", &r.name)
                        .p("tile", t)
                        .p("panel", p),
                ),
                Some((_, Some(t))) => out.push(
                    Msg::new("holdings.detail_tile")
                        .p("name", &r.name)
                        .p("tile", t),
                ),
                _ => {}
            }
        }
        if !self.raw.is_empty() {
            out.push(Msg::new("reward.raw_title"));
            out.extend(
                self.raw
                    .iter()
                    .map(|l| Msg::new("reward.raw_line").p("line", l)),
            );
        }
        out
    }
}

/// poe.ninja's value of one item in the display unit, unrounded.
fn each_of(ov: &ExchangeOverview, id: &str, english: Option<&str>, unit: &str) -> Option<f64> {
    let q = ninja::currency_quote_by(ov, id, english, None)?;
    Some(q.rate_primary.get() * ninja::units_per_primary(ov, unit)?)
}

/// A number with its unit's name (two significant digits under 10, round-2 review edit 11).
pub fn value(lang: &str, v: f64, unit: &str) -> String {
    format!(
        "{} {}",
        core::fmt_amount(v, unit),
        i18n::key(lang, &format!("unit.{unit}"))
    )
}

fn row_value(lang: &str, r: &Row, unit: &str) -> String {
    match r.state {
        RowState::Priced(p) => value(lang, p.total, unit),
        RowState::Unrecognised => i18n::key(lang, "reward.row.unrecognised"),
        RowState::NoType | RowState::NoPrice | RowState::Failed => {
            i18n::key(lang, "reward.row.no_price")
        }
        RowState::NoPriceYet => i18n::key(lang, "reward.row.no_price_yet"),
        RowState::NoRealm => i18n::key(lang, "reward.row.no_price_realm"),
        RowState::NoLeague => i18n::key(lang, "reward.row.no_league"),
        RowState::Pending => i18n::key(lang, "reward.row.pending"),
    }
}

/// The language tag the recognition reads for the setting and the detected item language.
pub fn ocr_tag(setting: &str, detected: &str) -> (&'static str, &'static str) {
    match (setting, detected) {
        ("zh-TW", _) | ("auto", "zh-TW") => ("zh-TW", "zh-Hant-TW"),
        _ => ("en", "en-US"),
    }
}

/// What the scan keeps of its time for loading the lists and answering after the quantity pass.
pub const SCAN_MARGIN_MS: u64 = 250;

/// Height under which the image is doubled for the recognition (small text reads better).
pub const SMALL_HEIGHT: u32 = 1200;

/// What one scan needs: everything is decided on the window thread, the work is done on the
/// scan's own thread.
#[derive(Clone, Debug)]
pub struct ScanJob {
    pub session: u64,
    /// The game window checked in front when the key was pressed (the reader checks it again).
    pub game: u64,
    /// The recognition's language tag and the client language it stands for.
    pub tag: &'static str,
    pub lang: &'static str,
    /// Our own windows over the game (screen pixels), blanked before the read.
    pub own: Vec<appraiser_shell::platform::Rect>,
    pub cache_dir: Option<std::path::PathBuf>,
    pub now_ms: u64,
    /// The international static list from an already loaded catalog, when the cache has none.
    pub pack_intl: Option<Vec<StaticEntry>>,
}

/// What one scan read.
#[derive(Clone, Debug, PartialEq)]
pub struct ScanRead {
    /// The static list of the language read (`None`: missing) and the international one.
    pub entries: Option<Vec<StaticEntry>>,
    pub intl: Option<Vec<StaticEntry>>,
    /// The panel read's lines and words (never logged).
    pub read: OcrRead,
    /// What the press found, decided on the scan's thread with the quantity pass (`None`: the
    /// lists are missing). Cells and tile texts only; never an image.
    pub panel: Option<PanelRead>,
    /// The quantity pass: tiles read, its milliseconds, whether it failed (counts only).
    pub tiles: usize,
    pub tile_ms: Option<u64>,
    pub tile_failed: bool,
    /// The tiles and the quantity pass's words, described for the smoke report; filled only in a
    /// smoke build (the CI decoy's synthetic text), always empty in the product.
    pub smoke_tiles: Vec<String>,
    /// Remnant rows must lie left of this: 40% of the game window, in pixels of the prepared
    /// image (the holdings spec, review edit 2).
    pub left_limit: f64,
    pub occluded: bool,
    pub elapsed_ms: u64,
}

/// Why a scan read nothing.
#[derive(Clone, Debug, PartialEq)]
pub enum ScanFail {
    Capture(String),
    /// One colour everywhere: exclusive fullscreen, or a minimised game.
    Uniform,
    LanguageMissing(String),
    Read(String),
}

impl ScanFail {
    pub fn msg(&self, lang: &str) -> Msg {
        match self {
            ScanFail::Capture(_) | ScanFail::Uniform => {
                Msg::new("spirit.line.reward.capture_failed")
            }
            ScanFail::LanguageMissing(tag) => Msg::new("spirit.line.reward.ocr_missing").p(
                "language",
                i18n::key(
                    lang,
                    if tag.starts_with("zh") {
                        "reward.lang.zh"
                    } else {
                        "reward.lang.en"
                    },
                ),
            ),
            ScanFail::Read(_) => Msg::new("spirit.line.reward.read_failed"),
        }
    }
    /// For the log: the reason, never pixels or text.
    pub fn log_text(&self) -> String {
        match self {
            ScanFail::Capture(e) => format!("capture: {e}"),
            ScanFail::Uniform => "capture: one colour (exclusive fullscreen?)".into(),
            ScanFail::LanguageMissing(t) => format!("no text recognition for {t}"),
            ScanFail::Read(e) => format!("recognition: {e}"),
        }
    }
}

/// One scan's answer, for its session.
#[derive(Clone, Debug, PartialEq)]
pub struct ScanOutcome {
    pub session: u64,
    pub result: Result<ScanRead, ScanFail>,
}

/// The scan (RP5, HP7): exactly one capture of the game window (checked to be the window pressed
/// over), our own windows blanked, the left 60% prepared and read once, the realm lists loaded,
/// and the panel decided; for holdings names, one more recognition of a mosaic of digit tiles cut
/// from the same capture (holdings round 2). No retry, no second capture, at most two reads.
/// Runs on a thread of its own.
pub fn scan(
    reader: &std::sync::Arc<dyn appraiser_shell::platform::ScreenReader>,
    job: ScanJob,
) -> ScanOutcome {
    let started = std::time::Instant::now();
    let result = (|| {
        let (mut image, origin) = reader.capture_game(job.game).map_err(ScanFail::Capture)?;
        if image.is_uniform() {
            return Err(ScanFail::Uniform);
        }
        // the read region (review edits 1 and 10): our windows over it are reported
        let crop_w = (f64::from(image.width) * core::READ_SHARE).round() as i64;
        let mut occluded = false;
        for r in &job.own {
            let (l, t) = (
                i64::from(r.left) - i64::from(origin.x),
                i64::from(r.top) - i64::from(origin.y),
            );
            let (rr, b) = (
                i64::from(r.right) - i64::from(origin.x),
                i64::from(r.bottom) - i64::from(origin.y),
            );
            occluded |= l < crop_w && rr > 0 && t < i64::from(image.height) && b > 0;
            image.blank(l, t, rr, b);
        }
        let max = reader.max_dimension();
        let scale = core::prepare_scale(
            image.width,
            image.height,
            core::READ_SHARE,
            SMALL_HEIGHT,
            max,
        );
        let left_limit = f64::from(image.width) * core::LEFT_SHARE * scale;
        let prepared = image.prepare(core::READ_SHARE, SMALL_HEIGHT, max);
        let read = reader.read_text(&prepared, job.tag).map_err(|e| match e {
            appraiser_shell::platform::ReadError::LanguageMissing(t) => {
                ScanFail::LanguageMissing(t)
            }
            appraiser_shell::platform::ReadError::Failed(m) => ScanFail::Read(m),
        })?;
        let load = |realm: &str| {
            job.cache_dir
                .as_deref()
                .and_then(|c| appraiser_data::refresh::load_static(c, realm, job.now_ms).0)
                .map(|l| l.value)
        };
        let intl = load("intl").or_else(|| job.pack_intl.clone());
        let entries = if job.lang == "zh-TW" {
            load("tw")
        } else {
            intl.clone()
        };
        // the quantity pass (round-2 review edits 1, 8, 10): from the blanked capture, within the
        // scan's time; a failed read leaves the panel read's result standing
        let (mut tiles, mut tile_ms, mut tile_failed) = (0, None, false);
        #[allow(unused_mut)]
        let mut smoke_tiles: Vec<String> = Vec::new();
        let panel = entries.as_deref().map(|es| {
            core::choose_panel(&read, left_limit, es, |stage| {
                let mosaic = core::build_mosaic(&image, stage, scale, max);
                let placed = mosaic.tiles.iter().filter(|t| t.slot.is_some()).count();
                if placed == 0 {
                    // no white digits anywhere (covered, or no icons): no pixel evidence
                    return None;
                }
                let budget = READ_TIMEOUT_MS * 2 / 3;
                if started.elapsed().as_millis() as u64 > budget {
                    tile_failed = true;
                    let none = vec![core::TileRead::default(); mosaic.tiles.len()];
                    return Some((mosaic, none));
                }
                // on a thread of its own, waited for only until the scan's time is nearly up: a
                // slow read leaves the panel read's result (review 3); the late answer is dropped
                let t0 = std::time::Instant::now();
                let left_ms = READ_TIMEOUT_MS
                    .saturating_sub(started.elapsed().as_millis() as u64)
                    .saturating_sub(SCAN_MARGIN_MS);
                let (tx, rx) = std::sync::mpsc::channel();
                let image = mosaic.image.clone();
                let tag = job.tag;
                {
                    let reader = reader.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(reader.read_digits(&image, tag));
                    });
                }
                let words = match rx.recv_timeout(std::time::Duration::from_millis(left_ms)) {
                    Ok(r) => r,
                    Err(_) => Err(appraiser_shell::platform::ReadError::Failed(
                        "the quantity pass ran out of time".into(),
                    )),
                };
                tile_ms = Some(t0.elapsed().as_millis() as u64);
                tiles = placed;
                #[cfg(feature = "smoke")]
                {
                    for t in &mosaic.tiles {
                        smoke_tiles.push(format!(
                            "tile {:?} slot {:?} mask {} edge {} tallest {} h {:.1}",
                            t.rect, t.slot, t.mask_ok, t.edge, t.tallest, mosaic.h
                        ));
                    }
                    if let Ok(r) = &words {
                        for w in &r.words {
                            smoke_tiles.push(format!(
                                "word {}@{:.0},{:.0},{:.0}x{:.0}",
                                w.text, w.left, w.top, w.width, w.height
                            ));
                        }
                    }
                }
                let reads = match words {
                    Ok(r) => core::read_tiles(&mosaic, &r.words),
                    Err(_) => {
                        tile_failed = true;
                        vec![core::TileRead::default(); mosaic.tiles.len()]
                    }
                };
                Some((mosaic, reads))
            })
        });
        Ok(ScanRead {
            entries,
            intl,
            read,
            panel,
            tiles,
            tile_ms,
            tile_failed,
            smoke_tiles,
            left_limit,
            occluded,
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    })();
    ScanOutcome {
        session: job.session,
        result,
    }
}
