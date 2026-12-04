//! The spirit (docs/research/2026-12-04-appraiser-spirit.md): a small window pinned at an anchor
//! of the work area, shown while the game is in front, with a speech bubble that grows toward
//! the screen centre. Placement, visibility, the window's shape and the linger rule live here, as
//! plain data driven by the platform traits; the binary only applies the result.

use crate::overlay::{clamp_into, PanelMode};
use crate::platform::{Point, Rect};

/// The spirit's own size in CSS pixels (S-A).
pub const SPIRIT_W: i32 = 120;
pub const SPIRIT_H: i32 = 150;
/// Distance from the work area's edges.
pub const EDGE: i32 = 16;
/// Space between the spirit and the bubble.
pub const GAP: i32 = 8;
/// The bubble's corner radius (spirit.css `.bubble`), for the window's shape.
pub const BUBBLE_RADIUS: i32 = 12;
/// A reported bubble size is accepted only inside these bounds (CSS pixels), and a scale only in
/// this range (S-A, SP6).
pub const BUBBLE_MIN: (f64, f64) = (120.0, 40.0);
pub const BUBBLE_MAX: (f64, f64) = (800.0, 1200.0);
pub const SCALE_RANGE: (f64, f64) = (0.5, 4.0);
/// The collapsed bubble's height before the page has measured it.
pub const BUBBLE_DEFAULT_H: i32 = 160;
/// Animation pauses this long after the last change of look while idle (S-B).
pub const PAUSE_AFTER_MS: u64 = 20_000;
/// The linger default and its range in seconds (S-C, S-E).
pub const LINGER_DEFAULT_S: u32 = 6;
pub const LINGER_MAX_S: u32 = 60;

/// Who presents a capture's result (S-F, owner decision D1): the spirit in Windows overlay
/// mode, the panel window everywhere else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presenter {
    Panel,
    Spirit,
}

impl Presenter {
    /// `spirit_capable` is the platform's answer (Windows only); window mode keeps the panel.
    pub fn choose(spirit_capable: bool, mode: PanelMode) -> Presenter {
        if spirit_capable && mode == PanelMode::Overlay {
            Presenter::Spirit
        } else {
            Presenter::Panel
        }
    }
}

/// Where the spirit sits (S-A): four corners and the right edge's middle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Tl,
    Tr,
    Bl,
    Br,
    Rm,
}

pub const ANCHORS: [&str; 5] = ["tl", "tr", "bl", "br", "rm"];
pub const DEFAULT_ANCHOR: &str = "rm";
pub const MOTIONS: [&str; 2] = ["calm", "off"];
pub const DEFAULT_MOTION: &str = "calm";

impl Anchor {
    pub fn parse(s: &str) -> Anchor {
        match s {
            "tl" => Anchor::Tl,
            "tr" => Anchor::Tr,
            "bl" => Anchor::Bl,
            "br" => Anchor::Br,
            _ => Anchor::Rm,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Anchor::Tl => "tl",
            Anchor::Tr => "tr",
            Anchor::Bl => "bl",
            Anchor::Br => "br",
            Anchor::Rm => "rm",
        }
    }
    /// The spirit is at the right edge, so the bubble grows to the left.
    pub fn right(self) -> bool {
        matches!(self, Anchor::Tr | Anchor::Br | Anchor::Rm)
    }
}

/// The three looks (S-B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Idle,
    Busy,
    Attention,
}

impl Look {
    pub fn name(self) -> &'static str {
        match self {
            Look::Idle => "idle",
            Look::Busy => "busy",
            Look::Attention => "attention",
        }
    }
}

/// The window and the two visible parts in it, in screen pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub window: Rect,
    pub spirit: Rect,
    pub bubble: Option<Rect>,
}

impl Layout {
    /// Whether the cursor is over a visible part (the linger rule).
    pub fn hit(&self, p: Point) -> bool {
        self.spirit.contains(p) || self.bubble.is_some_and(|b| b.contains(p))
    }

