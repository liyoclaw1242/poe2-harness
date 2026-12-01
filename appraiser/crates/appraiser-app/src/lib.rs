//! The tray application's state and its pricing worker. The binary `appraiser-tray` wires this
//! to Tauri, the tray and the platform; tests drive it with a fake platform and mocks.

pub mod bridge;
pub mod catalog;
pub mod dev;
pub mod hub;
pub mod icon;
pub mod nav;
pub mod winspec;
pub mod worker;

use appraiser_core::exchange;
use appraiser_core::item::parse;
use appraiser_core::link::site_for;
use appraiser_core::ninja;
use appraiser_core::price::summarize;
use appraiser_core::query::{QueryOptions, Realm};
use appraiser_net::Transport;
use appraiser_shell::background::{load_background, Background};
use appraiser_shell::capture::{Capture, CaptureOutcome};
use appraiser_shell::focus::{Focus, FocusEffect, FocusState};
use appraiser_shell::hotkeys::{HotkeySet, HotkeySlot, FOREGROUND_CHECK_MS};
use appraiser_shell::localhost::LocalServer;
use appraiser_shell::log::{Log, LogCategory, LogLevel};
use appraiser_shell::model::{
    open_plan, ErrorState, NinjaRequest, PanelAction, PanelEffect, PanelModel, PanelSession,
    PriceBlock, PriceKind, RateState,
};
use appraiser_shell::overlay::{place, Overlay, PanelMode, OPEN_CHECK_MS};
use appraiser_shell::platform::Platform;
use appraiser_shell::settings::{self, parse_hotkey, Settings};
use catalog::Catalog;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use worker::{Event, FailKind, Job, WorkerHandle};

/// Builds an HTTP transport; called by the worker only when it first sends a request.
pub type TransportFactory = Arc<dyn Fn() -> Result<Box<dyn Transport>, String> + Send + Sync>;

/// Everything the application state needs from outside.
pub struct AppConfig {
    pub settings_dir: PathBuf,
    pub cache_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub transport: TransportFactory,
    pub clock: Arc<dyn appraiser_net::Clock>,
    /// Loopback overrides for tests.
    pub trade_base: Option<String>,
    pub ninja_base: Option<String>,
}

/// The shell's clock over the network crate's clock.
struct ShellClock(Arc<dyn appraiser_net::Clock>);

impl appraiser_shell::platform::Clock for ShellClock {
    fn now_ms(&self) -> u64 {
        self.0.now_ms()
    }
    fn sleep_ms(&self, ms: u64) {
        self.0.sleep_ms(ms)
    }
}

/// B6-3: what the panel says when the copy key could not be sent.
pub const INPUT_BLOCKED_TEXT: &str = "The copy key could not be sent. Security software or a game running as administrator can block it.";
/// SH4: what the panel says when no item was under the cursor.
pub const NO_ITEM_TEXT: &str = "No item was under the cursor.";

/// Default panel height used to place it before the first frame.
pub const PANEL_HEIGHT: i32 = 560;

/// The result of starting the tray (B7).
pub enum Startup {
    Running(Box<AppState>, std::fs::File),
    AlreadyRunning,
}

/// The instance lock in the settings folder (B7-1).
pub const INSTANCE_LOCK: &str = "tray.lock";

/// Starts the tray (B7): takes an exclusive, non-blocking lock on `tray.lock` in the settings
/// folder and holds it in the returned file; a second start gets `AlreadyRunning` before any
/// platform is created, any hotkey registered, any window opened or any log written.
pub fn startup(cfg: AppConfig, make_platform: impl FnOnce() -> Box<dyn Platform>) -> Startup {
    let _ = std::fs::create_dir_all(&cfg.settings_dir);
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(cfg.settings_dir.join(INSTANCE_LOCK));
    let Ok(lock) = lock else {
        return Startup::AlreadyRunning;
    };
    if lock.try_lock().is_err() {
        return Startup::AlreadyRunning;
    }
    Startup::Running(Box::new(AppState::new(cfg, make_platform())), lock)
}

/// What the binary does with its windows after a state change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowRequest {
    /// Make the panel focusable and focus it (FT2).
    FocusPanel,
    /// Give up focus and restore the panel's no-activate style (FT2).
    RestoreNoActivate,
    OpenMenu,
    CloseMenu,
    /// Show and focus one of the ordinary windows (`paste`, `settings`, `log`).
    Show(&'static str),
}

pub struct AppState {
    cfg: AppConfig,
    settings: Settings,
    hotkeys: HotkeySet,
    focus: Focus,
    menu_open: bool,
    requests: Vec<WindowRequest>,
    hub: hub::SharedHub,
    seen_generation: u64,
    /// Fields that take effect after a restart keep their start values here (RB4).
    realm_at_start: String,
    mode_at_start: PanelMode,
    localhost_allowed: bool,
    server: Option<LocalServer>,
    log: Log,
    background: Option<String>,
    /// The last capture's message when no panel shows it (B6-3, SH4).
    message: Option<String>,
    first_launch: bool,
    /// A panel that could not be parsed yet (B2-2): its model and the item text.
    placeholder: Option<(PanelModel, String)>,
    platform: Box<dyn Platform>,
    capture: Capture,
    overlay: Overlay,
    notes: Vec<String>,
    catalogs: HashMap<&'static str, Catalog>,
    session: Option<PanelSession>,
    session_id: u64,
    ninja_request: Option<NinjaRequest>,
    currency: Option<ninja::ExchangeOverview>,
    exchange_body: Option<String>,
    exchange_pair: Option<(String, String)>,
    worker: Option<WorkerHandle>,
    pending: usize,
    last_foreground_check: u64,
    last_overlay_check: u64,
    rate_log: Vec<(RateState, usize)>,
    leagues: Vec<String>,
    opened: Vec<String>,
}

