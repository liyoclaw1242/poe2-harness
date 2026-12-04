//! The spirit's words (docs/research/2026-12-04-appraiser-spirit.md, S-B and S-D): one look
//! and one fixed template sentence chosen from the view, filled only with values the panel
//! already shows. There is no AI here: every sentence is a key of the string tables.
//!
//! These functions live in the app crate rather than in `appraiser-shell` because the error
//! messages (`bridge::error_msg`) and the compare section (`compare`) they reuse live here; they
//! are pure and are tested without a window.

use crate::compare::{self, BuildState, Compare, CompareState, SavedBuild};
use crate::i18n;
use appraiser_core::msg::Msg;
use appraiser_shell::model::{PanelModel, PriceKind, RateState};
pub use appraiser_shell::spirit::Look;
use serde_json::Value;

/// What the spirit's choice reads: the open item, its compare (only when it is for this item),
/// whether a request is in flight, the clock, and the price hotkey's name.
pub struct Facts<'a> {
    pub panel: Option<&'a PanelModel>,
    pub compare: Option<(&'a Compare, &'a SavedBuild)>,
    pub busy: bool,
    pub now_ms: u64,
    pub hotkey: String,
}

/// The look of the view (S-B).
pub fn spirit_state(lang: &str, f: &Facts) -> Look {
    decide(lang, f).0
}

/// The one sentence of the view (S-D).
pub fn spirit_line(lang: &str, f: &Facts) -> Msg {
    decide(lang, f).1
}

/// A message's parameter as written.
fn param<'a>(m: &'a Msg, name: &str) -> Option<&'a str> {
    m.params
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn render(lang: &str, m: &Msg) -> String {
    i18n::text(lang, m).0
}

/// The item's name as the panel's header names it.
fn item(lang: &str, m: &PanelModel) -> String {
    let n = m.name_line.trim();
    if n.is_empty() {
        i18n::key(lang, "spirit.item")
    } else {
        n.split('\n').next().unwrap_or(n).trim().to_string()
    }
}

/// Both looks and sentences in one pass; the order is the spec's priority.
pub fn decide(lang: &str, f: &Facts) -> (Look, Msg) {
    let Some(m) = f.panel else {
        return (
            Look::Idle,
            Msg::new("spirit.line.idle").p("hotkey", &f.hotkey),
        );
    };
    let name = item(lang, m);
    if let Some(e) = &m.error {
        let text = render(lang, &crate::bridge::error_msg(e));
        return (
            Look::Attention,
            Msg::new("spirit.line.error").p("error", text),
        );
    }
    match (m.rate, m.rate.countdown_s(f.now_ms)) {
        (RateState::Blocked { .. }, Some(s)) if s > 0 => {
            return (
                Look::Attention,
                Msg::new("spirit.line.blocked").p("seconds", s),
            );
        }
        (RateState::Waiting { .. }, Some(s)) => {
            return (
                Look::Busy,
                Msg::new("spirit.line.busy.wait").p("seconds", s),
            );
        }
        _ => {}
    }
    if f.busy {
        return (
            Look::Busy,
            Msg::new("spirit.line.busy.search").p("item", &name),
        );
    }
    if m.offer_available {
        return (
            Look::Attention,
            Msg::new("spirit.line.price.offer_wider").p("item", &name),
        );
    }
    if let Some(r) = price_line(lang, m, &name) {
        return r;
    }
    if let Some(r) = f.compare.and_then(|(c, b)| compare_line(lang, c, b)) {
        return r;
    }
    if m.press_search {
        return (
            Look::Idle,
            Msg::new("spirit.line.price.press_search").p("item", &name),
        );
    }
    (Look::Idle, Msg::new("spirit.line.opened").p("item", &name))
}

