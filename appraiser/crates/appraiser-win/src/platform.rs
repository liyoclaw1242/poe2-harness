//! `Platform` for Windows.

use crate::geom::{point_from, rect_from, to_point};
use crate::keys::{inputs_for, modifiers_for, vk_for_key_name};
use crate::text::{file_name, from_wide, to_wide};
use appraiser_shell::platform::*;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{w, PCWSTR, PWSTR};
// windows 0.62: GlobalFree is in Foundation, not System::Memory
use windows::Win32::Foundation::{
    CloseHandle, GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, POINT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, SendInput, UnregisterHotKey, INPUT, VK_CONTROL, VK_MENU,
    VK_SHIFT,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetCursorPos, GetForegroundWindow, GetMessageW,
    GetWindowThreadProcessId, InternalGetWindowText, IsWindow, PeekMessageW, PostThreadMessageW,
    SetForegroundWindow, HWND_MESSAGE, MSG, PM_NOREMOVE, SW_SHOWNORMAL, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_APP, WM_HOTKEY, WM_USER,
};

/// Hotkey ids per slot (1, 2, 3); also the WPARAM of the register and unregister messages.
fn slot_id(slot: HotkeySlot) -> i32 {
    match slot {
        HotkeySlot::Price => 1,
        HotkeySlot::Locked => 2,
        HotkeySlot::Focus => 3,
        HotkeySlot::Reward => 4,
    }
}

fn slot_of(id: i32) -> Option<HotkeySlot> {
    match id {
        1 => Some(HotkeySlot::Price),
        2 => Some(HotkeySlot::Locked),
        3 => Some(HotkeySlot::Focus),
        4 => Some(HotkeySlot::Reward),
        _ => None,
    }
}
const MSG_REGISTER: u32 = WM_APP + 1;
const MSG_UNREGISTER: u32 = WM_APP + 2;
/// Clipboard open: 5 tries, 10 ms apart (WN5).
const CLIPBOARD_TRIES: u32 = 5;
const CLIPBOARD_RETRY_MS: u64 = 10;

/// The thread that owns the hotkey and its message loop (WN2).
struct HotkeyThread {
    thread_id: u32,
    wanted: Arc<Mutex<[Option<Hotkey>; 4]>>,
    /// Replies tagged with the request they answer: a reply that came after its request timed
    /// out is never taken as the answer to the next one (audit).
    replies: Receiver<(usize, Result<(), String>)>,
    next_request: AtomicUsize,
}

/// A message-only window owned by the hotkey thread, as the clipboard's owner (with a null owner
/// SetClipboardData after EmptyClipboard can fail); 0 when it could not be created.
static CLIPBOARD_OWNER: AtomicIsize = AtomicIsize::new(0);

fn spawn_hotkey_thread(events: Sender<HotkeySlot>) -> Option<HotkeyThread> {
    let wanted: Arc<Mutex<[Option<Hotkey>; 4]>> = Arc::new(Mutex::new([None, None, None, None]));
    let (id_tx, id_rx) = channel::<u32>();
    let (reply_tx, replies) = channel::<(usize, Result<(), String>)>();
    let w = wanted.clone();
    std::thread::spawn(move || {
        let mut msg = MSG::default();
        // the thread's message queue exists before its id is handed out, so the first posted
        // request cannot fail (PeekMessageW creates it; nothing is removed)
        // SAFETY: `msg` is a valid MSG to fill; a null window means this thread's queue.
        let _ = unsafe { PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE) };
        // SAFETY: a message-only window (parent HWND_MESSAGE) of the predefined STATIC class,
        // owned by this thread, which runs its message loop below; never shown.
        if let Ok(h) = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!(""),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        } {
            CLIPBOARD_OWNER.store(h.0 as isize, Ordering::Relaxed);
        }
        // SAFETY: returns the calling thread's id; no preconditions.
        let _ = id_tx.send(unsafe { GetCurrentThreadId() });
        loop {
            // SAFETY: `msg` is a valid MSG to fill; a null window means this thread's queue.
            let got = unsafe { GetMessageW(&mut msg, None, 0, 0) };
            if got.0 <= 0 {
                break;
            }
            let request = msg.lParam.0 as usize;
            match msg.message {
                MSG_REGISTER => {
                    let id = msg.wParam.0 as i32;
                    let hk = slot_of(id).and_then(|_| {
                        w.lock().unwrap_or_else(|e| e.into_inner())[(id - 1) as usize].clone()
                    });
                    let r = match hk
                        .as_ref()
                        .and_then(|h| vk_for_key_name(&h.key).map(|vk| (h, vk)))
                    {
                        // SAFETY: registers a hotkey for this thread's queue (null window); the id
                        // is ours and is unregistered on this same thread.
                        Some((h, vk)) => unsafe { RegisterHotKey(None, id, modifiers_for(h), vk) }
                            .map_err(|e| e.to_string()),
                        None => Err("unsupported hotkey key".into()),
                    };
                    let _ = reply_tx.send((request, r));
                }
                MSG_UNREGISTER => {
                    let id = msg.wParam.0 as i32;
                    // SAFETY: unregisters an id this thread registered; harmless if none is.
                    let _ = unsafe { UnregisterHotKey(None, id) };
                    let _ = reply_tx.send((request, Ok(())));
                }
                WM_HOTKEY => {
                    if let Some(slot) = slot_of(msg.wParam.0 as i32) {
                        let _ = events.send(slot);
                    }
                }
                // messages posted to the clipboard owner window go to its window procedure
                _ if !msg.hwnd.0.is_null() => {
                    // SAFETY: `msg` was filled by GetMessageW for a window of this thread.
                    let _ = unsafe { DispatchMessageW(&msg) };
                }
                _ => {}
            }
        }
    });
    let thread_id = id_rx.recv_timeout(Duration::from_secs(2)).ok()?;
    Some(HotkeyThread {
        thread_id,
        wanted,
        replies,
        next_request: AtomicUsize::new(1),
    })
}

