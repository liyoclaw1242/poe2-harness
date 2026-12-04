//! Overlay placement and lifecycle (OV1, OV3).

use crate::platform::{Point, Rect};

/// Panel offset from the cursor.
pub const CURSOR_OFFSET: i32 = 12;
/// Ctrl and cursor check interval while the panel is open.
pub const OPEN_CHECK_MS: u64 = 50;

/// Top-left at the cursor plus 12 px, moved back inside the work area (OV1).
pub fn place(cursor: Point, width: i32, height: i32, work: Rect) -> Rect {
    let mut x = cursor.x + CURSOR_OFFSET;
    let mut y = cursor.y + CURSOR_OFFSET;
    if x + width > work.right {
        x = work.right - width;
    }
    if y + height > work.bottom {
        y = work.bottom - height;
    }
    x = x.max(work.left);
    y = y.max(work.top);
    Rect::new(x, y, width, height)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason {
    CtrlReleasedOutside,
    CloseButton,
    Replaced,
}

/// `overlay` (default) or `window` (LK5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelMode {
    #[default]
    Overlay,
    Window,
}

#[derive(Debug, Default)]
pub struct Overlay {
    rect: Option<Rect>,
    locked: bool,
    mode: PanelMode,
}

impl Overlay {
    /// Opens the panel; a panel already open is replaced.
    pub fn open(&mut self, rect: Rect) -> Option<CloseReason> {
        self.rect.replace(rect).map(|_| CloseReason::Replaced)
    }
    /// A new size or place for an open panel (the spirit's bubble, S-C); nothing when closed.
    pub fn resize(&mut self, rect: Rect) {
        if self.rect.is_some() {
            self.rect = Some(rect);
        }
    }
    /// The close button.
    pub fn close(&mut self) -> Option<CloseReason> {
        self.locked = false;
        self.rect.take().map(|_| CloseReason::CloseButton)
    }
    pub fn is_open(&self) -> bool {
        self.rect.is_some()
    }
    pub fn rect(&self) -> Option<Rect> {
        self.rect
    }
    /// One 50 ms check; returns the reason when the panel closes.
    pub fn tick(&mut self, ctrl_down: bool, cursor: Point) -> Option<CloseReason> {
        let r = self.rect?;
        if self.locked || self.mode == PanelMode::Window {
            return None;
        }
        if !ctrl_down && !r.contains(cursor) {
            self.rect = None;
            return Some(CloseReason::CtrlReleasedOutside);
        }
        None
    }

    /// Opens the panel locked (LK1); content replaced in an open panel keeps it locked.
    pub fn open_locked(&mut self, rect: Rect) -> Option<CloseReason> {
        self.locked = true;
        self.open(rect)
    }

    /// The pin control (LK2): a locked panel never becomes transient again.
    pub fn pin(&mut self) {
        if self.rect.is_some() {
            self.locked = true;
        }
    }

    pub fn is_locked(&self) -> bool {
        self.rect.is_some() && (self.locked || self.mode == PanelMode::Window)
    }

    pub fn set_mode(&mut self, mode: PanelMode) {
        self.mode = mode;
    }

    pub fn mode(&self) -> PanelMode {
        self.mode
    }

    /// Whether the 50 ms key-state and cursor checks run (OV3 vs LK3, LK5).
    pub fn needs_checks(&self) -> bool {
        self.rect.is_some() && !self.locked && self.mode == PanelMode::Overlay
    }

    /// One 50 ms check against the platform; reads the key state only when checks run (LK3).
    pub fn watch(&mut self, p: &dyn crate::platform::Platform) -> Option<CloseReason> {
        if !self.needs_checks() {
            return None;
        }
        let ctrl = p.modifiers().ctrl;
        self.tick(ctrl, p.cursor())
    }

    /// The locked hotkey found no item: a locked overlay panel closes (LK1).
    pub fn locked_hotkey_outcome(
        &mut self,
        o: &crate::capture::CaptureOutcome,
    ) -> Option<CloseReason> {
        if self.mode == PanelMode::Overlay
            && self.locked
            && matches!(o, crate::capture::CaptureOutcome::NoItem)
        {
            return self.close();
        }
        None
    }

    /// Drag by the header (LK4): the top-left moves to (x, y), clamped to a visible work area.
    pub fn drag_to(&mut self, x: f64, y: f64, p: &dyn crate::platform::Platform) -> Option<Rect> {
        let r = self.rect?;
        if !x.is_finite() || !y.is_finite() || x.abs() > 1e6 || y.abs() > 1e6 {
            return None;
        }
        let (x, y) = (x.round() as i32, y.round() as i32);
        let work = p.work_area_at(Point { x, y });
        let moved = clamp_into(Rect::new(x, y, r.width(), r.height()), work);
        self.rect = Some(moved);
        Some(moved)
    }

    /// A remembered position, re-clamped to the work area nearest to it (LK4).
    pub fn restore(
        pos: (i32, i32),
        width: i32,
        height: i32,
        p: &dyn crate::platform::Platform,
    ) -> Rect {
        let at = Point { x: pos.0, y: pos.1 };
        let work = p.work_area_at(at);
        clamp_into(Rect::new(pos.0, pos.1, width, height), work)
    }
}

/// Moves a rectangle inside a work area (its top-left wins when it does not fit).
pub fn clamp_into(r: Rect, work: Rect) -> Rect {
    let (w, h) = (r.width(), r.height());
    let x = r.left.min(work.right - w).max(work.left);
    let y = r.top.min(work.bottom - h).max(work.top);
    Rect::new(x, y, w, h)
}
