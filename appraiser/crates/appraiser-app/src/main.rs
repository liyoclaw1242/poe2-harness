//! `appraiser-tray`: the Tauri tray application. Three windows built from `winspec`: the panel
//! (hidden, never focused, shown at the cursor by OV1), the paste window and the settings window.
//! The page reaches Rust only through the five commands below (UI6); Rust pushes each new
//! view-model to the page as a `view` event (UI8). On Windows the Windows platform is used;
//! elsewhere the development platform (the paste window is the entry point).

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(feature = "layout-check")]
mod layout_check;
#[cfg(feature = "smoke")]
mod smoke_run;

use appraiser_app::nav::navigation_allowed;
use appraiser_app::spirit::{spirit_ops, ResizeAction, ResizeGuard, SpiritChange, WindowOp};
use appraiser_app::winspec::{
    window_def, window_defs, window_defs_for, window_defs_with, WindowDef,
};
use appraiser_app::{bridge, AppConfig, AppState, Startup, TransportFactory, WindowRequest};
use appraiser_net::{ReqwestTransport, SystemClock, Transport};
use appraiser_shell::hotkeys::HotkeySlot;
use appraiser_shell::log::LogCategory;
use appraiser_shell::overlay::PanelMode;
use appraiser_shell::platform::Platform;
use appraiser_shell::spirit::Presenter;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::webview::NewWindowResponse;
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};

const TICK_MS: u64 = 50;

/// A show that did not take is queued again at most this many times in a row (one second of
/// ticks), then given up with a log line (Z7).
const MAX_SHOW_RETRIES: u32 = 20;
static SHOW_RETRIES: Mutex<std::collections::BTreeMap<String, u32>> =
    Mutex::new(std::collections::BTreeMap::new());

/// The application state shared by the commands and the timer thread.
struct Shared(Arc<Mutex<AppState>>);

impl Shared {
    fn lock(&self) -> MutexGuard<'_, AppState> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[tauri::command]
fn get_view(state: tauri::State<'_, Shared>) -> Value {
    bridge::get_view(&state.lock())
}

#[tauri::command]
fn act(state: tauri::State<'_, Shared>, action: Value) -> Result<Value, String> {
    bridge::act(&mut state.lock(), action)
}

/// Item compare edit 1: async, so a build's load waits off the main thread and without the state
/// lock (`get_view` and `act` answer meanwhile).
/// The wait itself runs on a blocking thread, never on an async runtime worker (review item 6).
#[tauri::command(async)]
async fn paste_parse(state: tauri::State<'_, Shared>, text: String) -> Result<Value, String> {
    let shared = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || bridge::paste_parse_shared(&shared, text))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_settings(state: tauri::State<'_, Shared>) -> Value {
    bridge::get_settings(&state.lock())
}

#[tauri::command]
fn refresh_leagues(state: tauri::State<'_, Shared>) -> Result<(), String> {
    bridge::refresh_leagues(&mut state.lock())
}

#[tauri::command]
fn set_settings(state: tauri::State<'_, Shared>, patch: Value) -> Result<Value, Value> {
    bridge::set_settings(&mut state.lock(), patch)
}

#[tauri::command]
fn get_log(state: tauri::State<'_, Shared>, filter: Value) -> Result<Value, String> {
    bridge::get_log(&state.lock(), filter)
}

#[tauri::command]
fn menu_action(state: tauri::State<'_, Shared>, action: Value) -> Result<Value, String> {
    bridge::menu_action(&mut state.lock(), action)
}

#[tauri::command]
fn get_strings(state: tauri::State<'_, Shared>) -> Value {
    bridge::get_strings(&state.lock())
}

#[tauri::command]
fn set_background(state: tauri::State<'_, Shared>, action: Value) -> Result<Value, String> {
    bridge::set_background(&mut state.lock(), action)
}

#[tauri::command]
fn localhost(state: tauri::State<'_, Shared>, action: Value) -> Result<Value, String> {
    bridge::localhost(&mut state.lock(), action)
}

fn build_window(app: &AppHandle, d: &WindowDef, title: &str) -> tauri::Result<WebviewWindow> {
    let b = WebviewWindowBuilder::new(app, d.label, WebviewUrl::App(d.url.into()))
        .title(title)
        .inner_size(d.width, d.height)
        .decorations(d.decorations)
        .always_on_top(d.always_on_top)
        .skip_taskbar(d.skip_taskbar)
        .visible(d.visible)
        .focused(d.focused)
        .focusable(d.focusable)
        .resizable(d.resizable)
        // the transparent spirit has no system shadow: a shadow draws a frame and a thin border
        // around the whole window and offsets its content from the placed rectangle (audit)
        .shadow(!d.transparent);
    // the Windows smoke test (CI only): web view data under its folder, the painted signal
    #[cfg(feature = "smoke")]
    let b = smoke_run::builder_hook(b, d.label);
    // the spirit is narrower than the system's minimum width for a window (it fought every
    // placement in the 0.3.0 draft): its own minimum of 1×1 lifts it; it is also fixed-size
    let b = if d.resizable {
        b
    } else {
        b.min_inner_size(1.0, 1.0)
    };
    // the spirit (S-A): a transparent window; macOS never builds it (no private API, S-F)
    #[cfg(not(target_os = "macos"))]
    let b = b.transparent(d.transparent);
    let w = b
        .on_navigation(|url| navigation_allowed(url.as_str()))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()?;
    // closing an eager window hides it; closing a lazy one destroys it and its web content
    // process (round (r) LW3); the app lives in the tray either way
    if !d.lazy {
        let w2 = w.clone();
        w.on_window_event(move |e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = w2.hide();
            }
        });
    }
    Ok(w)
}

