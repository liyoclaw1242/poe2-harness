//! The development platform for macOS and other non-Windows systems (CR3): no global hotkey,
//! no key sending, no clipboard capture; the manual paste window is the entry point.

use appraiser_shell::platform::*;

#[derive(Debug, Default)]
pub struct DevPlatform;

impl Platform for DevPlatform {
    fn foreground(&self) -> Option<ForegroundWindow> {
        None
    }
    fn own_window_in_front(&self) -> bool {
        false
    }
    fn has_real_cursor(&self) -> bool {
        false
    }
    fn register_hotkey(&mut self, _hotkey: &Hotkey) -> Result<(), String> {
        Err("global hotkeys are not available on this platform; use the paste window".into())
    }
    fn unregister_hotkey(&mut self) {}
    fn modifiers(&self) -> Modifiers {
        Modifiers::default()
    }
    fn send_keys(&mut self, _plan: &[KeyEvent]) -> Result<(), String> {
        Err("key sending is not available on this platform".into())
    }
    fn clipboard_sequence(&self) -> u32 {
        0
    }
    fn remember_clipboard(&mut self) -> Option<String> {
        None
    }
    fn read_clipboard_text(&mut self) -> Option<String> {
        None
    }
    fn write_clipboard_text(&mut self, _text: &str) -> Result<(), String> {
        Err("clipboard writing is not available on this platform".into())
    }
    fn cursor(&self) -> Point {
        Point::default()
    }
    fn work_area_at(&self, _p: Point) -> Rect {
        Rect::new(0, 0, 1920, 1080)
    }
    fn open_url(&mut self, url: &str) -> Result<(), String> {
        if !appraiser_shell::opener::url_openable(url) {
            return Err(format!("refused to open {url}"));
        }
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(program)
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn open_folder(&mut self, path: &std::path::Path) -> Result<(), String> {
        if !path.is_absolute() || !path.is_dir() {
            return Err("not a folder".into());
        }
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(program)
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}