impl HotkeyThread {
    fn post(&self, msg: u32, slot: HotkeySlot) -> Result<(), String> {
        let request = self.next_request.fetch_add(1, Ordering::Relaxed);
        // SAFETY: posts a message to our own hotkey thread's queue; WPARAM is the slot's id and
        // LPARAM the request's number, echoed in the reply.
        unsafe {
            PostThreadMessageW(
                self.thread_id,
                msg,
                WPARAM(slot_id(slot) as usize),
                LPARAM(request as isize),
            )
        }
        .map_err(|e| e.to_string())?;
        let deadline = std::time::Instant::now() + Duration::from_millis(500);
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            match self.replies.recv_timeout(left) {
                Ok((n, r)) if n == request => return r,
                // a late reply to an earlier request that timed out: dropped
                Ok(_) => continue,
                Err(_) => return Err("the hotkey thread did not answer".into()),
            }
        }
    }
}

/// The Remnant pricing spec's reader: the one capture in `screen.rs`, the recognition in
/// `ocr.rs`; called only by the app's reward scan, on that scan's own thread.
struct WinScreenReader;

impl ScreenReader for WinScreenReader {
    fn capture_game(&self, game: u64) -> Result<(appraiser_core::reward::Image, Point), String> {
        crate::screen::capture_game_client(game)
    }
    fn read_text(
        &self,
        image: &appraiser_core::reward::Image,
        lang: &str,
    ) -> Result<Vec<appraiser_core::reward::OcrLine>, ReadError> {
        crate::ocr::read(image, lang)
    }
    fn max_dimension(&self) -> u32 {
        crate::ocr::max_dimension()
    }
}

/// The Windows platform.
pub struct WinPlatform {
    hotkeys: Option<HotkeyThread>,
    events: Option<Receiver<HotkeySlot>>,
}

impl WinPlatform {
    pub fn new() -> WinPlatform {
        let (tx, rx) = channel();
        WinPlatform {
            hotkeys: spawn_hotkey_thread(tx),
            events: Some(rx),
        }
    }

    /// Hotkey presses, once per WM_HOTKEY.
    pub fn take_hotkey_events(&mut self) -> Option<Receiver<HotkeySlot>> {
        self.events.take()
    }

    fn foreground_pid(&self) -> Option<(HWND, u32)> {
        // SAFETY: no preconditions; may return a null window.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        // SAFETY: `hwnd` came from GetForegroundWindow and `pid` is a valid out pointer.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid as *mut u32)) };
        Some((hwnd, pid))
    }

    /// Opens the clipboard with the bounded retry of WN5.
    fn open_clipboard(&self) -> bool {
        for i in 0..CLIPBOARD_TRIES {
            let owner = CLIPBOARD_OWNER.load(Ordering::Relaxed);
            let owner = (owner != 0).then_some(HWND(owner as *mut core::ffi::c_void));
            // SAFETY: opens the clipboard with our message-only window as its owner (null when
            // that window could not be created); every success is paired with CloseClipboard by
            // the caller on all paths.
            if unsafe { OpenClipboard(owner) }.is_ok() {
                return true;
            }
            if i + 1 < CLIPBOARD_TRIES {
                std::thread::sleep(Duration::from_millis(CLIPBOARD_RETRY_MS));
            }
        }
        false
    }

