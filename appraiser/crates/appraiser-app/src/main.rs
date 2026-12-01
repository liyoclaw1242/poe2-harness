//! `appraiser-tray`: the Tauri tray application. Three windows built from `winspec`: the panel
//! (hidden, never focused, shown at the cursor by OV1), the paste window and the settings window.
//! The page reaches Rust only through the five commands below (UI6); Rust pushes each new
//! view-model to the page as a `view` event (UI8). On Windows the Windows platform is used;
//! elsewhere the development platform (the paste window is the entry point).

#![cfg_attr(windows, windows_subsystem = "windows")]

use appraiser_app::nav::navigation_allowed;
use appraiser_app::winspec::{window_defs, WindowDef};
use appraiser_app::{bridge, AppConfig, AppState, TransportFactory};
use appraiser_net::{ReqwestTransport, SystemClock, Transport};
use appraiser_shell::platform::Platform;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Write;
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

#[tauri::command]
fn paste_parse(state: tauri::State<'_, Shared>, text: String) -> Result<Value, String> {
    bridge::paste_parse(&mut state.lock(), text)
}

#[tauri::command]
fn get_settings(state: tauri::State<'_, Shared>) -> Value {
    bridge::get_settings(&state.lock())
}

#[tauri::command]
fn refresh_leagues(state: tauri::State<'_, Shared>) -> Result<(), String> {
    bridge::refresh_leagues(&mut state.lock())
}

/// Appends one line to the tray log. Timings and errors only; never item or copied text.
fn log_line(path: &Path, line: &str) {
    eprintln!("{line}");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{line}");
    }
}

fn build_window(app: &AppHandle, d: &WindowDef) -> tauri::Result<WebviewWindow> {
    let w = WebviewWindowBuilder::new(app, d.label, WebviewUrl::App(d.url.into()))
        .title(d.title)
        .inner_size(d.width, d.height)
        .decorations(d.decorations)
        .always_on_top(d.always_on_top)
        .skip_taskbar(d.skip_taskbar)
        .visible(d.visible)
        .focused(d.focused)
        .focusable(d.focusable)
        .on_navigation(|url| navigation_allowed(url.as_str()))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()?;
    // closing a window hides it; the app lives in the tray
    let w2 = w.clone();
    w.on_window_event(move |e| {
        if let WindowEvent::CloseRequested { api, .. } = e {
            api.prevent_close();
            let _ = w2.hide();
        }
    });
    Ok(w)
}

/// Sets WS_EX_NOACTIVATE and WS_EX_TOPMOST on the panel (OV2, UI9).
#[cfg(windows)]
fn style_panel(w: &WebviewWindow) -> Result<(), String> {
    let h = w.hwnd().map_err(|e| e.to_string())?;
    appraiser_win::window::make_panel_window(h.0 as isize)
}

#[cfg(not(windows))]
fn style_panel(_w: &WebviewWindow) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn make_platform() -> (Box<dyn Platform>, Option<Receiver<()>>) {
    let mut p = appraiser_win::WinPlatform::new();
    let events = p.take_hotkey_events();
    (Box::new(p), events)
}

#[cfg(not(windows))]
fn make_platform() -> (Box<dyn Platform>, Option<Receiver<()>>) {
    (Box::new(appraiser_app::dev::DevPlatform), None)
}