/// Sets or removes WS_EX_NOACTIVATE (with WS_EX_TOPMOST) on the panel (OV2, FT2, UI9, W4-3).
#[cfg(windows)]
fn panel_no_activate(w: &WebviewWindow, on: bool) -> Result<(), String> {
    let h = w.hwnd().map_err(|e| e.to_string())?;
    if on {
        appraiser_win::window::make_panel_window(h.0 as isize)
    } else {
        appraiser_win::window::allow_activation(h.0 as isize)
    }
}

#[cfg(not(windows))]
fn panel_no_activate(_w: &WebviewWindow, _on: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn make_platform() -> (Box<dyn Platform>, Option<Receiver<HotkeySlot>>) {
    let mut p = appraiser_win::WinPlatform::new();
    let events = p.take_hotkey_events();
    (Box::new(p), events)
}

#[cfg(not(windows))]
fn make_platform() -> (Box<dyn Platform>, Option<Receiver<HotkeySlot>>) {
    (Box::new(appraiser_app::dev::DevPlatform), None)
}

/// The window key whose text is a window's title in the current language.
fn title_key(label: &str) -> String {
    format!("window.{label}")
}

/// Shows and focuses a window, building it first when it is a lazy window that does not exist
/// (round (r) LW2). Called from the timer thread only, with no state lock held; a failure is
/// logged.
fn show_window(
    app: &AppHandle,
    state: &Arc<Mutex<AppState>>,
    mode: PanelMode,
    label: &'static str,
) {
    let log = |text: String| {
        state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .log_event(LogCategory::Error, &text)
    };
    let w = match app.get_webview_window(label) {
        Some(w) => w,
        None => {
            let Some(d) = window_def(mode, label) else {
                log(format!("no window named {label}"));
                return;
            };
            // eager windows carry handlers attached in setup; they are never rebuilt here
            if !d.lazy {
                log(format!("window {label} is missing"));
                return;
            }
            let lang = state.lock().unwrap_or_else(|e| e.into_inner()).language();
            match build_window(app, &d, &appraiser_app::i18n::key(lang, &title_key(label))) {
                Ok(w) => w,
                Err(e) => {
                    log(format!("window {label} not built: {e}"));
                    return;
                }
            }
        }
    };
    // show() off the main thread only posts a message, which a window in its own teardown drops
    // silently; the visibility getter answers after the show was handled, and errs for a dead
    // window. Either failure is logged and the request queued again, so the next tick builds the
    // window once its label is gone (Z7).
    let shown = w.show().is_ok() && w.is_visible().unwrap_or(false);
    let mut retries = SHOW_RETRIES.lock().unwrap_or_else(|e| e.into_inner());
    if shown {
        retries.remove(label);
        drop(retries);
        let _ = w.set_focus();
        return;
    }
    let n = retries.entry(label.to_string()).or_insert(0);
    *n += 1;
    let again = *n <= MAX_SHOW_RETRIES;
    if !again {
        retries.remove(label);
    }
    drop(retries);
    log(format!(
        "window {label} not shown{}",
        if again { "; trying again" } else { "" }
    ));
    if again {
        state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .request_window(WindowRequest::Show(label));
    }
}

/// The spirit window's handle, taken once on the main thread at start-up: the timer applies raw
/// Win32 calls with it and never waits on the main thread for it (S-A).
#[cfg(windows)]
static SPIRIT_HWND: std::sync::OnceLock<isize> = std::sync::OnceLock::new();

/// A line for the log from the main thread (window events, posted window calls), written by the
/// timer: nothing on the main thread takes the state lock for it. A line equal to the one before
/// is dropped (a call that keeps failing is retried every tick).
fn spirit_log(error: bool, line: String) {
    let mut log = SPIRIT_LOG.lock().unwrap_or_else(|e| e.into_inner());
    let mut last = SPIRIT_LAST_LINE.lock().unwrap_or_else(|e| e.into_inner());
    if last.as_deref() == Some(line.as_str()) {
        return;
    }
    *last = Some(line.clone());
    log.push((error, line));
}

/// A failed op on the main thread: the timer applies the place or the visibility again.
fn spirit_retry(op: &WindowOp) {
    use std::sync::atomic::Ordering::Relaxed;
    match op {
        WindowOp::Place { .. } => SPIRIT_RETRY_PLACE.store(true, Relaxed),
        WindowOp::ShowNoActivate | WindowOp::Hide => SPIRIT_RETRY_SHOW.store(true, Relaxed),
        WindowOp::Focus => SPIRIT_FOCUS_FAILED.store(true, Relaxed),
        WindowOp::NoActivate => {}
    }
}

/// Carries out the spirit window's ops (S-A). On Windows only raw Win32 calls, never tao's flag
/// setters (`spirit::WindowOp` says why), posted to the main thread that owns the window: the
/// timer never waits on it, so a busy main thread (a menu, a window being built) cannot stall
/// hotkeys (audit). Results reach the log through `spirit_log`; a failure is retried. Returns
/// whether the ops were posted.
#[cfg(windows)]
fn apply_spirit_ops(w: &WebviewWindow, ops: Vec<WindowOp>) -> bool {
    let h = match SPIRIT_HWND.get() {
        Some(h) => *h,
        None => match w.hwnd() {
            Ok(h) => h.0 as isize,
            Err(e) => {
                spirit_log(true, format!("spirit window: {e}"));
                return false;
            }
        },
    };
    let focus = ops.contains(&WindowOp::Focus);
    let posted = w.run_on_main_thread(move || {
        for op in ops {
            let r = match &op {
                WindowOp::ShowNoActivate => appraiser_win::window::show_spirit(h),
                WindowOp::Hide => {
                    appraiser_win::window::hide_window(h);
                    Ok(())
                }
                WindowOp::Place { rect, region } => {
                    appraiser_win::window::place_spirit(h, rect.as_ref(), region)
                }
                WindowOp::NoActivate => appraiser_win::window::make_panel_window(h),
                WindowOp::Focus => appraiser_win::window::spirit_focus(h),
            };
            match r {
                Ok(()) if op == WindowOp::Focus => {
                    SPIRIT_FOCUS_DONE.store(true, std::sync::atomic::Ordering::Relaxed);
                    spirit_log(false, "spirit took keyboard focus".into());
                }
                Ok(()) => {}
                Err(e) => {
                    spirit_retry(&op);
                    spirit_log(true, format!("spirit window {op:?}: {e}"));
                }
            }
        }
    });
    match posted {
        Ok(()) => true,
        Err(e) => {
            if focus {
                SPIRIT_FOCUS_FAILED.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            spirit_log(true, format!("spirit window call not posted: {e}"));
            false
        }
    }
}

/// Elsewhere the spirit is never built (S-F); Tauri's own calls for completeness.
#[cfg(not(windows))]
fn apply_spirit_ops(w: &WebviewWindow, ops: Vec<WindowOp>) -> bool {
    for op in ops {
        let r = match op {
            WindowOp::ShowNoActivate => w.show(),
            WindowOp::Hide => w.hide(),
            WindowOp::Place { rect: Some(r), .. } => w
                .set_position(tauri::PhysicalPosition::new(r.left, r.top))
                .and_then(|()| {
                    w.set_size(tauri::PhysicalSize::new(
                        r.width() as u32,
                        r.height() as u32,
                    ))
                }),
            WindowOp::Focus => {
                SPIRIT_FOCUS_DONE.store(true, std::sync::atomic::Ordering::Relaxed);
                Ok(())
            }
            WindowOp::Place { rect: None, .. } | WindowOp::NoActivate => Ok(()),
        };
        if let Err(e) = r {
            spirit_retry(&op);
            spirit_log(true, format!("spirit window {op:?}: {e}"));
        }
    }
    true
}

/// Prepares the spirit window once, on the main thread after it is built (S-A): its handle,
/// never activated, top-most, a tool window (no taskbar button, not in Alt+Tab).
#[cfg(windows)]
fn spirit_init(w: &WebviewWindow) -> Result<(), String> {
    let h = w.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let _ = SPIRIT_HWND.set(h);
    appraiser_win::window::spirit_init(h)
}

#[cfg(not(windows))]
fn spirit_init(_w: &WebviewWindow) -> Result<(), String> {
    Ok(())
}

/// Set when the spirit window's size or scale changed outside our own placement (a DPI change):
/// the timer places it again (finding 5 of the code review), at most `RESIZE_REPLACE_LIMIT`
/// times in a row.
static SPIRIT_REPLACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The spirit window's size as last placed, to tell our own resize from another one.
static SPIRIT_SIZE: Mutex<Option<(u32, u32)>> = Mutex::new(None);
/// Resizes that were not ours (`spirit::ResizeGuard`), with the clock it counts by.
static SPIRIT_RESIZES: Mutex<ResizeGuard> = Mutex::new(ResizeGuard::new());
static SPIRIT_CLOCK: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
/// Log lines from the main thread (window events, posted window calls), written by the timer:
/// `(error, line)`. Nothing on the main thread takes the state lock for them.
static SPIRIT_LOG: Mutex<Vec<(bool, String)>> = Mutex::new(Vec::new());
/// The last line `spirit_log` took (repeats are dropped).
static SPIRIT_LAST_LINE: Mutex<Option<String>> = Mutex::new(None);
/// Set on the main thread when Ctrl+F1's focus call succeeded: the timer ends the wait for it.
static SPIRIT_FOCUS_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Set on the main thread when placing or showing the spirit failed: the timer applies it again.
static SPIRIT_RETRY_PLACE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static SPIRIT_RETRY_SHOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Set on the main thread when the system refused Ctrl+F1's SetForegroundWindow: the timer
/// resets the focus state (audit).
static SPIRIT_FOCUS_FAILED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Set on the main thread when the spirit window lost focus: the timer checks the foreground.
static SPIRIT_BLURRED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The spirit window's event handler (main thread): resizes and scale changes we did not make,
/// and a lost focus.
fn spirit_window_event(e: &WindowEvent) {
    use std::sync::atomic::Ordering::Relaxed;
    let line = match e {
        WindowEvent::Focused(false) => {
            SPIRIT_BLURRED.store(true, Relaxed);
            None
        }
        WindowEvent::ScaleFactorChanged { .. } => {
            SPIRIT_RESIZES
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .reset();
            SPIRIT_REPLACE.store(true, Relaxed);
            Some("spirit placed again after a scale change".to_string())
        }
        WindowEvent::Resized(s) => {
            let placed = *SPIRIT_SIZE.lock().unwrap_or_else(|e| e.into_inner());
            let now = SPIRIT_CLOCK.get_or_init(Instant::now).elapsed().as_millis() as u64;
            let mut guard = SPIRIT_RESIZES.lock().unwrap_or_else(|e| e.into_inner());
            let action = guard.decide(placed, (s.width, s.height), now);
            let n = guard.count();
            drop(guard);
            match action {
                ResizeAction::Replace => {
                    SPIRIT_REPLACE.store(true, Relaxed);
                    // one line per run of mismatches, not one per resize
                    (n == 1).then(|| {
                        format!(
                            "spirit resized to {}x{} by the system; placed again",
                            s.width, s.height
                        )
                    })
                }
                ResizeAction::GiveUp => Some(format!(
                    "spirit size {}x{} kept after {} placements; not placed again",
                    s.width,
                    s.height,
                    appraiser_app::spirit::RESIZE_REPLACE_LIMIT
                )),
                ResizeAction::Ours | ResizeAction::Ignore => None,
            }
        }
        _ => None,
    };
    if let Some(l) = line {
        spirit_log(false, l);
    }
}

/// Applies one change to the spirit window (no state lock held by the caller; failures reach the
/// log through `spirit_log`). Returns whether it was posted.
fn spirit_change(w: &WebviewWindow, change: SpiritChange) -> bool {
    apply_spirit_ops(w, spirit_ops(change))
}

/// Carries out the state's window requests (FT2, FM1, menu entries). `presenting` is the window
/// that shows results: `spirit` where the spirit presents, `panel` otherwise (S-C).
fn do_window_requests(
    app: &AppHandle,
    state: &Arc<Mutex<AppState>>,
    reqs: Vec<WindowRequest>,
    mode: PanelMode,
    presenting: &'static str,
) {
    for r in reqs {
        match r {
            WindowRequest::FocusPanel => {
                if let Some(p) = app.get_webview_window(presenting) {
                    if presenting == "spirit" {
                        // raw calls only (S-A): activation allowed, to the front
                        spirit_change(&p, SpiritChange::Focus);
                        continue;
                    }
                    if mode == PanelMode::Overlay {
                        let _ = panel_no_activate(&p, false);
                        let _ = p.set_focusable(true);
                    }
                    let _ = p.set_focus();
                }
            }
            WindowRequest::RestoreNoActivate => {
                if let Some(p) = app.get_webview_window(presenting) {
                    if presenting == "spirit" {
                        spirit_change(&p, SpiritChange::Unfocus);
                        continue;
                    }
                    if mode == PanelMode::Overlay {
                        let _ = p.set_focusable(false);
                        let _ = panel_no_activate(&p, true);
                    }
                }
            }
            WindowRequest::OpenMenu => show_window(app, state, mode, "menu"),
            WindowRequest::CloseMenu => {
                if let Some(m) = app.get_webview_window("menu") {
                    let _ = m.hide();
                }
            }
            WindowRequest::Show(label) => show_window(app, state, mode, label),
        }
    }
}

/// The timer: hotkey presses, the state's tick, window requests, panel placement, and `view`
/// events.
fn run_timer(
    app: AppHandle,
    state: Arc<Mutex<AppState>>,
    hotkeys: Option<Receiver<HotkeySlot>>,
    mode: PanelMode,
    tray_items: Vec<MenuItem<tauri::Wry>>,
) {
    let mut last_view = Value::Null;
    let mut last_lang = String::new();
    let mut last_labels: Vec<(String, String)> = Vec::new();
    let mut shown = false;
    let mut placed: Option<appraiser_shell::platform::Rect> = None;
    let mut hotkey_at: Option<Instant> = None;
    let presenting = state
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .presenting_label();
    // the spirit window as last applied: shown, where, its shape (S-A)
    let mut spirit_shown: Option<bool> = None;
    let mut spirit_rect: Option<appraiser_shell::platform::Rect> = None;
    let mut spirit_region: Option<appraiser_shell::spirit::Region> = None;
    loop {
        std::thread::sleep(Duration::from_millis(TICK_MS));
        let (view, open, rect, reqs, frame) = {
            let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
            for slot in hotkeys
                .iter()
                .flat_map(|rx| rx.try_iter())
                .collect::<Vec<_>>()
            {
                if slot != HotkeySlot::Focus {
                    hotkey_at = Some(Instant::now());
                    shown = false;
                }
                let _ = s.hotkey_slot_pressed(slot);
            }
            s.tick();
            #[cfg(feature = "smoke")]
            smoke_run::beat();
            (
                bridge::get_view(&s),
                s.panel_open(),
                s.panel_rect(),
                s.take_window_requests(),
                s.spirit_frame(),
            )
        };
        do_window_requests(&app, &state, reqs, mode, presenting);
        // F1-2: a language switch relabels the tray menu at once
        // round (s) UP3: also when the update entry's label changes
        let lang = view["language"].as_str().unwrap_or("en").to_string();
        let labels = state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .tray_labels();
        if labels != last_labels {
            for item in &tray_items {
                if let Some((_, l)) = labels.iter().find(|(id, _)| id == item.id().as_ref()) {
                    let _ = item.set_text(l);
                }
            }
            last_labels = labels;
        }
        if lang != last_lang {
            // the windows' own titles follow too
            for (label, key) in [
                ("panel", "window.panel"),
                ("spirit", "window.spirit"),
                ("paste", "window.paste"),
                ("settings", "window.settings"),
                ("log", "window.log"),
                ("menu", "window.menu"),
            ] {
                if let Some(w) = app.get_webview_window(label) {
                    let _ = w.set_title(&appraiser_app::i18n::key(&lang, key));
                }
            }
            last_lang = lang;
        }
        if view != last_view {
            let _ = app.emit("view", &view);
            if open && last_view.get("header") != view.get("header") {
                shown = false;
            }
            last_view = view;
        }
        // the spirit presents (S-A, S-C): place, show or hide, and the click-through state
        if let Some(f) = frame {
            let Some(w) = app.get_webview_window("spirit") else {
                continue;
            };
            let lines = std::mem::take(&mut *SPIRIT_LOG.lock().unwrap_or_else(|e| e.into_inner()));
            use std::sync::atomic::Ordering::Relaxed;
            let focus_failed = SPIRIT_FOCUS_FAILED.swap(false, Relaxed);
            let focus_done = SPIRIT_FOCUS_DONE.swap(false, Relaxed);
            let blurred = SPIRIT_BLURRED.swap(false, Relaxed);
            if !lines.is_empty() || focus_failed || focus_done || blurred {
                let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
                for (error, l) in lines {
                    let cat = if error {
                        LogCategory::Error
                    } else {
                        LogCategory::Hotkey
                    };
                    s.log_event(cat, &l);
                }
                if focus_done {
                    s.spirit_focus_done();
                }
                if focus_failed {
                    s.spirit_focus_failed();
                }
                if blurred {
                    s.spirit_blurred();
                }
            }
            if SPIRIT_REPLACE.swap(false, Relaxed) || SPIRIT_RETRY_PLACE.swap(false, Relaxed) {
                spirit_rect = None;
                spirit_region = None;
            }
            if SPIRIT_RETRY_SHOW.swap(false, Relaxed) {
                spirit_shown = None;
            }
            // place and shape in one posted call; the shape before the first show, so only the
            // spirit is ever drawn (S-A)
            let moved = spirit_rect != Some(f.rect);
            if moved || spirit_region != Some(f.region) {
                let r = f.rect;
                if moved {
                    *SPIRIT_SIZE.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some((r.width() as u32, r.height() as u32));
                }
                let change = SpiritChange::Place {
                    rect: moved.then_some(r),
                    region: f.region,
                };
                if spirit_change(&w, change) {
                    spirit_rect = Some(r);
                    spirit_region = Some(f.region);
                }
            }
            if spirit_shown != Some(f.visible) {
                let change = if f.visible {
                    SpiritChange::Show
                } else {
                    SpiritChange::Hide
                };
                if spirit_change(&w, change) {
                    spirit_shown = Some(f.visible);
                }
            }
            if open {
                if let Some(t) = hotkey_at.take() {
                    let ms = t.elapsed().as_millis();
                    state.lock().unwrap_or_else(|e| e.into_inner()).log_event(
                        LogCategory::Hotkey,
                        &format!("hotkey to bubble shown: {ms} ms"),
                    );
                }
            }
            continue;
        }
        let Some(panel) = app.get_webview_window("panel") else {
            continue;
        };
        if open && !shown {
            if let Some(r) = rect {
                let _ = panel.set_position(tauri::PhysicalPosition::new(r.left, r.top));
                let _ = panel.set_size(tauri::PhysicalSize::new(
                    r.width() as u32,
                    r.height() as u32,
                ));
            }
            let _ = panel.show();
            shown = true;
            placed = rect;
            if let Some(t) = hotkey_at.take() {
                let ms = t.elapsed().as_millis();
                state.lock().unwrap_or_else(|e| e.into_inner()).log_event(
                    LogCategory::Hotkey,
                    &format!("hotkey to panel shown: {ms} ms"),
                );
            }
        } else if open && shown && rect != placed {
            // a drag moved the panel (LK4)
            if let Some(r) = rect {
                let _ = panel.set_position(tauri::PhysicalPosition::new(r.left, r.top));
            }
            placed = rect;
        } else if !open && shown && mode == PanelMode::Overlay {
            let _ = panel.hide();
            shown = false;
        }
    }
}

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// Round (s) VR1: `--version` prints the workspace version, as the command line does.
fn version_line() -> String {
    format!("appraiser-tray {}", appraiser_core::version::CURRENT)
}

/// RL4: the checkout's pack as the last fallback, in debug builds only; a release build does
/// not carry the build machine's path.
#[cfg(debug_assertions)]
fn checkout_pack() -> Option<PathBuf> {
    Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/generated"))
}

#[cfg(not(debug_assertions))]
fn checkout_pack() -> Option<PathBuf> {
    None
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // appraiser engine phase 1: `--engine <payload>` runs Path of Building on stdin/stdout and
    // nothing else (no window, tray icon, hotkey, instance lock or network); checked before
    // tauri's context and the instance lock
    if let Some(code) = appraiser_engine::dispatch(&args) {
        std::process::exit(code);
    }
    // the Windows smoke test's decoy window (feature `smoke`, CI only)
    #[cfg(feature = "smoke")]
    if let Some(code) = smoke_run::decoy(&args) {
        std::process::exit(code);
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("{}", version_line());
        return;
    }
    // per-monitor DPI awareness before anything reads a monitor (the spirit's first work area is
    // read at start-up, before tao would turn it on: a 150% screen gave scaled-down coordinates)
    #[cfg(windows)]
    appraiser_win::window::dpi_aware();
    // one context per binary: tauri embeds it once
    let context = tauri::generate_context!();
    #[cfg(feature = "layout-check")]
    if let Some(i) = args.iter().position(|a| a == "--layout-check") {
        let lang = args.get(i + 1).cloned().unwrap_or_else(|| "zh-TW".into());
        // round 5 C2: `--layout-check <lang> waystone` measures a waystone with every row
        let variant = args.get(i + 2).cloned();
        layout_check::run(&lang, variant.as_deref(), context);
    }
    if args.iter().any(|a| a == "--self-test") {
        // D5: the windowed program prints nothing in a terminal, so the result also goes to
        // self-test.txt in the settings folder (overwritten each run). No instance lock (B7-3).
        let (line, code) = match appraiser_app::self_test() {
            Ok(s) => (s, 0),
            Err(e) => (format!("self-test failed: {e}"), 1),
        };
        if code == 0 {
            println!("{line}");
        } else {
            eprintln!("{line}");
        }
        let vars: HashMap<String, String> = std::env::vars().collect();
        if let Some(dir) = appraiser_shell::settings::config_dir(&vars) {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join("self-test.txt"), format!("{line}\nexit {code}\n"));
        }
        std::process::exit(code);
    }
    // the Windows smoke test (feature `smoke`, CI only): every file under its own folder, no
    // network, no engine, no update check
    #[cfg(feature = "smoke")]
    let smoke = smoke_run::prepare(&args);
    #[cfg(feature = "smoke")]
    let quiet = smoke.is_some();
    #[cfg(not(feature = "smoke"))]
    let quiet = false;
    #[cfg(feature = "smoke")]
    if let Some(d) = smoke {
        run(
            &args,
            Some(d.settings_dir),
            Some(d.cache_dir),
            Some(d.data_dir),
            quiet,
            context,
        );
        return;
    }
    run(&args, None, None, None, quiet, context);
}

/// The application, with the smoke test's folders when given.
fn run(
    args: &[String],
    smoke_settings: Option<PathBuf>,
    smoke_cache: Option<PathBuf>,
    smoke_data: Option<PathBuf>,
    quiet: bool,
    context: tauri::Context<tauri::Wry>,
) {
    let vars: HashMap<String, String> = std::env::vars().collect();
    let Some(settings_dir) =
        smoke_settings.or_else(|| appraiser_shell::settings::config_dir(&vars))
    else {
        eprintln!("no settings folder (set APPDATA or HOME)");
        std::process::exit(2);
    };
    let _ = std::fs::create_dir_all(&settings_dir);
    let cache_dir = smoke_cache.or_else(|| {
        vars.get("APPRAISER_CACHE_DIR")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                let base = if cfg!(windows) {
                    vars.get("LOCALAPPDATA").map(PathBuf::from)
                } else {
                    vars.get("HOME")
                        .map(|h| PathBuf::from(h).join("Library").join("Caches"))
                };
                base.map(|b| b.join(appraiser_shell::settings::APP_DIR))
            })
    });
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf));
    let checkout = checkout_pack();
    let cli_dir = arg_value(args, "--data-dir").map(PathBuf::from);
    let data_dir = smoke_data.or_else(|| {
        appraiser_shell::datadir::resolve(
            cli_dir.as_deref(),
            exe_dir.as_deref(),
            std::env::var_os("APPRAISER_DATA_DIR").as_deref(),
            checkout.as_deref(),
            &|p: &Path| p.is_dir(),
        )
    });
    let transport: TransportFactory = if quiet {
        Arc::new(|| Err("the smoke test makes no request".into()))
    } else {
        Arc::new(|| {
            ReqwestTransport::new(Duration::from_secs(10), Duration::from_secs(20))
                .map(|t| Box::new(t) as Box<dyn Transport>)
                .map_err(|e| e.to_string())
        })
    };
    // item compare (edit 7): the engine payload beside the exe; `APPRAISER_ENGINE_PAYLOAD` only
    // in a non-release build. Without one, compare is unavailable and pricing is unaffected.
    let engine = appraiser_app::compare::payload_dir(
        exe_dir.as_deref(),
        std::env::var_os("APPRAISER_ENGINE_PAYLOAD").as_deref(),
        !cfg!(debug_assertions),
    )
    .filter(|_| !quiet)
    .and_then(|payload| {
        let exe = std::env::current_exe().ok()?;
        Some(appraiser_app::compare::client_factory(exe, payload))
    });
    let mut hotkeys = None;
    // B7: one instance; a second start exits quietly before creating anything
    let started = appraiser_app::startup(
        AppConfig {
            settings_dir,
            cache_dir,
            data_dir,
            transport,
            clock: Arc::new(SystemClock),
            trade_base: None,
            ninja_base: None,
            release: if quiet {
                Default::default()
            } else {
                appraiser_app::update::ReleaseConfig {
                    github_base: None,
                    platform: appraiser_core::version::release_platform().map(str::to_string),
                    unattended: true,
                    release_folder: appraiser_data::release_folder(exe_dir.as_deref()),
                }
            },
            engine,
        },
        || {
            let (p, h) = make_platform();
            hotkeys = h;
            #[cfg(feature = "smoke")]
            let p = smoke_run::wrap(p);
            p
        },
    );
    let (state, _instance_lock) = match started {
        Startup::Running(state, lock) => (Arc::new(Mutex::new(*state)), lock),
        Startup::AlreadyRunning => {
            eprintln!("appraiser-tray is already running");
            return;
        }
        Startup::LockUnavailable(m) => {
            eprintln!("{m}");
            std::process::exit(appraiser_app::LOCK_UNAVAILABLE_EXIT);
        }
    };
    let mode = state.lock().unwrap_or_else(|e| e.into_inner()).panel_mode();
    let presenter = state.lock().unwrap_or_else(|e| e.into_inner()).presenter();
    let timer_state = state.clone();
    let tray_state = state.clone();
    let built = tauri::Builder::default()
        .manage(Shared(state))
        .invoke_handler(tauri::generate_handler![
            get_view,
            act,
            paste_parse,
            get_settings,
            refresh_leagues,
            set_settings,
            get_log,
            menu_action,
            localhost,
            get_strings,
            set_background
        ])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let handle = app.handle().clone();
            let defs = match (mode, presenter) {
                // the spirit takes the panel's place (S-F, owner decision D1)
                (_, Presenter::Spirit) => window_defs_with(mode, presenter),
                (PanelMode::Overlay, Presenter::Panel) => window_defs(),
                (PanelMode::Window, Presenter::Panel) => window_defs_for(mode),
            };
            // round (r) LW1: only the eager windows (panel or spirit, menu) exist from the start
            for d in defs.into_iter().filter(|d| !d.lazy) {
                let w = build_window(&handle, &d, d.title)?;
                if d.label == "spirit" {
                    // S-A: never activated, top-most, a tool window, shaped to the spirit and
                    // its bubble; driven by raw calls from here on (`apply_spirit_ops`)
                    if let Ok(sf) = w.scale_factor() {
                        // the window's own scale before the page reports it (audit)
                        timer_state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .set_spirit_scale(sf);
                    }
                    if let Err(e) = spirit_init(&w) {
                        timer_state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .log_event(
                                LogCategory::Error,
                                &format!("spirit window style not set: {e}"),
                            );
                    }
                    // a DPI change resizes the window behind our back: place it again
                    w.on_window_event(spirit_window_event);
                }
                if d.label == "panel" && mode == PanelMode::Overlay {
                    if let Err(e) = panel_no_activate(&w, true) {
                        timer_state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .log_event(
                                LogCategory::Error,
                                &format!("panel window style not set: {e}"),
                            );
                    }
                }
                if d.label == "menu" {
                    let st = timer_state.clone();
                    w.on_window_event(move |e| {
                        if let WindowEvent::Focused(false) = e {
                            st.lock().unwrap_or_else(|e| e.into_inner()).menu_closed();
                        }
                    });
                }
            }
            // F1-2: the tray menu from the same tables, relabelled when the language changes
            let labels: std::collections::HashMap<String, String> = timer_state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .tray_labels()
                .into_iter()
                .collect();
            let item = |id: &str, enabled: bool| {
                MenuItem::with_id(
                    app,
                    id,
                    labels.get(id).cloned().unwrap_or_default(),
                    enabled,
                    None::<&str>,
                )
            };
            let paste = item("paste", true)?;
            // item compare: "Build code…" opens the paste window
            let build = item("build", true)?;
            let settings = item("settings", true)?;
            let log = item("log", true)?;
            let folder = item("folder", true)?;
            let refresh = item("refresh", true)?;
            let reload = item("reload", true)?;
            // round (s) UP4: check for updates; says "version X can be updated" when offered
            let update = item("update", true)?;
            let version = item("version", false)?;
            let quit = item("quit", true)?;
            let tray_items: Vec<MenuItem<tauri::Wry>> = vec![
                paste.clone(),
                build.clone(),
                settings.clone(),
                log.clone(),
                folder.clone(),
                refresh.clone(),
                reload.clone(),
                update.clone(),
                version.clone(),
                quit.clone(),
            ];
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(
                app,
                &[
                    &paste, &build, &settings, &log, &folder, &refresh, &reload, &sep, &update,
                    &version, &quit,
                ],
            )?;
            let n = 32;
            let icon =
                tauri::image::Image::new(&appraiser_app::icon::icon_rgba(n), n, n).to_owned();
            TrayIconBuilder::with_id("main")
                .icon(icon)
                .tooltip("appraiser")
                .menu(&menu)
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    // queued for the timer thread: no window is built in an event handler (LW2)
                    "paste" | "build" | "settings" | "log" => {
                        let label = match event.id().as_ref() {
                            "paste" | "build" => "paste",
                            "settings" => "settings",
                            _ => "log",
                        };
                        tray_state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .request_window(WindowRequest::Show(label));
                    }
                    "folder" => {
                        tray_state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .open_settings_folder();
                    }
                    "update" => {
                        tray_state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .check_updates_now();
                    }
                    "reload" => {
                        tray_state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .reload_data();
                    }
                    "refresh" => {
                        tray_state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .refresh_leagues();
                        tray_state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .request_window(WindowRequest::Show("settings"));
                    }
                    "quit" => {
                        let engine = {
                            let mut s = tray_state.lock().unwrap_or_else(|e| e.into_inner());
                            s.localhost_stop();
                            s.take_engine()
                        };
                        // item compare edit 7: Stop to the engine worker, waited for at most 2 s
                        // without the state lock; an engine still running exits when its stdin
                        // closes with this process
                        if let Some(h) = engine {
                            h.quit(appraiser_app::compare::QUIT_WAIT);
                        }
                        app.exit(0)
                    }
                    _ => {}
                })
                .build(app)?;
            #[cfg(not(windows))]
            timer_state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .request_window(WindowRequest::Show("paste"));
            let st = timer_state.clone();
            #[cfg(feature = "smoke")]
            let smoke_handle = handle.clone();
            std::thread::spawn(move || run_timer(handle, st, hotkeys, mode, tray_items));
            #[cfg(feature = "smoke")]
            smoke_run::start(smoke_handle, timer_state.clone());
            Ok(())
        })
        .build(context);
    match built {
        Ok(app) => app.run(|_, event| {
            if let RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        }),
        Err(e) => {
            eprintln!("appraiser-tray: {e}");
            std::process::exit(1);
        }
    }
}