impl AppState {
    /// Builds the state. Sends nothing (PM8).
    pub fn new(cfg: AppConfig, platform: Box<dyn Platform>) -> AppState {
        let first_launch = !cfg.settings_dir.join(settings::SETTINGS_FILE).exists();
        let loaded = settings::load(&cfg.settings_dir);
        let mode = if loaded.settings.panel_mode == "window" {
            PanelMode::Window
        } else {
            PanelMode::Overlay
        };
        let mut overlay = Overlay::default();
        overlay.set_mode(mode);
        let now = cfg.clock.now_ms();
        let log = Log::open(
            &cfg.settings_dir.join("tray.log"),
            LogLevel::parse(&loaded.settings.log_level),
            now,
        );
        let hub = hub::SharedHub::new(
            cfg.settings_dir.clone(),
            cfg.cache_dir.clone(),
            loaded.settings.clone(),
        );
        let mut app = AppState {
            hotkeys: HotkeySet::new(
                loaded.hotkey.clone(),
                loaded.locked_hotkey.clone(),
                loaded.focus_hotkey.clone(),
            ),
            focus: Focus::default(),
            menu_open: false,
            requests: Vec::new(),
            hub,
            seen_generation: 0,
            realm_at_start: loaded.settings.realm.clone(),
            mode_at_start: mode,
            localhost_allowed: loaded.settings.localhost,
            server: None,
            log,
            background: None,
            message: None,
            first_launch: false,
            placeholder: None,
            settings: loaded.settings,
            notes: loaded.warnings,
            cfg,
            platform,
            capture: Capture::new(),
            overlay,
            catalogs: HashMap::new(),
            session: None,
            session_id: 0,
            ninja_request: None,
            currency: None,
            exchange_body: None,
            exchange_pair: None,
            worker: None,
            pending: 0,
            last_foreground_check: 0,
            last_overlay_check: 0,
            rate_log: Vec::new(),
            leagues: Vec::new(),
            opened: Vec::new(),
        };
        app.leagues = app
            .hub
            .lock()
            .leagues
            .get(&app.realm_at_start)
            .cloned()
            .unwrap_or_default();
        app.load_background();
        app.log(LogCategory::Settings, "started");
        app.first_launch = first_launch;
        if first_launch {
            // B1-4: the settings window opens once; nothing is requested
            app.requests.push(WindowRequest::Show("settings"));
        }
        app
    }

    fn log(&mut self, cat: LogCategory, text: &str) {
        let now = self.cfg.clock.now_ms();
        self.log.log(now, cat, text);
    }

    fn load_background(&mut self) {
        self.background = None;
        if !self.settings.background {
            return;
        }
        match load_background(&self.cfg.settings_dir) {
            Background::Image(url) => self.background = Some(url),
            Background::None => {}
            Background::Rejected(note) => {
                self.log(LogCategory::Error, &note);
                if !self.notes.contains(&note) {
                    self.notes.push(note);
                }
            }
        }
    }

    /// Adopts settings changed through the hub (settings window or localhost page): hotkeys
    /// re-register at once, appearance reaches the view, an open panel is rebuilt for a new
    /// league; realm, panel mode and the localhost switch wait for a restart (RB4).
    fn sync_settings(&mut self) {
        let (generation, mut fresh, changed, leagues) = {
            let mut h = self.hub.lock();
            if h.generation == self.seen_generation {
                return;
            }
            (
                h.generation,
                h.settings.clone(),
                std::mem::take(&mut h.changed),
                h.leagues
                    .get(&self.realm_at_start)
                    .cloned()
                    .unwrap_or_default(),
            )
        };
        self.seen_generation = generation;
        self.leagues = leagues;
        fresh.realm = self.realm_at_start.clone();
        fresh.panel_mode = self.settings.panel_mode.clone();
        fresh.localhost = self.localhost_allowed;
        let old = std::mem::replace(&mut self.settings, fresh);
        if changed.iter().any(|c| c != "panel_pos") {
            let mut names = changed.clone();
            names.retain(|c| c != "panel_pos");
            names.dedup();
            self.log(
                LogCategory::Settings,
                &format!("settings changed: {}", names.join(", ")),
            );
        }
        let slot_text = |s: &Settings, slot: HotkeySlot| match slot {
            HotkeySlot::Price => s.hotkey.clone(),
            HotkeySlot::Locked => s.locked_hotkey.clone(),
            HotkeySlot::Focus => s.focus_hotkey.clone(),
        };
        for slot in [HotkeySlot::Price, HotkeySlot::Locked, HotkeySlot::Focus] {
            let (a, b) = (slot_text(&old, slot), slot_text(&self.settings, slot));
            if a != b {
                let hk = parse_hotkey(&b).ok();
                self.hotkeys.rebind(slot, hk, self.platform.as_mut());
                self.log(LogCategory::Hotkey, &format!("{slot:?} hotkey rebound"));
            }
        }
        self.log
            .set_level(LogLevel::parse(&self.settings.log_level));
        if old.background != self.settings.background
            || changed.iter().any(|c| c.starts_with("background"))
        {
            self.load_background();
        }
        let realm = self.realm_at_start.clone();
        if old.leagues.get(&realm) != self.settings.leagues.get(&realm) {
            if let Some(text) = self.session.as_ref().map(|s| s.item_text().to_string()) {
                let locked = self.overlay.is_locked();
                let rect = self.overlay.rect();
                if self.open_text(&text).is_ok() && locked {
                    if let Some(r) = rect {
                        self.overlay.open_locked(r);
                    }
                }
            }
        }
    }

    /// A settings patch from the settings window (RB): the changed field names and those that
    /// wait for a restart, or the field errors.
    pub fn set_settings(
        &mut self,
        patch: &serde_json::Value,
    ) -> Result<Vec<String>, Vec<appraiser_shell::patch::FieldError>> {
        let r = self.hub.apply(patch);
        self.sync_settings();
        r
    }

    /// The settings view (UI12, RB).
    pub fn settings_view(&self) -> serde_json::Value {
        let mut v = self.hub.view(&self.notes);
        v["first_launch"] = serde_json::json!(self.first_launch);
        v
    }

    /// Stored league lists per realm.
    pub fn stored_leagues(&self, realm: &str) -> Vec<String> {
        self.hub
            .lock()
            .leagues
            .get(realm)
            .cloned()
            .unwrap_or_default()
    }

    /// Requests for the binary's windows since the last call.
    pub fn take_window_requests(&mut self) -> Vec<WindowRequest> {
        std::mem::take(&mut self.requests)
    }

    pub fn request_window(&mut self, r: WindowRequest) {
        self.requests.push(r);
    }

    pub fn focus_state(&self) -> FocusState {
        self.focus.state()
    }

    pub fn menu_is_open(&self) -> bool {
        self.menu_open
    }

    pub fn panel_locked(&self) -> bool {
        self.overlay.is_locked()
    }

