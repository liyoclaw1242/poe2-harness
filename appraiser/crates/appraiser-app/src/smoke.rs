//! The Windows smoke test's logic (docs/research/2026-12-04-appraiser-windows-smoke.md, WS2): the
//! steps, the checks on what Windows reports about the spirit window, the pixel checks, the
//! watchdog's verdict, the report, and the foreground wrapper. Platform-neutral and tested on
//! macOS; the binary's `--smoke` mode (feature `smoke`, Windows only) feeds it real observations.
//! Nothing here reads the screen or calls the system.

use crate::spirit::Frame;
use appraiser_shell::game::{classify, GameState, POE2_TITLE, POE_PROCESSES};
use appraiser_shell::platform::{
    ForegroundWindow, FrontInfo, Hotkey, HotkeySlot, KeyEvent, Modifiers, Platform, Point, Rect,
};
use appraiser_shell::spirit::Region;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;

/// The first step waits for WebView2's first start (software rendering on a runner).
pub const FIRST_STEP_MS: u64 = 30_000;
/// Every other step.
pub const STEP_MS: u64 = 3_000;
pub const POLL_MS: u64 = 50;
/// The timer has not ticked for this long: a hang.
pub const HEARTBEAT_STALL_MS: u64 = 3_000;
/// A step still running this long after its deadline (its checks, stability samples, a call
/// waiting on the main thread): a hang.
pub const STEP_GRACE_MS: u64 = 4_000;
/// Three samples this far apart must show the same rectangle (no resize loop).
pub const STABLE_SAMPLE_MS: u64 = 250;
/// The decoy (started before the application) must be classified as the game within this
/// time, or the classification is injected.
pub const DECOY_WAIT_MS: u64 = 3_000;

/// Extended window styles the checks read (winuser.h values).
pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub const WS_EX_APPWINDOW: u32 = 0x0004_0000;
pub const WS_EX_LAYERED: u32 = 0x0008_0000;
pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

/// A built-in fault (binding edit 8): each must fail the run at its step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// A tao flag setter after a raw show (tao re-applies its copy of the flags and hides it).
    TaoFlag,
    /// WS_EX_LAYERED without layer attributes.
    Layered,
    /// The state lock held, so the timer stops.
    Hang,
    /// The system shadow on the borderless spirit (a toolkit's shadow option, done with DWM).
    /// Not run in CI: with the spirit's window region DWM draws no shadow (checked on
    /// windows-latest), so the fault cannot show; the "no shadow" ring check stays for a border or
    /// frame outside the window.
    Shadow,
}

impl Fault {
    pub fn parse(s: &str) -> Option<Fault> {
        match s {
            "tao-flag" => Some(Fault::TaoFlag),
            "layered" => Some(Fault::Layered),
            "hang" => Some(Fault::Hang),
            "shadow" => Some(Fault::Shadow),
            _ => None,
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            Fault::TaoFlag => "tao-flag",
            Fault::Layered => "layered",
            Fault::Hang => "hang",
            Fault::Shadow => "shadow",
        }
    }
    /// The step the run must fail at, and a word its reason must contain.
    pub fn expected(&self) -> (&'static str, &'static str) {
        match self {
            Fault::TaoFlag => (FAULT_STEP, "visible"),
            Fault::Layered => (FAULT_STEP, "WS_EX_LAYERED"),
            Fault::Hang => (FAULT_STEP, "hang"),
            Fault::Shadow => (FAULT_STEP, "shadow"),
        }
    }
}

pub const FAULT_STEP: &str = "fault";

/// The steps in order; a fault adds its step right after start-up.
pub fn steps(fault: Option<Fault>) -> Vec<&'static str> {
    let mut v = vec!["startup"];
    if fault.is_some() {
        v.push(FAULT_STEP);
    }
    v.extend([
        "bubble-open",
        "details-expanded",
        "details-collapsed",
        "bubble-replaced",
        "error-bubble",
        "reward",
        "close",
        "holdings",
        "holdings-close",
        "hidden",
        "shown-again",
        "anchor-tl",
        "anchor-tr",
        "anchor-bl",
        "anchor-br",
        "anchor-rm",
        "language-zh",
        "language-en",
        "focus",
        "focus-restored",
        "quit",
    ]);
    v
}

/// The Remnant pricing spec (RP7): the English reward panel the decoy draws at its left, our own
/// text (no game art), read back through the reward key's own path.
pub const REWARD_PANEL: [(u32, &str); 4] = [
    (3, "Chaos Orb"),
    (1, "Exalted Orb"),
    (2, "Regal Orb"),
    (1, "Cyclonic Alloy"),
];
/// Where the decoy draws the panel's rows: left edge, first baseline, row step, font height
/// (clear of every anchor's spirit and its checked margin on a 1024×768 runner).
pub const REWARD_PANEL_AT: (i32, i32, i32, i32) = (40, 300, 48, 32);
/// The scan's own deadline inside the step (the recognition's first start can be slow).
pub const REWARD_SCAN_MS: u64 = 8_000;