    /// The window's shape (S-A, 2026-12-04 audit): the spirit as an ellipse and the bubble as a
    /// rounded rectangle, relative to the window's top-left. Outside it nothing is drawn and
    /// clicks reach the game, so no cursor polling and no layered window are needed.
    pub fn region(&self, scale: f64) -> Region {
        let rel = |r: Rect| {
            Rect::new(
                r.left - self.window.left,
                r.top - self.window.top,
                r.width(),
                r.height(),
            )
        };
        Region {
            spirit: rel(self.spirit),
            bubble: self.bubble.map(rel),
            radius: px(BUBBLE_RADIUS, scale).max(1),
        }
    }
}

/// The spirit window's shape in window pixels (`Layout::region`): an ellipse in `spirit`'s box and,
/// with a bubble, a rectangle with corners of `radius`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub spirit: Rect,
    pub bubble: Option<Rect>,
    pub radius: i32,
}

fn px(css: i32, scale: f64) -> i32 {
    (f64::from(css) * scale).round() as i32
}

/// Rounded up: a bubble's height never comes out a fraction short of its content (a scrollbar
/// would appear, the text re-wrap, and the size flip back and forth).
fn px_up(css: i32, scale: f64) -> i32 {
    (f64::from(css) * scale - 1e-9).ceil() as i32
}

/// The spirit's place at an anchor of a work area, `scale` physical pixels per CSS pixel.
pub fn spirit_rect(anchor: Anchor, work: Rect, scale: f64) -> Rect {
    let (w, h, e) = (px(SPIRIT_W, scale), px(SPIRIT_H, scale), px(EDGE, scale));
    let left = if anchor.right() {
        work.right - e - w
    } else {
        work.left + e
    };
    let top = match anchor {
        Anchor::Tl | Anchor::Tr => work.top + e,
        Anchor::Bl | Anchor::Br => work.bottom - e - h,
        Anchor::Rm => work.top + (work.height() - h) / 2,
    };
    clamp_into(Rect::new(left, top, w, h), work)
}

/// The window for the spirit alone, or with a bubble of `bubble` CSS pixels: it grows from the
/// spirit's anchored corner toward the screen centre (right anchors grow left, left anchors
/// right; bottom anchors up, top anchors down, `rm` around the spirit's middle), clamped to the
/// work area (S-C).
pub fn layout(anchor: Anchor, work: Rect, scale: f64, bubble: Option<(i32, i32)>) -> Layout {
    let spirit = spirit_rect(anchor, work, scale);
    let Some((bw, bh)) = bubble else {
        return Layout {
            window: spirit,
            spirit,
            bubble: None,
        };
    };
    let (sw, sh) = (spirit.width(), spirit.height());
    let gap = px(GAP, scale);
    // the whole width rounded once, so the bubble is not a pixel short of the page's layout; a
    // bubble larger than the work area is cut to it (the page scrolls inside)
    let total = px(SPIRIT_W + GAP + bw, scale).min(work.width());
    let bw = (total - sw - gap).max(1);
    let bh = px_up(bh, scale).min(work.height()).max(1);
    let (w, h) = (sw + gap + bw, sh.max(bh));
    let left = if anchor.right() {
        spirit.right - w
    } else {
        spirit.left
    };
    let top = match anchor {
        Anchor::Tl | Anchor::Tr => spirit.top,
        Anchor::Bl | Anchor::Br => spirit.bottom - h,
        Anchor::Rm => spirit.top - (h - sh) / 2,
    };
    let window = clamp_into(Rect::new(left, top, w, h), work);
    // the parts inside the clamped window, as the page lays them out
    let v = |part_h: i32| match anchor {
        Anchor::Tl | Anchor::Tr => window.top,
        Anchor::Bl | Anchor::Br => window.bottom - part_h,
        Anchor::Rm => window.top + (window.height() - part_h) / 2,
    };
    let (sx, bx) = if anchor.right() {
        (window.right - sw, window.left)
    } else {
        (window.left, window.left + sw + gap)
    };
    Layout {
        window,
        spirit: Rect::new(sx, v(sh), sw, sh),
        bubble: Some(Rect::new(bx, v(bh), bw, bh)),
    }
}