    /// The panel mode in force (LK5; a change waits for a restart).
    pub fn panel_mode(&self) -> PanelMode {
        self.mode_at_start
    }

    pub fn background(&self) -> Option<&str> {
        self.background.as_deref()
    }

    fn apply_focus_effect(&mut self, e: FocusEffect) {
        match e {
            FocusEffect::Nothing => {}
            FocusEffect::FocusPanel => self.requests.push(WindowRequest::FocusPanel),
            FocusEffect::RestoreNoActivate => self.requests.push(WindowRequest::RestoreNoActivate),
            FocusEffect::ClosePanel => {
                self.requests.push(WindowRequest::RestoreNoActivate);
                self.overlay.close();
                self.close_session();
            }
            FocusEffect::OpenMenu => {
                self.menu_open = true;
                self.requests.push(WindowRequest::OpenMenu);
            }
            FocusEffect::CloseMenu => {
                self.menu_open = false;
                self.requests.push(WindowRequest::CloseMenu);
            }
        }
    }

    /// The focus hotkey (FT1).
    pub fn focus_toggle(&mut self) -> FocusEffect {
        let e = self
            .focus
            .toggle(self.session.is_some(), self.platform.as_mut());
        self.log(LogCategory::Hotkey, &format!("focus toggle: {e:?}"));
        self.apply_focus_effect(e);
        e
    }

    /// Esc in the focused panel or menu (FT2, LK1, FM1).
    pub fn escape(&mut self) {
        let locked = self.overlay.is_locked();
        let e = self.focus.escape(locked, self.platform.as_mut());
        if e == FocusEffect::Nothing && self.session.is_some() {
            self.overlay.close();
            self.close_session();
        }
        self.apply_focus_effect(e);
    }

    /// The menu lost focus or closed itself (FM1).
    pub fn menu_closed(&mut self) {
        if self.menu_open {
            self.menu_open = false;
            self.focus.menu_closed(self.platform.as_mut());
            self.requests.push(WindowRequest::CloseMenu);
        }
    }

    /// A timing or window event from the binary, for the log (OW2: hotkey to panel shown).
    pub fn log_event(&mut self, cat: LogCategory, text: &str) {
        self.log(cat, text);
    }

    /// Tray menu: Reload data (B3-3): the catalog is rebuilt and an open panel's item parsed
    /// again. No request.
    pub fn reload_data(&mut self) {
        self.catalogs.clear();
        self.log(LogCategory::Settings, "data reloaded");
        self.reparse_open_item();
    }

    fn reparse_open_item(&mut self) {
        let text = self
            .session
            .as_ref()
            .map(|s| s.item_text().to_string())
            .or_else(|| self.placeholder.as_ref().map(|p| p.1.clone()));
        if let Some(t) = text {
            let locked = self.overlay.is_locked();
            let rect = self.overlay.rect();
            let _ = self.open_text(&t);
            if locked {
                if let Some(r) = rect {
                    self.overlay.open_locked(r);
                }
            }
        }
    }

    /// The league in force for the current realm, when it can be used (B1-2): not empty, and in
    /// the realm's stored list when one is stored.
    fn usable_league(&self) -> Option<String> {
        let realm = &self.realm_at_start;
        let l = self.settings.leagues.get(realm)?.trim().to_string();
        if l.is_empty() {
            return None;
        }
        let stored = self.stored_leagues(realm);
        (stored.is_empty() || stored.contains(&l)).then_some(l)
    }

    pub fn first_launch(&self) -> bool {
        self.first_launch
    }

    /// The last capture's message (B6-3).
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// B1-3: a league chosen in the panel, from the stored list of the current realm; the item
    /// is then priced by the PM2 rules as if just opened.
    pub fn choose_league(&mut self, league: &str) -> Result<(), String> {
        let realm = self.realm_at_start.clone();
        if !self.stored_leagues(&realm).iter().any(|l| l == league) {
            return Err(format!("'{league}' is not in the stored league list"));
        }
        self.set_settings(&serde_json::json!({"leagues": {realm: league}}))
            .map(|_| ())
            .map_err(|e| {
                e.iter()
                    .map(|f| f.message.clone())
                    .collect::<Vec<_>>()
                    .join("; ")
            })?;
        if self
            .session
            .as_ref()
            .is_some_and(|s| s.model().error == Some(ErrorState::NeedLeague))
        {
            self.reparse_open_item();
        }
        Ok(())
    }

    /// B2-3: the three data GETs of DR1 for a realm through the worker; only when asked.
    pub fn refresh_data(&mut self, realm: &str) -> Result<(), String> {
        if realm != "intl" && realm != "tw" {
            return Err(format!("unknown realm {realm}"));
        }
        let r = appraiser_core::query::parse_realm(realm).map_err(|e| e.to_string())?;
        let base = self
            .cfg
            .trade_base
            .clone()
            .unwrap_or_else(|| site_for(r).to_string());
        self.log(LogCategory::Net, &format!("refresh data for {realm}"));
        self.submit(Job::RefreshData {
            base,
            realm: realm.to_string(),
        });
        Ok(())
    }

    /// Opens the settings folder (W4-2, RA3): only that folder, checked by the opener.
    pub fn open_settings_folder(&mut self) {
        let dir = self.cfg.settings_dir.clone();
        let _ = std::fs::create_dir_all(&dir);
        if appraiser_shell::opener::folder_openable(&dir, &self.cfg.settings_dir) {
            if let Err(e) = self.platform.open_folder(&dir) {
                self.log(
                    LogCategory::Error,
                    &format!("settings folder not opened: {e}"),
                );
            }
        }
    }

    /// The panel's pin control (LK2).
    pub fn pin(&mut self) {
        self.overlay.pin();
    }

    /// The panel's return-to-game control.
    pub fn focus_game(&mut self) {
        let e = self.focus.focus_game(self.platform.as_mut());
        self.apply_focus_effect(e);
    }

    /// The panel's header was dragged (LK4): clamped, remembered per mode.
    pub fn drag_to(&mut self, x: f64, y: f64) -> Option<appraiser_shell::platform::Rect> {
        let r = self.overlay.drag_to(x, y, self.platform.as_ref())?;
        let mode = match self.mode_at_start {
            PanelMode::Overlay => "overlay",
            PanelMode::Window => "window",
        };
        let _ = self
            .hub
            .apply(&serde_json::json!({"panel_pos": {mode: [r.left, r.top]}}));
        self.sync_settings();
        Some(r)
    }