/// RP7: the rows read, in order, each matched on the list (the read path through the reward key);
/// the prices are reported, not gated (no request leaves a smoke run).
pub fn reward_checks(r: Option<&crate::reward::Reward>) -> Vec<Check> {
    let Some(r) = r else {
        return vec![Check::gate("reward rows read", false, "no reward list")];
    };
    let got: Vec<(u32, String)> = r
        .rows
        .iter()
        .map(|x| (x.qty.unwrap_or(0), x.name.clone()))
        .collect();
    let want: Vec<(u32, String)> = REWARD_PANEL
        .iter()
        .map(|(q, n)| (*q, n.to_string()))
        .collect();
    let status = match &r.status {
        crate::reward::Status::Scanning => "scanning".to_string(),
        crate::reward::Status::Failed(m) => format!("failed: {}", m.key),
        crate::reward::Status::Read => "read".to_string(),
    };
    let rows = got
        .iter()
        .map(|(q, n)| format!("{q}x {n}"))
        .collect::<Vec<_>>()
        .join(", ");
    let unmatched = r.rows.iter().filter(|x| x.item.is_none()).count();
    let states = r
        .rows
        .iter()
        .map(|x| format!("{:?}", x.state))
        .collect::<Vec<_>>()
        .join(", ");
    vec![
        // the raw lines go into smoke.json: they are the decoy's own synthetic panel on a CI
        // runner, never a player's screen (the product never logs them)
        Check::gate(
            "reward rows read",
            got == want,
            format!("{status}; rows [{rows}]; raw {:?}", r.raw),
        ),
        Check::gate(
            "reward names matched",
            !r.rows.is_empty() && unmatched == 0,
            format!("{unmatched} of {} not on the list", r.rows.len()),
        ),
        Check {
            name: "reward prices".into(),
            pass: true,
            gating: false,
            detail: states,
        },
    ]
}

/// The holdings spec (HP8, review edit 13): the English "I have" grid the decoy draws in its
/// second state, our own text (no game art): `(column, row, quantity, name lines)`; one name
/// wraps onto a second line.
pub const HOLDINGS_GRID: [(usize, usize, u32, &[&str]); 5] = [
    (0, 0, 3, &["Chaos Orb"]),
    (1, 0, 12, &["Exalted Orb"]),
    (0, 1, 1, &["Regal Orb"]),
    (1, 1, 5, &["Orb of", "Alchemy"]),
    (0, 2, 1779, &["Divine Orb"]),
];
/// The grid's section header, centred over it.
pub const HOLDINGS_HEADER: &str = "Currency";

/// Where the decoy draws the grid (pixels of a 1024×768 runner screen): each cell is a square at
/// the column's left with the quantity over its top-left corner, the name right of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridAt {
    pub cols: [i32; 2],
    pub top: i32,
    pub row_step: i32,
    /// The square under the quantity.
    pub square: i32,
    /// The quantity's font: height and average width (0: the font's own; a condensed Segoe UI
    /// read as letters in CI run 47755454493), and the name's font height.
    pub digit_px: i32,
    pub digit_w: i32,
    pub name_px: i32,
    /// The name's offset from the cell's top-left, and a wrapped line's step.
    pub name_dx: i32,
    pub name_dy: i32,
    pub wrap_step: i32,
    /// The recognition's box of a name drawn there, measured in CI (run 47740717919): left and
    /// top offset from where it is drawn, and its height (`h`, the tile unit).
    pub box_dx: i32,
    pub box_dy: i32,
    pub box_h: i32,
    /// Where the quantity is drawn (from the cell's top-left), the drawn digits' top below that
    /// point, their glyph height (about 0.75 h) and advance.
    pub digit_dx: i32,
    pub digit_dy: i32,
    pub digit_top: i32,
    pub digit_glyph: i32,
    pub digit_adv: i32,
    /// A gold patch inside the tile's crop (fails the white mask) and a white tier mark below it,
    /// from the cell's top-left (x0, y0, x1, y1).
    pub gold: (i32, i32, i32, i32),
    pub tier: (i32, i32, i32, i32),
}

/// Where a cell's quantity is drawn below the cell's top: a wrapped name's digits sit by the
/// whole name, as in the game, half a wrap step lower.
pub fn holdings_digit_dy(lines: usize) -> i32 {
    let g = HOLDINGS_GRID_AT;
    g.digit_dy + if lines > 1 { g.wrap_step / 2 } else { 0 }
}

/// The gold patch's colour (red, green, blue).
pub const HOLDINGS_GOLD: (u8, u8, u8) = (0xE0, 0xB0, 0x40);

