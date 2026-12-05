//! The Remnant reward-list result (docs/research/2026-12-05-appraiser-remnant-pricing.md): the
//! rows read from one screenshot, their match on the realm's static list and their poe.ninja
//! prices, and what the spirit says about them. Pure: no window, no screen, no network here.

use crate::i18n;
use appraiser_core::exchange::StaticEntry;
use appraiser_core::msg::Msg;
use appraiser_core::ninja::ExchangeOverview;
use appraiser_core::reward::{self as core, OcrLine, RowPrice};
use appraiser_shell::spirit::Look;
use serde_json::{json, Value};

/// How long the text recognition may take before the scan is given up (review edit 8).
pub const READ_TIMEOUT_MS: u64 = 3_000;

/// What became of one row.
#[derive(Clone, Debug, PartialEq)]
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
    /// poe.ninja answered without a line for it, or failed.
    NoPrice,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub qty: u32,
    /// The name as read (cleaned), or the list's text once matched.
    pub name: String,
    pub raw: String,
    /// (static id, English name, exchange type) once matched.
    pub item: Option<(String, Option<String>, Option<&'static str>)>,
    pub state: RowState,
}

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
        }
    }

    pub fn fail(&mut self, m: Msg) {
        self.status = Status::Failed(m);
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
                    qty: r.qty,
                    name: r.name,
                    raw: r.raw,
                    item: None,
                    state: RowState::Unrecognised,
                },
                Some(e) => {
                    let english = intl.iter().find(|i| i.id == e.id).map(|i| i.text.clone());
                    let kind = core::exchange_type(&e.group);
                    groups.push(e.group.clone());
                    Row {
                        qty: r.qty,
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
        let unit = self.unit.clone();
        for r in &mut self.rows {
            let Some((id, english, Some(k))) = &r.item else {
                continue;
            };
            if *k != kind || r.state != RowState::Pending {
                continue;
            }
            r.state = match core::price_row(ov, id, english.as_deref(), r.qty, &unit) {
                Some(p) => RowState::Priced(p),
                None => RowState::NoPrice,
            };
        }
    }

    /// poe.ninja failed for one type: its rows have no price.
    pub fn type_failed(&mut self, kind: &str) {
        for r in &mut self.rows {
            if r.state == RowState::Pending && r.item.as_ref().and_then(|i| i.2) == Some(kind) {
                r.state = RowState::NoPrice;
            }
        }
    }

    pub fn pending(&self) -> bool {
        self.status == Status::Scanning || self.rows.iter().any(|r| r.state == RowState::Pending)
    }

    /// The row with the highest total (a tie: the first on screen).
    pub fn best(&self) -> Option<usize> {
        let totals: Vec<Option<f64>> = self
            .rows
            .iter()
            .map(|r| match r.state {
                RowState::Priced(p) => Some(p.total),
                _ => None,
            })
            .collect();
        core::best_index(&totals)
    }

    /// The spirit's look and sentence (RP4).
    pub fn decide(&self, lang: &str) -> (Look, Msg) {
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
                            .p("qty", r.qty)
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

    /// The bubble's list, in screen order: `{qty}x {name}` and its total or state (RP3).
    pub fn view_json(&self, lang: &str) -> Value {
        let best = self.best();
        let rows: Vec<Value> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                json!({
                    "text": format!("{}x {}", r.qty, r.name),
                    "value": row_value(lang, r, &self.unit),
                    "best": Some(i) == best,
                })
            })
            .collect();
        json!({
            "rows": rows,
            "occluded": self.occluded.then(|| i18n::key(lang, "reward.occluded")),
        })
    }

    /// Details: one line per row with the unit price, then the lines as read (review edit 9).
    pub fn detail_notes(&self, lang: &str) -> Vec<Msg> {
        let mut out: Vec<Msg> = self
            .rows
            .iter()
            .map(|r| match r.state {
                RowState::Priced(p) => Msg::new("reward.detail_row")
                    .p("qty", r.qty)
                    .p("name", &r.name)
                    .p("each", value(lang, p.unit, &self.unit))
                    .p("total", value(lang, p.total, &self.unit)),
                _ => Msg::new("reward.detail_state")
                    .p("qty", r.qty)
                    .p("name", &r.name)
                    .p("state", row_value(lang, r, &self.unit)),
            })
            .collect();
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

/// A number with its unit's name.
pub fn value(lang: &str, v: f64, unit: &str) -> String {
    format!("{v} {}", i18n::key(lang, &format!("unit.{unit}")))
}

fn row_value(lang: &str, r: &Row, unit: &str) -> String {
    match r.state {
        RowState::Priced(p) => value(lang, p.total, unit),
        RowState::Unrecognised => i18n::key(lang, "reward.row.unrecognised"),
        RowState::NoType | RowState::NoPrice => i18n::key(lang, "reward.row.no_price"),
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
    pub lines: Vec<OcrLine>,
    /// Rows must lie left of this (pixels of the prepared image: all of it, already cropped).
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

/// The scan (RP5): exactly one capture of the game window (checked to be the window pressed
/// over), our own windows blanked, the left part prepared and read once, then the realm lists
/// loaded and parsed. No retry, no second capture. Runs on a thread of its own.
pub fn scan(reader: &dyn appraiser_shell::platform::ScreenReader, job: ScanJob) -> ScanOutcome {
    let started = std::time::Instant::now();
    let result = (|| {
        let (mut image, origin) = reader.capture_game(job.game).map_err(ScanFail::Capture)?;
        if image.is_uniform() {
            return Err(ScanFail::Uniform);
        }
        let crop_w = (f64::from(image.width) * core::LEFT_SHARE).round() as i64;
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
        let prepared = image.prepare(core::LEFT_SHARE, SMALL_HEIGHT, reader.max_dimension());
        let lines = reader.read_text(&prepared, job.tag).map_err(|e| match e {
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
        Ok(ScanRead {
            entries,
            intl,
            lines,
            left_limit: f64::from(prepared.width) + 1.0,
            occluded,
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    })();
    ScanOutcome {
        session: job.session,
        result,
    }
}