    /// Opens the floating menu (FM1); it sends nothing (FM3).
    pub fn open_menu(&mut self) -> serde_json::Value {
        if !self.menu_open {
            self.menu_open = true;
            self.requests.push(WindowRequest::OpenMenu);
        }
        bridge::get_view(self)
    }

    /// The divine-to-exalted rate and its 7-day change from the poe.ninja cache file only.
    pub fn cached_divine_rate(&self) -> Option<String> {
        let league = self.settings.leagues.get(&self.realm_at_start)?;
        let p = self
            .cfg
            .cache_dir
            .as_ref()?
            .join("ninja")
            .join("poe2")
            .join(appraiser_core::link::percent_encode(league))
            .join("Currency.json");
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
        let ov = ninja::parse_exchange_overview(&v["response"].to_string()).ok()?;
        let q = ninja::currency_quote(&ov, "divine", None)?;
        let ex = q.rate_exalted?.0;
        let mut line = format!("1 divine = {} exalted", fmt(ex));
        if let Some(c) = q.change_pct {
            line.push_str(&format!(
                " ({:+}% over 7 days)",
                fmt(c.0).parse::<f64>().unwrap_or(c.0)
            ));
        }
        Some(line)
    }

    /// Log lines in the ring, filtered (LG3).
    pub fn log_lines(&self, cat: Option<LogCategory>, text: &str) -> Vec<String> {
        self.log.lines(cat, text)
    }

    /// Starts the localhost settings page and opens it in the browser (LH, C4-1). Returns
    /// whether it runs; never the token or the URL.
    pub fn localhost_start(&mut self) -> Result<bool, String> {
        if !self.localhost_allowed {
            return Err("the localhost page is off; turn it on in the settings and restart".into());
        }
        if self.server.as_ref().is_some_and(|s| s.is_running()) {
            return Ok(true);
        }
        let server = LocalServer::start(
            Arc::new(hub::HubApi(self.hub.clone())),
            Arc::new(ShellClock(self.cfg.clock.clone())),
            hub::local_page_files(),
        )
        .map_err(|e| format!("the localhost page could not start: {e}"))?;
        appraiser_shell::opener::set_local_page(Some(server.page()));
        let port = server.local_addr().port();
        self.server = Some(server);
        self.log(
            LogCategory::Settings,
            &format!("localhost page started on port {port}"),
        );
        if let Some(url) = appraiser_shell::opener::local_page_url() {
            if appraiser_shell::opener::url_openable(&url) && self.platform.open_url(&url).is_ok() {
                // N3: the app keeps only the scheme and host of the local page
                self.opened.push("http://127.0.0.1".to_string());
            }
        }
        Ok(true)
    }

    pub fn localhost_stop(&mut self) {
        if let Some(s) = self.server.take() {
            s.stop();
            appraiser_shell::opener::set_local_page(None);
            self.log(LogCategory::Settings, "localhost page stopped");
        }
    }

    pub fn localhost_running(&self) -> bool {
        self.server.as_ref().is_some_and(|s| s.is_running())
    }

    fn now(&self) -> u64 {
        self.cfg.clock.now_ms()
    }

    fn realm(&self) -> Realm {
        appraiser_core::query::parse_realm(&self.realm_at_start).unwrap_or(Realm::Intl)
    }

    fn trade_base(&self) -> String {
        self.cfg
            .trade_base
            .clone()
            .unwrap_or_else(|| site_for(self.realm()).to_string())
    }

    /// poe.ninja on intl only; never against a test trade site without a test poe.ninja.
    fn ninja_ok(&self) -> bool {
        self.realm() == Realm::Intl
            && (self.cfg.trade_base.is_none() || self.cfg.ninja_base.is_some())
    }

    fn submit(&mut self, job: Job) {
        if self.worker.is_none() {
            self.worker = Some(worker::spawn(
                self.cfg.transport.clone(),
                self.cfg.clock.clone(),
                self.cfg.ninja_base.clone(),
                self.cfg.cache_dir.clone(),
            ));
        }
        if let Some(w) = &self.worker {
            w.submit(job);
            self.pending += 1;
        }
    }

    fn log_rate(&mut self, r: RateState) {
        let sent = self.requests_sent();
        if let Some(s) = self.session.as_mut() {
            s.set_rate(r);
        }
        self.rate_log.push((r, sent));
    }

    /// Timers and worker results; never blocks.
    pub fn tick(&mut self) {
        let now = self.now();
        if now.saturating_sub(self.last_foreground_check) >= FOREGROUND_CHECK_MS {
            self.last_foreground_check = now;
            self.hotkeys.tick(self.platform.as_mut());
            self.focus.note_foreground(self.platform.as_ref());
        }
        // OV3; LK3 and LK5: no key-state read for a locked panel or in window mode
        if self.overlay.needs_checks()
            && self.focus.state() != FocusState::Panel
            && now.saturating_sub(self.last_overlay_check) >= OPEN_CHECK_MS
        {
            self.last_overlay_check = now;
            if self.overlay.watch(self.platform.as_ref()).is_some() {
                self.close_session();
            }
        }
        self.sync_settings();
        if self.server.as_ref().is_some_and(|s| !s.is_running()) {
            self.server = None;
            appraiser_shell::opener::set_local_page(None);
            self.log(
                LogCategory::Settings,
                "localhost page stopped after 10 idle minutes",
            );
        }
        while let Some(ev) = self.worker.as_ref().and_then(|w| w.poll()) {
            self.on_event(ev);
        }
    }