/// The spirit window's left edge while the holdings step runs (the right-middle anchor with its
/// bubble open, 1024×768 runner, observed in CI): the grid ends left of it, or the scan blanks it.
pub const SPIRIT_LEFT_AT_HOLDINGS: i32 = 460;

pub const HOLDINGS_GRID_AT: GridAt = GridAt {
    cols: [24, 200],
    top: 300,
    row_step: 80,
    square: 36,
    digit_px: 16,
    digit_w: 0,
    name_px: 24,
    name_dx: 44,
    name_dy: 8,
    wrap_step: 18,
    box_dx: 1,
    box_dy: 5,
    box_h: 13,
    digit_dx: 13,
    digit_dy: 2,
    digit_top: 4,
    digit_glyph: 9,
    digit_adv: 6,
    gold: (35, 6, 38, 12),
    tier: (28, 26, 33, 34),
};

/// The file beside the decoy that switches it to the holdings grid, and its answer once painted.
pub const DECOY_SHOW_FILE: &str = "decoy-show.txt";
pub const DECOY_SHOWN_FILE: &str = "decoy-shown.txt";

/// HP8: the holdings rows read through the reward key's path, as a set (the bubble orders them
/// by total), each matched on the list; prices reported only (no request leaves a smoke run).
pub fn holdings_checks(r: Option<&crate::reward::Reward>) -> Vec<Check> {
    let Some(r) = r else {
        return vec![Check::gate("holdings rows read", false, "no list")];
    };
    let mut got: Vec<(Option<u32>, String)> =
        r.rows.iter().map(|x| (x.qty, x.name.clone())).collect();
    got.sort_by(|a, b| a.1.cmp(&b.1));
    let mut want: Vec<(Option<u32>, String)> = HOLDINGS_GRID
        .iter()
        .map(|(_, _, q, l)| (Some(*q), l.join(" ")))
        .collect();
    want.sort_by(|a, b| a.1.cmp(&b.1));
    let status = match &r.status {
        crate::reward::Status::Scanning => "scanning".to_string(),
        crate::reward::Status::Failed(m) => format!("failed: {}", m.key),
        crate::reward::Status::Read => "read".to_string(),
    };
    let rows = got
        .iter()
        .map(|(q, n)| format!("{}x {n}", q.map_or("1?".to_string(), |q| q.to_string())))
        .collect::<Vec<_>>()
        .join(", ");
    let unmatched = r.rows.iter().filter(|x| x.item.is_none()).count();
    let states = r
        .rows
        .iter()
        .map(|x| format!("{:?}", x.state))
        .collect::<Vec<_>>()
        .join(", ");
    // round 2 (review edit 13): every quantity from the quantity pass
    let sources = r
        .rows
        .iter()
        .map(|x| format!("{}: {:?} {:?}", x.name, x.source, x.reads))
        .collect::<Vec<_>>()
        .join(", ");
    let tiled = !r.rows.is_empty()
        && r.rows
            .iter()
            .all(|x| x.source == appraiser_core::reward::QtySource::Tile);
    vec![
        // the raw text goes into smoke.json: the decoy's own synthetic grid on a CI runner,
        // never a player's screen (the product never logs it)
        Check::gate("holdings quantities from the tiles", tiled, sources),
        Check::gate(
            "holdings panel",
            r.panel == crate::reward::Panel::Holdings,
            format!("{:?}; {status}", r.panel),
        ),
        Check::gate(
            "holdings rows read",
            got == want,
            format!("rows [{rows}]; raw {:?}", r.raw),
        ),
        Check::gate(
            "holdings names matched",
            !r.rows.is_empty() && unmatched == 0,
            format!("{unmatched} of {} not on the list", r.rows.len()),
        ),
        Check {
            name: "holdings tiles".into(),
            pass: true,
            gating: false,
            detail: r.smoke_tiles.join("; "),
        },
        Check {
            name: "holdings words".into(),
            pass: true,
            gating: false,
            detail: r
                .smoke_words
                .iter()
                .map(|w| {
                    format!(
                        "{}@{:.0},{:.0},{:.0}x{:.0}#{}",
                        w.text, w.left, w.top, w.width, w.height, w.line
                    )
                })
                .collect::<Vec<_>>()
                .join(" "),
        },
        Check {
            name: "holdings prices".into(),
            pass: true,
            gating: false,
            detail: states,
        },
    ]
}

/// The deadline of a step (the holdings step waits for the decoy's repaint and the scan).
pub fn deadline_ms(step: &str) -> u64 {
    if step == "startup" {
        FIRST_STEP_MS
    } else if step == "holdings" {
        STEP_MS + REWARD_SCAN_MS + 2_000
    } else {
        STEP_MS
    }
}

