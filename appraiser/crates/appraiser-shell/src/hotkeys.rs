//! The price-check hotkey exists only while the game is in front (SH2).

use crate::game::{classify, GameState};
use crate::platform::{Hotkey, Platform};

/// How often the foreground window is checked.
pub const FOREGROUND_CHECK_MS: u64 = 250;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyChange {
    Registered,
    Unregistered,
    Unchanged,
}

pub struct HotkeyGuard {
    pub hotkey: Hotkey,
    registered: bool,
}

impl HotkeyGuard {
    pub fn new(hotkey: Hotkey) -> HotkeyGuard {
        HotkeyGuard {
            hotkey,
            registered: false,
        }
    }

    pub fn is_registered(&self) -> bool {
        self.registered
    }

    /// One foreground check: register while PoE2 is in front, unregister when another program
    /// is; the app's own windows leave the state as it is.
    pub fn tick(&mut self, p: &mut dyn Platform) -> HotkeyChange {
        let game = classify(p.foreground().as_ref()) == GameState::Poe2;
        if game && !self.registered {
            if p.register_hotkey(&self.hotkey).is_ok() {
                self.registered = true;
                return HotkeyChange::Registered;
            }
        } else if !game && self.registered && !p.own_window_in_front() {
            p.unregister_hotkey();
            self.registered = false;
            return HotkeyChange::Unregistered;
        }
        HotkeyChange::Unchanged
    }
}
