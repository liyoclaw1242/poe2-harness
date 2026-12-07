//! `appraiser-tray --smoke <out> [--smoke-fault tao-flag|layered|hang]` (feature `smoke`, CI only;
//! docs/research/2026-12-04-appraiser-windows-smoke.md). Starts the real application with the
//! real Windows platform and windows, a decoy "game" window from a copy of this binary, no
//! network and every file under `<out>`; a sequence thread drives the steps and checks what
//! Windows reports about the spirit window against the state's frame; a watchdog thread reports a
//! hang. The report goes to `<out>/smoke.json`; the exit code is 0 only when every gating check
//! passed. The logic lives in `appraiser_app::smoke`; this file only feeds it.

#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
mod other {
    /// The smoke test runs on Windows only.
    pub fn decoy(_args: &[String]) -> Option<i32> {
        None
    }
    pub fn prepare(args: &[String]) -> Option<super::Dirs> {
        if args.iter().any(|a| a == "--smoke") {
            eprintln!("appraiser-tray --smoke: not supported on this platform");
            std::process::exit(2);
        }
        None
    }
    pub fn wrap(
        p: Box<dyn appraiser_shell::platform::Platform>,
    ) -> Box<dyn appraiser_shell::platform::Platform> {
        p
    }
    pub fn builder_hook<'a>(
        b: tauri::WebviewWindowBuilder<'a, tauri::Wry, tauri::AppHandle>,
        _label: &str,
    ) -> tauri::WebviewWindowBuilder<'a, tauri::Wry, tauri::AppHandle> {
        b
    }
    pub fn beat() {}
    pub fn count_get_view() {}
    pub fn start(
        _app: tauri::AppHandle,
        _state: std::sync::Arc<std::sync::Mutex<appraiser_app::AppState>>,
    ) {
    }
}

#[cfg(not(windows))]
pub use other::*;

/// The folders of a smoke run.
pub struct Dirs {
    pub settings_dir: std::path::PathBuf,
    pub cache_dir: std::path::PathBuf,
    pub data_dir: std::path::PathBuf,
}