/// A rare that waits for Search (a league is set).
pub const ITEM_RARE: &str = "Item Class: Rings\nRarity: Rare\nSmoke Test Loop\nSapphire Ring\n--------\nItem Level: 79\n--------\n+24% to Cold Resistance (implicit)\n--------\n+52 to maximum Life\n+31% to Fire Resistance\n";
/// Another rare, to replace the first bubble.
pub const ITEM_RARE_B: &str = "Item Class: Rings\nRarity: Rare\nSmoke Test Band\nSapphire Ring\n--------\nItem Level: 80\n--------\n+22% to Cold Resistance (implicit)\n--------\n+40 to maximum Life\n+25% to Lightning Resistance\n+18% to Fire Resistance\n";
/// A Traditional Chinese item without the TW lists: an error bubble with no request.
pub const ITEM_ERROR: &str =
    "物品種類: 戒指\n稀有度: 稀有\n煙霧測試之環\n藍玉戒指\n--------\n物品等級: 79\n--------\n+52 最大生命\n";

/// One check of a step.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub name: String,
    pub pass: bool,
    /// A failed gating check fails the step; the others are warnings.
    pub gating: bool,
    pub detail: String,
}

impl Check {
    fn gate(name: impl Into<String>, pass: bool, detail: impl Into<String>) -> Check {
        Check {
            name: name.into(),
            pass,
            gating: true,
            detail: detail.into(),
        }
    }
    fn warn(name: impl Into<String>, pass: bool, detail: impl Into<String>) -> Check {
        Check {
            name: name.into(),
            pass,
            gating: false,
            detail: detail.into(),
        }
    }
    pub fn to_json(&self) -> Value {
        json!({"name": self.name, "pass": self.pass, "gating": self.gating, "detail": self.detail})
    }
}

/// What Windows reported about the spirit window (`appraiser-smoke::probe`), plus the page's
/// painted signal and tao's own visibility flag.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Observed {
    pub visible: bool,
    pub ex_style: u32,
    pub rect: Option<Rect>,
    /// Window coordinates.
    pub region_box: Option<Rect>,
    pub frame_bounds: Option<Rect>,
    pub foreground_is_spirit: bool,
    pub child_visible: bool,
    /// `None`: not asked for at this step.
    pub painted: Option<bool>,
    /// tao's `is_visible()`: recorded, never gating (binding edit 7).
    pub tao_visible: Option<bool>,
}

/// What the application's state says the window should be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Expected {
    pub visible: bool,
    pub rect: Rect,
    /// Window coordinates.
    pub region_box: Rect,
    /// The focus step: the spirit may be in front and activatable.
    pub focus: bool,
}

impl Expected {
    pub fn from_frame(f: &Frame, focus: bool) -> Expected {
        Expected {
            visible: f.visible,
            rect: f.rect,
            region_box: region_box(&f.region),
            focus,
        }
    }
}

/// The bounding box of the window's shape (the spirit's ellipse and the bubble).
pub fn region_box(r: &Region) -> Rect {
    match r.bubble {
        None => r.spirit,
        Some(b) => Rect {
            left: r.spirit.left.min(b.left),
            top: r.spirit.top.min(b.top),
            right: r.spirit.right.max(b.right),
            bottom: r.spirit.bottom.max(b.bottom),
        },
    }
}

/// Whether two rectangles agree within `tol` pixels on every edge.
pub fn near(a: Rect, b: Rect, tol: i32) -> bool {
    (a.left - b.left).abs() <= tol
        && (a.top - b.top).abs() <= tol
        && (a.right - b.right).abs() <= tol
        && (a.bottom - b.bottom).abs() <= tol
}

fn show(r: Option<Rect>) -> String {
    match r {
        Some(r) => format!("({},{})-({},{})", r.left, r.top, r.right, r.bottom),
        None => "none".into(),
    }
}