/// The first price block the panel shows, in the order listings, exchange, poe.ninja.
fn price_line(lang: &str, m: &PanelModel, name: &str) -> Option<(Look, Msg)> {
    let block = |k: PriceKind| m.prices.iter().find(|b| b.kind == k);
    let notice = |l: &Msg| {
        (
            Look::Attention,
            Msg::new("spirit.line.notice").p("line", render(lang, l)),
        )
    };
    if let Some(b) = block(PriceKind::Listings) {
        for l in &b.lines {
            let (Some(cur), Some(count), Some(low)) =
                (param(l, "currency"), param(l, "count"), param(l, "lowest"))
            else {
                continue;
            };
            let msg = match (l.key.as_str(), param(l, "median")) {
                ("price.currency_median", Some(med)) => {
                    Msg::new("spirit.line.price.listings").p("median", med)
                }
                ("price.currency_few" | "price.currency_plain", _) => {
                    Msg::new("spirit.line.price.listings_lowest")
                }
                _ => continue,
            };
            return Some((
                Look::Idle,
                msg.p("item", name)
                    .p("currency", cur)
                    .p("count", count)
                    .p("lowest", low),
            ));
        }
        if let Some(l) = b.lines.iter().find(|l| l.key == "price.site_changed") {
            return Some(notice(l));
        }
        return Some((
            Look::Attention,
            Msg::new("spirit.line.price.none").p("item", name),
        ));
    }
    if let Some(b) = block(PriceKind::Exchange) {
        if let Some(l) = b.lines.iter().find(|l| l.key == "price.site_changed") {
            return Some(notice(l));
        }
        let counted = b
            .lines
            .iter()
            .find(|l| l.key == "price.exchange")
            .and_then(|l| param(l, "counted"));
        if let (Some(med), Some(n)) = (
            b.lines
                .iter()
                .find(|l| l.key == "price.exchange_median")
                .and_then(|l| param(l, "median")),
            counted,
        ) {
            return Some((
                Look::Idle,
                Msg::new("spirit.line.price.exchange")
                    .p("item", name)
                    .p("median", med)
                    .p("counted", n),
            ));
        }
        return Some((
            Look::Attention,
            Msg::new("spirit.line.price.exchange_thin").p("item", name),
        ));
    }
    if let Some(b) = block(PriceKind::Ninja) {
        let l = b.lines.first()?;
        let single = |value: &str, currency: &str| {
            (
                Look::Idle,
                Msg::new("spirit.line.price.single")
                    .p("item", name)
                    .p("value", value)
                    .p("currency", currency),
            )
        };
        return Some(match l.key.as_str() {
            "price.ninja_item" | "price.ninja_item_count" | "price.ninja_item_low" => single(
                param(l, "price").unwrap_or(""),
                param(l, "primary").unwrap_or(""),
            ),
            "price.ninja_quote" | "price.ninja_quote_exalted" => single(
                param(l, "rate").unwrap_or(""),
                param(l, "primary").unwrap_or(""),
            ),
            "price.ninja_none" | "price.ninja_none_currency" => (
                Look::Attention,
                Msg::new("spirit.line.price.none_ninja").p("item", name),
            ),
            _ => notice(l),
        });
    }
    None
}

/// The resistance with the largest absolute change; a tie goes to fire, cold, lightning, chaos,
/// then any other, in that order (S-D).
pub fn largest_resist(resists: &[Value]) -> Option<&Value> {
    let order = |t: &str| match t {
        "Fire" => 0,
        "Cold" => 1,
        "Lightning" => 2,
        "Chaos" => 3,
        _ => 4,
    };
    let change = |r: &Value| match (compare::finite(&r["before"]), compare::finite(&r["after"])) {
        (Some(b), Some(a)) if a != b => Some((a - b).abs()),
        _ => None,
    };
    let mut best: Option<(&Value, f64)> = None;
    for r in resists {
        let Some(c) = change(r) else { continue };
        let better = match best {
            None => true,
            Some((b, bc)) => {
                c > bc
                    || (c == bc
                        && order(r["type"].as_str().unwrap_or(""))
                            < order(b["type"].as_str().unwrap_or("")))
            }
        };
        if better {
            best = Some((r, c));
        }
    }
    best.map(|(r, _)| r)
}