fn show_window(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// The timer: hotkey presses, the state's tick, panel placement, and `view` events.
fn run_timer(
    app: AppHandle,
    state: Arc<Mutex<AppState>>,
    hotkeys: Option<Receiver<()>>,
    log: PathBuf,
) {
    let mut last_view = Value::Null;
    let mut shown = false;
    let mut hotkey_at: Option<Instant> = None;
    loop {
        std::thread::sleep(Duration::from_millis(TICK_MS));
        let (view, open, rect) = {
            let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
            if hotkeys.as_ref().is_some_and(|rx| rx.try_iter().count() > 0) {
                hotkey_at = Some(Instant::now());
                let _ = s.hotkey_pressed();
                shown = false;
            }
            s.tick();
            (bridge::get_view(&s), s.panel_open(), s.panel_rect())
        };
        if view != last_view {
            let _ = app.emit("view", &view);
            if open && last_view.get("header") != view.get("header") {
                shown = false;
            }
            last_view = view;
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
            if let Some(t) = hotkey_at.take() {
                log_line(
                    &log,
                    &format!("hotkey to panel shown: {} ms", t.elapsed().as_millis()),
                );
            }
        } else if !open && shown {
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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--self-test") {
        match appraiser_app::self_test() {
            Ok(s) => {
                println!("{s}");
                return;
            }
            Err(e) => {
                eprintln!("self-test failed: {e}");
                std::process::exit(1);
            }
        }
    }
    let vars: HashMap<String, String> = std::env::vars().collect();
    let Some(settings_dir) = appraiser_shell::settings::config_dir(&vars) else {
        eprintln!("no settings folder (set APPDATA or HOME)");
        std::process::exit(2);
    };
    let _ = std::fs::create_dir_all(&settings_dir);
    let cache_dir = vars
        .get("APPRAISER_CACHE_DIR")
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
        });
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf));
    let checkout = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let cli_dir = arg_value(&args, "--data-dir").map(PathBuf::from);
    let data_dir = appraiser_shell::datadir::resolve(
        cli_dir.as_deref(),
        exe_dir.as_deref(),
        std::env::var_os("APPRAISER_DATA_DIR").as_deref(),
        Some(&checkout),
        &|p: &Path| p.is_dir(),
    );
    let transport: TransportFactory = Arc::new(|| {
        ReqwestTransport::new(Duration::from_secs(10), Duration::from_secs(20))
            .map(|t| Box::new(t) as Box<dyn Transport>)
            .map_err(|e| e.to_string())
    });
    let (platform, hotkeys) = make_platform();
    let log = settings_dir.join("tray.log");
    let state = Arc::new(Mutex::new(AppState::new(
        AppConfig {
            settings_dir,
            cache_dir,
            data_dir,
            transport,
            clock: Arc::new(SystemClock),
            trade_base: None,
            ninja_base: None,
        },
        platform,
    )));
    let timer_state = state.clone();
    let tray_state = state.clone();
    let built = tauri::Builder::default()
        .manage(Shared(state))
        .invoke_handler(tauri::generate_handler![
            get_view,
            act,
            paste_parse,
            get_settings,
            refresh_leagues
        ])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let handle = app.handle().clone();
            for d in window_defs() {
                let w = build_window(&handle, &d)?;
                if d.label == "panel" {
                    if let Err(e) = style_panel(&w) {
                        log_line(&log, &format!("panel window style not set: {e}"));
                    }
                }
            }
            let paste = MenuItem::with_id(app, "paste", "Paste an item…", true, None::<&str>)?;
            let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
            let refresh = MenuItem::with_id(app, "refresh", "Refresh leagues", true, None::<&str>)?;
            let version = MenuItem::with_id(
                app,
                "version",
                format!("appraiser {}", env!("CARGO_PKG_VERSION")),
                false,
                None::<&str>,
            )?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu =
                Menu::with_items(app, &[&paste, &settings, &refresh, &sep, &version, &quit])?;
            let n = 32;
            let icon =
                tauri::image::Image::new(&appraiser_app::icon::icon_rgba(n), n, n).to_owned();
            TrayIconBuilder::with_id("main")
                .icon(icon)
                .tooltip("appraiser")
                .menu(&menu)
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "paste" => show_window(app, "paste"),
                    "settings" => show_window(app, "settings"),
                    "refresh" => {
                        tray_state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .refresh_leagues();
                        show_window(app, "settings");
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;
            #[cfg(not(windows))]
            show_window(&handle, "paste");
            let log = log.clone();
            std::thread::spawn(move || run_timer(handle, timer_state, hotkeys, log));
            Ok(())
        })
        .build(tauri::generate_context!());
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