/// The window checks of one observation (binding edits 6 and 7).
pub fn checks(o: &Observed, e: &Expected) -> Vec<Check> {
    let mut v = vec![Check::gate(
        "visible",
        o.visible == e.visible,
        format!("IsWindowVisible {} expected {}", o.visible, e.visible),
    )];
    let has = |f: u32| o.ex_style & f != 0;
    let mut present = vec![
        ("WS_EX_TOPMOST", WS_EX_TOPMOST),
        ("WS_EX_TOOLWINDOW", WS_EX_TOOLWINDOW),
    ];
    if !e.focus {
        present.push(("WS_EX_NOACTIVATE", WS_EX_NOACTIVATE));
    }
    for (n, f) in present {
        v.push(Check::gate(
            format!("{n} present"),
            has(f),
            format!("ex style {:#010x}", o.ex_style),
        ));
    }
    for (n, f) in [
        ("WS_EX_APPWINDOW", WS_EX_APPWINDOW),
        ("WS_EX_LAYERED", WS_EX_LAYERED),
        ("WS_EX_TRANSPARENT", WS_EX_TRANSPARENT),
    ] {
        v.push(Check::gate(
            format!("{n} absent"),
            !has(f),
            format!("ex style {:#010x}", o.ex_style),
        ));
    }
    if e.visible {
        v.push(Check::gate(
            "rect",
            o.rect.is_some_and(|r| near(r, e.rect, 2)),
            format!("window {} expected {}", show(o.rect), show(Some(e.rect))),
        ));
        v.push(Check::gate(
            "region",
            o.region_box.is_some_and(|r| near(r, e.region_box, 2)),
            format!(
                "region box {} expected {}",
                show(o.region_box),
                show(Some(e.region_box))
            ),
        ));
        v.push(Check::gate(
            "frame bounds",
            match (o.frame_bounds, o.rect) {
                (Some(f), Some(r)) => near(f, r, 1),
                _ => false,
            },
            format!("DWM frame {} window {}", show(o.frame_bounds), show(o.rect)),
        ));
        v.push(Check::gate(
            "web view child visible",
            o.child_visible,
            format!("child visible {}", o.child_visible),
        ));
    }
    if !e.focus {
        v.push(Check::gate(
            "foreground",
            !o.foreground_is_spirit,
            "the spirit must not take the foreground",
        ));
    }
    if let Some(p) = o.painted {
        v.push(Check::gate(
            "painted",
            p,
            "the page reports a frame painted",
        ));
    }
    if let Some(t) = o.tao_visible {
        v.push(Check::warn(
            "tao visible flag",
            t == o.visible,
            format!("tao says {t}, Windows says {}", o.visible),
        ));
    }
    v
}

/// Whether every gating check passed.
pub fn passed(checks: &[Check]) -> bool {
    checks.iter().all(|c| c.pass || !c.gating)
}

/// The failed gating checks, for a step's reason.
pub fn reason(checks: &[Check]) -> String {
    checks
        .iter()
        .filter(|c| c.gating && !c.pass)
        .map(|c| format!("{}: {}", c.name, c.detail))
        .collect::<Vec<_>>()
        .join("; ")
}

/// A screen capture: `px` row by row, each `0x00RRGGBB`, `origin` its top-left on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub origin: Point,
    pub width: i32,
    pub height: i32,
    pub px: Vec<u32>,
}

impl Image {
    fn at(&self, x: i32, y: i32) -> Option<u32> {
        let (lx, ly) = (x - self.origin.x, y - self.origin.y);
        (lx >= 0 && ly >= 0 && lx < self.width && ly < self.height)
            .then(|| self.px[(ly * self.width + lx) as usize])
    }
}

/// Whether a pixel is the backdrop colour (a small tolerance per channel).
pub fn is_backdrop(p: u32, (r, g, b): (u8, u8, u8)) -> bool {
    let c = |shift: u32, want: u8| ((p >> shift) & 0xFF) as i32 - i32::from(want);
    c(16, r).abs() <= 12 && c(8, g).abs() <= 12 && c(0, b).abs() <= 12
}

fn in_ellipse(x: i32, y: i32, e: Rect, grow: f64) -> bool {
    let rx = f64::from(e.width()) / 2.0 + grow;
    let ry = f64::from(e.height()) / 2.0 + grow;
    if rx <= 0.0 || ry <= 0.0 {
        return false;
    }
    let cx = f64::from(e.left) + f64::from(e.width()) / 2.0;
    let cy = f64::from(e.top) + f64::from(e.height()) / 2.0;
    let dx = (f64::from(x) + 0.5 - cx) / rx;
    let dy = (f64::from(y) + 0.5 - cy) / ry;
    dx * dx + dy * dy <= 1.0
}

fn grow(r: Rect, by: i32) -> Rect {
    Rect {
        left: r.left - by,
        top: r.top - by,
        right: r.right + by,
        bottom: r.bottom + by,
    }
}

fn offset(r: Rect, dx: i32, dy: i32) -> Rect {
    Rect {
        left: r.left + dx,
        top: r.top + dy,
        right: r.right + dx,
        bottom: r.bottom + dy,
    }
}

/// The share of pixels matching `pick` that are the backdrop colour (`None`: no such pixel).
fn share(img: &Image, backdrop: (u8, u8, u8), pick: impl Fn(i32, i32) -> bool) -> Option<f64> {
    let (mut n, mut bd) = (0u64, 0u64);
    for y in img.origin.y..img.origin.y + img.height {
        for x in img.origin.x..img.origin.x + img.width {
            if pick(x, y) {
                n += 1;
                if img.at(x, y).is_some_and(|p| is_backdrop(p, backdrop)) {
                    bd += 1;
                }
            }
        }
    }
    (n > 0).then(|| bd as f64 / n as f64)
}

/// Pixels this far outside the window may hold a shadow; the backdrop is read beyond them.
pub const SHADOW_RING: i32 = 8;
/// How far around the window a capture reaches (the backdrop ring is `SHADOW_RING`..this).
pub const CAPTURE_MARGIN: i32 = 12;