    fn on_event(&mut self, ev: Event) {
        let current = self.session_id;
        match ev {
            Event::Done { .. } => self.pending = self.pending.saturating_sub(1),
            Event::DataRefreshed { realm, error } => match error {
                None => {
                    self.log(LogCategory::Net, &format!("data for {realm} refreshed"));
                    // B3-1: the catalog is rebuilt before the next parse
                    self.catalogs.clear();
                    self.reparse_open_item();
                }
                Some(e) => {
                    self.log(
                        LogCategory::Error,
                        &format!("data refresh for {realm} failed: {e}"),
                    );
                    if let Some(p) = self.placeholder.as_mut() {
                        p.0.notes.push(format!("Download failed: {e}"));
                    } else {
                        self.message = Some(format!("Download failed: {e}"));
                    }
                }
            },
            Event::Leagues(l) => {
                self.log(LogCategory::Net, &format!("{} leagues fetched", l.len()));
                let realm = self.realm_at_start.clone();
                self.hub.store_leagues(&realm, l.clone());
                self.leagues = l;
            }
            Event::Request { line, headers } => {
                self.log(LogCategory::Net, &line);
                let now = self.cfg.clock.now_ms();
                self.log
                    .verbose(now, LogCategory::Net, &format!("{line} {headers}"));
            }
            Event::Waiting {
                session,
                until_ms,
                sent,
            } if session == current => {
                if let Some(s) = self.session.as_mut() {
                    s.set_rate(RateState::Waiting {
                        deadline_ms: until_ms,
                    });
                }
                self.rate_log.push((
                    RateState::Waiting {
                        deadline_ms: until_ms,
                    },
                    sent,
                ));
            }
            Event::Searched {
                session,
                id,
                total,
                listings,
            } if session == current => {
                let summary = summarize(&listings, (self.now() / 1000) as i64);
                let mut lines = vec![format!(
                    "{} listings fetched of {total} found ({})",
                    listings.len(),
                    summary.note
                )];
                for c in &summary.currencies {
                    let tail = match (&c.median, &c.label) {
                        (Some(m), _) => format!("median {}", fmt(m.0)),
                        (None, Some(l)) => l.clone(),
                        _ => String::new(),
                    };
                    lines.push(format!(
                        "{}: {} listings, lowest {}, {tail}",
                        c.currency,
                        c.count,
                        fmt(c.lowest.0)
                    ));
                }
                if summary.unpriced > 0 {
                    lines.push(format!("without price: {}", summary.unpriced));
                }
                self.log(
                    LogCategory::Price,
                    &format!(
                        "search done: {} listings fetched of {total} found",
                        listings.len()
                    ),
                );
                let converted = self
                    .currency
                    .as_ref()
                    .and_then(|ov| ninja::convert(&listings, ov));
                if let Some(s) = self.session.as_mut() {
                    s.set_search_id(id);
                    s.set_error(None);
                    s.push_price(PriceBlock {
                        kind: PriceKind::Listings,
                        lines,
                    });
                    if let Some(c) = converted {
                        let mut l = format!("lowest {} exalted", fmt(c.lowest_exalted.0));
                        if let Some(m) = c.median_exalted {
                            l.push_str(&format!(", median {} exalted", fmt(m.0)));
                        }
                        s.push_price(PriceBlock {
                            kind: PriceKind::Converted,
                            lines: vec![l],
                        });
                    }
                }
                self.log_rate(RateState::Idle);
            }
            Event::ExchangeBody { session, body } if session == current => {
                self.exchange_body = Some(body);
                self.show_exchange();
                self.log_rate(RateState::Idle);
            }
            Event::NinjaBody {
                session,
                kind,
                body,
                exchange,
            } => {
                if exchange && kind == "Currency" {
                    self.currency = ninja::parse_exchange_overview(&body).ok();
                }
                if session == current {
                    self.show_ninja(&kind, &body, exchange);
                    if self.exchange_body.is_some() {
                        self.show_exchange();
                    }
                }
            }
            Event::Failed {
                session,
                error,
                kind,
                retry_after_s,
                ninja,
            } if session == current => {
                if ninja {
                    if let Some(s) = self.session.as_mut() {
                        s.add_note(format!("poe.ninja: {error}"));
                    }
                    return;
                }
                let link = self
                    .session
                    .as_ref()
                    .map(|s| s.model().trade_link.clone())
                    .unwrap_or_default();
                let state = match kind {
                    FailKind::Challenge => Some(ErrorState::Challenge {
                        message: error,
                        link,
                    }),
                    FailKind::InvalidLimit => Some(ErrorState::InvalidLimit(error)),
                    FailKind::Network => Some(ErrorState::Network(error)),
                    FailKind::RateLimited => {
                        let until = self.now() + retry_after_s.unwrap_or(60) * 1000;
                        self.log_rate(RateState::Blocked { until_ms: until });
                        None
                    }
                    FailKind::Other => Some(ErrorState::Network(error)),
                };
                if let (Some(e), Some(s)) = (state, self.session.as_mut()) {
                    s.set_error(Some(e));
                    s.set_rate(RateState::Idle);
                    self.rate_log.push((RateState::Idle, 0));
                }
            }
            _ => {}
        }
    }

    fn show_ninja(&mut self, kind: &str, body: &str, exchange: bool) {
        let Some(req) = self.ninja_request.clone() else {
            return;
        };
        let line = match (&req, exchange) {
            (
                NinjaRequest::Items {
                    kind: k,
                    name,
                    base,
                },
                false,
            ) if k == kind => {
                let primary = ninja::overview_primary(body).unwrap_or_else(|| "divine".into());
                ninja::parse_item_overview(body).ok().map(|items| {
                    match items
                        .iter()
                        .find(|i| &i.name == name && (base.is_none() || i.base_type == *base))
                    {
                        Some(i) => {
                            let mut s = format!("{} {primary}", fmt(i.price));
                            if let Some(c) = i.count {
                                s.push_str(&format!(" ({c} listings)"));
                            }
                            if i.low_confidence {
                                s.push_str(", low confidence");
                            }
                            s
                        }
                        None => "no poe.ninja price for this unique".to_string(),
                    }
                })
            }
            (NinjaRequest::Exchange { kind: k, name }, true) if k == kind => {
                ninja::parse_exchange_overview(body).ok().map(|ov| {
                    match ninja::currency_quote(&ov, name, None) {
                        Some(q) => {
                            let mut s =
                                format!("1 {name} = {} {}", fmt(q.rate_primary.0), q.primary);
                            if let Some(e) = q.rate_exalted {
                                s.push_str(&format!(" = {} exalted", fmt(e.0)));
                            }
                            s
                        }
                        None => format!("no poe.ninja price for {name}"),
                    }
                })
            }
            _ => None,
        };
        if let (Some(l), Some(s)) = (line, self.session.as_mut()) {
            s.push_price(PriceBlock {
                kind: PriceKind::Ninja,
                lines: vec![l],
            });
        }
    }

