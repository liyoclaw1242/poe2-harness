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

/// A scripted screen reader (the Remnant pricing spec): counts captures and reads, keeps the
/// last image it was asked to read.
#[derive(Debug)]
pub struct FakeReader {
    pub image: Mutex<Result<appraiser_core::reward::Image, String>>,
    pub origin: Point,
    pub lines: Mutex<Result<Vec<appraiser_core::reward::OcrLine>, ReadError>>,
    /// The words of the lines (the holdings spec); empty for a reader given lines only.
    pub words: Mutex<Vec<appraiser_core::reward::OcrWord>>,
    /// Holdings round 2: what the quantity pass reads, one text per non-empty tile of the mosaic
    /// in reading order (found by the mosaic's white gaps), or this error.
    pub digit_texts: Mutex<Vec<String>>,
    pub digit_error: Mutex<Option<ReadError>>,
    /// Quantity-pass reads (also counted in `reads`).
    pub digit_reads: std::sync::atomic::AtomicUsize,
    pub captures: std::sync::atomic::AtomicUsize,
    pub reads: std::sync::atomic::AtomicUsize,
    pub last_read: Mutex<Option<(appraiser_core::reward::Image, String)>>,
    /// Real milliseconds the read takes (a scan still running when the key is pressed again).
    pub delay_ms: u64,
    /// The foreground window when the capture runs (`None`: whatever was asked for).
    pub front_now: Mutex<Option<u64>>,
    /// The game handles captures were asked for.
    pub asked: Mutex<Vec<u64>>,
}