/// The pixel checks (binding edit 6): they gate only when the ring 8 to 12 px around the window
/// shows the decoy's colour (the capture works); otherwise one warning "capture unavailable". A
/// shadow or border within 8 px of the window therefore fails "no shadow" instead of making the
/// capture look unavailable. `window` is on screen, `region` in window coordinates.
pub fn pixel_checks(
    img: &Image,
    window: Rect,
    region: &Region,
    visible: bool,
    backdrop: (u8, u8, u8),
) -> Vec<Check> {
    let near_ring = grow(window, SHADOW_RING);
    let margin = share(img, backdrop, |x, y| !near_ring.contains(Point { x, y }));
    let Some(m) = margin.filter(|m| *m >= 0.95) else {
        return vec![Check::warn(
            "capture",
            false,
            format!(
                "capture unavailable: {:.0}% of the margin is the backdrop",
                margin.unwrap_or(0.0) * 100.0
            ),
        )];
    };
    let mut v = vec![Check::warn(
        "capture",
        true,
        format!("{:.0}% of the margin is the backdrop", m * 100.0),
    )];
    // within 8 px outside the window: nothing (no system shadow or frame)
    let ring = share(img, backdrop, |x, y| {
        let p = Point { x, y };
        near_ring.contains(p) && !window.contains(p)
    });
    v.push(Check::gate(
        "no shadow",
        ring.is_none_or(|r| r >= 0.98),
        format!(
            "{:.0}% of the 8 px around the window is the backdrop",
            ring.unwrap_or(1.0) * 100.0
        ),
    ));
    let spirit = offset(region.spirit, window.left, window.top);
    let bubble = region.bubble.map(|b| offset(b, window.left, window.top));
    if visible {
        // the spirit's middle (its inner half) is drawn
        let drawn = share(img, backdrop, |x, y| {
            in_ellipse(x, y, spirit, -f64::from(spirit.width()) / 4.0)
        })
        .map(|s| 1.0 - s)
        .unwrap_or(0.0);
        v.push(Check::gate(
            "spirit drawn",
            drawn >= 0.05,
            format!(
                "{:.0}% of the spirit's middle differs from the backdrop",
                drawn * 100.0
            ),
        ));
        // inside the window and outside its shape: nothing drawn (no box, border or shadow)
        let clear = share(img, backdrop, |x, y| {
            let p = Point { x, y };
            window.contains(p)
                && !in_ellipse(x, y, spirit, 3.0)
                && !bubble.is_some_and(|b| grow(b, 3).contains(p))
        });
        v.push(Check::gate(
            "no box",
            clear.is_none_or(|c| c >= 0.98),
            format!(
                "{:.0}% of the window outside its shape is the backdrop",
                clear.unwrap_or(1.0) * 100.0
            ),
        ));
    } else {
        let clear = share(img, backdrop, |x, y| window.contains(Point { x, y }));
        v.push(Check::gate(
            "hidden not drawn",
            clear.is_none_or(|c| c >= 0.98),
            format!(
                "{:.0}% of the hidden window's area is the backdrop",
                clear.unwrap_or(1.0) * 100.0
            ),
        ));
    }
    v
}

/// At most one "placed again" log line per step (a resize the app did not make, placed again).
pub fn placed_again(lines: usize) -> Check {
    Check::gate(
        "placed again",
        lines <= 1,
        format!("{lines} 'placed again' log lines in the step"),
    )
}

/// Every command of the page's burst reached the application.
pub fn burst(received: u64, sent: u64) -> Check {
    Check::gate(
        "command burst",
        received >= sent,
        format!("{received} of {sent} get_view calls received"),
    )
}

/// The game (the decoy) is still the foreground window: the application took nothing from it.
pub fn game_keeps_front(is_decoy: bool, holder: &str) -> Check {
    Check::gate(
        "game keeps the foreground",
        is_decoy,
        format!("the foreground is {holder}"),
    )
}

/// At most this many samples are taken for `stable`.
pub const STABLE_MAX_SAMPLES: usize = 8;

/// The last three rectangles, sampled `STABLE_SAMPLE_MS` apart, agree (a window still settling
/// after a size report may move once; a resize loop never settles).
pub fn stable(samples: &[Option<Rect>]) -> Check {
    let ok = samples.len() >= 3
        && samples[samples.len() - 3..]
            .windows(2)
            .all(|w| w[0] == w[1]);
    Check::gate(
        "stable",
        ok,
        format!(
            "rects {}",
            samples
                .iter()
                .map(|r| show(*r))
                .collect::<Vec<_>>()
                .join(" ")
        ),
    )
}