    fn close_clipboard(&self) {
        // SAFETY: called only after a successful OpenClipboard.
        let _ = unsafe { CloseClipboard() };
    }

    fn clipboard_text(&self) -> Option<String> {
        if !self.open_clipboard() {
            return None;
        }
        // SAFETY: the clipboard is open; CF_UNICODETEXT data is an HGLOBAL holding a
        // NUL-terminated UTF-16 string, locked only while it is read.
        let text = unsafe {
            match GetClipboardData(CF_UNICODETEXT.0 as u32) {
                Ok(h) if !h.0.is_null() => {
                    let g = HGLOBAL(h.0);
                    let p = GlobalLock(g) as *const u16;
                    if p.is_null() {
                        None
                    } else {
                        let mut len = 0usize;
                        while *p.add(len) != 0 {
                            len += 1;
                        }
                        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
                        let _ = GlobalUnlock(g);
                        Some(s)
                    }
                }
                _ => None,
            }
        };
        self.close_clipboard();
        text
    }
}

/// The title and process image of a foreground window. An own window's title is never read
/// (`game::reads_title`); for others InternalGetWindowText reads the stored text without sending
/// the window a message.
fn describe(hwnd: HWND, pid: u32) -> Option<ForegroundWindow> {
    // SAFETY: no preconditions.
    let me = unsafe { GetCurrentProcessId() };
    let title = if appraiser_shell::game::reads_title(pid, me) {
        let mut buf = [0u16; 512];
        // SAFETY: `buf` is a writable buffer whose length is passed through the slice.
        let n = unsafe { InternalGetWindowText(hwnd, &mut buf) };
        from_wide(&buf[..n.max(0) as usize])
    } else {
        String::new()
    };
    // SAFETY: limited-information access only, for the image name; the handle is closed below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut size = buf.len() as u32;
    // SAFETY: `buf` and `size` describe a writable UTF-16 buffer; `process` is open.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
    }
    .is_ok();
    // SAFETY: closes the handle OpenProcess returned.
    let _ = unsafe { CloseHandle(process) };
    ok.then(|| ForegroundWindow {
        title,
        process_image: file_name(&from_wide(&buf[..size as usize])),
    })
}

impl Default for WinPlatform {
    fn default() -> Self {
        WinPlatform::new()
    }
}

impl Platform for WinPlatform {
    /// The spirit spec (S-A, S-F): Windows presents results through the spirit window.
    fn screen_reader(&self) -> Option<Arc<dyn ScreenReader>> {
        Some(Arc::new(WinScreenReader))
    }

    fn spirit_capable(&self) -> bool {
        true
    }

    fn foreground(&self) -> Option<ForegroundWindow> {
        let (hwnd, pid) = self.foreground_pid()?;
        describe(hwnd, pid)
    }

    /// One GetForegroundWindow for the whole check (audit): described, ours or not, its handle.
    fn front(&self) -> FrontInfo {
        let Some((hwnd, pid)) = self.foreground_pid() else {
            return FrontInfo::default();
        };
        // SAFETY: no preconditions.
        let me = unsafe { GetCurrentProcessId() };
        FrontInfo {
            window: describe(hwnd, pid),
            own: pid == me,
            handle: Some(hwnd.0 as usize as u64),
        }
    }

    fn own_window_in_front(&self) -> bool {
        // SAFETY: no preconditions.
        let me = unsafe { GetCurrentProcessId() };
        self.foreground_pid().is_some_and(|(_, pid)| pid == me)
    }

    fn register_hotkey(&mut self, hotkey: &Hotkey) -> Result<(), String> {
        self.register_hotkey_slot(HotkeySlot::Price, hotkey)
    }

    fn unregister_hotkey(&mut self) {
        self.unregister_hotkey_slot(HotkeySlot::Price)
    }

    fn register_hotkey_slot(&mut self, slot: HotkeySlot, hotkey: &Hotkey) -> Result<(), String> {
        let t = self.hotkeys.as_ref().ok_or("no hotkey thread")?;
        t.wanted.lock().unwrap_or_else(|e| e.into_inner())[(slot_id(slot) - 1) as usize] =
            Some(hotkey.clone());
        t.post(MSG_REGISTER, slot)
    }

    fn unregister_hotkey_slot(&mut self, slot: HotkeySlot) {
        if let Some(t) = &self.hotkeys {
            let _ = t.post(MSG_UNREGISTER, slot);
        }
    }

    fn foreground_handle(&self) -> Option<u64> {
        self.foreground_pid().map(|(h, _)| h.0 as usize as u64)
    }