impl FakeReader {
    /// A reader whose capture is a `w`×`h` grey image and whose recognition answers `lines`.
    pub fn new(w: u32, h: u32, lines: Vec<appraiser_core::reward::OcrLine>) -> FakeReader {
        let mut bgra = Vec::with_capacity((w * h * 4) as usize);
        for i in 0..(w * h) {
            let v = (i % 251) as u8;
            bgra.extend_from_slice(&[v, v, v, 255]);
        }
        FakeReader {
            image: Mutex::new(Ok(appraiser_core::reward::Image {
                width: w,
                height: h,
                bgra,
            })),
            origin: Point { x: 0, y: 0 },
            lines: Mutex::new(Ok(lines)),
            words: Mutex::new(Vec::new()),
            digit_texts: Mutex::new(Vec::new()),
            digit_error: Mutex::new(None),
            digit_reads: Default::default(),
            captures: Default::default(),
            reads: Default::default(),
            last_read: Mutex::new(None),
            delay_ms: 0,
            front_now: Mutex::new(None),
            asked: Mutex::new(Vec::new()),
        }
    }
    /// A reader whose recognition answers `words` and the lines they make.
    pub fn with_words(w: u32, h: u32, words: Vec<appraiser_core::reward::OcrWord>) -> FakeReader {
        let r = FakeReader::new(w, h, Vec::new());
        r.set_words(words);
        r
    }
    /// The next reads answer `words` and the lines they make.
    pub fn set_words(&self, words: Vec<appraiser_core::reward::OcrWord>) {
        *self.lines.lock().unwrap_or_else(|e| e.into_inner()) = Ok(FakeReader::lines_of(&words));
        *self.words.lock().unwrap_or_else(|e| e.into_inner()) = words;
    }
    /// The lines of `words` (by their line index, every index up to the largest), text joined
    /// with spaces, boxes the union of the words'.
    pub fn lines_of(
        words: &[appraiser_core::reward::OcrWord],
    ) -> Vec<appraiser_core::reward::OcrLine> {
        let n = words.iter().map(|w| w.line + 1).max().unwrap_or(0);
        (0..n)
            .map(|i| {
                let mut ws: Vec<&appraiser_core::reward::OcrWord> =
                    words.iter().filter(|w| w.line == i).collect();
                ws.sort_by(|a, b| a.left.total_cmp(&b.left));
                let left = ws.iter().map(|w| w.left).fold(f64::MAX, f64::min);
                let top = ws.iter().map(|w| w.top).fold(f64::MAX, f64::min);
                let right = ws.iter().map(|w| w.left + w.width).fold(f64::MIN, f64::max);
                let bottom = ws.iter().map(|w| w.top + w.height).fold(f64::MIN, f64::max);
                appraiser_core::reward::OcrLine {
                    text: ws
                        .iter()
                        .map(|w| w.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" "),
                    left: if ws.is_empty() { 0.0 } else { left },
                    top: if ws.is_empty() { 0.0 } else { top },
                    width: if ws.is_empty() { 0.0 } else { right - left },
                    height: if ws.is_empty() { 0.0 } else { bottom - top },
                }
            })
            .collect()
    }
    pub fn captures(&self) -> usize {
        self.captures.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl ScreenReader for FakeReader {
    fn capture_game(&self, game: u64) -> Result<(appraiser_core::reward::Image, Point), String> {
        self.asked
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(game);
        if let Some(now) = *self.front_now.lock().unwrap_or_else(|e| e.into_inner()) {
            if now != game {
                return Err("the game is no longer in front".into());
            }
        }
        self.captures
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.image
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .map(|i| (i, self.origin))
    }
    fn read_text(
        &self,
        image: &appraiser_core::reward::Image,
        lang: &str,
    ) -> Result<appraiser_core::reward::OcrRead, ReadError> {
        self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if self.delay_ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(self.delay_ms));
        }
        *self.last_read.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((image.clone(), lang.to_string()));
        let lines = self
            .lines
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()?;
        let words = self.words.lock().unwrap_or_else(|e| e.into_inner()).clone();
        Ok(appraiser_core::reward::OcrRead { lines, words })
    }
    fn read_digits(
        &self,
        image: &appraiser_core::reward::Image,
        lang: &str,
    ) -> Result<appraiser_core::reward::OcrRead, ReadError> {
        self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.digit_reads
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if self.delay_ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(self.delay_ms));
        }
        *self.last_read.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((image.clone(), lang.to_string()));
        if let Some(e) = self
            .digit_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            return Err(e);
        }
        let texts = self
            .digit_texts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        // each tile is drawn twice: two boxes per tile, both read as its text
        let boxes = ink_boxes(image);
        let words = boxes
            .chunks(2)
            .zip(texts)
            .flat_map(|(pair, text)| {
                pair.iter()
                    .map(|&(l, t, r, b)| appraiser_core::reward::OcrWord {
                        text: text.clone(),
                        left: l as f64,
                        top: t as f64,
                        width: (r - l) as f64,
                        height: (b - t) as f64,
                        line: 0,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        Ok(appraiser_core::reward::OcrRead {
            lines: Vec::new(),
            words,
        })
    }
}

#[derive(Debug, Default)]
pub struct FakePlatform {
    /// The Remnant pricing spec: the screen reader, when the test gives one.
    pub reader: Option<Arc<FakeReader>>,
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
    fn screen_reader(&self) -> Option<Arc<dyn ScreenReader>> {
        self.reader.clone().map(|r| r as Arc<dyn ScreenReader>)
    }
}

/// The dark areas of a black-on-white image in reading order: bands of rows with ink, then
/// within each band runs of columns with ink, runs closer than 0.4 of the band's height
/// joined (the fake quantity pass: one box per copy of a tile).
fn ink_boxes(img: &appraiser_core::reward::Image) -> Vec<(u32, u32, u32, u32)> {
    let ink = |x: u32, y: u32| img.bgra[((y * img.width + x) * 4) as usize] < 128;
    let mut out = Vec::new();
    let mut y = 0;
    while y < img.height {
        if !(0..img.width).any(|x| ink(x, y)) {
            y += 1;
            continue;
        }
        let top = y;
        while y < img.height && (0..img.width).any(|x| ink(x, y)) {
            y += 1;
        }
        let bottom = y;
        let band = bottom - top;
        let col = |x: u32| (top..bottom).any(|yy| ink(x, yy));
        let mut runs: Vec<(u32, u32)> = Vec::new();
        let mut x = 0;
        while x < img.width {
            if !col(x) {
                x += 1;
                continue;
            }
            let l = x;
            while x < img.width && col(x) {
                x += 1;
            }
            match runs.last_mut() {
                Some(last) if 5 * (l - last.1) < 2 * band => last.1 = x,
                _ => runs.push((l, x)),
            }
        }
        out.extend(runs.into_iter().map(|(l, r)| (l, top, r, bottom)));
    }
    out
}
