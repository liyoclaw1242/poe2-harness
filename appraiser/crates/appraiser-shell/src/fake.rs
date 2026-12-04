//! A fake platform and clock for tests: records every call, touches nothing real.

use crate::platform::*;
use std::cell::Cell;
use std::sync::{Arc, Mutex};

/// A clock that only moves when told to; sleeping advances it.
#[derive(Clone, Debug, Default)]
pub struct FakeClock(pub Arc<Mutex<u64>>);

impl FakeClock {
    pub fn new(start: u64) -> FakeClock {
        FakeClock(Arc::new(Mutex::new(start)))
    }
    pub fn advance(&self, ms: u64) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) += ms;
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn sleep_ms(&self, ms: u64) {
        self.advance(ms);
    }
}

#[derive(Debug, Default)]
pub struct FakePlatform {
    pub foreground: Option<ForegroundWindow>,
    pub own_in_front: bool,
    pub registered: Option<Hotkey>,
    pub register_calls: usize,
    pub unregister_calls: usize,
    pub held: Modifiers,
    /// Every key plan sent, one entry per `send_keys` call.
    pub sent: Vec<Vec<KeyEvent>>,
    /// Clipboard sequence number.
    pub sequence: Cell<u32>,
    pub sequence_checks: Cell<u32>,
    /// After a key send, the sequence number changes on this sequence check (`None`: never).
    pub copy_after_checks: Option<u32>,
    pending_copy: Cell<Option<u32>>,
    /// What the clipboard holds now.
    pub clipboard: Option<String>,
    /// What the game puts on the clipboard after the copy chord.
    pub game_copy: Option<String>,
    pub text_reads: usize,
    pub remembers: usize,
    pub text_writes: Vec<String>,
    pub cursor: Point,
    pub monitors: Vec<Rect>,
    pub opened: Vec<String>,
    /// Every slot registration, in order: `register Locked Ctrl+Alt+D`, `unregister Focus`.
    pub slot_log: Vec<String>,
    /// Key-state reads (LK3).
    pub modifier_reads: Cell<usize>,
    pub foreground_handle: Option<u64>,
    /// Window handles that exist.
    pub windows: Vec<u64>,
    /// Every `focus_window` call.
    pub focused: Vec<u64>,
    pub folders: Vec<std::path::PathBuf>,
    /// When set, `send_keys` fails with this reason (B6).
    pub send_error: Option<String>,
    /// Every URL opened, shared with the test that keeps a clone (N3).
    pub opened_log: std::sync::Arc<Mutex<Vec<String>>>,
    /// The spirit spec: answers `spirit_capable` (false by default, as on macOS).
    pub spirit: bool,
    /// When set, the foreground window comes from here, shared with the test that keeps a clone
    /// and changes it while the app runs (the spirit's foreground checks).
    pub foreground_shared: Option<std::sync::Arc<Mutex<Option<ForegroundWindow>>>>,
    /// When set, whether an own window is in front comes from here (shared like
    /// `foreground_shared`).
    pub own_shared: Option<std::sync::Arc<Mutex<bool>>>,
    /// `foreground` calls, to check it is read once per foreground check (shared with the test
    /// that keeps a clone).
    pub foreground_reads: Arc<std::sync::atomic::AtomicUsize>,
    /// Answers `has_real_cursor` with false (the development platform's case).
    pub no_real_cursor: bool,
    /// When set, the cursor comes from here (shared with the test, which moves it).
    pub cursor_shared: Option<std::sync::Arc<Mutex<Point>>>,
}

impl FakePlatform {
    /// PoE2 in front, a one-monitor desktop, the game copies `item`.
    pub fn with_game(item: &str) -> FakePlatform {
        FakePlatform {
            foreground: Some(ForegroundWindow {
                title: "Path of Exile 2".into(),
                process_image: "PathOfExileSteam.exe".into(),
            }),
            game_copy: Some(item.into()),
            copy_after_checks: Some(3),
            clipboard: Some("user text".into()),
            monitors: vec![Rect::new(0, 0, 1920, 1080)],
            cursor: Point { x: 400, y: 300 },
            ..FakePlatform::default()
        }
    }