/// The spirit's state between ticks.
#[derive(Clone, Debug)]
pub struct Spirit {
    pub anchor: Anchor,
    /// 0: the bubble stays until closed.
    pub linger_ms: u64,
    /// The work area of the monitor of the last capture (S-A).
    pub work: Rect,
    pub scale: f64,
    visible: bool,
    /// The bubble's size as the page measured it, CSS pixels.
    reported: Option<(i32, i32)>,
    pub expanded: bool,
    outside_since: Option<u64>,
    /// Bubbles opened so far: the page measures every new bubble again, even one the same size as
    /// the last (a replaced bubble kept the default height in the 0.3.0 audit).
    open_seq: u64,
    /// Whether a capture placed the spirit on a monitor yet (before one, the work area is read
    /// again when it first shows: the start-up reading can come before DPI awareness).
    captured: bool,
    look: Look,
    look_since: u64,
    /// Foreground checks in a row with another program in front.
    away_polls: u32,
}

/// What a foreground check saw (S-A).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Front {
    Game,
    /// One of the app's own windows.
    Own,
    /// Another program.
    Other,
    /// No foreground window, or one the system would not describe.
    Unknown,
}

/// Checks in a row with another program in front before the spirit hides (2 × 250 ms).
pub const HIDE_AFTER_POLLS: u32 = 2;

/// The file name of a process image, for the log: never a folder (a path can hold the user's
/// name) and never a window title.
pub fn image_file_name(image: &str) -> &str {
    image.rsplit(['\\', '/']).next().unwrap_or(image)
}

impl Spirit {
    pub fn new(anchor: Anchor, linger_s: u32, work: Rect, now_ms: u64) -> Spirit {
        Spirit {
            anchor,
            linger_ms: u64::from(linger_s.min(LINGER_MAX_S)) * 1000,
            work,
            scale: 1.0,
            visible: false,
            reported: None,
            expanded: false,
            outside_since: None,
            open_seq: 0,
            captured: false,
            look: Look::Idle,
            look_since: now_ms,
            away_polls: 0,
        }
    }

