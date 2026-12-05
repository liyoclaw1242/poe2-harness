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

pub use crate::platform::HotkeySlot;

/// The three hotkeys under one rule (SH2, FT1): registered while the game is in front, kept
/// while one of the app's own windows is, released for any other program.
pub struct HotkeySet {
    slots: Vec<(HotkeySlot, Option<Hotkey>, bool)>,
    active: bool,
}

impl HotkeySet {
    pub fn new(
        price: Hotkey,
        locked: impl Into<Option<Hotkey>>,
        focus: Option<Hotkey>,
    ) -> HotkeySet {
        HotkeySet {
            slots: vec![
                (HotkeySlot::Price, Some(price), false),
                (HotkeySlot::Locked, locked.into(), false),
                (HotkeySlot::Focus, focus, false),
            ],
            active: false,
        }
    }

    /// The reward-scan key (the Remnant pricing spec), registered under the same rule.
    pub fn with_reward(mut self, reward: Option<Hotkey>) -> HotkeySet {
        self.slots.push((HotkeySlot::Reward, reward, false));
        self
    }

    pub fn is_registered(&self, slot: HotkeySlot) -> bool {
        self.slots.iter().any(|(s, _, r)| *s == slot && *r)
    }

    pub fn hotkey(&self, slot: HotkeySlot) -> Option<&Hotkey> {
        self.slots
            .iter()
            .find(|(s, _, _)| *s == slot)
            .and_then(|(_, h, _)| h.as_ref())
    }

    fn register_all(&mut self, p: &mut dyn Platform) {
        for (slot, hk, reg) in self.slots.iter_mut() {
            if let (Some(h), false) = (hk.as_ref(), *reg) {
                *reg = p.register_hotkey_slot(*slot, h).is_ok();
            }
        }
    }

    fn unregister_all(&mut self, p: &mut dyn Platform) {
        for (slot, _, reg) in self.slots.iter_mut() {
            if *reg {
                p.unregister_hotkey_slot(*slot);
                *reg = false;
            }
        }
    }

    /// One foreground check (every 250 ms).
    pub fn tick(&mut self, p: &mut dyn Platform) {
        let game = classify(p.foreground().as_ref()) == GameState::Poe2;
        let own = !game && p.own_window_in_front();
        self.tick_with(p, game, own);
    }

    /// The same check with the foreground already read (`Platform::front`, once per check).
    pub fn tick_with(&mut self, p: &mut dyn Platform, game: bool, own: bool) {
        if game {
            self.active = true;
            self.register_all(p);
        } else if self.active && !own {
            self.active = false;
            self.unregister_all(p);
        }
    }

    /// A rebind (RB4): the old chord is unregistered, then the new one registered, only while
    /// the hotkeys are active; otherwise the new chord is only stored.
    pub fn rebind(&mut self, slot: HotkeySlot, hotkey: Option<Hotkey>, p: &mut dyn Platform) {
        let active = self.active;
        if let Some(entry) = self.slots.iter_mut().find(|(s, _, _)| *s == slot) {
            if entry.1 == hotkey {
                return;
            }
            if entry.2 {
                p.unregister_hotkey_slot(slot);
                entry.2 = false;
            }
            entry.1 = hotkey;
            if active {
                if let Some(h) = entry.1.as_ref() {
                    entry.2 = p.register_hotkey_slot(slot, h).is_ok();
                }
            }
        }
    }
}