/// Polls `f` every `poll_ms` until it reports done or `deadline_ms` passes; returns whether it
/// was done, its last value, and the time taken.
pub fn poll_until<T>(
    now: &dyn Fn() -> u64,
    sleep: &dyn Fn(u64),
    deadline_ms: u64,
    poll_ms: u64,
    mut f: impl FnMut() -> (bool, T),
) -> (bool, T, u64) {
    let start = now();
    loop {
        let (done, v) = f();
        let t = now().saturating_sub(start);
        if done || t >= deadline_ms {
            return (done, v, t);
        }
        sleep(poll_ms);
    }
}

/// The watchdog's view (binding edit 2): the step being run and the timer's heartbeat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Watch {
    pub step: String,
    pub step_started_ms: u64,
    pub step_deadline_ms: u64,
    pub last_beat: u64,
    pub last_beat_change_ms: u64,
}

impl Watch {
    pub fn start_step(&mut self, step: &str, now: u64) {
        self.step = step.to_string();
        self.step_started_ms = now;
        self.step_deadline_ms = deadline_ms(step);
    }
}

/// One look by the watchdog: `Some(reason)` when the run hangs.
pub fn watchdog_verdict(w: &mut Watch, now: u64, beat: u64) -> Option<String> {
    if beat != w.last_beat {
        w.last_beat = beat;
        w.last_beat_change_ms = now;
    }
    if now.saturating_sub(w.last_beat_change_ms) > HEARTBEAT_STALL_MS {
        return Some(format!(
            "hang at {}: the timer has not ticked for {} ms",
            w.step,
            now - w.last_beat_change_ms
        ));
    }
    if now > w.step_started_ms + w.step_deadline_ms + STEP_GRACE_MS {
        return Some(format!(
            "hang at {}: the step has not finished after {} ms",
            w.step,
            now - w.step_started_ms
        ));
    }
    None
}

/// One step's result.
#[derive(Clone, Debug, PartialEq)]
pub struct StepRecord {
    pub name: String,
    pub pass: bool,
    pub ms: u64,
    pub checks: Vec<Check>,
}

impl StepRecord {
    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "pass": self.pass,
            "ms": self.ms,
            "checks": self.checks.iter().map(Check::to_json).collect::<Vec<_>>(),
        })
    }
}

/// The run's report (`smoke.json`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub fault: Option<Fault>,
    /// "decoy" when the decoy window was classified as the game, "injected" otherwise.
    pub foreground: String,
    pub steps: Vec<StepRecord>,
    pub failed_step: Option<String>,
    pub reason: Option<String>,
    /// Whether any pixel check ran (the capture worked at least once).
    pub pixels_ran: bool,
    /// Facts about the run (how the decoy took the foreground).
    pub notes: Vec<String>,
}

impl Report {
    /// Records a step; the first failed step ends the run.
    pub fn record(&mut self, step: StepRecord) {
        if !step.pass && self.failed_step.is_none() {
            self.failed_step = Some(step.name.clone());
            self.reason = Some(reason(&step.checks));
        }
        if step.checks.iter().any(|c| c.name == "capture" && c.pass) {
            self.pixels_ran = true;
        }
        self.steps.push(step);
    }
    /// A hang or another failure outside the checks.
    pub fn fail(&mut self, step: &str, why: &str) {
        if self.failed_step.is_none() {
            self.failed_step = Some(step.to_string());
            self.reason = Some(why.to_string());
        }
    }
    pub fn exit_code(&self) -> i32 {
        i32::from(self.failed_step.is_some())
    }
    pub fn to_json(&self) -> Value {
        json!({
            "fault": self.fault.map(|f| f.name()),
            "foreground": self.foreground,
            "pixels": if self.pixels_ran { "ran" } else { "capture unavailable" },
            "failed_step": self.failed_step,
            "reason": self.reason,
            "pass": self.failed_step.is_none(),
            "notes": self.notes,
            "steps": self.steps.iter().map(StepRecord::to_json).collect::<Vec<_>>(),
        })
    }
}

/// Whether a fault run failed where it must (the CI check, also used by the tests).
pub fn fault_run_ok(fault: Fault, report: &Value) -> Result<(), String> {
    let (step, word) = fault.expected();
    let failed = report["failed_step"].as_str().unwrap_or("");
    let why = report["reason"].as_str().unwrap_or("");
    if failed != step {
        return Err(format!(
            "fault {} failed at '{failed}', not '{step}'",
            fault.name()
        ));
    }
    if !why.contains(word) {
        return Err(format!(
            "fault {}: reason '{why}' lacks '{word}'",
            fault.name()
        ));
    }
    Ok(())
}

/// What the smoke run forces the foreground classification to (binding edit 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Force {
    /// The real classification.
    Real,
    /// The game in front when nothing of ours is (the fallback when the decoy never got the
    /// foreground).
    Game,
    /// Another program in front (the hide step).
    Other,
}

/// Shared between the wrapper and the smoke run.
#[derive(Debug, Default)]
pub struct FrontControl {
    force: AtomicU8,
    real_game_seen: AtomicBool,
    injected: AtomicBool,
    /// The real foreground as last described ("image | title", or why there was none), for the
    /// report when the decoy is never classified as the game.
    last_real: std::sync::Mutex<String>,
}

