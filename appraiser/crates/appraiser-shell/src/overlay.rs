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

#[derive(Debug, Default)]
pub struct Overlay {
    rect: Option<Rect>,
}

impl Overlay {
    /// Opens the panel; a panel already open is replaced.
    pub fn open(&mut self, rect: Rect) -> Option<CloseReason> {
        self.rect.replace(rect).map(|_| CloseReason::Replaced)
    }
    /// The close button.
    pub fn close(&mut self) -> Option<CloseReason> {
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
        if !ctrl_down && !r.contains(cursor) {
            self.rect = None;
            return Some(CloseReason::CtrlReleasedOutside);
        }
        None
    }
}