    /// W4-1: gives focus back to the game window the foreground check saw.
    fn focus_window(&mut self, handle: u64) -> Result<(), String> {
        let hwnd = HWND(handle as usize as *mut core::ffi::c_void);
        // SAFETY: `hwnd` came from GetForegroundWindow and was checked with IsWindow by the
        // caller; SetForegroundWindow only asks the system to bring it to the front.
        let ok = unsafe { SetForegroundWindow(hwnd) }.as_bool();
        if ok {
            Ok(())
        } else {
            Err("the game window could not be brought to the front".into())
        }
    }

    /// W4-1: whether the remembered handle still names a window.
    fn window_exists(&self, handle: u64) -> bool {
        let hwnd = HWND(handle as usize as *mut core::ffi::c_void);
        // SAFETY: IsWindow accepts any value and only reports whether it names a window.
        unsafe { IsWindow(Some(hwnd)) }.as_bool()
    }

    /// W4-2: the settings folder, after the caller's `folder_openable` check.
    fn open_folder(&mut self, path: &std::path::Path) -> Result<(), String> {
        if !path.is_absolute() || !path.is_dir() {
            return Err("not a folder".into());
        }
        let wide = to_wide(&path.to_string_lossy());
        // SAFETY: both strings are NUL-terminated UTF-16 that outlive the call; the "open" verb
        // on a folder shows it in the file manager.
        let r = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if r.0 as isize > 32 {
            Ok(())
        } else {
            Err("the folder could not be opened".into())
        }
    }

    fn modifiers(&self) -> Modifiers {
        // SAFETY: GetAsyncKeyState only reads key state; the high bit means "held".
        let held = |vk: i32| unsafe { GetAsyncKeyState(vk) } < 0;
        Modifiers {
            ctrl: held(VK_CONTROL.0 as i32),
            alt: held(VK_MENU.0 as i32),
            shift: held(VK_SHIFT.0 as i32),
        }
    }

    fn send_keys(&mut self, plan: &[KeyEvent]) -> Result<(), String> {
        let inputs = inputs_for(plan);
        // SAFETY: `inputs` is a slice of initialised keyboard INPUTs and the size is that of INPUT.
        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        crate::keys::check_inserted(sent, inputs.len())
    }

    fn clipboard_sequence(&self) -> u32 {
        // SAFETY: no preconditions.
        unsafe { GetClipboardSequenceNumber() }
    }

    fn remember_clipboard(&mut self) -> Option<String> {
        self.clipboard_text()
    }

    fn read_clipboard_text(&mut self) -> Option<String> {
        self.clipboard_text()
    }

    fn write_clipboard_text(&mut self, text: &str) -> Result<(), String> {
        let wide = to_wide(text);
        if !self.open_clipboard() {
            return Err("the clipboard is held by another program".into());
        }
        // SAFETY: the clipboard is open; the movable block is filled while locked and handed to
        // the system by SetClipboardData, which then owns it; on failure we free it ourselves.
        let r = unsafe {
            let _ = EmptyClipboard();
            match GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
                Ok(g) => {
                    let p = GlobalLock(g) as *mut u16;
                    if p.is_null() {
                        let _ = GlobalFree(Some(g));
                        Err("could not lock clipboard memory".to_string())
                    } else {
                        std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                        let _ = GlobalUnlock(g);
                        match SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(g.0))) {
                            Ok(_) => Ok(()),
                            Err(e) => {
                                let _ = GlobalFree(Some(g));
                                Err(e.to_string())
                            }
                        }
                    }
                }
                Err(e) => Err(e.to_string()),
            }
        };
        self.close_clipboard();
        r
    }

    fn cursor(&self) -> Point {
        let mut p = POINT::default();
        // SAFETY: `p` is a valid out pointer.
        let _ = unsafe { GetCursorPos(&mut p) };
        point_from(p)
    }

    fn work_area_at(&self, p: Point) -> Rect {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: MonitorFromPoint has no preconditions; `info` has its size set as required.
        unsafe {
            let m = MonitorFromPoint(to_point(p), MONITOR_DEFAULTTONEAREST);
            let _ = GetMonitorInfoW(m, &mut info);
        }
        rect_from(info.rcWork)
    }

    fn open_url(&mut self, url: &str) -> Result<(), String> {
        if !appraiser_shell::opener::url_openable(url) {
            return Err(format!("refused to open {url}"));
        }
        let wide = to_wide(url);
        // SAFETY: both strings are NUL-terminated UTF-16 that outlive the call; the "open" verb
        // with a URL hands it to the default browser.
        let r = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if r.0 as isize > 32 {
            Ok(())
        } else {
            Err("the browser could not be opened".into())
        }
    }
}