impl FrontControl {
    pub fn set(&self, f: Force) {
        let v = match f {
            Force::Real => 0,
            Force::Game => 1,
            Force::Other => 2,
        };
        self.force.store(v, Ordering::Relaxed);
    }
    pub fn force(&self) -> Force {
        match self.force.load(Ordering::Relaxed) {
            1 => Force::Game,
            2 => Force::Other,
            _ => Force::Real,
        }
    }
    /// The real foreground was the game (the decoy) at least once.
    pub fn real_game_seen(&self) -> bool {
        self.real_game_seen.load(Ordering::Relaxed)
    }
    /// The game classification was injected at least once.
    pub fn injected(&self) -> bool {
        self.injected.load(Ordering::Relaxed)
    }
    /// The real foreground as last described.
    pub fn last_real(&self) -> String {
        self.last_real
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// The platform under the smoke run: the real one, whose `front()` is always called; only the
/// classification it returns is rewritten (binding edit 3), and only when forced. The handle and
/// whether an own window is in front stay real, except "another program" (the hide step).
pub struct SmokePlatform {
    pub inner: Box<dyn Platform>,
    pub control: Arc<FrontControl>,
}

impl Platform for SmokePlatform {
    fn foreground(&self) -> Option<ForegroundWindow> {
        self.front().window
    }
    fn own_window_in_front(&self) -> bool {
        self.front().own
    }
    fn front(&self) -> FrontInfo {
        let mut f = self.inner.front();
        let real = classify(f.window.as_ref()) == GameState::Poe2;
        *self
            .control
            .last_real
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = match &f.window {
            Some(w) => format!("{} | {}", w.process_image, w.title),
            None if f.own => "an own window".into(),
            None => "no window described".into(),
        };
        if real {
            self.control.real_game_seen.store(true, Ordering::Relaxed);
        }
        match self.control.force() {
            Force::Real => {}
            Force::Game => {
                if !real && !f.own {
                    self.control.injected.store(true, Ordering::Relaxed);
                    f.window = Some(ForegroundWindow {
                        title: POE2_TITLE.into(),
                        process_image: POE_PROCESSES[1].into(),
                    });
                }
            }
            Force::Other => {
                f.window = Some(ForegroundWindow {
                    title: "smoke other program".into(),
                    process_image: "smoke-other.exe".into(),
                });
                f.own = false;
            }
        }
        f
    }
    fn register_hotkey(&mut self, hotkey: &Hotkey) -> Result<(), String> {
        self.inner.register_hotkey(hotkey)
    }
    fn unregister_hotkey(&mut self) {
        self.inner.unregister_hotkey()
    }
    fn modifiers(&self) -> Modifiers {
        self.inner.modifiers()
    }
    fn send_keys(&mut self, plan: &[KeyEvent]) -> Result<(), String> {
        self.inner.send_keys(plan)
    }
    fn clipboard_sequence(&self) -> u32 {
        self.inner.clipboard_sequence()
    }
    fn remember_clipboard(&mut self) -> Option<String> {
        self.inner.remember_clipboard()
    }
    fn read_clipboard_text(&mut self) -> Option<String> {
        self.inner.read_clipboard_text()
    }
    fn write_clipboard_text(&mut self, text: &str) -> Result<(), String> {
        self.inner.write_clipboard_text(text)
    }
    fn cursor(&self) -> Point {
        self.inner.cursor()
    }
    fn work_area_at(&self, p: Point) -> Rect {
        self.inner.work_area_at(p)
    }
    fn open_url(&mut self, url: &str) -> Result<(), String> {
        self.inner.open_url(url)
    }
    fn register_hotkey_slot(&mut self, slot: HotkeySlot, hotkey: &Hotkey) -> Result<(), String> {
        self.inner.register_hotkey_slot(slot, hotkey)
    }
    fn unregister_hotkey_slot(&mut self, slot: HotkeySlot) {
        self.inner.unregister_hotkey_slot(slot)
    }
    fn foreground_handle(&self) -> Option<u64> {
        self.front().handle
    }
    fn focus_window(&mut self, handle: u64) -> Result<(), String> {
        self.inner.focus_window(handle)
    }
    fn window_exists(&self, handle: u64) -> bool {
        self.inner.window_exists(handle)
    }
    fn has_real_cursor(&self) -> bool {
        self.inner.has_real_cursor()
    }
    fn spirit_capable(&self) -> bool {
        self.inner.spirit_capable()
    }
    fn screen_reader(&self) -> Option<std::sync::Arc<dyn appraiser_shell::platform::ScreenReader>> {
        self.inner.screen_reader()
    }
    fn open_folder(&mut self, path: &std::path::Path) -> Result<(), String> {
        self.inner.open_folder(path)
    }
}
