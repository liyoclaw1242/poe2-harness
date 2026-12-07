//! The platform traits (SH). Windows implements them in `appraiser-win`; tests use `fake`.

use serde::{Deserialize, Serialize};

/// The foreground window: its title and its process image file name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForegroundWindow {
    pub title: String,
    pub process_image: String,
}

/// One look at the foreground (the spirit spec's code review: read once per 250 ms check and
/// shared by the hotkeys, the focus toggle and the spirit).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrontInfo {
    /// The window in front, described (`None`: no window, or one the system would not describe).
    pub window: Option<ForegroundWindow>,
    /// Whether it is one of this application's own windows.
    pub own: bool,
    /// Its handle, to give focus back to it later (FT2).
    pub handle: Option<u64>,
}

/// Modifier keys physically held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

/// The only keys a key plan may contain (KP3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Ctrl,
    Alt,
    Shift,
    C,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: Key,
    pub down: bool,
}

impl KeyEvent {
    pub fn down(key: Key) -> KeyEvent {
        KeyEvent { key, down: true }
    }
    pub fn up(key: Key) -> KeyEvent {
        KeyEvent { key, down: false }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// A rectangle in screen pixels; `right` and `bottom` are exclusive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn new(left: i32, top: i32, width: i32, height: i32) -> Rect {
        Rect {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.left && p.x < self.right && p.y >= self.top && p.y < self.bottom
    }
}

/// A global hotkey: at least one modifier and one other key (ST4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The non-modifier key, e.g. `D`, `F5`.
    pub key: String,
}

impl std::fmt::Display for Hotkey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        parts.push(&self.key);
        write!(f, "{}", parts.join("+"))
    }
}

/// The hotkeys (price check, locked panel, focus toggle, and the Remnant reward scan).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HotkeySlot {
    Price,
    Locked,
    Focus,
    /// One screenshot of the game, read for a reward list (the Remnant pricing spec).
    Reward,
}

/// Why the text of a screenshot could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// The system has no text recognition for this language (BCP-47 tag).
    LanguageMissing(String),
    Failed(String),
}

/// The screen reader of the Remnant pricing spec: one capture of the game window's client
/// area per press of the reward key, and the system's text recognition. Called only from the
/// app's reward scan (RP5), on a thread of its own, never on the window or hotkey thread.
pub trait ScreenReader: Send + Sync {
    /// One screen capture of the client area of `game` (the window handle checked in front
    /// when the key was pressed), in memory, and its top-left corner on the screen; refused when
    /// `game` is no longer the foreground window.
    fn capture_game(&self, game: u64) -> Result<(appraiser_core::reward::Image, Point), String>;
    /// The lines the system's text recognition reads in `image`, for the language tag, and
    /// their words with their boxes (the holdings spec, review edit 3).
    fn read_text(
        &self,
        image: &appraiser_core::reward::Image,
        lang: &str,
    ) -> Result<appraiser_core::reward::OcrRead, ReadError>;
    /// The quantity pass of holdings round 2: one more recognition, of the mosaic of digit tiles
    /// built from the same capture in memory (never a second capture).
    fn read_digits(
        &self,
        image: &appraiser_core::reward::Image,
        lang: &str,
    ) -> Result<appraiser_core::reward::OcrRead, ReadError> {
        self.read_text(image, lang)
    }
    /// The largest side the recognition takes, in pixels.
    fn max_dimension(&self) -> u32 {
        2600
    }
}

/// Operating-system services the shell uses. Nothing else of the system is touched.
pub trait Platform: Send {
    fn foreground(&self) -> Option<ForegroundWindow>;
    /// Whether one of this application's own windows is in front.
    fn own_window_in_front(&self) -> bool;
    fn register_hotkey(&mut self, hotkey: &Hotkey) -> Result<(), String>;
    fn unregister_hotkey(&mut self);
    fn modifiers(&self) -> Modifiers;
    /// Sends one plan of key events in a single call.
    fn send_keys(&mut self, plan: &[KeyEvent]) -> Result<(), String>;
    fn clipboard_sequence(&self) -> u32;
    /// The clipboard text before a capture, to put back afterwards (SH3 "remember").
    fn remember_clipboard(&mut self) -> Option<String>;
    /// Reads the copied item text (SH3 "read once").
    fn read_clipboard_text(&mut self) -> Option<String>;
    fn write_clipboard_text(&mut self, text: &str) -> Result<(), String>;
    fn cursor(&self) -> Point;
    /// Work area of the monitor that contains the point.
    fn work_area_at(&self, p: Point) -> Rect;
    /// Opens a URL that passed `opener::url_openable`.
    fn open_url(&mut self, url: &str) -> Result<(), String>;
    /// Registers one of the three hotkeys; the price-check slot is the phase-3 hotkey.
    fn register_hotkey_slot(&mut self, slot: HotkeySlot, hotkey: &Hotkey) -> Result<(), String> {
        match slot {
            HotkeySlot::Price => self.register_hotkey(hotkey),
            _ => Err("this platform has one hotkey".into()),
        }
    }
    fn unregister_hotkey_slot(&mut self, slot: HotkeySlot) {
        if slot == HotkeySlot::Price {
            self.unregister_hotkey()
        }
    }
    /// The handle of the foreground window, to give focus back to it later (FT2).
    fn foreground_handle(&self) -> Option<u64> {
        None
    }
    /// Brings a window to the front (W4-1).
    fn focus_window(&mut self, _handle: u64) -> Result<(), String> {
        Err("not available on this platform".into())
    }
    /// Whether a window handle still names a window (W4-1).
    fn window_exists(&self, _handle: u64) -> bool {
        false
    }
    /// The foreground, read once (`FrontInfo`). Platforms that can answer in one system call
    /// override it; the default asks the three questions separately.
    fn front(&self) -> FrontInfo {
        FrontInfo {
            window: self.foreground(),
            own: self.own_window_in_front(),
            handle: self.foreground_handle(),
        }
    }
    /// Whether the cursor position and key state are real (false on the development platform,
    /// whose cursor is always at the origin and Ctrl always up: a pasted item's panel would be
    /// closed by the cursor check before it is seen).
    fn has_real_cursor(&self) -> bool {
        true
    }
    /// Whether this platform presents results through the spirit window (Windows only; the
    /// spirit spec S-A, S-F).
    fn spirit_capable(&self) -> bool {
        false
    }
    /// The screen reader for the reward scan (Windows only; `None` elsewhere).
    fn screen_reader(&self) -> Option<std::sync::Arc<dyn ScreenReader>> {
        None
    }
    /// Opens a folder that passed `opener::folder_openable` (W4-2).
    fn open_folder(&mut self, _path: &std::path::Path) -> Result<(), String> {
        Err("not available on this platform".into())
    }
}

/// Time source of the shell.
pub trait Clock: Send + Sync {
    fn now_ms(&self) -> u64;
    fn sleep_ms(&self, ms: u64);
}

/// The real clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }
    fn sleep_ms(&self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}