    fn show_exchange(&mut self) {
        let Some(body) = &self.exchange_body else {
            return;
        };
        let Ok((_, offers)) = exchange::parse_exchange_response(body) else {
            return;
        };
        // CF3 reference: poe.ninja's rate for the pair (have per want), when known
        let reference = match (&self.currency, &self.exchange_pair) {
            (Some(ov), Some((want, have))) => {
                let pv = |id: &str| ov.lines.iter().find(|l| l.id == id).map(|l| l.value);
                match (pv(want), pv(have)) {
                    (Some(w), Some(h)) if h > 0.0 => Some(w / h),
                    _ => None,
                }
            }
            _ => None,
        };
        let s = exchange::summarize_exchange(&offers, reference);
        let mut line = format!(
            "{} offers, {} counted, {} outliers set aside",
            s.offers, s.counted, s.outliers
        );
        if let Some(m) = s.median_ratio {
            line.push_str(&format!(", median {}", fmt(m.0)));
        } else if let Some(l) = &s.label {
            line.push_str(&format!(", {l}"));
        }
        if let Some(sess) = self.session.as_mut() {
            sess.push_price(PriceBlock {
                kind: PriceKind::Exchange,
                lines: vec![line],
            });
        }
    }

    fn catalog(&mut self, realm: Realm) -> Result<&Catalog, ErrorState> {
        let key = realm.name();
        if !self.catalogs.contains_key(key) {
            let c = catalog::load(
                self.cfg.data_dir.as_deref(),
                self.cfg.cache_dir.as_deref(),
                realm,
                self.now(),
            )?;
            for n in &c.notes {
                if !self.notes.contains(n) {
                    self.notes.push(n.clone());
                }
            }
            self.catalogs.insert(key, c);
        }
        Ok(&self.catalogs[key])
    }

    fn close_session(&mut self) {
        if let Some(w) = &self.worker {
            w.cancel(self.session_id);
        }
        self.session = None;
        self.placeholder = None;
        self.ninja_request = None;
        self.exchange_body = None;
        self.exchange_pair = None;
    }

    /// The price-check hotkey fired.
    pub fn hotkey_pressed(&mut self) -> CaptureOutcome {
        self.hotkey_slot_pressed(HotkeySlot::Price)
    }

    /// One of the three hotkeys fired (SH3, LK1, FT1).
    pub fn hotkey_slot_pressed(&mut self, slot: HotkeySlot) -> CaptureOutcome {
        if slot == HotkeySlot::Focus {
            self.focus_toggle();
            return CaptureOutcome::NotInGame;
        }
        let clock = ShellClock(self.cfg.clock.clone());
        let out = self
            .capture
            .press(self.platform.as_mut(), &clock, self.settings.copy_mode);
        let what = match &out {
            CaptureOutcome::Item(_) => "item copied",
            CaptureOutcome::NotInGame => "not in game",
            CaptureOutcome::Busy => "dropped (busy)",
            CaptureOutcome::NoItem => "no item under the cursor",
            CaptureOutcome::NotAnItem => "not an item",
            CaptureOutcome::InputBlocked(_) => "input blocked",
        };
        self.log(LogCategory::Hotkey, &format!("{slot:?} hotkey: {what}"));
        match &out {
            CaptureOutcome::InputBlocked(reason) => {
                // B6-3: its own message, and one hotkey error line with the reason
                self.message = Some(INPUT_BLOCKED_TEXT.to_string());
                self.log(
                    LogCategory::Hotkey,
                    &format!("error: the copy key was not sent: {reason}"),
                );
            }
            CaptureOutcome::NoItem => self.message = Some(NO_ITEM_TEXT.to_string()),
            _ => {}
        }
        match &out {
            CaptureOutcome::Item(text) => {
                let text = text.clone();
                if self.menu_open {
                    self.menu_closed();
                }
                let was_locked = self.overlay.is_locked();
                let rect = self.overlay.rect();
                match self.open_text(&text) {
                    Ok(()) => {
                        if slot == HotkeySlot::Locked || was_locked {
                            // a locked panel stays where it is; its content changes (LK1); a new
                            // one opens at the remembered position, re-clamped (LK4)
                            let remembered = self.settings.panel_pos.get("overlay").map(|p| {
                                let (w, h) = self
                                    .overlay
                                    .rect()
                                    .map(|r| (r.width(), r.height()))
                                    .unwrap_or((self.settings.panel_width as i32, PANEL_HEIGHT));
                                Overlay::restore(*p, w, h, self.platform.as_ref())
                            });
                            let r = rect
                                .filter(|_| was_locked)
                                .or(remembered)
                                .or(self.overlay.rect())
                                .unwrap_or_default();
                            self.overlay.open_locked(r);
                        }
                    }
                    Err(e) => {
                        self.log(LogCategory::Error, &e.text());
                        self.notes.push(e.text());
                    }
                }
            }
            o if slot == HotkeySlot::Locked && self.overlay.locked_hotkey_outcome(o).is_some() => {
                self.focus.panel_closed(self.platform.as_mut());
                self.close_session();
            }
            _ => {}
        }
        out
    }

