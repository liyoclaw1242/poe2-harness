//! One capture per key press (SH3–SH5).

use crate::game::{classify, GameState};
use crate::keyplan::{key_plan, CopyMode};
use crate::platform::{Clock, Platform};
use std::sync::atomic::{AtomicBool, Ordering};

/// Sequence-number check interval and timeout.
pub const SEQUENCE_POLL_MS: u64 = 10;
pub const SEQUENCE_TIMEOUT_MS: u64 = 300;

#[derive(Debug, PartialEq, Eq)]
pub enum CaptureOutcome {
    /// Item text, parsed later.
    Item(String),
    /// The game was not in front: nothing was done.
    NotInGame,
    /// A capture was already running: the press was dropped.
    Busy,
    /// The platform refused the key send (B6-1); nothing was read.
    InputBlocked(String),
    /// The clipboard did not change in time: no item under the cursor (SH4).
    NoItem,
    /// The clipboard changed but holds no item text; it was discarded (SH5).
    NotAnItem,
}

/// Shown when the clipboard did not change.
pub const NO_ITEM_TEXT: &str = "No item was under the cursor.";

#[derive(Default)]
pub struct Capture {
    busy: AtomicBool,
}

/// Held while a capture runs; dropping it ends the capture.
pub struct CaptureGuard<'a>(&'a AtomicBool);

impl Drop for CaptureGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl Capture {
    pub fn new() -> Capture {
        Capture::default()
    }

    /// Marks a capture as running; `None` when one already is.
    pub fn begin(&self) -> Option<CaptureGuard<'_>> {
        self.busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| CaptureGuard(&self.busy))
    }

    /// Tests only: marks a capture as running (or not).
    #[cfg(any(test, feature = "test-support"))]
    pub fn force_busy(&self, busy: bool) {
        self.busy.store(busy, Ordering::SeqCst);
    }

    /// One press of the price-check hotkey: confirm the game, remember the clipboard, send the
    /// copy chord once, wait for the sequence number to change (10 ms steps, 300 ms at most),
    /// read the text once, put the remembered text back.
    pub fn press(&self, p: &mut dyn Platform, clock: &dyn Clock, mode: CopyMode) -> CaptureOutcome {
        if classify(p.foreground().as_ref()) != GameState::Poe2 {
            return CaptureOutcome::NotInGame;
        }
        let Some(_guard) = self.begin() else {
            return CaptureOutcome::Busy;
        };
        let before = p.remember_clipboard();
        let sequence = p.clipboard_sequence();
        let plan = key_plan(p.modifiers(), mode);
        // B6-1: a refused key send is not "no item"; nothing is read, the clipboard stays
        if let Err(reason) = p.send_keys(&plan) {
            return CaptureOutcome::InputBlocked(reason);
        }
        let start = clock.now_ms();
        let mut changed = false;
        while clock.now_ms().saturating_sub(start) < SEQUENCE_TIMEOUT_MS {
            clock.sleep_ms(SEQUENCE_POLL_MS);
            if p.clipboard_sequence() != sequence {
                changed = true;
                break;
            }
        }
        if !changed {
            return CaptureOutcome::NoItem;
        }
        let text = p.read_clipboard_text();
        if let Some(prev) = before.as_deref() {
            let _ = p.write_clipboard_text(prev);
        }
        match text {
            Some(t) if appraiser_core::lang::detect(&t).is_some() => CaptureOutcome::Item(t),
            _ => CaptureOutcome::NotAnItem,
        }
    }
}