/// The compare section in one sentence (S-D): calculating, a note, the first row's summary, or
/// the skip line.
fn compare_line(lang: &str, c: &Compare, b: &SavedBuild) -> Option<(Look, Msg)> {
    let note =
        |look: Look, line: String| (look, Msg::new("spirit.line.compare.note").p("line", line));
    Some(match &c.state {
        CompareState::Calculating => (Look::Busy, Msg::new("spirit.line.busy.engine")),
        CompareState::Failed => note(Look::Attention, i18n::key(lang, "cmp.failed")),
        CompareState::ZhTw => note(Look::Idle, i18n::key(lang, "cmp.zh")),
        CompareState::Build => match &b.state {
            BuildState::Newer(v) => (
                Look::Attention,
                Msg::new("spirit.line.pob_too_new").p("version", v.as_deref().unwrap_or("?")),
            ),
            _ => note(Look::Attention, compare::build_line(lang, b)),
        },
        CompareState::Done(r) if r["parsed"] != true => {
            note(Look::Attention, i18n::key(lang, "cmp.unparsed"))
        }
        CompareState::Done(r) => {
            let slots = r["slots"].as_array().cloned().unwrap_or_default();
            let Some(x) = slots.first() else {
                let skip = r["skipped"]
                    .as_array()
                    .and_then(|s| s.first())
                    .map(|s| render(lang, &compare::skip_msg(s)))
                    .unwrap_or_else(|| i18n::key(lang, "cmp.skip_no_slot"));
                return Some((
                    Look::Idle,
                    Msg::new("spirit.line.compare.skipped").p("skip", skip),
                ));
            };
            if x.get("error").is_some_and(|e| !e.is_null()) {
                return Some(note(Look::Attention, i18n::key(lang, "cmp.slot_error")));
            }
            let main = b.main_group().map(|m| m.1);
            let (_, lines) = compare::row_msgs(x, main.as_deref());
            let headline = lines.first().map(|l| render(lang, l)).unwrap_or_default();
            let life = match compare::finite(&x["life"]["delta"]) {
                Some(d) => Msg::new("cmp.life").p("value", compare::fmt_signed(d)),
                None => Msg::new("cmp.life").k("value", "cmp.na"),
            };
            let head = render(lang, &compare::row_head(x));
            if x["kind"] == "toggle" {
                return Some((
                    Look::Idle,
                    Msg::new("spirit.line.compare.toggle")
                        .p("head", head)
                        .p("headline", headline)
                        .p("life", render(lang, &life)),
                ));
            }
            let n = b
                .weapon_set()
                .map(|n| n.to_string())
                .unwrap_or_else(|| i18n::key(lang, "cmp.na"));
            let resists = x["resists"].as_array().cloned().unwrap_or_default();
            let res = largest_resist(&resists).and_then(compare::resist_msg);
            let msg = match res {
                Some(r) => Msg::new("spirit.line.compare.summary").p("res", render(lang, &r)),
                None => Msg::new("spirit.line.compare.summary_nores"),
            };
            (
                Look::Idle,
                msg.p("head", head)
                    .p("n", n)
                    .p("headline", headline)
                    .p("life", render(lang, &life)),
            )
        }
    })
}

/// A change the timer makes to the spirit window (S-A, S-C).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpiritChange {
    Show,
    Hide,
    /// A new place (when `rect` is set) and shape, applied together: only the spirit and the
    /// bubble are drawn and take clicks, and no frame shows a new place with the old shape.
    Place {
        rect: Option<appraiser_shell::platform::Rect>,
        region: appraiser_shell::spirit::Region,
    },
    /// Ctrl+F1: the bubble takes keyboard focus.
    Focus,
    /// Focus goes back to the game.
    Unfocus,
}