    /// The paste window's Parse button (OV5), or a successful capture.
    pub fn open_text(&mut self, text: &str) -> Result<(), ErrorState> {
        let realm = self.realm();
        self.message = None;
        // B2-2: Traditional Chinese text needs the TW lists, on either realm; nothing is tried
        let zh = appraiser_core::lang::detect(text) == Some(appraiser_core::lang::Language::ZhTw);
        let has_tw = self
            .cfg
            .cache_dir
            .as_deref()
            .and_then(|c| appraiser_data::refresh::fetched_at(c, "tw", "stats"))
            .is_some();
        if zh && !has_tw {
            let model = PanelModel {
                header: "Traditional Chinese item".into(),
                realm: realm.name().into(),
                language: Some("zh-TW".into()),
                error: Some(ErrorState::NeedZhData(
                    "appraiser data refresh --realm tw".into(),
                )),
                ..PanelModel::default()
            };
            self.close_session();
            self.session_id += 1;
            let cursor = self.platform.cursor();
            let work = self.platform.work_area_at(cursor);
            let width = self.settings.panel_width as i32;
            if !self.overlay.is_locked() {
                self.overlay.open(place(cursor, width, PANEL_HEIGHT, work));
            }
            self.placeholder = Some((model, text.to_string()));
            self.log(
                LogCategory::Price,
                "panel opened: the Traditional Chinese lists are missing",
            );
            return Ok(());
        }
        // B3-2: a list rewritten since the catalog was built is picked up now
        if self
            .catalogs
            .get(realm.name())
            .is_some_and(|c| c.is_stale(self.cfg.cache_dir.as_deref()))
        {
            self.catalogs.remove(realm.name());
            self.log(LogCategory::Settings, "refreshed lists picked up");
        }
        // B1-2: no request is planned without a usable league
        let usable = self.usable_league();
        let league = usable.clone().unwrap_or_default();
        let (status, tolerance, pseudo) = (
            self.settings.status.clone(),
            self.settings.tolerance,
            self.settings.pseudo,
        );
        let catalog = self.catalog(realm)?;
        let item =
            parse(text, &catalog.pack).map_err(|e| ErrorState::Unsupported(e.to_string()))?;
        let tiers = appraiser_core::tiers::infer_tiers(&item, &catalog.pack);
        let opts = QueryOptions {
            status,
            tolerance_pct: tolerance,
            pseudo,
            realm,
            realm_ids: catalog.realm_ids.clone(),
            ..QueryOptions::default()
        };
        let group = item
            .base_type
            .as_deref()
            .and_then(|b| {
                catalog
                    .static_entries
                    .as_deref()
                    .and_then(|s| exchange::static_id(s, b))
            })
            .map(|e| (e.id.clone(), e.group.clone()));
        let mut session = PanelSession::new(text.to_string(), item, tiers, opts, league.clone())?;
        for n in self.notes.clone() {
            session.add_note(n);
        }
        let plan = open_plan(session.item(), realm, group.as_ref().map(|g| g.1.as_str()));
        self.close_session();
        self.session_id += 1;
        let width = self.settings.panel_width as i32;
        let rect = match (self.mode_at_start, self.overlay.rect()) {
            // window mode and a locked panel keep their place (LK1, LK5)
            (_, Some(r)) if self.overlay.is_locked() => r,
            (PanelMode::Window, None) => {
                let pos = self
                    .settings
                    .panel_pos
                    .get("window")
                    .copied()
                    .unwrap_or((100, 100));
                Overlay::restore(pos, width, PANEL_HEIGHT, self.platform.as_ref())
            }
            _ => {
                let cursor = self.platform.cursor();
                let work = self.platform.work_area_at(cursor);
                place(cursor, width, PANEL_HEIGHT, work)
            }
        };
        self.overlay.open(rect);
        self.log(
            LogCategory::Price,
            &format!(
                "panel opened (plan: search {}, exchange {})",
                plan.search, plan.exchange
            ),
        );
        self.placeholder = None;
        if usable.is_none() {
            session.set_error(Some(ErrorState::NeedLeague));
            self.session = Some(session);
            return Ok(());
        }
        let base = self.trade_base();
        let ninja_ok = self.ninja_ok();
        let id = self.session_id;
        self.ninja_request = plan.ninja.clone().filter(|_| ninja_ok);
        if let Some(req) = &self.ninja_request {
            let (kind, exchange) = match req {
                NinjaRequest::Items { kind, .. } => (kind.clone(), false),
                NinjaRequest::Exchange { kind, .. } => (kind.clone(), true),
            };
            self.submit(Job::Ninja {
                session: id,
                league: league.clone(),
                kind: kind.clone(),
                exchange,
            });
            if !(exchange && kind == "Currency") && plan.search {
                self.submit(Job::Ninja {
                    session: id,
                    league: league.clone(),
                    kind: "Currency".into(),
                    exchange: true,
                });
            }
        }
        if plan.search {
            self.submit(Job::Search {
                session: id,
                base: base.clone(),
                league: league.clone(),
                body: session.body(),
                fetch: 10,
            });
        }
        if plan.exchange {
            if let Some((want, _)) = &group {
                let have = exchange::default_have(want);
                self.exchange_pair = Some((want.clone(), have.to_string()));
                // E2: the exchange status setting (default `any`)
                let status = exchange::parse_exchange_status(&self.settings.exchange_status)
                    .unwrap_or_else(|_| exchange::DEFAULT_EXCHANGE_STATUS.to_string());
                let body = exchange::build_exchange(want, have, &status).to_string();
                self.submit(Job::Exchange {
                    session: id,
                    base,
                    league,
                    body,
                });
            } else {
                session
                    .add_note("not in the realm's static list; run: appraiser data refresh".into());
            }
        }
        self.session = Some(session);
        Ok(())
    }

    pub fn act(&mut self, a: PanelAction) {
        let usable = self.usable_league();
        let Some(s) = self.session.as_mut() else {
            // a placeholder panel (B2-2) can only be closed
            if a == PanelAction::Close && self.placeholder.is_some() {
                self.overlay.close();
                self.close_session();
            }
            return;
        };
        match s.apply(&a) {
            PanelEffect::Nothing => {}
            PanelEffect::Search { .. } if usable.is_none() => {
                // B1-2: Search without a usable league asks for one; the worker is not asked
                s.set_error(Some(ErrorState::NeedLeague));
            }
            PanelEffect::Search { league, body } => {
                if let RateState::Blocked { until_ms } = s.model().rate {
                    if self.cfg.clock.now_ms() < until_ms {
                        return;
                    }
                }
                s.set_error(None);
                let (id, base) = (self.session_id, self.trade_base());
                self.log(LogCategory::Price, "search sent");
                if self.ninja_ok() && self.currency.is_none() {
                    self.submit(Job::Ninja {
                        session: id,
                        league: league.clone(),
                        kind: "Currency".into(),
                        exchange: true,
                    });
                }
                self.submit(Job::Search {
                    session: id,
                    base,
                    league,
                    body,
                    fetch: 10,
                });
            }
            PanelEffect::Open(url) => {
                if appraiser_shell::opener::url_openable(&url)
                    && self.platform.open_url(&url).is_ok()
                {
                    self.opened.push(url);
                }
            }
            PanelEffect::Report => {
                let lang = s.model().language.clone().unwrap_or_else(|| "en".into());
                let url = appraiser_shell::report::report_url(
                    env!("CARGO_PKG_VERSION"),
                    &s.model().realm,
                    &lang,
                    s.item_text(),
                    s.body_json(),
                );
                if appraiser_shell::opener::url_openable(&url)
                    && self.platform.open_url(&url).is_ok()
                {
                    self.opened.push(url);
                }
            }
            PanelEffect::Close => {
                self.overlay.close();
                self.close_session();
                let was_panel = self.focus.state() == FocusState::Panel;
                self.focus.panel_closed(self.platform.as_mut());
                if was_panel {
                    self.requests.push(WindowRequest::RestoreNoActivate);
                }
            }
        }
    }