#[cfg(windows)]
mod win {
    use super::Dirs;
    use appraiser_app::smoke::{
        self, burst, checks, game_keeps_front, passed, pixel_checks, placed_again, poll_until,
        stable, Check, Expected, Fault, Force, FrontControl, Image, Observed, Report,
        SmokePlatform, StepRecord, Watch,
    };
    use appraiser_app::{bridge, AppState};
    use appraiser_shell::hotkeys::HotkeySlot;
    use appraiser_shell::platform::{Platform, Point, Rect};
    use serde_json::json;
    use std::path::PathBuf;
    use std::process::Child;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Manager, WebviewWindow};

    struct Ctx {
        out: PathBuf,
        fault: Option<Fault>,
        control: Arc<FrontControl>,
        decoy: Mutex<Option<Child>>,
        /// The decoy's window (0: unknown) and how it took the front.
        decoy_hwnd: isize,
        decoy_how: String,
        /// The foreground lock timeout before the run, put back at the end.
        lock_timeout: Option<u32>,
    }

    static CTX: OnceLock<Ctx> = OnceLock::new();
    static START: OnceLock<Instant> = OnceLock::new();
    static HEARTBEAT: AtomicU64 = AtomicU64::new(0);
    static PAINTED: AtomicU64 = AtomicU64::new(0);
    static REPORT: Mutex<Option<Report>> = Mutex::new(None);
    static WATCH: Mutex<Option<Watch>> = Mutex::new(None);
    /// `get_view` calls received (the command burst of the focus step).
    static GET_VIEW: AtomicU64 = AtomicU64::new(0);
    static BURST_FROM: AtomicU64 = AtomicU64::new(0);
    const BURST: u64 = 50;

    fn now() -> u64 {
        START.get_or_init(Instant::now).elapsed().as_millis() as u64
    }

    fn sleep(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    fn arg(args: &[String], name: &str) -> Option<String> {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    }

    /// `--smoke-decoy <parent pid>`: the decoy window (from the copy named like the game).
    pub fn decoy(args: &[String]) -> Option<i32> {
        let pid = arg(args, "--smoke-decoy")?;
        let pid: u32 = pid.parse().unwrap_or(0);
        // RP7: the English reward panel at the decoy's left
        appraiser_smoke::set_panel(
            smoke::REWARD_PANEL
                .iter()
                .map(|(q, n)| format!("{q}x {n}"))
                .collect(),
            smoke::REWARD_PANEL_AT,
        );
        // HP8: the English holdings grid, drawn instead once the run asks for it
        let g = smoke::HOLDINGS_GRID_AT;
        appraiser_smoke::set_holdings(appraiser_smoke::HoldingsGrid {
            cells: smoke::HOLDINGS_GRID
                .iter()
                .map(|(col, row, q, lines)| {
                    (
                        g.cols[*col],
                        g.top + g.row_step * *row as i32,
                        q.to_string(),
                        lines.iter().map(|l| l.to_string()).collect(),
                        smoke::holdings_digit_dy(lines.len()),
                    )
                })
                .collect(),
            header: (
                smoke::HOLDINGS_HEADER.to_string(),
                (g.cols[0] + g.cols[1]) / 2 + g.name_dx / 2,
                g.top - g.row_step / 2 - g.name_px,
            ),
            square: g.square,
            digit_px: g.digit_px,
            digit_w: g.digit_w,
            digit_dx: g.digit_dx,
            gold: g.gold,
            gold_rgb: smoke::HOLDINGS_GOLD,
            tier: g.tier,
            name_px: g.name_px,
            name_dx: g.name_dx,
            name_dy: g.name_dy,
            wrap_step: g.wrap_step,
            show_file: smoke::DECOY_SHOW_FILE,
            shown_file: smoke::DECOY_SHOWN_FILE,
        });
        Some(appraiser_smoke::run_decoy(
            appraiser_shell::game::POE2_TITLE,
            pid,
        ))
    }

    /// Sets up a smoke run when `--smoke <out>` is given: the folders, a data pack, the
    /// settings, the decoy. Exits with 2 on a setup error.
    pub fn prepare(args: &[String]) -> Option<Dirs> {
        let out = PathBuf::from(arg(args, "--smoke")?);
        let fault = arg(args, "--smoke-fault").map(|f| {
            Fault::parse(&f).unwrap_or_else(|| {
                eprintln!("unknown fault {f}");
                std::process::exit(2);
            })
        });
        START.get_or_init(Instant::now);
        let r = (|| -> Result<Dirs, String> {
            let _ = std::fs::remove_dir_all(&out);
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            let out = out.canonicalize().map_err(|e| e.to_string())?;
            let dirs = Dirs {
                settings_dir: out.join("settings"),
                cache_dir: out.join("cache"),
                data_dir: out.join("data"),
            };
            appraiser_data::write_pack_full(
                &dirs.data_dir,
                &appraiser_data::testpack::stats(),
                &appraiser_data::testpack::mods(),
                &appraiser_data::testpack::bases(),
                &[],
                &appraiser_core::pack::Meta {
                    schema_version: appraiser_core::pack::SCHEMA_VERSION,
                    pob_commit: "smoke".into(),
                    generated_at: "smoke".into(),
                },
            )
            .map_err(|e| e.to_string())?;
            let mut s = appraiser_shell::settings::Settings {
                ui_language: "en".into(),
                update_check: false,
                // RP7: the decoy's reward panel is English
                reward_language: "en".into(),
                ..Default::default()
            };
            // the international static list (the reward rows are matched on it), as the site
            // publishes it
            let mut groups: std::collections::BTreeMap<String, Vec<serde_json::Value>> =
                Default::default();
            for e in appraiser_data::testpack::static_entries("intl") {
                groups
                    .entry(e.group.clone())
                    .or_default()
                    .push(json!({"id": e.id, "text": e.text}));
            }
            let result: Vec<serde_json::Value> = groups
                .into_iter()
                .map(|(g, es)| json!({"id": g, "entries": es}))
                .collect();
            appraiser_data::refresh::save(
                &dirs.cache_dir,
                "intl",
                "static",
                &json!({ "result": result }).to_string(),
                appraiser_net::Clock::now_ms(&appraiser_net::SystemClock),
            )
            .map_err(|e| e.to_string())?;
            s.leagues.insert("intl".into(), "Smoke League".into());
            appraiser_shell::settings::save(&dirs.settings_dir, &s).map_err(|e| e.to_string())?;
            // the decoy: this binary copied under the game's executable name and started before
            // the application, as the game is already running when a player starts it; the run
            // then checks the application took nothing from it
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let copy = out.join(appraiser_shell::game::POE_PROCESSES[1]);
            std::fs::copy(&exe, &copy).map_err(|e| e.to_string())?;
            let lock_timeout = appraiser_smoke::allow_foreground();
            let child = std::process::Command::new(&copy)
                .args(["--smoke-decoy", &std::process::id().to_string()])
                .spawn()
                .map_err(|e| e.to_string())?;
            let report = out.join("decoy.txt");
            let (_, said, _) = poll_until(&now, &sleep, 10_000, 100, || {
                let t = std::fs::read_to_string(&report).unwrap_or_default();
                (t.lines().count() >= 2, t)
            });
            let mut lines = said.lines();
            let decoy_hwnd = lines
                .next()
                .and_then(|l| l.trim().parse().ok())
                .unwrap_or(0);
            let decoy_how = lines.next().unwrap_or("no answer").to_string();
            let _ = CTX.set(Ctx {
                out: out.clone(),
                fault,
                control: Arc::new(FrontControl::default()),
                decoy: Mutex::new(Some(child)),
                decoy_hwnd,
                decoy_how,
                lock_timeout,
            });
            Ok(dirs)
        })();
        match r {
            Ok(d) => Some(d),
            Err(e) => {
                eprintln!("smoke setup failed: {e}");
                std::process::exit(2);
            }
        }
    }

    /// The real platform behind the foreground wrapper (binding edit 3).
    pub fn wrap(p: Box<dyn Platform>) -> Box<dyn Platform> {
        match CTX.get() {
            Some(c) => Box::new(SmokePlatform {
                inner: p,
                control: c.control.clone(),
            }),
            None => p,
        }
    }

    /// Every web view's data under `<out>`, and the spirit page's painted signal.
    pub fn builder_hook<'a>(
        b: tauri::WebviewWindowBuilder<'a, tauri::Wry, AppHandle>,
        label: &str,
    ) -> tauri::WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
        let Some(c) = CTX.get() else {
            return b;
        };
        let b = b.data_directory(c.out.join("webview"));
        if label != "spirit" {
            return b;
        }
        b.on_document_title_changed(|_, title| {
            if let Some(n) = title.strip_prefix("SMOKE-PAINTED ") {
                if let Ok(n) = n.trim().parse::<u64>() {
                    PAINTED.store(n, Ordering::Relaxed);
                }
            }
        })
    }

    /// The timer ticked (the watchdog's heartbeat).
    pub fn beat() {
        HEARTBEAT.fetch_add(1, Ordering::Relaxed);
    }

    /// A `get_view` call reached the application.
    pub fn count_get_view() {
        GET_VIEW.fetch_add(1, Ordering::Relaxed);
    }

    /// Starts the watchdog and the sequence (after the timer runs).
    pub fn start(app: AppHandle, state: Arc<Mutex<AppState>>) {
        let Some(c) = CTX.get() else {
            return;
        };
        let mut w = Watch::default();
        w.start_step("startup", now());
        w.last_beat_change_ms = now();
        *WATCH.lock().unwrap_or_else(|e| e.into_inner()) = Some(w);
        *REPORT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Report {
            fault: c.fault,
            notes: vec![format!("decoy foreground: {}", c.decoy_how)],
            ..Report::default()
        });
        std::thread::spawn(watchdog);
        std::thread::spawn(move || sequence(app, state));
    }

    /// Which of the application's windows holds the foreground (a diagnostic for the report).
    fn own_front(app: &AppHandle, fg: isize) -> String {
        for (label, w) in app.webview_windows() {
            if w.hwnd().is_ok_and(|h| h.0 as isize == fg) {
                return format!("window '{label}'");
            }
        }
        format!("a window of this process that is not a web view window ({fg:#x})")
    }

    /// Writes the report, ends the decoy and exits.
    fn finish(report: &Report) -> ! {
        if let Some(c) = CTX.get() {
            let text = serde_json::to_string_pretty(&report.to_json()).unwrap_or_default();
            let _ = std::fs::write(c.out.join("smoke.json"), &text);
            println!("{text}");
            if let Some(mut d) = c.decoy.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let _ = d.kill();
            }
            if let Some(t) = c.lock_timeout {
                appraiser_smoke::restore_foreground_lock(t);
            }
        }
        std::process::exit(report.exit_code());
    }

    /// The watchdog (binding edit 2): reads only atomics and its own data; on a hang it writes
    /// the report so far and exits 1.
    fn watchdog() {
        loop {
            sleep(100);
            let verdict = {
                let mut w = WATCH.lock().unwrap_or_else(|e| e.into_inner());
                w.as_mut()
                    .and_then(|w| {
                        smoke::watchdog_verdict(w, now(), HEARTBEAT.load(Ordering::Relaxed))
                    })
                    .map(|why| (w.as_ref().map(|w| w.step.clone()).unwrap_or_default(), why))
            };
            if let Some((step, why)) = verdict {
                let mut r = match REPORT.try_lock() {
                    Ok(g) => g.clone().unwrap_or_default(),
                    Err(_) => Report::default(),
                };
                r.fail(&step, &why);
                finish(&r);
            }
        }
    }

    fn rect_of(b: appraiser_smoke::Bounds) -> Rect {
        Rect {
            left: b.left,
            top: b.top,
            right: b.right,
            bottom: b.bottom,
        }
    }

    fn observe(hwnd: isize) -> Observed {
        let p = appraiser_smoke::probe(hwnd);
        Observed {
            visible: p.visible,
            ex_style: p.ex_style,
            rect: p.rect.map(rect_of),
            region_box: p.region_box.map(rect_of),
            frame_bounds: p.frame_bounds.map(rect_of),
            foreground_is_spirit: p.foreground_is_window,
            child_visible: p.child_visible,
            painted: None,
            tao_visible: None,
        }
    }

    /// What one step does to the application, and what it asks of the checks.
    struct Plan {
        painted: bool,
        focus: bool,
        /// The state must have reached this visibility (the hide takes two foreground polls).
        visible: Option<bool>,
    }

    fn lock(state: &Arc<Mutex<AppState>>) -> std::sync::MutexGuard<'_, AppState> {
        state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn settings(state: &Arc<Mutex<AppState>>, patch: serde_json::Value) {
        let _ = bridge::set_settings(&mut lock(state), patch);
    }

    /// Carries out a step's action.
    fn act(
        step: &str,
        app: &AppHandle,
        w: &WebviewWindow,
        hwnd: isize,
        state: &Arc<Mutex<AppState>>,
        c: &Ctx,
        last_force: &mut Force,
    ) -> Plan {
        let plain = Plan {
            painted: false,
            focus: false,
            visible: None,
        };
        match step {
            "startup" => Plan {
                painted: true,
                focus: false,
                visible: Some(true),
            },
            smoke::FAULT_STEP => {
                match c.fault {
                    Some(Fault::TaoFlag) => {
                        // a tao flag setter after a raw show: tao re-applies its copy of the flags
                        let _ = w.set_focusable(true);
                        let _ = w.set_focusable(false);
                        // tao applies them on the main thread: wait until it has (it hides the
                        // window) before the step's checks start
                        let _ = poll_until(&now, &sleep, 2_000, smoke::POLL_MS, || {
                            (!appraiser_smoke::probe(hwnd).visible, ())
                        });
                    }
                    Some(Fault::Layered) => {
                        let _ = w.run_on_main_thread(move || appraiser_smoke::fault_layered(hwnd));
                        // the posted call has run before the step's checks start
                        let _ = poll_until(&now, &sleep, 2_000, smoke::POLL_MS, || {
                            (
                                appraiser_smoke::probe(hwnd).ex_style & smoke::WS_EX_LAYERED != 0,
                                (),
                            )
                        });
                    }
                    Some(Fault::Shadow) => {
                        let _ = w.run_on_main_thread(move || appraiser_smoke::fault_shadow(hwnd));
                        sleep(500);
                    }
                    Some(Fault::Hang) => {
                        // the state lock is never released: the timer stops ticking
                        std::mem::forget(lock(state));
                        loop {
                            sleep(1000);
                        }
                    }
                    None => {}
                }
                plain
            }
            "bubble-open" => {
                let _ = lock(state).open_item(smoke::ITEM_RARE);
                Plan {
                    painted: true,
                    focus: false,
                    visible: None,
                }
            }
            "details-expanded" => {
                let _ = bridge::act(
                    &mut lock(state),
                    json!({"action": "spirit_details", "open": true}),
                );
                Plan {
                    painted: true,
                    focus: false,
                    visible: None,
                }
            }
            "details-collapsed" => {
                let _ = bridge::act(
                    &mut lock(state),
                    json!({"action": "spirit_details", "open": false}),
                );
                plain
            }
            "bubble-replaced" => {
                let _ = lock(state).open_item(smoke::ITEM_RARE_B);
                plain
            }
            "error-bubble" => {
                let _ = lock(state).open_item(smoke::ITEM_ERROR);
                plain
            }
            "reward" => {
                // RP7: the reward key's own path (no key press); the scan reads the decoy's panel
                let _ = lock(state).hotkey_slot_pressed(HotkeySlot::Reward);
                let _ = poll_until(&now, &sleep, smoke::REWARD_SCAN_MS, smoke::POLL_MS, || {
                    let done = lock(state).reward().is_some_and(|r| {
                        !matches!(r.status, appraiser_app::reward::Status::Scanning)
                    });
                    (done, ())
                });
                Plan {
                    painted: true,
                    focus: false,
                    visible: None,
                }
            }
            "close" | "holdings-close" => {
                let _ = bridge::act(&mut lock(state), json!({"action": "close"}));
                plain
            }
            "holdings" => {
                // HP8: the decoy switches to its holdings grid (a file beside it; it answers once
                // painted), then the reward key's own path reads it
                let _ = std::fs::write(c.out.join(smoke::DECOY_SHOW_FILE), "holdings");
                let shown = c.out.join(smoke::DECOY_SHOWN_FILE);
                let (painted, _, _) = poll_until(&now, &sleep, 2_000, smoke::POLL_MS, || {
                    (shown.is_file(), ())
                });
                if !painted {
                    if let Some(r) = REPORT.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                        r.notes
                            .push("the decoy did not answer the holdings switch".into());
                    }
                }
                let _ = lock(state).hotkey_slot_pressed(HotkeySlot::Reward);
                let _ = poll_until(&now, &sleep, smoke::REWARD_SCAN_MS, smoke::POLL_MS, || {
                    let done = lock(state).reward().is_some_and(|r| {
                        !matches!(r.status, appraiser_app::reward::Status::Scanning)
                    });
                    (done, ())
                });
                Plan {
                    painted: true,
                    focus: false,
                    visible: None,
                }
            }
            "hidden" => {
                *last_force = c.control.force();
                c.control.set(Force::Other);
                Plan {
                    visible: Some(false),
                    ..plain
                }
            }
            "shown-again" => {
                c.control.set(*last_force);
                Plan {
                    visible: Some(true),
                    ..plain
                }
            }
            s if s.starts_with("anchor-") => {
                settings(state, json!({"spirit_anchor": &s["anchor-".len()..]}));
                plain
            }
            "language-zh" => {
                settings(state, json!({"ui_language": "zh-TW"}));
                plain
            }
            "language-en" => {
                settings(state, json!({"ui_language": "en"}));
                plain
            }
            "focus" => {
                let _ = lock(state).open_item(smoke::ITEM_RARE);
                sleep(300);
                let _ = lock(state).hotkey_slot_pressed(HotkeySlot::Focus);
                // the page competes for the state lock while the focus call runs
                BURST_FROM.store(GET_VIEW.load(Ordering::Relaxed), Ordering::Relaxed);
                let _ = w.eval(
                    "for (let i = 0; i < 50; i++) { window.__TAURI__.core.invoke('get_view').catch(() => {}); }",
                );
                Plan {
                    painted: false,
                    focus: true,
                    visible: Some(true),
                }
            }
            "focus-restored" => {
                let focused =
                    lock(state).focus_state() == appraiser_shell::focus::FocusState::Panel;
                if focused {
                    let _ = lock(state).hotkey_slot_pressed(HotkeySlot::Focus);
                }
                let _ = app;
                plain
            }
            _ => plain,
        }
    }

    fn ask_painted(w: &WebviewWindow, token: u64) {
        let _ = w.eval(format!(
            "requestAnimationFrame(() => requestAnimationFrame(() => {{ document.title = 'SMOKE-PAINTED {token}'; }}))"
        ));
    }

    fn run_step(
        step: &str,
        app: &AppHandle,
        state: &Arc<Mutex<AppState>>,
        c: &Ctx,
        token: &mut u64,
        last_force: &mut Force,
    ) -> StepRecord {
        let started = now();
        let fail = |why: String| StepRecord {
            name: step.to_string(),
            pass: false,
            ms: now() - started,
            checks: vec![Check {
                name: "setup".into(),
                pass: false,
                gating: true,
                detail: why,
            }],
        };
        let Some(w) = app.get_webview_window("spirit") else {
            return fail("no spirit window".into());
        };
        let Some(&hwnd) = super::super::SPIRIT_HWND.get() else {
            return fail("no spirit window handle".into());
        };
        if step == "startup" {
            // the decoy in front, or the classification injected (binding edits 3 and 4)
            let (seen, _, _) =
                poll_until(&now, &sleep, smoke::DECOY_WAIT_MS, smoke::POLL_MS, || {
                    (c.control.real_game_seen(), ())
                });
            if !seen {
                c.control.set(Force::Game);
                *last_force = Force::Game;
                let held = own_front(app, appraiser_smoke::foreground());
                if let Some(r) = REPORT.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                    r.notes.push(format!(
                        "decoy not classified as the game; the real foreground was: {} ({held})",
                        c.control.last_real()
                    ));
                }
            }
        }
        if step == "quit" {
            return StepRecord {
                name: step.into(),
                pass: true,
                ms: 0,
                checks: Vec::new(),
            };
        }
        let placed_before = placed_lines(c);
        let plan = act(step, app, &w, hwnd, state, c, last_force);
        if plan.painted {
            *token += 1;
            ask_painted(&w, *token);
        }
        let want = *token;
        let mut last_ask = now();
        let deadline = smoke::deadline_ms(step);
        let (ok, (obs, exp), _) = poll_until(&now, &sleep, deadline, smoke::POLL_MS, || {
            let frame = lock(state).spirit_frame();
            let Some(f) = frame else {
                return (false, (Observed::default(), None));
            };
            let mut o = observe(hwnd);
            if plan.painted {
                let got = PAINTED.load(Ordering::Relaxed) >= want;
                o.painted = Some(got);
                if !got && now() - last_ask > 1000 {
                    ask_painted(&w, want);
                    last_ask = now();
                }
            }
            let e = Expected::from_frame(&f, plan.focus);
            let mut cs = checks(&o, &e);
            if plan.focus {
                cs.push(focus_check(&o, state, strict_focus(c)));
            }
            if let Some(v) = plan.visible {
                cs.push(state_visible(f.visible, v));
            }
            (passed(&cs), (o, Some(e)))
        });
        let Some(exp) = exp else {
            return fail("the spirit does not present".into());
        };
        let mut obs = obs;
        obs.tao_visible = w.is_visible().ok();
        let strict = strict_focus(c);
        let mut cs = checks(&obs, &exp);
        if plan.focus {
            cs.push(focus_check(&obs, state, strict));
            // every call of the page's burst arrives
            let from = BURST_FROM.load(Ordering::Relaxed);
            let (_, got, _) = poll_until(&now, &sleep, 2_000, smoke::POLL_MS, || {
                let got = GET_VIEW.load(Ordering::Relaxed).saturating_sub(from);
                (got >= BURST, got)
            });
            cs.push(burst(got, BURST));
        }
        // the game keeps the foreground after start-up, and gets it back after Ctrl+F1's
        // second press
        if step == "startup" || step == "focus-restored" {
            let fg = appraiser_smoke::foreground();
            let is_decoy = c.decoy_hwnd != 0 && fg == c.decoy_hwnd;
            let holder = if is_decoy {
                "the decoy".to_string()
            } else {
                own_front(app, fg)
            };
            let mut k = game_keeps_front(is_decoy, &holder);
            k.gating = step == "startup" || strict;
            cs.push(k);
        }
        if let Some(v) = plan.visible {
            cs.push(state_visible(exp.visible, v));
        }
        if ok {
            // no resize loop: the last three samples agree
            let mut samples = Vec::new();
            for i in 0..smoke::STABLE_MAX_SAMPLES {
                if i > 0 {
                    sleep(smoke::STABLE_SAMPLE_MS);
                }
                samples.push(observe(hwnd).rect);
                if stable(&samples).pass {
                    break;
                }
            }
            cs.push(stable(&samples));
            // the pixels, once the window has settled
            cs.extend(pixels(hwnd, state));
        }
        cs.push(placed_again(placed_lines(c).saturating_sub(placed_before)));
        if step == "reward" {
            cs.extend(smoke::reward_checks(lock(state).reward()));
        }
        if step == "holdings" {
            cs.extend(smoke::holdings_checks(lock(state).reward()));
        }
        StepRecord {
            name: step.to_string(),
            pass: passed(&cs),
            ms: now() - started,
            checks: cs,
        }
    }

    /// The decoy is the real game in front (not injected): Ctrl+F1 must then take the foreground.
    fn strict_focus(c: &Ctx) -> bool {
        c.decoy_hwnd != 0 && c.control.real_game_seen() && !c.control.injected()
    }

    /// "placed again" lines in the log so far.
    fn placed_lines(c: &Ctx) -> usize {
        std::fs::read_to_string(c.out.join("settings").join("tray.log"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.contains("placed again"))
            .count()
    }

    /// Ctrl+F1: with the real decoy in front the spirit must take the foreground; with an injected
    /// game a refusal is allowed if it resets the focus state (never a stuck state).
    fn focus_check(o: &Observed, state: &Arc<Mutex<AppState>>, strict: bool) -> Check {
        let focused = lock(state).focus_state() == appraiser_shell::focus::FocusState::Panel;
        let ok = o.foreground_is_spirit || (!strict && !focused);
        Check {
            name: "focus".into(),
            pass: ok,
            gating: true,
            detail: format!(
                "spirit in front {}, focus state {}",
                o.foreground_is_spirit,
                if focused { "panel" } else { "game" }
            ),
        }
    }

    fn state_visible(got: bool, want: bool) -> Check {
        Check {
            name: "state visible".into(),
            pass: got == want,
            gating: true,
            detail: format!("the state's spirit visible {got}, wanted {want}"),
        }
    }

    /// The pixels against a fresh frame and a fresh look at the window (both after the settling
    /// samples), so a state that changed meanwhile is not checked against an old expectation.
    fn pixels(hwnd: isize, state: &Arc<Mutex<AppState>>) -> Vec<Check> {
        let Some(f) = lock(state).spirit_frame() else {
            return Vec::new();
        };
        let o = observe(hwnd);
        let window = o.rect.unwrap_or(f.rect);
        let visible = f.visible && o.visible;
        let m = smoke::CAPTURE_MARGIN;
        let area = appraiser_smoke::Bounds {
            left: window.left - m,
            top: window.top - m,
            right: window.right + m,
            bottom: window.bottom + m,
        };
        let Some(px) = appraiser_smoke::capture(area) else {
            return vec![Check {
                name: "capture".into(),
                pass: false,
                gating: false,
                detail: "capture unavailable: the screen could not be read".into(),
            }];
        };
        let img = Image {
            origin: Point {
                x: area.left,
                y: area.top,
            },
            width: area.right - area.left,
            height: area.bottom - area.top,
            px,
        };
        pixel_checks(&img, window, &f.region, visible, appraiser_smoke::DECOY_RGB)
    }

    fn sequence(app: AppHandle, state: Arc<Mutex<AppState>>) {
        let Some(c) = CTX.get() else {
            return;
        };
        let mut token = 0u64;
        let mut last_force = Force::Real;
        for step in smoke::steps(c.fault) {
            if let Some(w) = WATCH.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                w.start_step(step, now());
            }
            let rec = run_step(step, &app, &state, c, &mut token, &mut last_force);
            let failed = !rec.pass;
            let mut g = REPORT.lock().unwrap_or_else(|e| e.into_inner());
            let r = g.get_or_insert_with(Report::default);
            r.record(rec);
            r.foreground = if c.control.injected() || !c.control.real_game_seen() {
                "injected".into()
            } else {
                "decoy".into()
            };
            if failed || step == "quit" {
                let r = r.clone();
                drop(g);
                finish(&r);
            }
        }
    }
}
