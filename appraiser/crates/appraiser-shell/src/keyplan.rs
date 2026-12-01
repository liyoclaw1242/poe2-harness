//! The key plan of one copy (KP): a pure function.

use crate::platform::{Key, KeyEvent, Modifiers};
use serde::{Deserialize, Serialize};

/// Copy chord: Ctrl+C (plain) or Ctrl+Alt+C (advanced) (SH7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CopyMode {
    #[default]
    Plain,
    Advanced,
}

/// Most events a plan may contain (KP3).
pub const MAX_PLAN: usize = 8;

/// Events for one send call: release held modifiers the chord does not want, press wanted ones
/// not held, C down, C up, release what this plan pressed, press again what it released.
pub fn key_plan(held: Modifiers, mode: CopyMode) -> Vec<KeyEvent> {
    let want = Modifiers {
        ctrl: true,
        alt: mode == CopyMode::Advanced,
        shift: false,
    };
    let pairs = [
        (Key::Ctrl, held.ctrl, want.ctrl),
        (Key::Alt, held.alt, want.alt),
        (Key::Shift, held.shift, want.shift),
    ];
    let mut plan = Vec::new();
    for (k, h, w) in pairs {
        if h && !w {
            plan.push(KeyEvent::up(k));
        }
    }
    for (k, h, w) in pairs {
        if w && !h {
            plan.push(KeyEvent::down(k));
        }
    }
    plan.push(KeyEvent::down(Key::C));
    plan.push(KeyEvent::up(Key::C));
    for (k, h, w) in pairs.iter().rev() {
        if *w && !*h {
            plan.push(KeyEvent::up(*k));
        }
    }
    for (k, h, w) in pairs.iter().rev() {
        if *h && !*w {
            plan.push(KeyEvent::down(*k));
        }
    }
    plan
}