    pub fn set_linger_s(&mut self, s: u32) {
        self.linger_ms = u64::from(s.min(LINGER_MAX_S)) * 1000;
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Bubbles opened so far (`open_seq`).
    pub fn open_seq(&self) -> u64 {
        self.open_seq
    }

    /// Whether a capture has placed the spirit yet.
    pub fn captured(&self) -> bool {
        self.captured
    }

    /// One foreground check (250 ms): shown while PoE2 or one of the app's own windows is in
    /// front (the paste window too); hidden once another program has been in front for
    /// `HIDE_AFTER_POLLS` checks in a row, so a passing window during an activation change does
    /// not hide it; an unknown foreground (no window, or one the system would not describe)
    /// changes nothing (S-A; the 0.3.0 draft hid and showed it every few seconds). Returns
    /// whether the visibility changed.
    pub fn note_foreground(&mut self, front: Front, now_ms: u64) -> bool {
        let v = match front {
            Front::Unknown => return false,
            Front::Game | Front::Own => {
                self.away_polls = 0;
                true
            }
            Front::Other => {
                self.away_polls = self.away_polls.saturating_add(1);
                if self.away_polls < HIDE_AFTER_POLLS {
                    return false;
                }
                false
            }
        };
        let changed = v != self.visible;
        self.visible = v;
        if changed {
            self.look_since = now_ms;
        }
        changed
    }

    /// A new capture: the bubble starts collapsed on the monitor of the cursor, and the spirit
    /// shows at once, wherever the item came from (a capture or the paste window); the
    /// animation wakes. A move to another monitor keeps the old scale until the page reports
    /// the new one (it re-reports on its resolution change). The last measured height is kept
    /// until the page measures the new bubble (it does for every new `open_seq`).
    pub fn open_at(&mut self, work: Rect, now_ms: u64) {
        self.work = work;
        self.expanded = false;
        self.outside_since = None;
        self.open_seq = self.open_seq.wrapping_add(1);
        self.captured = true;
        self.visible = true;
        self.away_polls = 0;
        self.look_since = now_ms;
    }

    /// Before any capture, a new reading of the start-up monitor's work area (the first reading
    /// can come before the process is DPI aware); after a capture its monitor stays.
    pub fn refresh_work(&mut self, work: Rect) {
        if !self.captured {
            self.work = work;
        }
    }

    /// The linger check did not run (the bubble is locked or has keyboard focus): its clock
    /// starts again when the check resumes.
    pub fn reset_linger(&mut self) {
        self.outside_since = None;
    }

    /// The bubble closed: the window goes back to the spirit alone.
    pub fn closed(&mut self) {
        self.expanded = false;
        self.outside_since = None;
    }

    /// The page's measurement of the collapsed bubble and its pixel ratio (S-A `SpiritSize`).
    /// Out-of-range numbers are refused and change nothing.
    /// `0 × 0` reports the scale alone (no collapsed bubble is on show).
    pub fn report_size(&mut self, w: f64, h: f64, scale: f64) -> Result<(), String> {
        let ok = |v: f64, lo: f64, hi: f64| v.is_finite() && v >= lo && v <= hi;
        if w == 0.0 && h == 0.0 {
            if !ok(scale, SCALE_RANGE.0, SCALE_RANGE.1) {
                return Err("a scale out of range".into());
            }
            self.scale = scale;
            return Ok(());
        }
        if !ok(w, BUBBLE_MIN.0, BUBBLE_MAX.0)
            || !ok(h, BUBBLE_MIN.1, BUBBLE_MAX.1)
            || !ok(scale, SCALE_RANGE.0, SCALE_RANGE.1)
        {
            return Err("a bubble size or scale out of range".into());
        }
        // the height rounded up: a fraction short shows a scrollbar (2026-12-04 audit)
        self.reported = Some((w.round() as i32, (h - 1e-9).ceil() as i32));
        self.scale = scale;
        Ok(())
    }

    /// The bubble's size for a panel width setting: Details uses the panel's height rule.
    pub fn bubble_size(&self, panel_width: i32, panel_height: i32) -> (i32, i32) {
        if self.expanded {
            (panel_width, panel_height)
        } else {
            match self.reported {
                Some((_, h)) => (panel_width, h),
                None => (panel_width, BUBBLE_DEFAULT_H),
            }
        }
    }

    /// The layout with or without the bubble.
    pub fn layout(&self, bubble: Option<(i32, i32)>) -> Layout {
        layout(self.anchor, self.work, self.scale, bubble)
    }

    /// The linger rule (S-C): an open, unlocked bubble closes once Ctrl is up and the cursor has
    /// been outside the window for `linger_ms`; 0 keeps it. Returns true when it should close.
    pub fn linger_tick(&mut self, ctrl: bool, cursor: Point, l: &Layout, now_ms: u64) -> bool {
        if ctrl || l.hit(cursor) {
            self.outside_since = None;
            return false;
        }
        let since = *self.outside_since.get_or_insert(now_ms);
        self.linger_ms > 0 && now_ms.saturating_sub(since) >= self.linger_ms
    }

    /// The look the pause timer last saw.
    pub fn look(&self) -> Look {
        self.look
    }

    /// Records the look shown now; the pause timer restarts when it changes.
    pub fn note_look(&mut self, look: Look, now_ms: u64) {
        if look != self.look {
            self.look = look;
            self.look_since = now_ms;
        }
    }

    /// The animation is paused while hidden and 20 s after the last change while idle (S-B).
    pub fn paused(&self, now_ms: u64) -> bool {
        !self.visible
            || (self.look == Look::Idle && now_ms.saturating_sub(self.look_since) >= PAUSE_AFTER_MS)
    }
}
