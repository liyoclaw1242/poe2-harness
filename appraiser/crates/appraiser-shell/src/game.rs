//! Game detection (SH1): process image names and the window title, nothing else.

use crate::platform::ForegroundWindow;

/// Process image names of the game (Standalone and Steam, 32- and 64-bit names).
pub const POE_PROCESSES: [&str; 4] = [
    "PathOfExile.exe",
    "PathOfExile_x64.exe",
    "PathOfExileSteam.exe",
    "PathOfExile_x64Steam.exe",
];
pub const POE2_TITLE: &str = "Path of Exile 2";
pub const POE1_TITLE: &str = "Path of Exile";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameState {
    Poe2,
    /// Recognised only to say that PoE1 arrives in a later phase.
    Poe1,
    Other,
}

/// Whether a foreground check reads the window's title (SH1). Never for one of the app's own
/// windows: reading an own window's title sends it a message, which the main thread answers, and
/// the main thread can be waiting for the state lock the reader holds (a hang in the 0.3.0
/// draft). An own window is never the game, so its title is not needed.
pub fn reads_title(foreground_pid: u32, own_pid: u32) -> bool {
    foreground_pid != own_pid
}

pub fn classify(fg: Option<&ForegroundWindow>) -> GameState {
    let Some(w) = fg else { return GameState::Other };
    let image = w.process_image.to_ascii_lowercase();
    if !POE_PROCESSES
        .iter()
        .any(|p| p.to_ascii_lowercase() == image)
    {
        return GameState::Other;
    }
    match w.title.as_str() {
        POE2_TITLE => GameState::Poe2,
        POE1_TITLE => GameState::Poe1,
        _ => GameState::Other,
    }
}

/// The message for a PoE1 window.
pub const POE1_NOTE: &str =
    "Path of Exile 1 is supported in a later phase; this build prices PoE2 items only";