    pub fn key_sends(&self) -> usize {
        self.sent.len()
    }
}

impl Platform for FakePlatform {
    fn foreground(&self) -> Option<ForegroundWindow> {
        self.foreground_reads
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        match &self.foreground_shared {
            Some(f) => f.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            None => self.foreground.clone(),
        }
    }
    fn own_window_in_front(&self) -> bool {
        match &self.own_shared {
            Some(o) => *o.lock().unwrap_or_else(|e| e.into_inner()),
            None => self.own_in_front,
        }
    }
    fn has_real_cursor(&self) -> bool {
        !self.no_real_cursor
    }
    fn register_hotkey(&mut self, hotkey: &Hotkey) -> Result<(), String> {
        self.register_calls += 1;
        self.registered = Some(hotkey.clone());
        Ok(())
    }
    fn unregister_hotkey(&mut self) {
        self.unregister_calls += 1;
        self.registered = None;
    }
    fn modifiers(&self) -> Modifiers {
        self.modifier_reads.set(self.modifier_reads.get() + 1);
        self.held
    }
    fn send_keys(&mut self, plan: &[KeyEvent]) -> Result<(), String> {
        self.sent.push(plan.to_vec());
        if let Some(e) = &self.send_error {
            return Err(e.clone());
        }
        if let Some(n) = self.copy_after_checks {
            self.pending_copy.set(Some(self.sequence_checks.get() + n));
        }
        Ok(())
    }
    fn clipboard_sequence(&self) -> u32 {
        let checks = self.sequence_checks.get() + 1;
        self.sequence_checks.set(checks);
        if let Some(at) = self.pending_copy.get() {
            if checks >= at {
                self.pending_copy.set(None);
                self.sequence.set(self.sequence.get() + 1);
            }
        }
        self.sequence.get()
    }
    fn remember_clipboard(&mut self) -> Option<String> {
        self.remembers += 1;
        self.clipboard.clone()
    }
    fn read_clipboard_text(&mut self) -> Option<String> {
        self.text_reads += 1;
        if self.sequence.get() > 0 && self.game_copy.is_some() {
            if let Some(g) = self.game_copy.take() {
                self.clipboard = Some(g);
            }
        }
        self.clipboard.clone()
    }
    fn write_clipboard_text(&mut self, text: &str) -> Result<(), String> {
        self.text_writes.push(text.to_string());
        self.clipboard = Some(text.to_string());
        Ok(())
    }
    fn cursor(&self) -> Point {
        match &self.cursor_shared {
            Some(c) => *c.lock().unwrap_or_else(|e| e.into_inner()),
            None => self.cursor,
        }
    }
    fn work_area_at(&self, p: Point) -> Rect {
        self.monitors
            .iter()
            .copied()
            .find(|m| m.contains(p))
            .or_else(|| self.monitors.first().copied())
            .unwrap_or_default()
    }
    fn open_url(&mut self, url: &str) -> Result<(), String> {
        self.opened.push(url.to_string());
        self.opened_log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(url.to_string());
        Ok(())
    }
    fn register_hotkey_slot(&mut self, slot: HotkeySlot, hotkey: &Hotkey) -> Result<(), String> {
        self.slot_log.push(format!("register {slot:?} {hotkey}"));
        if slot == HotkeySlot::Price {
            return self.register_hotkey(hotkey);
        }
        Ok(())
    }
    fn unregister_hotkey_slot(&mut self, slot: HotkeySlot) {
        self.slot_log.push(format!("unregister {slot:?}"));
        if slot == HotkeySlot::Price {
            self.unregister_hotkey();
        }
    }
    fn foreground_handle(&self) -> Option<u64> {
        self.foreground_handle
    }
    fn focus_window(&mut self, handle: u64) -> Result<(), String> {
        self.focused.push(handle);
        Ok(())
    }
    fn window_exists(&self, handle: u64) -> bool {
        self.windows.contains(&handle)
    }
    fn open_folder(&mut self, path: &std::path::Path) -> Result<(), String> {
        self.folders.push(path.to_path_buf());
        Ok(())
    }
    fn spirit_capable(&self) -> bool {
        self.spirit
    }
}