/// The window calls that carry out a change. On Windows every one is a raw Win32 call
/// (`appraiser-win::window`) made on the main thread (the timer posts it and never waits),
/// never one of tao's flag setters: tao re-applies its own copy of the window's flags on any
/// flag change, and that copy says "hidden" for a window shown by a raw call, so a tao setter
/// would hide the spirit again (the 0.3.0 draft's bug).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowOp {
    /// SetWindowPos(HWND_TOPMOST, SWP_SHOWWINDOW | SWP_NOACTIVATE): shown, on top, not activated.
    ShowNoActivate,
    /// ShowWindow(SW_HIDE).
    Hide,
    /// SetWindowRgn with the spirit's ellipse and the bubble's rounded rectangle (no layered
    /// window, no click-through style, no cursor polling: the 2026-12-04 audit), then, when
    /// `rect` is set, SetWindowPos(SWP_NOZORDER | SWP_NOACTIVATE) to it, in one call on the main
    /// thread: the region is set without a redraw first and the move redraws, so a growing
    /// right-anchored window never shows a frame with the old shape.
    Place {
        rect: Option<appraiser_shell::platform::Rect>,
        region: appraiser_shell::spirit::Region,
    },
    /// WS_EX_NOACTIVATE and WS_EX_TOPMOST on again.
    NoActivate,
    /// WS_EX_NOACTIVATE off, then SetForegroundWindow (bounded: never attached to a hung
    /// window's thread).
    Focus,
}

/// The ops for one change.
pub fn spirit_ops(change: SpiritChange) -> Vec<WindowOp> {
    match change {
        SpiritChange::Show => vec![WindowOp::ShowNoActivate],
        SpiritChange::Hide => vec![WindowOp::Hide],
        SpiritChange::Place { rect, region } => vec![WindowOp::Place { rect, region }],
        SpiritChange::Focus => vec![WindowOp::Focus],
        SpiritChange::Unfocus => vec![WindowOp::NoActivate],
    }
}

/// A size difference the window may show against the size placed, in physical pixels (rounding
/// at fractional scales).
pub const RESIZE_TOLERANCE_PX: u32 = 2;
/// Re-placements after resizes we did not make, within `RESIZE_QUIET_MS` of each other, before
/// the timer stops trying (a size the system refuses would otherwise be fought every tick).
pub const RESIZE_REPLACE_LIMIT: u32 = 3;
/// Time without a mismatch after which the count starts again. Our own resizes in between do
/// not reset it, so a cycle of "ours, refused, placed again" still reaches the limit.
pub const RESIZE_QUIET_MS: u64 = 2000;

/// What a window resize means for the spirit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeAction {
    /// Our own placement (within the tolerance).
    Ours,
    /// Not ours: place the window again.
    Replace,
    /// Not ours, and the limit is reached: stop, and log it once.
    GiveUp,
    /// Before any placement, or after giving up: nothing.
    Ignore,
}

/// Counts resizes we did not make (`Resized` events on the main thread).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResizeGuard {
    count: u32,
    last_mismatch_ms: Option<u64>,
}

impl ResizeGuard {
    pub const fn new() -> ResizeGuard {
        ResizeGuard {
            count: 0,
            last_mismatch_ms: None,
        }
    }

    /// A real scale change: the count starts again.
    pub fn reset(&mut self) {
        *self = ResizeGuard::new();
    }

    /// Decides on a `Resized` event: `placed` is the size last set, `got` the size the window
    /// reports.
    pub fn decide(
        &mut self,
        placed: Option<(u32, u32)>,
        got: (u32, u32),
        now_ms: u64,
    ) -> ResizeAction {
        let Some((w, h)) = placed else {
            return ResizeAction::Ignore;
        };
        if w.abs_diff(got.0) <= RESIZE_TOLERANCE_PX && h.abs_diff(got.1) <= RESIZE_TOLERANCE_PX {
            return ResizeAction::Ours;
        }
        if self
            .last_mismatch_ms
            .is_some_and(|t| now_ms.saturating_sub(t) >= RESIZE_QUIET_MS)
        {
            self.count = 0;
        }
        self.last_mismatch_ms = Some(now_ms);
        self.count = self.count.saturating_add(1);
        match self.count {
            n if n <= RESIZE_REPLACE_LIMIT => ResizeAction::Replace,
            n if n == RESIZE_REPLACE_LIMIT + 1 => ResizeAction::GiveUp,
            _ => ResizeAction::Ignore,
        }
    }

    /// Mismatches counted in the current run.
    pub fn count(&self) -> u32 {
        self.count
    }
}

/// The spirit window as the binary applies it each tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub visible: bool,
    pub rect: appraiser_shell::platform::Rect,
    /// The window's shape for that rectangle (S-A).
    pub region: appraiser_shell::spirit::Region,
}