    pub fn panel(&self) -> Option<&PanelModel> {
        self.session
            .as_ref()
            .map(|s| s.model())
            .or(self.placeholder.as_ref().map(|p| &p.0))
    }

    /// URLs this state had the platform open (Trade, Report), in order.
    pub fn opened_urls(&self) -> Vec<String> {
        self.opened.clone()
    }

    /// The current time of the state's clock.
    pub fn now_ms(&self) -> u64 {
        self.cfg.clock.now_ms()
    }

    pub fn panel_open(&self) -> bool {
        self.session.is_some() || self.placeholder.is_some()
    }

    /// Where the panel goes on screen.
    pub fn panel_rect(&self) -> Option<appraiser_shell::platform::Rect> {
        self.overlay.rect()
    }

    /// Notes for the user (settings warnings, font note, …).
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    pub fn add_note(&mut self, n: String) {
        self.notes.push(n);
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn settings_dir(&self) -> &std::path::Path {
        &self.cfg.settings_dir
    }

    /// Tray menu: Refresh leagues.
    pub fn refresh_leagues(&mut self) {
        self.log(LogCategory::Net, "refresh leagues");
        let base = self.trade_base();
        self.submit(Job::Leagues { base });
    }

    pub fn leagues(&self) -> &[String] {
        &self.leagues
    }

    /// Every rate state the panel went through, with the number of requests the worker had sent
    /// at that moment (PM6).
    pub fn rate_log(&self) -> Vec<(RateState, usize)> {
        self.rate_log.clone()
    }

    /// Requests the worker has sent so far.
    pub fn requests_sent(&self) -> usize {
        self.worker
            .as_ref()
            .map(|w| w.sent.load(std::sync::atomic::Ordering::SeqCst))
            .unwrap_or(0)
    }

    /// Whether the worker has nothing queued or in flight.
    pub fn idle(&self) -> bool {
        self.pending == 0
    }
}

fn fmt(v: f64) -> String {
    let r = (v * 1e6).round() / 1e6;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

/// The synthetic item the self-test prices offline.
pub const SELF_TEST_ITEM: &str = "Item Class: Rings\nRarity: Rare\nSelf Test Loop\nSapphire Ring\n--------\nItem Level: 79\n--------\n+24% to Cold Resistance (implicit)\n--------\n+52 to maximum Life\n+31% to Fire Resistance\n";

/// UI4x-3: the localhost server on loopback, one valid GET and one refused request with a wrong
/// token through a plain TCP client, then a stop and a closed port.
fn self_test_localhost(app: &AppState) -> Result<String, String> {
    use std::io::{Read, Write};
    let server = LocalServer::start(
        Arc::new(hub::HubApi(app.hub.clone())),
        Arc::new(appraiser_shell::platform::SystemClock),
        hub::local_page_files(),
    )
    .map_err(|e| format!("localhost: {e}"))?;
    let port = server.local_addr().port();
    appraiser_shell::opener::set_local_page(Some(server.page()));
    let token = appraiser_shell::opener::local_page_url()
        .and_then(|u| {
            u.trim_end_matches('/')
                .rsplit('/')
                .next()
                .map(str::to_string)
        })
        .unwrap_or_default();
    appraiser_shell::opener::set_local_page(None);
    let get = |path: &str| -> Result<String, String> {
        let mut c = std::net::TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
        let _ = c.set_read_timeout(Some(std::time::Duration::from_secs(5)));
        c.write_all(format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").as_bytes())
            .map_err(|e| e.to_string())?;
        let mut out = String::new();
        let _ = c.read_to_string(&mut out);
        Ok(out.lines().next().unwrap_or("").to_string())
    };
    let ok = get(&format!("/{token}/api/settings"))?;
    let refused = get(&format!("/{}/api/settings", "0".repeat(32)))?;
    server.stop();
    let closed = std::net::TcpStream::connect(("127.0.0.1", port)).is_err();
    if !ok.contains(" 200 ") || !refused.contains(" 404 ") || !closed {
        return Err(format!(
            "localhost round trip failed: {ok} / {refused} / closed {closed}"
        ));
    }
    Ok("localhost round trip (200, wrong token 404, port closed)".to_string())
}

/// `appraiser-tray --self-test` (UI13): state with settings in a temporary folder, the
/// view-model of an embedded synthetic item serialised, the commands `get_view` and one `act`
/// run against it; no window, no webview, no network.
pub fn self_test() -> Result<String, String> {
    let dir = std::env::temp_dir().join(format!("appraiser-self-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let data = dir.join("data");
    appraiser_data::write_pack_full(
        &data,
        &appraiser_data::testpack::stats(),
        &appraiser_data::testpack::mods(),
        &appraiser_data::testpack::bases(),
        &[],
        &appraiser_core::pack::Meta {
            schema_version: appraiser_core::pack::SCHEMA_VERSION,
            pob_commit: "self-test".into(),
            generated_at: "self-test".into(),
        },
    )
    .map_err(|e| e.to_string())?;
    let no_network: TransportFactory = Arc::new(|| Err("the self-test makes no request".into()));
    let mut app = AppState::new(
        AppConfig {
            settings_dir: dir.join("settings"),
            cache_dir: Some(dir.join("cache")),
            data_dir: Some(data),
            transport: no_network,
            clock: Arc::new(appraiser_net::SystemClock),
            trade_base: None,
            ninja_base: None,
        },
        Box::new(dev::DevPlatform),
    );
    let result = (|| {
        app.open_text(SELF_TEST_ITEM).map_err(|e| e.text())?;
        let view = bridge::get_view(&app);
        let text = serde_json::to_string(&view).map_err(|e| e.to_string())?;
        let rows = view["rows"].as_array().map(Vec::len).unwrap_or(0);
        let first = view["rows"][0]["index"].clone();
        let after = bridge::act(
            &mut app,
            serde_json::json!({"action": "toggle", "index": first}),
        )?;
        if !text.contains("Self Test Loop")
            || rows == 0
            || after["rows"][0]["checked"] == view["rows"][0]["checked"]
            || app.requests_sent() != 0
        {
            return Err("the commands did not answer as expected".to_string());
        }
        let local = self_test_localhost(&app)?;
        Ok(format!(
            "self-test ok: view of {} bytes, {rows} filters, get_view and act answered, {local}, no window, no request",
            text.len()
        ))
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}
