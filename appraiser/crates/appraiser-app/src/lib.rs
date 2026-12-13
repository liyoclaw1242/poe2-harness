//! The tray application's state and its pricing worker. The binary `appraiser-tray` wires this
//! to Tauri, the tray and the platform; tests drive it with a fake platform and mocks.

pub mod bridge;
pub mod catalog;
pub mod compare;
pub mod dev;
pub mod hub;
pub mod i18n;
pub mod icon;
pub mod nav;
pub mod reward;
#[cfg(any(feature = "smoke", feature = "test-support"))]
pub mod smoke;
pub mod spirit;
pub mod update;
pub mod winspec;
pub mod worker;

use appraiser_core::exchange;
use appraiser_core::item::parse;
use appraiser_core::link::site_for;
use appraiser_core::msg::Msg;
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
    ErrorState, NinjaRequest, PanelAction, PanelEffect, PanelModel, PanelSession, PriceBlock,
    PriceKind, RateState,
};
use appraiser_shell::overlay::{place, Overlay, PanelMode, OPEN_CHECK_MS};
use appraiser_shell::platform::{Platform, Point, Rect};
use appraiser_shell::settings::{self, parse_hotkey, Settings};
use appraiser_shell::spirit::{Anchor, Presenter, Spirit};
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
    /// Round (s): the update check and the release folder (tests keep the default: no
    /// unattended check).
    pub release: update::ReleaseConfig,
    /// Item compare, phase 2: makes the engine (`None`: this copy has no engine payload).
    pub engine: Option<compare::EngineFactory>,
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

/// The display units' table keys (listed so every key is visibly used).
pub const UNIT_KEYS: [&str; 3] = ["unit.chaos", "unit.exalted", "unit.divine"];

/// UL3: (pack date, PoB commit, intl stat fetch time, TW stat fetch time).
type DataInfo = (String, String, Option<u64>, Option<u64>);

/// AG1: (count, unit key) of an age in seconds, in one coarse unit.
fn age_parts(secs: i64) -> (i64, &'static str) {
    match secs {
        // a time in the future (clock skew) or under a minute: "just now", never "1 min ago"
        s if s < 60 => (0, "age.just_now"),
        s if s < 3600 => ((s / 60).max(1), "age.minutes"),
        s if s < 86_400 => (s / 3600, "age.hours"),
        s if s < 7 * 86_400 => (s / 86_400, "age.days"),
        s => (s / (7 * 86_400), "age.weeks"),
    }
}

/// AG1: the age of a listing from the time the site sent; `None` rather than a guess.
fn listing_age(l: &appraiser_core::price::Listing, now_s: i64) -> Option<(i64, &'static str)> {
    let t = l
        .indexed
        .as_deref()
        .and_then(appraiser_core::price::parse_iso8601)?;
    Some(age_parts(now_s - t))
}

/// JS1: the listing status a search body sends.
fn status_of(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v["query"]["status"]["option"].as_str().map(str::to_string))
        .unwrap_or_default()
}

/// UL2/UL5: the label key of a data list.
fn list_key(kind: &str) -> &'static str {
    match kind {
        "stats" => "list.stats",
        "items" => "list.items",
        _ => "list.static",
    }
}

/// `YYYY-MM-DD` (UTC) of a time in milliseconds.
pub fn ymd(ms: u64) -> String {
    let days = (ms / 86_400_000) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// CL1: how many copied links the state keeps (tests read them).
const COPIED_KEPT: usize = 16;
/// B6-3: the key of what the panel says when the copy key could not be sent.
pub const INPUT_BLOCKED_KEY: &str = "msg.input_blocked";
/// SH4: the key of what the panel says when no item was under the cursor.
pub const NO_ITEM_KEY: &str = "msg.no_item";

/// Default panel height used to place it before the first frame.
pub const PANEL_HEIGHT: i32 = 560;
/// How long Ctrl+F1's focus call may stay unanswered before the foreground check stops waiting
/// for it (the answer normally comes within one tick).
pub const FOCUS_PENDING_MS: u64 = 2000;

/// 0.4.1 R9: the start fetch of the league list waits this long after start (timer only).
pub const LEAGUES_START_DELAY_MS: u64 = 5_000;

/// The result of starting the tray (B7).
pub enum Startup {
    Running(Box<AppState>, std::fs::File),
    AlreadyRunning,
    /// R1: `tray.lock` could not be created or opened.
    LockUnavailable(String),
}

/// R1: the exit code when the instance lock cannot be taken.
pub const LOCK_UNAVAILABLE_EXIT: i32 = 3;

/// The instance lock in the settings folder (B7-1).
pub const INSTANCE_LOCK: &str = "tray.lock";

/// Starts the tray (B7): takes an exclusive, non-blocking lock on `tray.lock` in the settings
/// folder and holds it in the returned file; a second start gets `AlreadyRunning` before any
/// platform is created, any hotkey registered, any window opened or any log written.
pub fn startup(cfg: AppConfig, make_platform: impl FnOnce() -> Box<dyn Platform>) -> Startup {
    let path = cfg.settings_dir.join(INSTANCE_LOCK);
    let lock = std::fs::create_dir_all(&cfg.settings_dir).and_then(|_| {
        std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
    });
    let lock = match lock {
        Ok(l) => l,
        Err(e) => {
            // R1: the settings folder is what failed, so the note goes to the temporary folder
            let line = format!(
                "appraiser-tray: the instance lock {} could not be created or opened: {e}",
                path.display()
            );
            let _ = std::fs::write(
                std::env::temp_dir().join("startup-error.txt"),
                format!("{line}\n"),
            );
            return Startup::LockUnavailable(line);
        }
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
    message: Option<Msg>,
    first_launch: bool,
    /// A panel that could not be parsed yet (B2-2): its model and the item text.
    placeholder: Option<(PanelModel, String)>,
    platform: Box<dyn Platform>,
    capture: Capture,
    overlay: Overlay,
    notes: Vec<Msg>,
    catalogs: HashMap<&'static str, Catalog>,
    session: Option<PanelSession>,
    session_id: u64,
    ninja_request: Option<NinjaRequest>,
    currency: Option<ninja::ExchangeOverview>,
    exchange_body: Option<String>,
    exchange_pair: Option<(String, String)>,
    /// The last search's listings and total, for re-rendering in another unit.
    last_listings: Option<(Vec<appraiser_core::price::Listing>, u64)>,
    /// When the poe.ninja Currency overview in `currency` was obtained.
    currency_at: Option<u64>,
    worker: Option<WorkerHandle>,
    pending: usize,
    last_foreground_check: u64,
    last_overlay_check: u64,
    rate_log: Vec<(RateState, usize)>,
    leagues: Vec<String>,
    opened: Vec<String>,
    /// CL1: texts this state put on the clipboard (Copy link), the last `COPIED_KEPT`.
    copied: Vec<String>,
    /// LT4: the bulk-exchange request of the open check (shown and walked).
    exchange_request: Option<serde_json::Value>,
    /// SC3: key skeletons already written to the log this run.
    skeletons_logged: std::collections::HashSet<String>,
    /// B12a: the zh stackable of the open check (id route), for poe.ninja's lookup.
    zh_stack: Option<appraiser_core::zh_intl::Stackable>,
    /// 0.4.1 R11: the zh → English unique name table from the data folder (none: the modifier
    /// route, as in 0.4.0).
    zh_names: Option<Arc<appraiser_core::zh_intl::ZhUniqueNames>>,
    /// 0.4.1 L1/R9: the start fetch of the league list was considered (once per process).
    leagues_at_start: bool,
    /// 0.4.1 L2: the saved-league notice, shown once on the next check.
    league_notice: Option<Msg>,
    /// SC5: "site changed" answers in a row, per kind of response.
    site_changed_run: HashMap<String, u32>,
    /// UL3: the Data line's facts (pack date, PoB commit, per-realm stat fetch time), read once
    /// and again after a refresh, not on every view build.
    data_info: std::cell::RefCell<Option<DataInfo>>,
    /// Round (s) UP3–UP5.
    update: update::Tracker,
    /// Item compare, phase 2: the engine worker (started with the first build to load).
    engine: Option<compare::EngineHandle>,
    /// The saved build (`build.txt`); `None`: no compare section and no engine.
    build: Option<compare::SavedBuild>,
    /// The last build generation handed out (edit 6).
    next_gen: u64,
    /// Pasted builds being loaded: (generation, code).
    pending_builds: Vec<(u64, String)>,
    /// Edit 5: bumped when an item opens and when the build changes.
    compare_id: u64,
    compare: Option<compare::Compare>,
    /// Phase 3a, edit 7: when a load or compare was last submitted or answered (app clock).
    last_engine_activity: u64,
    /// Phase 3a, edit 7: the engine was stopped for idleness; the next compare starts it.
    engine_idle_stopped: bool,
    /// Phase 3a, edit 10: the build view last given to the localhost page (no picker).
    web_build: serde_json::Value,
    /// The spirit spec (S-F): who presents results, fixed at start.
    presenter: Presenter,
    /// The spirit spec (S-A to S-C): placement, visibility, cursor and linger state.
    spirit: Spirit,
    /// The last foreground check saw no describable window (logged once per run, verbose).
    spirit_unknown_front: bool,
    /// What the last foreground check saw (the linger rule pauses while another of the app's
    /// windows is in front).
    last_front: appraiser_shell::spirit::Front,
    /// Ctrl+F1 asked the main thread to focus the spirit and has no answer yet (since when): the
    /// foreground check does not reset the focus state meanwhile (the game is still in front until
    /// the posted call runs).
    spirit_focus_pending: Option<u64>,
    last_spirit_check: u64,
    /// Jobs in flight per item session (search, exchange, poe.ninja); the spirit is busy only
    /// with the open item's own requests, never with leagues, lists or releases (S-B).
    session_jobs: HashMap<u64, usize>,
    /// The Remnant pricing spec: the screen reader (Windows only).
    reader: Option<Arc<dyn appraiser_shell::platform::ScreenReader>>,
    /// The reward list on show (its bubble is a placeholder panel).
    reward: Option<reward::Reward>,
    /// The scan in flight: its session and when it started (a second press is dropped).
    reward_scan: Option<(u64, u64)>,
    /// The language the scan in flight reads (`en` or `zh-TW`).
    reward_lang: &'static str,
    /// poe.ninja types asked for the reward list, in the worker's order.
    reward_waiting: std::collections::VecDeque<&'static str>,
    reward_tx: std::sync::mpsc::Sender<reward::ScanOutcome>,
    reward_rx: std::sync::mpsc::Receiver<reward::ScanOutcome>,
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
        let presenter = Presenter::choose(platform.spirit_capable(), mode);
        // S-A: before any capture, the primary monitor (the one holding the origin)
        let spirit = Spirit::new(
            Anchor::parse(&loaded.settings.spirit_anchor),
            loaded.settings.spirit_linger_s,
            platform.work_area_at(Point { x: 0, y: 0 }),
            now,
        );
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
        let (reward_tx, reward_rx) = std::sync::mpsc::channel();
        let reader = platform.screen_reader();
        let mut app = AppState {
            hotkeys: HotkeySet::new(
                loaded.hotkey.clone(),
                loaded.locked_hotkey.clone(),
                loaded.focus_hotkey.clone(),
            )
            .with_reward(loaded.reward_hotkey.clone()),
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
            notes: loaded.messages,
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
            last_listings: None,
            currency_at: None,
            worker: None,
            pending: 0,
            last_foreground_check: 0,
            last_overlay_check: 0,
            rate_log: Vec::new(),
            leagues: Vec::new(),
            opened: Vec::new(),
            copied: Vec::new(),
            exchange_request: None,
            skeletons_logged: std::collections::HashSet::new(),
            site_changed_run: HashMap::new(),
            zh_stack: None,
            zh_names: None,
            leagues_at_start: false,
            league_notice: None,
            data_info: std::cell::RefCell::new(None),
            update: update::Tracker {
                started_ms: now,
                ..update::Tracker::default()
            },
            engine: None,
            build: None,
            next_gen: 0,
            pending_builds: Vec::new(),
            compare_id: 0,
            compare: None,
            last_engine_activity: now,
            engine_idle_stopped: false,
            web_build: serde_json::Value::Null,
            presenter,
            spirit,
            spirit_unknown_front: false,
            last_front: appraiser_shell::spirit::Front::Unknown,
            spirit_focus_pending: None,
            last_spirit_check: 0,
            session_jobs: HashMap::new(),
            reader,
            reward: None,
            reward_scan: None,
            reward_lang: "en",
            reward_waiting: Default::default(),
            reward_tx,
            reward_rx,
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
        // R11: the name table is read once, at start, from the data folder beside the pack
        if let Some(d) = app.cfg.data_dir.clone() {
            match appraiser_data::load_zh_unique_names(&d) {
                Ok(Some((t, _))) => {
                    app.log(
                        LogCategory::Settings,
                        &format!("zh unique name table: {} entries", t.entries.len()),
                    );
                    app.zh_names = Some(Arc::new(t));
                }
                Ok(None) => {}
                Err(e) => app.log(
                    LogCategory::Error,
                    &format!("zh unique name table not used: {e}"),
                ),
            }
        }
        app.load_saved_build();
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
                let file = note
                    .split_whitespace()
                    .next()
                    .unwrap_or("background")
                    .to_string();
                let m = Msg::new("note.background_rejected").p("file", file);
                if !self.notes.contains(&m) {
                    self.notes.push(m);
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
            HotkeySlot::Reward => s.reward_hotkey.clone(),
        };
        for slot in [
            HotkeySlot::Price,
            HotkeySlot::Locked,
            HotkeySlot::Focus,
            HotkeySlot::Reward,
        ] {
            let (a, b) = (slot_text(&old, slot), slot_text(&self.settings, slot));
            if a != b {
                let hk = parse_hotkey(&b).ok();
                self.hotkeys.rebind(slot, hk, self.platform.as_mut());
                self.log(LogCategory::Hotkey, &format!("{slot:?} hotkey rebound"));
            }
        }
        self.log
            .set_level(LogLevel::parse(&self.settings.log_level));
        // S-E: the anchor and linger apply at once; an open bubble moves with its spirit
        self.spirit.anchor = Anchor::parse(&self.settings.spirit_anchor);
        self.spirit.set_linger_s(self.settings.spirit_linger_s);
        self.resize_spirit();
        if old.background != self.settings.background
            || changed.iter().any(|c| c.starts_with("background"))
        {
            self.load_background();
        }
        let realm = self.realm_at_start.clone();
        if old.leagues.get(&realm) != self.settings.leagues.get(&realm) {
            // 0.4.1 L2: another league chosen: the notice goes only when the new league is in
            // the stored list; otherwise it names the new league
            if self.hub.lock().league_saved_missing.is_some() {
                let missing = self
                    .settings
                    .leagues
                    .get(&realm)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty() && !self.stored_leagues(&realm).contains(s));
                self.league_notice = missing
                    .as_ref()
                    .map(|name| Msg::new("lg.saved_missing").p("name", name));
                self.hub.set_league_saved_missing(missing);
            } else {
                self.league_notice = None;
            }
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
        // the spirit's settings only where the spirit presents (window mode and macOS: no rows)
        v["spirit_capable"] = serde_json::json!(self.presenter == Presenter::Spirit);
        v["data_line"] = serde_json::json!(self.data_line());
        // round (s) UP3, UP4, PD1: the offer, the check's state and the footer
        v["update"] = self.update_view();
        v["update_status"] = serde_json::json!(self.update_status());
        v["about"] = serde_json::json!(self.about_line());
        // item compare (edit 8): the saved build's facts and line, never its code; phase 3a: the
        // main-skill picker (the app's settings window only)
        v["build"] = match &self.build {
            Some(b) => compare::build_json(self.language(), b, true),
            None => serde_json::Value::Null,
        };
        v
    }

    /// UL3: the pack's date and PoB commit, and per realm the fetch date of the refreshed
    /// lists or "not refreshed". Reads files only; no request.
    pub fn data_line(&self) -> String {
        let (date, commit, intl, tw) = self.data_info_cached();
        let mut m = Msg::new("data.line")
            .p("pack_date", date)
            .p("commit", commit);
        for (realm, t) in [("intl", intl), ("tw", tw)] {
            m = match t {
                Some(t) => m.p(realm, ymd(t)),
                None => m.k(realm, "data.not_refreshed"),
            };
        }
        i18n::text(self.language(), &m).0
    }

    fn data_info_cached(&self) -> DataInfo {
        let cached = self.data_info.borrow().clone();
        match cached {
            Some(i) => i,
            None => {
                let i = self.read_data_info();
                *self.data_info.borrow_mut() = Some(i.clone());
                i
            }
        }
    }

    fn read_data_info(&self) -> DataInfo {
        let (date, commit) = self
            .cfg
            .data_dir
            .as_ref()
            .and_then(|d| std::fs::read_to_string(d.join("meta.json")).ok())
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .map(|v| {
                let s = |k: &str, n: usize| {
                    v[k].as_str()
                        .unwrap_or("")
                        .chars()
                        .take(n)
                        .collect::<String>()
                };
                (s("generated_at", 10), s("pob_commit", 8))
            })
            .unwrap_or_default();
        let fetched = |realm: &str| {
            self.cfg
                .cache_dir
                .as_deref()
                .and_then(|c| appraiser_data::refresh::fetched_at(c, realm, "stats"))
        };
        (date, commit, fetched("intl"), fetched("tw"))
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
            FocusEffect::FocusPanel => {
                if self.presenter == Presenter::Spirit {
                    self.spirit_focus_pending = Some(self.now_ms());
                }
                self.requests.push(WindowRequest::FocusPanel);
            }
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
        // a placeholder bubble (B2-2, C2) is open too: it takes focus like any other
        let open = self.panel_open();
        let e = self.focus.toggle(open, self.platform.as_mut());
        self.log(LogCategory::Hotkey, &format!("focus toggle: {e:?}"));
        self.apply_focus_effect(e);
        e
    }

    /// Esc in the focused panel or menu (FT2, LK1, FM1).
    pub fn escape(&mut self) {
        let locked = self.overlay.is_locked();
        let e = self.focus.escape(locked, self.platform.as_mut());
        if e == FocusEffect::Nothing && self.panel_open() {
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

    /// One foreground check for the spirit (S-A), on the foreground read once for this check. The
    /// log names only the process image's file name of the program in front, never its window
    /// title (it can be private).
    fn spirit_foreground(&mut self, fr: &appraiser_shell::platform::FrontInfo, now: u64) {
        use appraiser_shell::spirit::{image_file_name, Front};
        let front = if fr.own {
            Front::Own
        } else {
            match fr.window.as_ref() {
                None => Front::Unknown,
                Some(w)
                    if appraiser_shell::game::classify(Some(w))
                        == appraiser_shell::game::GameState::Poe2 =>
                {
                    Front::Game
                }
                Some(_) => Front::Other,
            }
        };
        self.last_front = front;
        if front == Front::Unknown {
            if !self.spirit_unknown_front {
                self.log_event_verbose(LogCategory::Hotkey, "spirit: unknown foreground");
            }
            self.spirit_unknown_front = true;
        } else {
            self.spirit_unknown_front = false;
        }
        // the bubble had keyboard focus and something else is in front now (the player clicked
        // back into the game): the focus state follows, without moving any window (audit)
        if matches!(front, Front::Game | Front::Other) && !self.spirit_focus_waiting(now) {
            self.spirit_focus_lost("another window is in front");
        }
        let was = self.spirit.is_visible();
        if self.spirit.note_foreground(front, now) {
            if !was && self.spirit.is_visible() && !self.spirit.captured() {
                // the start-up reading may predate DPI awareness: read the monitor again
                let work = self.platform.work_area_at(Point { x: 0, y: 0 });
                self.spirit.refresh_work(work);
            }
            let line = match (self.spirit.is_visible(), front) {
                (true, Front::Game) => "spirit shown (the game is in front)".to_string(),
                (true, _) => "spirit shown (an appraiser window is in front)".to_string(),
                (false, _) => format!(
                    "spirit hidden: {} in front",
                    fr.window
                        .as_ref()
                        .map(|w| image_file_name(&w.process_image))
                        .unwrap_or("another program")
                ),
            };
            self.log(LogCategory::Hotkey, &line);
        }
    }

    /// The bubble's keyboard focus ended without the toggle (another window in front, or the
    /// system refused to bring the spirit forward): the state is reset and the no-activate style
    /// restored; the game is not brought forward.
    fn spirit_focus_lost(&mut self, why: &str) {
        if self.presenter == Presenter::Spirit && self.focus.lost() {
            self.requests.push(WindowRequest::RestoreNoActivate);
            self.log(
                LogCategory::Hotkey,
                &format!("spirit keyboard focus ended: {why}"),
            );
        }
    }

    /// Whether Ctrl+F1's focus call is still on its way (at most `FOCUS_PENDING_MS`, in case
    /// its answer never comes).
    fn spirit_focus_waiting(&mut self, now: u64) -> bool {
        match self.spirit_focus_pending {
            Some(t) if now.saturating_sub(t) < FOCUS_PENDING_MS => true,
            Some(_) => {
                self.spirit_focus_pending = None;
                false
            }
            None => false,
        }
    }

    /// The binary: the spirit took keyboard focus for Ctrl+F1.
    pub fn spirit_focus_done(&mut self) {
        self.spirit_focus_pending = None;
    }

    /// The binary: the system refused to bring the spirit to the front for Ctrl+F1.
    pub fn spirit_focus_failed(&mut self) {
        self.spirit_focus_pending = None;
        self.spirit_focus_lost("the system refused to bring the spirit to the front");
    }

    /// The binary: the spirit window lost focus. Checked against the foreground at once (the web
    /// content taking focus inside the spirit also reports it, so this alone resets nothing).
    pub fn spirit_blurred(&mut self) {
        let now = self.now_ms();
        if self.spirit_focus_waiting(now) {
            return;
        }
        let fr = self.platform.front();
        if !fr.own {
            self.spirit_focus_lost("the spirit lost focus");
        }
    }

    /// The binary: the spirit window's scale factor as built (before the page reports it).
    pub fn set_spirit_scale(&mut self, scale: f64) {
        let (lo, hi) = appraiser_shell::spirit::SCALE_RANGE;
        if self.presenter == Presenter::Spirit && scale.is_finite() && (lo..=hi).contains(&scale) {
            self.spirit.scale = scale;
            self.resize_spirit();
        }
    }

    /// The same, written only at the verbose level (the spirit's click-through toggles).
    pub fn log_event_verbose(&mut self, cat: LogCategory, text: &str) {
        let now = self.cfg.clock.now_ms();
        self.log.verbose(now, cat, text);
    }

    /// F1: the active interface language.
    pub fn language(&self) -> &'static str {
        i18n::resolve(&self.settings.ui_language, &self.settings.detected_language)
    }

    /// F1-2: the tray menu's labels, (id, label), from the same tables.
    pub fn tray_labels(&self) -> Vec<(String, String)> {
        let lang = self.language();
        let mut v: Vec<(String, String)> = [
            ("paste", "tray.paste"),
            ("build", "tray.build"),
            ("settings", "tray.settings"),
            ("log", "tray.log"),
            ("folder", "tray.folder"),
            ("refresh", "tray.refresh"),
            ("reload", "tray.reload"),
            ("quit", "tray.quit"),
        ]
        .iter()
        .map(|(id, k)| (id.to_string(), i18n::key(lang, k)))
        .collect();
        // UP3/UP4: the update entry says what it would do
        let key = self.update.tray_key();
        let mut m = Msg::new(key);
        if let Some(o) = self.update.visible() {
            m = m.p("version", o.version.to_string());
        }
        v.push(("update".into(), i18n::text(lang, &m).0));
        v.push((
            "version".into(),
            i18n::text(
                lang,
                &Msg::new("tray.version").p("version", env!("CARGO_PKG_VERSION")),
            )
            .0,
        ));
        v
    }

    /// The background chosen in the settings window: stored as `background.<ext>` and applied
    /// at once, or removed. The page never names a path.
    pub fn set_background(&mut self, bytes: Option<&[u8]>) -> Result<(), Msg> {
        let dir = self.cfg.settings_dir.clone();
        match bytes {
            Some(b) => {
                appraiser_shell::background::store_background(&dir, b).map_err(Msg::new)?;
                self.log(LogCategory::Settings, "background stored");
                if !self.settings.background {
                    let _ = self.set_settings(&serde_json::json!({"background": true}));
                }
            }
            None => {
                appraiser_shell::background::remove_background(&dir);
                self.log(LogCategory::Settings, "background removed");
            }
        }
        self.load_background();
        Ok(())
    }

    /// Field errors rendered for a page (F1).
    pub fn field_errors_json(&self, e: &[appraiser_shell::patch::FieldError]) -> serde_json::Value {
        self.hub.errors_json(e)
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
    pub fn message(&self) -> Option<&Msg> {
        self.message.as_ref()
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
        // UL5: a first intl refresh is measured against the pack's stat count; the TW realm has
        // no list in the pack, so a first TW refresh is measured by "parses and is not empty"
        let pack_stats = if r == Realm::Intl {
            self.catalog(r).map(|c| c.pack_stats).unwrap_or(0)
        } else {
            0
        };
        self.submit(Job::RefreshData {
            base,
            realm: realm.to_string(),
            pack_stats,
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
    pub fn cached_divine_rate(&self) -> Option<Msg> {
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
        let ov = appraiser_net::decode::decode_ninja_exchange(&v["response"].to_string()).ok()?;
        let q = ninja::currency_quote(&ov, "divine", None)?;
        // in the display unit (exalted when the unit is divine itself)
        let unit = match self.display_currency() {
            "divine" => "exalted",
            u => u,
        };
        let per = ninja::round_unit(ninja::convert_to(1.0, "divine", &ov, unit)?, unit);
        let unit_key = match unit {
            "chaos" => "unit.chaos",
            _ => "unit.exalted",
        };
        Some(match q.change_pct {
            Some(c) => Msg::new("menu.divine_rate_change")
                .p("rate", fmt(per))
                .k("unit", unit_key)
                .p(
                    "change",
                    format!("{:+}", fmt(c.0).parse::<f64>().unwrap_or(c.0)),
                ),
            None => Msg::new("menu.divine_rate")
                .p("rate", fmt(per))
                .k("unit", unit_key),
        })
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
            let session = job.session();
            w.submit(job);
            self.pending += 1;
            if session != 0 {
                *self.session_jobs.entry(session).or_insert(0) += 1;
            }
        }
    }

    /// UP1, UP5: submits one update check; the stamp is written on every attempt.
    fn start_update_check(&mut self, manual: bool) {
        let now = self.now();
        let mut stamp = self
            .cfg
            .cache_dir
            .as_deref()
            .map(update::read_stamp)
            .unwrap_or_default();
        stamp.last_attempt_ms = now;
        if let Some(c) = self.cfg.cache_dir.as_deref() {
            if let Err(e) = update::write_stamp(c, &stamp) {
                self.log(
                    LogCategory::Error,
                    &format!("update check stamp not written: {e}"),
                );
            }
        }
        // without a stamp file there is no copy to compare, so no ETag either
        let etag = stamp.etag.filter(|_| stamp.body.is_some());
        let base = self
            .cfg
            .release
            .github_base
            .clone()
            .unwrap_or_else(|| appraiser_net::update::API_BASE.to_string());
        self.update.checking = true;
        self.update.up_to_date = false;
        self.log(
            LogCategory::Net,
            if manual {
                "update check (asked for)"
            } else {
                "update check"
            },
        );
        self.submit(Job::Releases { base, etag, manual });
    }

    /// UP4: the tray entry (and the settings button): a check now, at most once a minute; while
    /// an update is offered it opens the settings window, where the choice is.
    pub fn check_updates_now(&mut self) -> bool {
        if self.update.visible().is_some() {
            self.requests.push(WindowRequest::Show("settings"));
            return false;
        }
        let now = self.now();
        if self.update.checking || !update::manual_allowed(now, self.update.last_manual_ms) {
            self.log(
                LogCategory::Net,
                "update check not sent: at most one a minute",
            );
            return false;
        }
        self.update.last_manual_ms = Some(now);
        self.start_update_check(true);
        true
    }

    /// UP2, UP3: an update check's answer. A failed check is logged and shown nowhere else.
    fn on_releases(
        &mut self,
        manual: bool,
        result: Result<appraiser_net::update::Fetched, appraiser_net::ApiError>,
    ) {
        use appraiser_net::update::{pick_update, Fetched};
        self.update.checking = false;
        let cache = self.cfg.cache_dir.clone();
        let mut stamp = cache.as_deref().map(update::read_stamp).unwrap_or_default();
        let body = match result {
            Err(e) => {
                self.log(LogCategory::Error, &format!("update check failed: {e}"));
                return;
            }
            Ok(Fetched::Body { body, etag }) => {
                stamp.etag = etag;
                stamp.body = Some(body.clone());
                if let Some(c) = cache.as_deref() {
                    let _ = update::write_stamp(c, &stamp);
                }
                body
            }
            Ok(Fetched::NotModified) => match stamp.body.clone() {
                Some(b) => b,
                None => {
                    // a 304 with no copy kept: the next check asks for the whole list
                    stamp.etag = None;
                    if let Some(c) = cache.as_deref() {
                        let _ = update::write_stamp(c, &stamp);
                    }
                    String::from("[]")
                }
            },
        };
        let Some(platform) = self.cfg.release.platform.clone() else {
            self.log(
                LogCategory::Net,
                "update check: no release is made for this platform",
            );
            self.update.offer = None;
            self.update.up_to_date = manual;
            return;
        };
        let current = appraiser_core::version::Version::current();
        match pick_update(&body, current, &platform) {
            Err(e) => self.log(LogCategory::Error, &format!("update check failed: {e}")),
            Ok(o) => match update::offered(o, &self.settings.update_skip, manual) {
                Some(o) => {
                    self.log(
                        LogCategory::Net,
                        &format!("update check: version {} is available", o.version),
                    );
                    self.update.offer = Some(o);
                    self.update.hidden = false;
                    if manual {
                        self.requests.push(WindowRequest::Show("settings"));
                    }
                }
                None => {
                    self.log(LogCategory::Net, "update check: up to date");
                    self.update.offer = None;
                    self.update.up_to_date = manual;
                }
            },
        }
    }

    /// UP3: open the offered release's page (built from the parsed version), skip it, or hide
    /// it until the next check. Downloads nothing (Z4).
    pub fn update_choice(&mut self, choice: &str) -> Result<(), String> {
        let Some(o) = self.update.visible().cloned() else {
            return Err("no update is offered".into());
        };
        match choice {
            "open" => self.open_github(&appraiser_net::update::release_page(o.version)),
            "skip" => {
                self.set_settings(&serde_json::json!({"update_skip": o.version.to_string()}))
                    .map_err(|e| {
                        e.iter()
                            .map(|f| f.message.clone())
                            .collect::<Vec<_>>()
                            .join("; ")
                    })?;
                self.update.offer = None;
                self.log(
                    LogCategory::Settings,
                    &format!("update {} skipped", o.version),
                );
            }
            "later" => self.update.hidden = true,
            _ => return Err(format!("unknown choice {choice}")),
        }
        Ok(())
    }

    /// PD1: the releases page or the new-issue page (the opener's rules apply).
    pub fn open_project_page(&mut self, page: &str) -> Result<(), String> {
        let url = match page {
            "releases" => appraiser_net::update::releases_page(),
            "issues" => format!(
                "https://{}{}",
                appraiser_shell::opener::GITHUB_HOST,
                appraiser_shell::opener::GITHUB_ISSUE_PATH
            ),
            _ => return Err(format!("unknown page {page}")),
        };
        self.open_github(&url);
        Ok(())
    }

    fn open_github(&mut self, url: &str) {
        if !appraiser_shell::opener::url_openable(url) {
            self.log(LogCategory::Error, &format!("not opened: {url}"));
            return;
        }
        match self.platform.open_url(url) {
            Ok(()) => self.opened.push(url.to_string()),
            Err(e) => self.log(LogCategory::Error, &format!("page not opened: {e}")),
        }
    }

    /// UP3: the offer on show, for the panel and the settings window, in a language.
    pub fn update_view(&self) -> serde_json::Value {
        let lang = self.language();
        match self.update.visible() {
            Some(o) => serde_json::json!({
                "text": i18n::text(lang, &Msg::new("update.available").p("version", o.version.to_string())).0,
                "notes": o.notes,
            }),
            None => serde_json::Value::Null,
        }
    }

    /// UP4: the state of the update check, for the settings window.
    pub fn update_status(&self) -> Option<String> {
        let lang = self.language();
        if self.update.checking {
            Some(i18n::key(lang, "update.checking"))
        } else if self.update.up_to_date {
            Some(i18n::key(lang, "update.up_to_date"))
        } else {
            None
        }
    }

    /// PD1: the settings footer: version, data pack date and PoB commit.
    pub fn about_line(&self) -> String {
        let (date, commit, _, _) = self.data_info_cached();
        let m = Msg::new("about.line")
            .p("version", appraiser_core::version::CURRENT)
            .p("pack_date", date)
            .p("commit", commit);
        i18n::text(self.language(), &m).0
    }

    fn log_rate(&mut self, r: RateState) {
        let sent = self.requests_sent();
        if let Some(s) = self.session.as_mut() {
            s.set_rate(r);
        }
        self.rate_log.push((r, sent));
    }

    /// The reward-scan key (the Remnant pricing spec): one screenshot, read on a thread of its
    /// own; a second press while a scan runs is dropped (RP5).
    pub fn reward_pressed(&mut self) {
        if let Some((s, _)) = self.reward_scan {
            self.log(
                LogCategory::Hotkey,
                &format!("Reward hotkey: dropped (scan {s} running)"),
            );
            return;
        }
        if self.menu_open {
            self.menu_closed();
        }
        // our own windows over the game are blanked in the image (review edit 6): the bubble
        // as it was before this press, and as it is once the reward bubble opens
        let mut own: Vec<Rect> = self.overlay.rect().into_iter().collect();
        // the capture is tied to the game: PoE2 must be in front now, and still be the window
        // captured (the reader checks the handle again)
        let front = self.platform.front();
        let game = (appraiser_shell::game::classify(front.window.as_ref())
            == appraiser_shell::game::GameState::Poe2)
            .then_some(front.handle)
            .flatten();
        let (lang, tag) = reward::ocr_tag(
            &self.settings.reward_language,
            &self.settings.detected_language,
        );
        // the holdings spec (review edit 8): the "I have" list on show is carried into this
        // press while its bubble is open and nothing it was read for has changed
        let context = format!(
            "{}|{}|{lang}|{}",
            self.realm().name(),
            self.usable_league().unwrap_or_default(),
            self.settings.display_currency
        );
        let carried = self.reward.take().filter(|r| {
            r.panel == reward::Panel::Holdings && !r.rows.is_empty() && r.context == context
        });
        self.close_session();
        self.session_id += 1;
        let session = self.session_id;
        let mut r = reward::Reward::scanning(session, &self.settings.display_currency);
        r.context = context;
        if let Some(c) = carried {
            r.carry(c);
        }
        let Some(reader) = self.reader.clone() else {
            r.fail(Msg::new("spirit.line.reward.no_reader"));
            let types = r.ask_pending();
            self.open_reward(r);
            self.ask_reward_types(session, &types);
            return;
        };
        let Some(game) = game else {
            r.fail(Msg::new("spirit.line.reward.capture_failed"));
            self.log(
                LogCategory::Hotkey,
                "Reward hotkey: the game is not in front",
            );
            let types = r.ask_pending();
            self.open_reward(r);
            self.ask_reward_types(session, &types);
            return;
        };
        self.reward_lang = lang;
        // a carried list's waiting types are asked once the read says which panel it is
        self.open_reward(r);
        own.extend(self.overlay.rect().or_else(|| {
            (self.presenter == Presenter::Spirit).then(|| self.spirit_window_rect(false))
        }));
        // the lists are read and parsed on the scan's thread, never on this one (review)
        let job = reward::ScanJob {
            session,
            game,
            tag,
            lang,
            own,
            cache_dir: self.cfg.cache_dir.clone(),
            now_ms: self.cfg.clock.now_ms(),
            pack_intl: self
                .catalogs
                .get(Realm::Intl.name())
                .and_then(|c| c.static_entries.clone()),
        };
        let tx = self.reward_tx.clone();
        self.reward_scan = Some((session, self.now()));
        self.log(LogCategory::Hotkey, "Reward hotkey: scan started");
        std::thread::spawn(move || {
            let _ = tx.send(reward::scan(&reader, job));
        });
    }

    /// Opens the bubble with a reward list (a placeholder panel: Close, linger, Details and the
    /// focus toggle work as for any bubble).
    fn open_reward(&mut self, r: reward::Reward) {
        let rect = self.open_rect();
        if !self.overlay.is_locked() {
            self.open_overlay(rect);
        }
        self.reward = Some(r);
        self.placeholder = Some((PanelModel::default(), String::new()));
        self.reward_changed();
    }

    /// The placeholder panel follows the reward list (Details: the rows with unit prices, the
    /// lines as read).
    fn reward_changed(&mut self) {
        let lang = self.language();
        let realm = self.realm().name().to_string();
        let Some(r) = &self.reward else {
            return;
        };
        let notes = r.detail_notes(lang);
        let model = PanelModel {
            header: i18n::key(lang, "reward.header"),
            realm,
            language: Some(self.reward_lang.to_string()),
            notes,
            ..PanelModel::default()
        };
        self.placeholder = Some((model, String::new()));
    }

    /// The scan's answer, or its time-out (review edit 8).
    fn poll_reward(&mut self, now: u64) {
        while let Ok(out) = self.reward_rx.try_recv() {
            if self.reward_scan.is_some_and(|(s, _)| s == out.session) {
                self.reward_scan = None;
            }
            let current = self
                .reward
                .as_ref()
                .is_some_and(|r| r.session == out.session && r.status == reward::Status::Scanning);
            if current {
                self.reward_read(out);
            }
        }
        if let Some((session, started)) = self.reward_scan {
            if now.saturating_sub(started) > reward::READ_TIMEOUT_MS {
                self.reward_scan = None;
                let mut types = Vec::new();
                if let Some(r) = self.reward.as_mut().filter(|r| r.session == session) {
                    r.fail(Msg::new("spirit.line.reward.timeout"));
                    types = r.ask_pending();
                }
                self.ask_reward_types(session, &types);
                self.log(LogCategory::Error, "reward scan: no answer in time");
                self.reward_changed();
            }
        }
    }

    fn reward_read(&mut self, out: reward::ScanOutcome) {
        let lang = self.reward_lang;
        let read = match out.result {
            Err(f) => {
                self.log(
                    LogCategory::Error,
                    &format!("reward scan failed: {}", f.log_text()),
                );
                let m = f.msg(self.language());
                let mut types = Vec::new();
                if let Some(r) = self.reward.as_mut() {
                    r.fail(m);
                    types = r.ask_pending();
                }
                self.ask_reward_types(out.session, &types);
                self.reward_changed();
                return;
            }
            Ok(read) => read,
        };
        let intl = read.intl.clone();
        let entries = read.entries.clone();
        let Some(entries) = entries else {
            let m = if lang == "zh-TW" {
                Msg::new("spirit.line.error").p(
                    "error",
                    i18n::text(
                        self.language(),
                        &bridge::error_msg(&ErrorState::NeedZhData(
                            "appraiser data refresh --realm tw".into(),
                        )),
                    )
                    .0,
                )
            } else {
                Msg::new("spirit.line.reward.no_lists")
            };
            let mut types = Vec::new();
            if let Some(r) = self.reward.as_mut() {
                r.fail(m);
                types = r.ask_pending();
            }
            self.ask_reward_types(out.session, &types);
            self.reward_changed();
            return;
        };
        let league = self.usable_league();
        let prices = if !self.ninja_ok() {
            reward::Prices::NoRealm
        } else if league.is_none() {
            reward::Prices::NoLeague
        } else {
            reward::Prices::Priced
        };
        let priced = prices == reward::Prices::Priced;
        let session = out.session;
        let Some(r) = self.reward.as_mut() else {
            return;
        };
        r.occluded = read.occluded;
        let panel = read.panel.clone().unwrap_or_else(|| {
            appraiser_core::reward::choose_panel(&read.read, read.left_limit, &entries, |_| None)
        });
        let types = r.apply(panel, &entries, intl.as_deref().unwrap_or(&[]), prices);
        // the smoke report's diagnostic (the decoy's own text on a CI runner)
        #[cfg(feature = "smoke")]
        {
            r.smoke_words = read.read.words.clone();
            r.smoke_tiles = read.smoke_tiles.clone();
        }
        let rows = r.read_rows;
        // counts and time only: never a name, a quantity or a total (review edit 12)
        if r.panel == reward::Panel::Holdings {
            let tiles = read.tiles;
            let pass = match read.tile_ms {
                Some(ms) if !read.tile_failed => {
                    format!("; quantity pass: {tiles} tiles in {} ms", ms)
                }
                Some(ms) => format!("; quantity pass failed after {ms} ms"),
                None if read.tile_failed => "; quantity pass failed (out of time)".to_string(),
                None => String::new(),
            };
            self.log(
                LogCategory::Price,
                &format!(
                    "holdings scan: {rows} rows read in {} ms{pass}",
                    read.elapsed_ms
                ),
            );
        } else {
            self.log(
                LogCategory::Price,
                &format!("reward scan: {rows} rows read in {} ms", read.elapsed_ms),
            );
        }
        if priced {
            self.ask_reward_types(session, &types);
        }
        self.reward_changed();
    }

    /// Asks poe.ninja (through the worker's 30-minute cache) for the exchange types of the
    /// reward list on show, under its session.
    fn ask_reward_types(&mut self, session: u64, types: &[&'static str]) {
        if types.is_empty() || !self.ninja_ok() {
            return;
        }
        let Some(league) = self.usable_league() else {
            return;
        };
        for &kind in types {
            self.reward_waiting.push_back(kind);
            self.submit(Job::Ninja {
                session,
                league: league.clone(),
                kind: kind.to_string(),
                exchange: true,
            });
        }
    }

    /// The reward list on show (tests).
    pub fn reward(&self) -> Option<&reward::Reward> {
        self.reward.as_ref()
    }

    /// The spirit's 50 ms checks (S-C): an open, unlocked, unfocused bubble closes by the linger
    /// rule, which pauses while another of the app's windows is in front (settings); the look's
    /// pause timer. Clicks need no check: the window's shape lets them through (S-A).
    fn spirit_tick(&mut self, now: u64) {
        let look = match &self.reward {
            Some(r) => r.decide(self.language()).0,
            None => spirit::spirit_state(self.language(), &self.spirit_facts()),
        };
        self.spirit.note_look(look, now);
        if !self.spirit.is_visible() || now.saturating_sub(self.last_spirit_check) < OPEN_CHECK_MS {
            return;
        }
        self.last_spirit_check = now;
        let open = self.overlay.is_open();
        if !open
            || self.overlay.is_locked()
            || self.focus.state() == FocusState::Panel
            || self.last_front == appraiser_shell::spirit::Front::Own
        {
            self.spirit.reset_linger();
        } else {
            let l = self.spirit_layout(open);
            let cursor = self.platform.cursor();
            let ctrl = self.platform.modifiers().ctrl;
            if self.spirit.linger_tick(ctrl, cursor, &l, now) {
                self.overlay.close();
                self.close_session();
                self.log(
                    LogCategory::Hotkey,
                    "spirit bubble closed after the linger time",
                );
            }
        }
    }

    /// Timers and worker results; never blocks.
    pub fn tick(&mut self) {
        let now = self.now();
        if now.saturating_sub(self.last_foreground_check) >= FOREGROUND_CHECK_MS {
            self.last_foreground_check = now;
            // the foreground read once for the hotkeys, the focus toggle and the spirit (audit)
            let fr = self.platform.front();
            let game = appraiser_shell::game::classify(fr.window.as_ref())
                == appraiser_shell::game::GameState::Poe2;
            self.hotkeys.tick_with(self.platform.as_mut(), game, fr.own);
            if game {
                self.focus.note_game(fr.handle);
            }
            // S-A: the spirit shows with the game, stays for the app's own windows, hides after
            // another program has been in front for two checks; an unknown foreground keeps it
            if self.presenter == Presenter::Spirit {
                self.spirit_foreground(&fr, now);
            }
        }
        if self.presenter == Presenter::Spirit {
            self.spirit_tick(now);
        }
        // OV3; LK3 and LK5: no key-state read for a locked panel or in window mode; the spirit's
        // bubble has its own linger rule instead (S-C)
        if self.presenter == Presenter::Panel
            && self.overlay.needs_checks()
            && self.focus.state() != FocusState::Panel
            && now.saturating_sub(self.last_overlay_check) >= OPEN_CHECK_MS
        {
            self.last_overlay_check = now;
            if self.overlay.watch(self.platform.as_ref()).is_some() {
                self.close_session();
            }
        }
        self.sync_settings();
        // UP5: the unattended check, from the timer only, never on the hotkey path
        if self.cfg.release.unattended && !self.update.checking {
            let last = self
                .cfg
                .cache_dir
                .as_deref()
                .map(|c| update::read_stamp(c).last_attempt_ms)
                .unwrap_or(0);
            if update::unattended_due(
                self.settings.update_check,
                now,
                self.update.started_ms,
                last,
            ) {
                self.start_update_check(false);
            }
        }
        // 0.4.1 L1/R9: one league fetch per start, from the timer only, 5 s after start; not on
        // first launch (no league saved) and not with the setting off
        if self.cfg.release.auto_leagues
            && !self.leagues_at_start
            && now.saturating_sub(self.update.started_ms) >= LEAGUES_START_DELAY_MS
        {
            self.leagues_at_start = true;
            let saved = self
                .settings
                .leagues
                .get(&self.realm_at_start)
                .is_some_and(|l| !l.trim().is_empty());
            if self.settings.league_refresh && saved {
                self.log(LogCategory::Net, "league list fetched at start");
                let base = self.trade_base();
                self.submit(Job::Leagues { base });
            }
        }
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
        self.poll_reward(now);
        self.poll_engine();
        self.idle_engine(now);
        self.publish_build();
    }

    fn on_event(&mut self, ev: Event) {
        let current = self.session_id;
        match ev {
            Event::Done { session } => {
                self.pending = self.pending.saturating_sub(1);
                if let Some(n) = self.session_jobs.get_mut(&session) {
                    *n = n.saturating_sub(1);
                    if *n == 0 {
                        self.session_jobs.remove(&session);
                    }
                }
            }
            Event::DataRefreshed {
                realm,
                error,
                rejected,
            } => match error {
                None => {
                    self.log(LogCategory::Net, &format!("data for {realm} refreshed"));
                    // UL5: a broken list was kept aside; the old one stays, and we say so
                    for (kind, reason) in &rejected {
                        self.log(
                            LogCategory::Error,
                            &format!("{kind} list for {realm} rejected: {reason}"),
                        );
                    }
                    let rejected_msg = rejected
                        .first()
                        .map(|(kind, _)| Msg::new("msg.list_rejected").k("list", list_key(kind)));
                    // B3-1: the catalog is rebuilt before the next parse; UL3's facts too
                    self.catalogs.clear();
                    *self.data_info.borrow_mut() = None;
                    self.reparse_open_item();
                    if rejected_msg.is_some() {
                        self.message = rejected_msg;
                    }
                }
                Some(e) => {
                    self.log(
                        LogCategory::Error,
                        &format!("data refresh for {realm} failed: {e}"),
                    );
                    if let Some(p) = self.placeholder.as_mut() {
                        p.0.notes.push(Msg::new("msg.download_failed"));
                    } else {
                        self.message = Some(Msg::new("msg.download_failed"));
                    }
                }
            },
            Event::Leagues(l) => {
                self.log(LogCategory::Net, &format!("{} leagues fetched", l.len()));
                let realm = self.realm_at_start.clone();
                // LG3: an empty answer never empties a stored list
                if l.is_empty() {
                    self.hub.set_leagues_error(Some("lg.reason.site_changed"));
                } else {
                    self.hub.store_leagues(&realm, l.clone());
                    self.hub.set_leagues_error(None);
                    // L2/R14: a saved league the fresh list lacks is noticed, never changed
                    let missing = self
                        .settings
                        .leagues
                        .get(&realm)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty() && !l.contains(s));
                    if let Some(name) = &missing {
                        self.log(
                            LogCategory::Settings,
                            &format!("the saved league {name} is not in the fetched list"),
                        );
                    }
                    self.league_notice = missing
                        .as_ref()
                        .map(|name| Msg::new("lg.saved_missing").p("name", name));
                    self.hub.set_league_saved_missing(missing);
                    self.leagues = l;
                }
            }
            Event::LeaguesFailed { reason, detail } => {
                // LG1, LG3: nothing is blocked or emptied; the settings window says why
                self.log(
                    LogCategory::Net,
                    &format!("league list not fetched: {detail}"),
                );
                self.hub.set_leagues_error(Some(reason));
            }
            Event::Releases { manual, result } => self.on_releases(manual, result),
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
                status,
                skipped,
                inexact,
            } if session == current => {
                // SC5: a readable search and fetch end their runs
                self.site_changed_run.remove("search");
                self.site_changed_run.remove("fetch");
                self.log(
                    LogCategory::Price,
                    &format!(
                        "search done: {} listings fetched of {total} found",
                        listings.len()
                    ),
                );
                let listings_len = listings.len();
                self.last_listings = Some((listings, total));
                if let Some(s) = self.session.as_mut() {
                    s.set_search_id(id);
                    s.set_result_total(total);
                    // JS1: labelled by what the job sent, not by the controls now
                    s.set_result_status(&status);
                    // TD3: entries that could not be read, of all the result held
                    s.set_unreadable(skipped, listings_len + skipped);
                    s.set_newer_version(false);
                    // XR1: a new search collapses the expanded row
                    s.set_expanded(None);
                    // IX: one note when the site marked the result inexact
                    if inexact {
                        s.add_note(Msg::new("note.inexact"));
                    }
                    s.set_error(None);
                }
                self.push_listing_blocks();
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
            } if self.reward.as_ref().is_some_and(|r| r.session == session) => {
                if exchange && kind == "Currency" {
                    self.currency = appraiser_net::decode::decode_ninja_exchange(&body).ok();
                    self.currency_at = Some(self.now());
                }
                if let Some(i) = self.reward_waiting.iter().position(|k| *k == kind) {
                    self.reward_waiting.remove(i);
                }
                match appraiser_core::ninja::parse_exchange_overview(&body) {
                    Ok(ov) => {
                        if let Some(r) = self.reward.as_mut() {
                            r.overview(&kind, &ov);
                        }
                    }
                    Err(_) => {
                        if let Some(r) = self.reward.as_mut() {
                            r.type_failed(&kind);
                        }
                    }
                }
                self.reward_changed();
            }
            Event::Failed {
                session,
                error,
                ninja: true,
                ninja_kind,
                ..
            } if self.reward.as_ref().is_some_and(|r| r.session == session) => {
                self.log(LogCategory::Net, &format!("poe.ninja: {error}"));
                // the failure belongs to its own type (review: never by queue order)
                if let Some(kind) = ninja_kind {
                    self.reward_waiting.retain(|k| *k != kind);
                    if let Some(r) = self.reward.as_mut() {
                        r.type_failed(&kind);
                    }
                }
                self.reward_changed();
            }
            Event::NinjaBody {
                session,
                kind,
                body,
                exchange,
            } => {
                if exchange && kind == "Currency" {
                    self.currency = appraiser_net::decode::decode_ninja_exchange(&body).ok();
                    self.currency_at = Some(self.now());
                    // the rate arrived after the listings: convert them now
                    if self.last_listings.is_some() {
                        self.push_listing_blocks();
                    }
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
                ninja_kind: _,
                site,
            } if session == current => {
                // SC3: the key skeleton once per distinct skeleton per run
                if let Some((what, skeleton)) = &site {
                    if self.skeletons_logged.insert(skeleton.clone()) {
                        self.log(
                            LogCategory::Net,
                            &format!("site changed ({what}): keys {skeleton}"),
                        );
                    }
                }
                if ninja {
                    self.log(LogCategory::Net, &format!("poe.ninja: {error}"));
                    if let Some(s) = self.session.as_mut() {
                        s.add_note(Msg::new("note.ninja_failed"));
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
                    // QC3/QC5: the filters stay as they are; the Trade link is offered
                    FailKind::SiteChanged => {
                        // SC5: three in a row suggest a newer version
                        let (what, skeleton) = site.clone().unwrap_or_default();
                        let run = self.site_changed_run.entry(what.clone()).or_insert(0);
                        *run += 1;
                        let newer = *run >= 3;
                        if let Some(s) = self.session.as_mut() {
                            s.set_newer_version(newer);
                        }
                        Some(ErrorState::SiteChanged {
                            what,
                            skeleton,
                            link: link.clone(),
                        })
                    }
                    FailKind::UnknownLeague => Some(ErrorState::UnknownLeague(
                        self.usable_league().unwrap_or_default(),
                    )),
                    FailKind::TooComplex(repeat) => Some(ErrorState::TooComplex {
                        message: error,
                        repeat,
                        link,
                    }),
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
        // SC4: an unreadable poe.ninja body fails its own block only, with this wording
        let unreadable = if exchange {
            appraiser_net::decode::decode_ninja_exchange(body).is_err()
        } else {
            appraiser_net::decode::decode_ninja_items(body).is_err()
        };
        if unreadable {
            self.log(LogCategory::Net, "poe.ninja answered in an unknown form");
            if let Some(s) = self.session.as_mut() {
                s.push_price(PriceBlock {
                    kind: PriceKind::Ninja,
                    lines: vec![Msg::new("price.site_changed").k("what", "what.ninja")],
                });
            }
            return;
        }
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
                appraiser_net::decode::decode_ninja_items(body)
                    .ok()
                    .map(|items| {
                        match items
                            .iter()
                            .find(|i| &i.name == name && (base.is_none() || i.base_type == *base))
                        {
                            Some(i) => {
                                let m = match i.count {
                                    Some(c) => Msg::new("price.ninja_item_count").p("count", c),
                                    None => Msg::new("price.ninja_item"),
                                }
                                .p("price", fmt(i.price))
                                .p("primary", &primary);
                                if i.low_confidence {
                                    Msg::new("price.ninja_item_low")
                                        .p("price", fmt(i.price))
                                        .p("primary", &primary)
                                } else {
                                    m
                                }
                            }
                            None => Msg::new("price.ninja_none"),
                        }
                    })
            }
            (NinjaRequest::Exchange { kind: k, name }, true) if k == kind => {
                appraiser_net::decode::decode_ninja_exchange(body)
                    .ok()
                    .map(|ov| {
                        match self.zh_stack.as_ref().map_or_else(
                            || ninja::currency_quote(&ov, name, None),
                            |s| {
                                // B12a A4: by id, then the English name; the block names it as copied
                                ninja::currency_quote_by(&ov, &s.id, s.english.as_deref(), None)
                            },
                        ) {
                            Some(q) => match q.rate_exalted {
                                Some(e) => {
                                    Msg::new("price.ninja_quote_exalted").p("exalted", fmt(e.0))
                                }
                                None => Msg::new("price.ninja_quote"),
                            }
                            .p("name", name)
                            .p("rate", fmt(q.rate_primary.0))
                            .p("primary", &q.primary),
                            None => Msg::new("price.ninja_none_currency").p("name", name),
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

    /// The display unit in force (owner's addition to 4.2).
    pub fn display_currency(&self) -> &str {
        match self.settings.display_currency.as_str() {
            "chaos" => "chaos",
            "divine" => "divine",
            _ => "exalted",
        }
    }

    /// The panel's unit toggle: through `apply_patch`, remembered, no request; the listing and
    /// converted blocks are rebuilt in the new unit.
    pub fn set_display_currency(&mut self, unit: &str) -> Result<(), String> {
        if !ninja::DISPLAY_UNITS.contains(&unit) {
            return Err(format!("unknown unit {unit}"));
        }
        self.set_settings(&serde_json::json!({ "display_currency": unit }))
            .map_err(|e| {
                e.iter()
                    .map(|f| f.message.clone())
                    .collect::<Vec<_>>()
                    .join("; ")
            })?;
        if self.last_listings.is_some() {
            self.push_listing_blocks();
        }
        Ok(())
    }

    /// CL1–CL3: puts the URL Trade would open on the clipboard as text; nothing is opened and no
    /// request is made. Refused while a capture owns the clipboard; absent without a league.
    pub fn copy_link(&mut self) -> Result<(), String> {
        let usable = self.usable_league().is_some();
        let Some(s) = self.session.as_ref() else {
            return Err("no panel is open".into());
        };
        if !usable || s.model().error == Some(ErrorState::NeedLeague) {
            return Err("no link without a league".into());
        }
        let url = s.model().trade_link.clone();
        let written = match self.capture.begin() {
            None => None,
            Some(_guard) => Some(self.platform.write_clipboard_text(&url)),
        };
        match written {
            None => {
                self.message = Some(Msg::new("msg.copy_busy"));
                self.log(LogCategory::Price, "link not copied: a capture is running");
            }
            Some(Ok(())) => {
                // bounded: the last few links only
                self.copied.push(url);
                if self.copied.len() > COPIED_KEPT {
                    self.copied.remove(0);
                }
                if let Some(s) = self.session.as_mut() {
                    s.set_link_copied();
                }
                // CL2: the log records the action, not the URL
                self.log(LogCategory::Price, "link copied");
            }
            Some(Err(e)) => {
                self.message = Some(Msg::new("msg.copy_failed"));
                self.log(LogCategory::Price, &format!("link not copied: {e}"));
            }
        }
        Ok(())
    }

    /// CL2, tests only: marks a capture as running (or not) without a key press.
    #[cfg(feature = "test-support")]
    pub fn set_capture_busy(&self, busy: bool) {
        self.capture.force_busy(busy);
    }

    /// The listing block (summary per currency, each listing with its converted value) and the
    /// converted estimate, in the display unit, from the cached poe.ninja rates only; without a
    /// rate the original currencies only and one note (never a guessed rate).
    fn push_listing_blocks(&mut self) {
        let Some((listings, total)) = self.last_listings.clone() else {
            return;
        };
        let unit = self.display_currency().to_string();
        let unit_key = format!("unit.{unit}");
        let summary = summarize(&listings, (self.now() / 1000) as i64);
        let ov = self.currency.clone();
        let mut lines = vec![
            Msg::new("price.fetched")
                .p("fetched", listings.len())
                .p("total", total),
            Msg::new("price.per_currency"),
        ];
        // AG2: the oldest and the newest of the fetched listings
        let now_s = (self.now() / 1000) as i64;
        let ages: Vec<i64> = listings
            .iter()
            .filter_map(|l| {
                l.indexed
                    .as_deref()
                    .and_then(appraiser_core::price::parse_iso8601)
            })
            .map(|t| now_s - t)
            .collect();
        if let (Some(old), Some(new)) = (ages.iter().max(), ages.iter().min()) {
            let (on, ou) = age_parts(*old);
            let (nn, nu) = age_parts(*new);
            let msg = match (ou, nu) {
                ("age.just_now", _) => Msg::new("price.ages_all_now"),
                (_, "age.just_now") => Msg::new("price.ages_now").p("on", on).k("ou", ou),
                _ => Msg::new("price.ages")
                    .p("on", on)
                    .k("ou", ou)
                    .p("nn", nn)
                    .k("nu", nu),
            };
            lines.insert(1, msg);
        }
        for c in &summary.currencies {
            lines.push(
                match (&c.median, &c.label) {
                    (Some(m), _) => Msg::new("price.currency_median").p("median", fmt(m.0)),
                    (None, Some(_)) => Msg::new("price.currency_few"),
                    _ => Msg::new("price.currency_plain"),
                }
                .p("currency", &c.currency)
                .p("count", c.count)
                .p("lowest", fmt(c.lowest.0)),
            );
        }
        if summary.unpriced > 0 {
            lines.push(Msg::new("price.unpriced").p("count", summary.unpriced));
        }
        let mut rows = Vec::new();
        for (index, l) in listings.iter().enumerate() {
            let (Some(a), Some(c)) = (l.amount, l.currency.as_deref()) else {
                continue;
            };
            // XR1: this line is listing `index`'s row
            rows.push((lines.len(), index));
            let conv = ov.as_ref().and_then(|o| ninja::convert_to(a, c, o, &unit));
            // AG1: how long ago it was listed, in one coarse unit; nothing without a time
            let age = listing_age(l, now_s);
            let now = matches!(age, Some((_, "age.just_now")));
            let msg = match (conv, age) {
                (Some(v), Some(_)) if now => Msg::new("price.listing_converted_now")
                    .p("value", fmt(ninja::round_unit(v, &unit)))
                    .k("unit", &unit_key),
                (None, Some(_)) if now => Msg::new("price.listing_now"),
                (Some(v), Some(_)) => Msg::new("price.listing_converted_aged")
                    .p("value", fmt(ninja::round_unit(v, &unit)))
                    .k("unit", &unit_key),
                (Some(v), None) => Msg::new("price.listing_converted")
                    .p("value", fmt(ninja::round_unit(v, &unit)))
                    .k("unit", &unit_key),
                (None, Some(_)) => Msg::new("price.listing_aged"),
                (None, None) => Msg::new("price.listing"),
            };
            let msg = match age {
                Some((n, k)) => msg.p("n", n).k("age_unit", k),
                None => msg,
            };
            lines.push(msg.p("amount", fmt(a)).p("currency", c));
        }
        let mut conv_lines = Vec::new();
        match ov.as_ref() {
            Some(o) => {
                if let Some(c) = ninja::convert(&listings, o) {
                    let ex = ninja::units_per_primary(o, "exalted").unwrap_or(1.0);
                    let to_unit = |v_ex: f64| {
                        ninja::units_per_primary(o, &unit)
                            .map(|u| ninja::round_unit(v_ex / ex * u, &unit))
                    };
                    if let Some(v) = to_unit(c.lowest_exalted.0) {
                        // N2-1: the lowest names its own price
                        conv_lines.push(
                            Msg::new("price.converted")
                                .p("value", fmt(v))
                                .k("unit", &unit_key)
                                .p("amount", fmt(c.lowest_amount.0))
                                .p("currency", &c.lowest_currency),
                        );
                    }
                    if let Some(v) = c.median_exalted.and_then(|m| to_unit(m.0)) {
                        conv_lines.push(
                            Msg::new("price.converted_median")
                                .p("value", fmt(v))
                                .k("unit", &unit_key),
                        );
                    }
                    // N2-2: the lowest among common currencies when the cheapest is a stray
                    if let Some(cl) = &c.common_lowest {
                        if let Some(v) = to_unit(cl.exalted.0) {
                            conv_lines.push(
                                Msg::new("price.converted_common")
                                    .p("value", fmt(v))
                                    .k("unit", &unit_key)
                                    .p("amount", fmt(cl.amount.0))
                                    .p("currency", &cl.currency),
                            );
                        }
                    }
                }
                // the rate source and its age, once
                let (rate, per) = if unit == "divine" {
                    (ninja::units_per_primary(o, "exalted"), "unit.exalted")
                } else {
                    (ninja::units_per_primary(o, &unit), unit_key.as_str())
                };
                if let Some(r) = rate {
                    let minutes = self
                        .currency_at
                        .map(|t| self.now().saturating_sub(t) / 60_000)
                        .unwrap_or(0);
                    conv_lines.push(
                        Msg::new("price.rate_source")
                            .p(
                                "rate",
                                fmt(ninja::round_unit(
                                    r,
                                    if unit == "divine" { "exalted" } else { &unit },
                                )),
                            )
                            .k("unit", per)
                            .p("minutes", minutes),
                    );
                }
            }
            None => lines.push(Msg::new("price.no_conversion")),
        }
        if let Some(s) = self.session.as_mut() {
            s.set_listing_rows(rows);
            s.push_price(PriceBlock {
                kind: PriceKind::Listings,
                lines,
            });
            if !conv_lines.is_empty() {
                // JS2: the unit toggle re-renders by design, so the block says what it shows in
                let mut lines = vec![Msg::new("price.shown_in").k("unit", &unit_key)];
                lines.extend(conv_lines);
                s.push_price(PriceBlock {
                    kind: PriceKind::Converted,
                    lines,
                });
            }
        }
    }

    fn show_exchange(&mut self) {
        let Some(body) = &self.exchange_body else {
            return;
        };
        let offers = match appraiser_net::decode::decode_exchange(body) {
            Ok((_, offers)) => offers,
            Err(_) => {
                // SC4: the exchange block fails on its own, with the site-changed wording
                if let Some(s) = self.session.as_mut() {
                    s.push_price(PriceBlock {
                        kind: PriceKind::Exchange,
                        lines: vec![Msg::new("price.site_changed").k("what", "what.exchange")],
                    });
                }
                return;
            }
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
        let mut line = vec![Msg::new("price.exchange")
            .p("offers", s.offers)
            .p("counted", s.counted)
            .p("outliers", s.outliers)];
        if let Some(m) = s.median_ratio {
            line.push(Msg::new("price.exchange_median").p("median", fmt(m.0)));
        } else if s.label.is_some() {
            line.push(Msg::new("price.exchange_thin"));
        }
        // JS2: the exchange block names the status its request was sent with
        if let Some(st) = self
            .exchange_request
            .as_ref()
            .and_then(|r| r["query"]["status"]["option"].as_str())
        {
            line.insert(
                0,
                Msg::new("price.exchange_status").k("status", crate::bridge::status_key(st)),
            );
        }
        if let Some(sess) = self.session.as_mut() {
            sess.push_price(PriceBlock {
                kind: PriceKind::Exchange,
                lines: line,
            });
        }
    }

    fn catalog(&mut self, realm: Realm) -> Result<&Catalog, ErrorState> {
        let key = realm.name();
        if !self.catalogs.contains_key(key) {
            let c = catalog::load_in(
                self.cfg.data_dir.as_deref(),
                self.cfg.cache_dir.as_deref(),
                realm,
                self.now(),
                self.cfg.release.release_folder,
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

    /// U4/U5: the unique was changed in the panel: what was in flight for the old choice is
    /// dropped, and poe.ninja is asked for the new one as on open (PM2); the trade search
    /// follows from the panel's own effect.
    fn unique_changed(&mut self) {
        if let Some(w) = &self.worker {
            w.cancel(self.session_id);
        }
        self.session_id += 1;
        self.last_listings = None;
        let realm = self.realm();
        let Some((item, plan)) = self
            .session
            .as_ref()
            .map(|s| (s.item().clone(), s.open_plan(realm, None)))
        else {
            return;
        };
        // by modifiers there is no English name for poe.ninja
        let by_name = item.name.as_deref().is_some_and(|n| n.is_ascii());
        self.ninja_request = plan.ninja.filter(|_| by_name && self.ninja_ok());
        if let Some(NinjaRequest::Items { kind, .. }) = self.ninja_request.clone() {
            let league = self.usable_league().unwrap_or_default();
            self.submit(Job::Ninja {
                session: self.session_id,
                league,
                kind,
                exchange: false,
            });
        }
    }

    fn close_session(&mut self) {
        if let Some(w) = &self.worker {
            w.cancel(self.session_id);
        }
        self.session = None;
        self.placeholder = None;
        self.reward = None;
        self.reward_waiting.clear();
        // every close path collapses the spirit's bubble state (audit); a new bubble opens anew
        self.spirit.closed();
        self.ninja_request = None;
        self.exchange_request = None;
        self.exchange_body = None;
        self.exchange_pair = None;
        self.last_listings = None;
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
        if slot == HotkeySlot::Reward {
            self.reward_pressed();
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
                self.message = Some(Msg::new(INPUT_BLOCKED_KEY));
                self.log(
                    LogCategory::Hotkey,
                    &format!("error: the copy key was not sent: {reason}"),
                );
            }
            CaptureOutcome::NoItem => self.message = Some(Msg::new(NO_ITEM_KEY)),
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
                match self.open_item(&text) {
                    Ok(()) if self.presenter == Presenter::Spirit => {
                        if slot == HotkeySlot::Locked || was_locked {
                            // the spirit's bubble locks where the spirit is (S-C)
                            let r = self.spirit_window_rect(true);
                            self.overlay.open_locked(r);
                        }
                    }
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
                        self.message = Some(bridge::error_msg(&e));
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
        // F1-1: `auto` follows the language of the item text, remembered for the next start
        let item_lang = if zh { "zh-TW" } else { "en" };
        if appraiser_core::lang::detect(text).is_some()
            && self.settings.detected_language != item_lang
        {
            self.hub.set_detected(item_lang);
            self.sync_settings();
        }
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
            let rect = self.open_rect();
            if !self.overlay.is_locked() {
                self.open_overlay(rect);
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
        let (status, tolerance, pseudo, price_currency) = (
            self.settings.status.clone(),
            self.settings.tolerance,
            self.settings.pseudo,
            self.settings.price_currency.clone(),
        );
        // B12a A3: the TW static list the zh path already asks for (no new request path)
        let now_ms = self.cfg.clock.now_ms();
        let tw_static = self
            .cfg
            .cache_dir
            .as_deref()
            .and_then(|c| appraiser_data::refresh::load_static(c, "tw", now_ms).0)
            .map(|l| l.value);
        let auto_search = self.settings.auto_search;
        let zh_names = self.zh_names.clone();
        let catalog = self.catalog(realm)?;
        let item =
            parse(text, &catalog.pack).map_err(|e| ErrorState::Unsupported(e.to_string()))?;
        let tiers = appraiser_core::tiers::infer_tiers(&item, &catalog.pack);
        // B12: zh text on the international realm, resolved from the official lists and the pack
        let zh_res = appraiser_core::zh_intl::resolve(
            &item,
            &catalog.pack,
            realm == Realm::Intl,
            tw_static.as_deref(),
            catalog.static_entries.as_deref(),
            zh_names.as_deref(),
        );
        let copied_name = match (&item.name, &item.base_type) {
            (Some(n), Some(b)) => format!("{n}, {b}"),
            (None, Some(b)) => b.clone(),
            (Some(n), None) => n.clone(),
            (None, None) => String::new(),
        };
        use appraiser_core::identify::UniqueMatch;
        use appraiser_core::zh_intl::ZhResolution;
        let as_copied = (item.name.clone(), item.base_type.clone());
        // Z5: the name wins over a confident modifier-route winner; both go to the log
        let mut disagreement = None;
        let zh_view = match &zh_res {
            ZhResolution::NamedUnique { c, by_mods } => {
                if let UniqueMatch::Identified(w) = by_mods {
                    if w.name != c.name {
                        disagreement = Some(format!(
                            "zh unique named {} by its name; its modifiers point at {}",
                            c.name, w.name
                        ));
                    }
                }
                Some(appraiser_shell::model::ZhUniqueView {
                    state: "named".into(),
                    english: Some((c.name.clone(), c.base_type.clone())),
                    agree: c.agree,
                    of: c.of,
                    own: c.own,
                    candidates: appraiser_core::zh_intl::unique_candidates(
                        &item,
                        &catalog.pack,
                        &zh_res,
                    ),
                    as_copied,
                    named: Some(c.name.clone()),
                })
            }
            ZhResolution::Unique(m) => {
                let cands =
                    appraiser_core::zh_intl::unique_candidates(&item, &catalog.pack, &zh_res);
                Some(match m {
                    UniqueMatch::Identified(c) => appraiser_shell::model::ZhUniqueView {
                        state: "identified".into(),
                        english: Some((c.name.clone(), c.base_type.clone())),
                        agree: c.agree,
                        of: c.of,
                        own: c.own,
                        candidates: cands,
                        as_copied,
                        named: None,
                    },
                    UniqueMatch::Offered(cs) => appraiser_shell::model::ZhUniqueView {
                        state: "offered".into(),
                        candidates: cs.clone(),
                        as_copied,
                        ..Default::default()
                    },
                    UniqueMatch::None => appraiser_shell::model::ZhUniqueView {
                        state: "none".into(),
                        as_copied,
                        ..Default::default()
                    },
                })
            }
            ZhResolution::Stackable(_) | ZhResolution::Untouched => None,
        };
        let zh_stack = match &zh_res {
            ZhResolution::Stackable(s) => Some(s.clone()),
            ZhResolution::Unique(_)
            | ZhResolution::NamedUnique { .. }
            | ZhResolution::Untouched => None,
        };
        let (item, opts_zh) =
            appraiser_core::zh_intl::apply(&item, &QueryOptions::default(), &zh_res);
        // LT1, PC2: the saved listing type and buyout currency start every check; the rarity
        // always starts from the item (RR3)
        let opts = QueryOptions {
            status,
            tolerance_pct: tolerance,
            pseudo,
            realm,
            realm_ids: catalog.realm_ids.clone(),
            price_currency,
            // IL2: the base's cap from the pack
            ilvl_cap: appraiser_core::tiers::ilvl_cap(&item, &catalog.pack),
            zh_resolved: opts_zh.zh_resolved,
            english_type: opts_zh.english_type.clone(),
            unique_by_mods: opts_zh.unique_by_mods,
            unique_name_only: opts_zh.unique_name_only,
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
            .map(|e| (e.id.clone(), e.group.clone()))
            // B12a: a zh name matched in the TW list carries its id and group
            .or(zh_stack.as_ref().map(|s| (s.id.clone(), s.group.clone())));
        let mut session =
            match PanelSession::new(text.to_string(), item, tiers, opts, league.clone()) {
                Ok(s) => s,
                // B12c C2: what still needs an English name opens a clear state with "Open the trade
                // site" (the league's search page, no query) instead of failing
                Err(ErrorState::NeedsEnglishName(m)) if zh && realm == Realm::Intl => {
                    let link = if league.is_empty() {
                        format!("{}/trade2", appraiser_core::link::site_for(realm))
                    } else {
                        format!(
                            "{}/trade2/search/poe2/{}",
                            appraiser_core::link::site_for(realm),
                            appraiser_core::link::percent_encode(&league)
                        )
                    };
                    let model = PanelModel {
                        header: copied_name.clone(),
                        name_line: copied_name.clone(),
                        realm: realm.name().into(),
                        language: Some("zh-TW".into()),
                        error: Some(ErrorState::NeedsEnglishName(m)),
                        trade_link: link,
                        ..PanelModel::default()
                    };
                    self.close_session();
                    self.session_id += 1;
                    let rect = self.open_rect();
                    if !self.overlay.is_locked() {
                        self.open_overlay(rect);
                    }
                    self.placeholder = Some((model, text.to_string()));
                    self.log(
                        LogCategory::Price,
                        "panel opened: the item needs its English name",
                    );
                    return Ok(());
                }
                Err(e) => return Err(e),
            };
        if zh_stack.is_some() || zh_view.is_some() {
            session.set_copied_name(Some(copied_name.clone()));
            session.set_zh(zh_stack.is_some(), zh_view);
        }
        if let Some(line) = disagreement {
            self.log(LogCategory::Price, &line);
        }
        // UL2: half or more of the counted lines not understood: the patch-day note with the
        // age of each list in use, and Update the lists for this realm
        if session.item().line_counts().patch_day() {
            let pack_date = self
                .catalogs
                .get(realm.name())
                .map(|c| c.pack_date.clone())
                .unwrap_or_default();
            let ages = ["stats", "items", "static"]
                .iter()
                .map(|kind| {
                    let t =
                        self.cfg.cache_dir.as_deref().and_then(|c| {
                            appraiser_data::refresh::fetched_at(c, realm.name(), kind)
                        });
                    match t {
                        Some(t) => Msg::new("ul.age_fetched")
                            .k("list", list_key(kind))
                            .p("date", ymd(t)),
                        None if *kind == "stats" => Msg::new("ul.age_pack")
                            .k("list", list_key(kind))
                            .p("date", &pack_date),
                        None => Msg::new("ul.age_none").k("list", list_key(kind)),
                    }
                })
                .collect();
            session.set_patch_day(Some((ages, realm.name().to_string())));
        }
        for n in self.notes.clone() {
            session.add_note(n);
        }
        // 0.4.1 L2: once, on the next check
        if let Some(n) = self.league_notice.take() {
            session.add_note(n);
        }
        let mut plan = session.open_plan(realm, group.as_ref().map(|g| g.1.as_str()));
        // B12a A2/A4: a zh stackable on the international realm: the bulk exchange by id (when
        // the international list does not lack it), poe.ninja by id then English name
        if let Some(s) = &zh_stack {
            plan.exchange = s.on_intl != Some(false);
            if let Some(appraiser_shell::model::NinjaRequest::Exchange { name, .. }) =
                plan.ninja.as_mut()
            {
                *name = copied_name.clone();
            }
            match s.on_intl {
                Some(false) => session.add_note(Msg::new("note.zh_not_on_exchange")),
                None => session.add_note(Msg::new("note.zh_intl_list_missing")),
                Some(true) => {}
            }
        }
        self.zh_stack = zh_stack.clone();
        // B12a: an item search that would name no item is never sent
        if session.needs_english_name() {
            plan.search = false;
        }
        // U4: an offered unique is not searched until the user chooses one
        if session
            .model()
            .search_options
            .zh_unique
            .as_ref()
            .is_some_and(|u| u.state == "offered")
        {
            plan.search = false;
            plan.ninja = None;
        }
        // B13 S3: with auto_search on, a rare or magic item searches at once, as uniques do
        let waits = !plan.search
            && matches!(
                session.item().rarity.as_deref(),
                Some("Rare" | "Magic" | "Normal")
            )
            && session.model().search_options.filters.is_some();
        if waits && auto_search {
            plan.search = true;
        }
        // B13 S1: an item that waits for Search says so
        session.set_press_search(waits && !auto_search);
        self.close_session();
        self.session_id += 1;
        let width = self.settings.panel_width as i32;
        let rect = match (self.mode_at_start, self.overlay.rect()) {
            // the spirit stays at its anchor; its bubble starts collapsed again
            _ if self.presenter == Presenter::Spirit => self.open_rect(),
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
            _ => self.open_rect(),
        };
        self.open_overlay(rect);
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
            session.mark_searched();
            self.submit(Job::Search {
                session: id,
                base: base.clone(),
                league: league.clone(),
                body: session.body(),
                fetch: 10,
                status: status_of(&session.body()),
            });
        }
        if plan.exchange {
            if let Some((want, _)) = &group {
                let have = exchange::default_have(want);
                self.exchange_pair = Some((want.clone(), have.to_string()));
                // E2: the exchange status setting (default `any`)
                let status = exchange::parse_exchange_status(&self.settings.exchange_status)
                    .unwrap_or_else(|_| exchange::DEFAULT_EXCHANGE_STATUS.to_string());
                let request = exchange::build_exchange(want, have, &status);
                // LT4, PC3: an exchange check: no listing-status or currency control, and the
                // exchange's own request is shown
                session.set_exchange(Some(appraiser_shell::model::ExchangeView {
                    // A5: a zh item matched by id is named as copied, never by its id
                    want: if self.zh_stack.is_some() {
                        session.model().name_line.clone()
                    } else {
                        want.clone()
                    },
                    // A5: and so is what it is priced in (the TW list's name for the id)
                    have: self
                        .zh_stack
                        .as_ref()
                        .and(tw_static.as_deref())
                        .and_then(|l| l.iter().find(|e| e.id == have))
                        .map_or_else(|| have.to_string(), |e| e.text.clone()),
                    status: status.clone(),
                }));
                self.exchange_request = Some(request.clone());
                let body = request.to_string();
                self.submit(Job::Exchange {
                    session: id,
                    base,
                    league,
                    body,
                });
            } else {
                session.add_note(Msg::new("note.not_in_static"));
            }
        }
        self.session = Some(session);
        Ok(())
    }

    pub fn act(&mut self, a: PanelAction) {
        let usable = self.usable_league();
        let Some(s) = self.session.as_mut() else {
            // a placeholder panel (B2-2) can only be closed, or (C2) open the trade site
            if a == PanelAction::Close && self.placeholder.is_some() {
                self.close_bubble();
            }
            if a == PanelAction::Trade {
                if let Some(url) = self.placeholder.as_ref().map(|p| p.0.trade_link.clone()) {
                    if !url.is_empty()
                        && appraiser_shell::opener::url_openable(&url)
                        && self.platform.open_url(&url).is_ok()
                    {
                        self.opened.push(url);
                    }
                }
            }
            return;
        };
        let effect = s.apply(&a);
        if matches!(a, PanelAction::ChooseUnique(_)) && effect != PanelEffect::Nothing {
            self.unique_changed();
        }
        let Some(s) = self.session.as_mut() else {
            return;
        };
        match effect {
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
                let status = status_of(&body);
                self.submit(Job::Search {
                    session: id,
                    base,
                    league,
                    body,
                    fetch: 10,
                    status,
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
                // SC2: a "site changed" state adds the answer's key names, never values
                let skeleton = match &s.model().error {
                    Some(ErrorState::SiteChanged { skeleton, .. }) => Some(skeleton.as_str()),
                    _ => None,
                };
                let url = appraiser_shell::report::report_url_with_skeleton(
                    env!("CARGO_PKG_VERSION"),
                    &s.model().realm,
                    &lang,
                    s.item_text(),
                    s.body_json(),
                    skeleton,
                );
                if appraiser_shell::opener::url_openable(&url)
                    && self.platform.open_url(&url).is_ok()
                {
                    self.opened.push(url);
                }
            }
            PanelEffect::Close => self.close_bubble(),
        }
    }

    /// The Close control, for an item's panel or a placeholder alike: closed, and keyboard focus
    /// (if it had it) given back with the no-activate style restored.
    fn close_bubble(&mut self) {
        self.overlay.close();
        self.close_session();
        let was_panel = self.focus.state() == FocusState::Panel;
        self.focus.panel_closed(self.platform.as_mut());
        if was_panel {
            self.requests.push(WindowRequest::RestoreNoActivate);
        }
    }

    /// Opens the overlay at `rect`. Without a real cursor (the development platform) the
    /// cursor check would close an overlay panel before it is seen, so it opens locked there.
    fn open_overlay(&mut self, rect: Rect) {
        if self.presenter == Presenter::Panel
            && self.mode_at_start == PanelMode::Overlay
            && !self.platform.has_real_cursor()
        {
            self.overlay.open_locked(rect);
        } else {
            self.overlay.open(rect);
        }
    }

    pub fn panel(&self) -> Option<&PanelModel> {
        self.session
            .as_ref()
            .map(|s| s.model())
            .or(self.placeholder.as_ref().map(|p| &p.0))
    }

    /// LT4: the bulk-exchange request planned for the open check, if any.
    pub fn exchange_request(&self) -> Option<serde_json::Value> {
        self.exchange_request.clone()
    }

    /// XR1: expand one fetched listing (by index) or collapse; no request is sent.
    pub fn expand_listing(&mut self, index: Option<usize>) -> Result<(), String> {
        let Some(s) = self.session.as_mut() else {
            return Err("no panel is open".into());
        };
        let e = match index {
            None => None,
            Some(i) => {
                if !s.model().listing_rows.iter().any(|(_, l)| *l == i) {
                    return Err(format!("no listing {i}"));
                }
                let detail = self
                    .last_listings
                    .as_ref()
                    .and_then(|(ls, _)| ls.get(i))
                    .and_then(|l| l.detail.as_deref().cloned());
                Some((i, detail))
            }
        };
        let now_s = (self.cfg.clock.now_ms() / 1000) as i64;
        let age = index
            .and_then(|i| self.last_listings.as_ref().and_then(|(ls, _)| ls.get(i)))
            .and_then(|l| listing_age(l, now_s))
            .map(|(n, k)| match k {
                "age.just_now" => Msg::new("xr.listed_now"),
                k => Msg::new("xr.listed").p("n", n).k("unit", k),
            });
        s.set_expanded(e);
        s.set_expanded_age(age);
        Ok(())
    }

    /// CL1: links this state put on the clipboard, in order.
    pub fn copied_links(&self) -> Vec<String> {
        self.copied.clone()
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

    /// Who presents results (the spirit spec, S-F).
    pub fn presenter(&self) -> Presenter {
        self.presenter
    }

    /// The window a capture's result is shown in, for the focus toggle and the no-activate
    /// style (S-C): `spirit` when it presents, `panel` otherwise.
    pub fn presenting_label(&self) -> &'static str {
        match self.presenter {
            Presenter::Spirit => "spirit",
            Presenter::Panel => "panel",
        }
    }

    /// The spirit's state, for tests and the view.
    pub fn spirit(&self) -> &Spirit {
        &self.spirit
    }

    /// Where a new result opens: at the cursor for the panel (OV1), at the spirit's anchor on
    /// the cursor's monitor for the spirit (S-A).
    fn open_rect(&mut self) -> Rect {
        let cursor = self.platform.cursor();
        let work = self.platform.work_area_at(cursor);
        match self.presenter {
            Presenter::Panel => place(cursor, self.settings.panel_width as i32, PANEL_HEIGHT, work),
            Presenter::Spirit => {
                let now = self.now_ms();
                let was = self.spirit.is_visible();
                self.spirit.open_at(work, now);
                if !was {
                    self.log(LogCategory::Hotkey, "spirit shown (a bubble opened)");
                }
                self.spirit_window_rect(true)
            }
        }
    }

    /// The spirit window with or without its bubble (S-C).
    fn spirit_window_rect(&self, open: bool) -> Rect {
        self.spirit_layout(open).window
    }

    fn spirit_layout(&self, open: bool) -> appraiser_shell::spirit::Layout {
        let b = open.then(|| {
            self.spirit
                .bubble_size(self.settings.panel_width as i32, PANEL_HEIGHT)
        });
        self.spirit.layout(b)
    }

    /// The open bubble's window follows a new size, Details, or a new anchor.
    fn resize_spirit(&mut self) {
        if self.presenter != Presenter::Spirit || !self.overlay.is_open() {
            return;
        }
        let r = self.spirit_window_rect(true);
        if self.overlay.rect() != Some(r) {
            self.overlay.resize(r);
        }
    }

    /// The page measured the collapsed bubble (S-A `SpiritSize`); refused out of range.
    pub fn spirit_size(&mut self, w: f64, h: f64, scale: f64) -> Result<(), String> {
        if self.presenter != Presenter::Spirit {
            return Err("no spirit on this platform".into());
        }
        self.spirit.report_size(w, h, scale)?;
        self.log_event_verbose(
            LogCategory::Hotkey,
            &format!("spirit size reported: {w:.0}x{h:.0} at scale {scale:.2}"),
        );
        self.resize_spirit();
        Ok(())
    }

    /// The bubble's Details button (S-C): the full panel content, or back to one sentence.
    pub fn spirit_details(&mut self, open: bool) -> Result<(), String> {
        if self.presenter != Presenter::Spirit || !self.overlay.is_open() {
            return Err("no bubble is open".into());
        }
        self.spirit.expanded = open;
        self.resize_spirit();
        Ok(())
    }

    /// The spirit window as the binary applies it: shown or hidden, where, and its shape (S-A);
    /// `None` when the panel presents.
    pub fn spirit_frame(&self) -> Option<spirit::Frame> {
        (self.presenter == Presenter::Spirit).then(|| {
            // the rectangle and the shape from the same layout: the shape is measured from the
            // rectangle actually applied (review of b7b2702)
            let l = self.spirit_layout(self.overlay.is_open());
            spirit::Frame {
                visible: self.spirit.is_visible(),
                rect: l.window,
                region: l.region(self.spirit.scale),
            }
        })
    }

    /// The compare of the open item, as `compare_view` shows it.
    fn spirit_compare(&self) -> Option<(&compare::Compare, &compare::SavedBuild)> {
        let b = self.build.as_ref()?;
        let c = self.compare.as_ref()?;
        (self.panel_item_text() == Some(c.text.as_str())).then_some((c, b))
    }

    /// What the spirit's words read (S-D).
    pub fn spirit_facts(&self) -> spirit::Facts<'_> {
        spirit::Facts {
            panel: self.panel(),
            compare: self.spirit_compare(),
            busy: self
                .session_jobs
                .get(&self.session_id)
                .is_some_and(|n| *n > 0)
                && self.panel().is_some(),
            now_ms: self.now_ms(),
            hotkey: self.settings.hotkey.clone(),
        }
    }

    /// The spirit part of the view (S-B, S-C): look, label, sentence, motion, pause, anchor.
    pub fn spirit_view(&self) -> Option<serde_json::Value> {
        if self.presenter != Presenter::Spirit {
            return None;
        }
        let lang = self.language();
        let (look, line) = match &self.reward {
            Some(r) => r.decide(lang),
            None => spirit::decide(lang, &self.spirit_facts()),
        };
        // paused only once the timer has seen this look (the next tick restarts it otherwise)
        let paused = self.spirit.paused(self.now_ms()) && self.spirit.look() == look;
        Some(serde_json::json!({
            "anchor": self.spirit.anchor.name(),
            "look": look.name(),
            "label": i18n::key(lang, match look {
                spirit::Look::Idle => "spirit.state.idle",
                spirit::Look::Busy => "spirit.state.busy",
                spirit::Look::Attention => "spirit.state.attention",
            }),
            "line": i18n::text(lang, &line).0,
            "open": self.overlay.is_open(),
            // a new bubble: the page measures it again, even at the last one's size (audit)
            "open_seq": self.spirit.open_seq(),
            "expanded": self.spirit.expanded,
            "motion": self.settings.spirit_motion,
            // the bubble's width in CSS pixels after the work-area clamp (finding 9)
            "bubble_width": self.spirit_layout(true).bubble.map(|b| {
                (f64::from(b.width()) / self.spirit.scale).round() as i64
            }),
            "paused": paused,
            // the Remnant pricing spec: the reward list's rows in screen order
            "reward": self.reward.as_ref().map(|r| r.view_json(lang)),
        }))
    }

    /// Notes for the user (settings warnings, font note, …).
    pub fn notes(&self) -> &[Msg] {
        &self.notes
    }

    pub fn add_note(&mut self, n: Msg) {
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

/// Item compare, phase 2 (docs/research/2026-12-03-appraiser-compare-ui.md) and phase 3a
/// (docs/research/2026-12-04-appraiser-compare-phase3a.md: the main-skill choice, idle stop,
/// refused builds).
impl AppState {
    fn engine_submit(&mut self, job: compare::Job) -> bool {
        let Some(factory) = self.cfg.engine.clone() else {
            return false;
        };
        // phase 3a, edit 7: a load or compare is engine activity; a submitted job restarts a
        // stopped engine
        if matches!(
            job,
            compare::Job::Load { .. } | compare::Job::Compare { .. }
        ) {
            self.last_engine_activity = self.now();
            self.engine_idle_stopped = false;
        }
        let h = self
            .engine
            .get_or_insert_with(|| compare::EngineHandle::spawn(factory));
        h.submit(job);
        true
    }

    fn new_gen(&mut self) -> u64 {
        self.next_gen += 1;
        self.next_gen
    }

    /// At launch (owner decision 3): `build.txt` is loaded, starting the engine before any
    /// capture; without it nothing starts. Phase 3a: the stored main-skill choice comes with it
    /// and is checked once the build has loaded.
    fn load_saved_build(&mut self) {
        let stored = compare::read_build(&self.cfg.settings_dir, bridge::MAX_PASTE);
        let (code, saved_ms, state) = match stored {
            compare::Stored::None => return,
            compare::Stored::TooLarge(when) => {
                self.log(
                    LogCategory::Error,
                    "build.txt is larger than the paste limit; not loaded",
                );
                (String::new(), when, compare::BuildState::TooLarge)
            }
            compare::Stored::Unreadable(when) => {
                self.log(LogCategory::Error, "build.txt is not text; not loaded");
                (String::new(), when, compare::BuildState::Unreadable)
            }
            compare::Stored::Code(code, when) => {
                let state = if self.cfg.engine.is_some() {
                    compare::BuildState::Loading
                } else {
                    compare::BuildState::Unavailable
                };
                (code, when, state)
            }
        };
        let gen = self.new_gen();
        if state == compare::BuildState::Loading {
            self.engine_submit(compare::Job::Load {
                code: code.clone(),
                gen,
                reply: None,
            });
            self.log(LogCategory::Settings, "saved build loading");
        }
        let dir = &self.cfg.settings_dir;
        let choice = compare::read_choice(dir);
        // a file that holds no choice is stale: said once the build has loaded
        let choice_note = choice.is_none() && compare::choice_file_exists(dir);
        self.build = Some(compare::SavedBuild {
            code,
            gen,
            state,
            saved_ms,
            choice,
            choice_note,
        });
        if choice_note {
            self.drop_choice_file("main skill choice unreadable");
        }
    }

    /// The saved build for the paste and settings windows, or null.
    pub fn build_view(&self) -> serde_json::Value {
        match &self.build {
            Some(b) => compare::build_json(self.language(), b, false),
            None => serde_json::Value::Null,
        }
    }

    /// Phase 3a, edit 10: the localhost page's build line (facts, main skill and its mark, no
    /// picker), given to the settings hub when it changes.
    fn publish_build(&mut self) {
        let v = self.build_view();
        if v != self.web_build {
            self.hub.lock().web_build = v.clone();
            self.web_build = v;
        }
    }

    /// Whether a build is saved (tests).
    pub fn build_state(&self) -> Option<compare::BuildState> {
        self.build.as_ref().map(|b| b.state.clone())
    }

    /// Phase 3a: the stored main-skill choice (tests).
    pub fn main_choice(&self) -> Option<compare::Choice> {
        self.build.as_ref().and_then(|b| b.choice.clone())
    }

    /// The paste window's build code (edit 1): the load is handed to the engine worker; the
    /// answer comes on the returned channel. `Err` with the message when this copy has no engine.
    pub fn submit_build(
        &mut self,
        code: String,
    ) -> Result<(u64, std::sync::mpsc::Receiver<compare::LoadOutcome>), Msg> {
        if self.cfg.engine.is_none() {
            return Err(Msg::new("build.unavailable_paste"));
        }
        let gen = self.new_gen();
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending_builds.push((gen, code.clone()));
        self.engine_submit(compare::Job::Load {
            code,
            gen,
            reply: Some(tx),
        });
        self.log(LogCategory::Settings, "pasted build loading");
        Ok((gen, rx))
    }

    /// The engine worker's answers; never blocks.
    pub fn poll_engine(&mut self) {
        while let Some(ev) = self.engine.as_ref().and_then(|h| h.poll()) {
            // phase 3a, edit 7: an answer is engine activity too
            self.last_engine_activity = self.now();
            self.on_engine_event(ev);
        }
    }

    fn on_engine_event(&mut self, ev: compare::Event) {
        use compare::{BuildState, CompareOutcome, CompareState, LoadOutcome};
        match ev {
            compare::Event::Loaded { gen, outcome } => {
                if let Some(i) = self.pending_builds.iter().position(|p| p.0 == gen) {
                    let (_, code) = self.pending_builds.remove(i);
                    match outcome {
                        LoadOutcome::Loaded(facts) => {
                            let saved_ms = match compare::write_build(&self.cfg.settings_dir, &code)
                            {
                                Ok(t) => t,
                                Err(e) => {
                                    // not stored, so not adopted: the stored build stays in force
                                    self.log(
                                        LogCategory::Error,
                                        &format!("build.txt not written: {}", e.kind()),
                                    );
                                    self.restore_engine_build();
                                    return;
                                }
                            };
                            // phase 3a: a new paste clears the main-skill choice
                            if compare::choice_file_exists(&self.cfg.settings_dir) {
                                self.drop_choice_file("main skill choice cleared by a new build");
                            }
                            self.build = Some(compare::SavedBuild {
                                code,
                                gen,
                                state: BuildState::Ready(facts),
                                saved_ms,
                                choice: None,
                                choice_note: false,
                            });
                            self.log(LogCategory::Settings, "pasted build saved");
                            self.build_changed();
                        }
                        LoadOutcome::Unreadable => {
                            self.log(LogCategory::Settings, "pasted build not read by PoB");
                            self.stop_engine_without_build();
                        }
                        LoadOutcome::Refused { newer, .. } => {
                            self.log(
                                LogCategory::Settings,
                                if newer {
                                    "pasted build refused: newer PoB"
                                } else {
                                    "pasted build refused: version"
                                },
                            );
                            self.stop_engine_without_build();
                        }
                        LoadOutcome::Failed { kind, cmd } => {
                            self.log(LogCategory::Error, &format!("engine error: {kind} ({cmd})"));
                            self.stop_engine_without_build();
                        }
                    }
                    return;
                }
                let Some(b) = self.build.as_mut().filter(|b| b.gen == gen) else {
                    return;
                };
                let (state, line) = match outcome {
                    LoadOutcome::Loaded(f) => (BuildState::Ready(f), "saved build loaded".into()),
                    LoadOutcome::Unreadable | LoadOutcome::Refused { newer: false, .. } => {
                        (BuildState::Unreadable, "saved build not read by PoB".into())
                    }
                    LoadOutcome::Refused { newer: true, pob } => (
                        BuildState::Newer(pob),
                        "saved build refused: newer PoB".into(),
                    ),
                    LoadOutcome::Failed { kind, cmd } => {
                        (BuildState::Failed, format!("engine error: {kind} ({cmd})"))
                    }
                };
                b.state = state.clone();
                let ready = matches!(state, BuildState::Ready(_));
                self.log(
                    if ready {
                        LogCategory::Settings
                    } else {
                        LogCategory::Error
                    },
                    &line,
                );
                if ready {
                    // phase 3a, edit 4: after every load of the stored build; then a compare
                    // that waited for the build goes with its main group
                    self.check_choice();
                    self.submit_compare(false);
                } else if let Some(c) = self
                    .compare
                    .as_mut()
                    .filter(|c| c.state == CompareState::Calculating)
                {
                    // a compare waiting for this build will not get an answer
                    c.state = if state == BuildState::Failed {
                        CompareState::Failed
                    } else {
                        CompareState::Build
                    };
                }
            }
            compare::Event::Compared { id, gen, outcome } => {
                // edit 5, edit 6: an answer for an older item or build is dropped
                if id != self.compare_id || self.build.as_ref().map(|b| b.gen) != Some(gen) {
                    return;
                }
                // only a calculating section for a ready build takes an answer: a saved build
                // PoB could not read keeps its own line (review item 2)
                if self
                    .compare
                    .as_ref()
                    .is_none_or(|c| c.id != id || c.state != CompareState::Calculating)
                    || !matches!(
                        self.build.as_ref().map(|b| &b.state),
                        Some(BuildState::Ready(_))
                    )
                {
                    return;
                }
                let state = match outcome {
                    CompareOutcome::Result(v) => CompareState::Done(v),
                    CompareOutcome::NoBuild => CompareState::Failed,
                    CompareOutcome::Failed { kind, cmd } => {
                        self.log(LogCategory::Error, &format!("engine error: {kind} ({cmd})"));
                        CompareState::Failed
                    }
                };
                if let Some(c) = self.compare.as_mut() {
                    c.state = state;
                    c.starting = false;
                }
            }
        }
    }

    /// Phase 3a, edit 4: a stored choice the loaded build no longer holds (index, skill name and
    /// weapon-set label) is deleted; automatic is used and the build line says so. An open item
    /// is compared again when the main group changed under it.
    fn check_choice(&mut self) {
        let Some(b) = self.build.as_mut() else {
            return;
        };
        let compare::BuildState::Ready(f) = &b.state else {
            return;
        };
        if b.choice.as_ref().is_none_or(|c| c.matches(f)) {
            return;
        }
        b.choice = None;
        b.choice_note = true;
        self.drop_choice_file("main skill choice no longer matches the build");
        self.build_changed();
    }

    fn drop_choice_file(&mut self, why: &str) {
        if let Err(e) = compare::remove_choice(&self.cfg.settings_dir) {
            self.log(
                LogCategory::Error,
                &format!("build-main.txt not deleted: {}", e.kind()),
            );
        }
        self.log(LogCategory::Settings, why);
    }

    /// Phase 3a (edit 5): the settings window's main-skill choice, `menu_action`'s
    /// `set_main_group{index}`: 0 is automatic (deletes `build-main.txt`); 1..n must be an index
    /// of the build's measurable groups. Refused while the build is not ready. The open item is
    /// compared again.
    pub fn set_main_group(&mut self, index: u64) -> Result<(), String> {
        let dir = self.cfg.settings_dir.clone();
        let Some(b) = self.build.as_mut() else {
            return Err("no build is saved".into());
        };
        let compare::BuildState::Ready(f) = &b.state else {
            return Err("the build is not ready".into());
        };
        if index == 0 {
            compare::remove_choice(&dir).map_err(|e| format!("not saved: {}", e.kind()))?;
            b.choice = None;
            b.choice_note = false;
            self.log(LogCategory::Settings, "main skill: automatic");
        } else {
            let g = i64::try_from(index)
                .ok()
                .and_then(|i| f.group(i))
                .ok_or_else(|| format!("no measurable group {index}"))?;
            let c = compare::Choice::of(g);
            compare::write_choice(&dir, &c).map_err(|e| format!("not saved: {}", e.kind()))?;
            b.choice = Some(c);
            b.choice_note = false;
            self.log(LogCategory::Settings, "main skill chosen");
        }
        self.build_changed();
        Ok(())
    }

    /// The group compares send: the choice, else the automatic main group (phase 3a, edit 6).
    fn compare_group(&self) -> Option<i64> {
        self.build
            .as_ref()
            .and_then(|b| b.main_group())
            .map(|m| m.0)
    }

    /// Phase 3a, edit 7: the engine stops after `engine_idle_minutes` without a load or compare,
    /// only while the build is ready, no pasted build is loading and no compare is calculating.
    fn idle_engine(&mut self, now: u64) {
        let minutes = u64::from(self.settings.engine_idle_minutes);
        if minutes == 0
            || self.engine_idle_stopped
            || self.engine.is_none()
            || !self.pending_builds.is_empty()
            || !matches!(
                self.build.as_ref().map(|b| &b.state),
                Some(compare::BuildState::Ready(_))
            )
            || self
                .compare
                .as_ref()
                .is_some_and(|c| c.state == compare::CompareState::Calculating)
            || now.saturating_sub(self.last_engine_activity) < minutes * 60_000
        {
            return;
        }
        if let Some(h) = &self.engine {
            h.submit(compare::Job::Idle);
        }
        self.engine_idle_stopped = true;
        self.log(LogCategory::Settings, "engine stopped after idle minutes");
    }

    /// The localhost page's settings view (the hub's), for tests (phase 3a, edit 10).
    pub fn hub_view_for_test(&self) -> serde_json::Value {
        self.hub.view(&[])
    }

    /// The compare staleness key (tests: a new choice bumps it, phase 3a edit 11).
    pub fn compare_id(&self) -> u64 {
        self.compare_id
    }

    /// Phase 3a: whether the engine was stopped for idleness (tests).
    pub fn engine_idle_stopped(&self) -> bool {
        self.engine_idle_stopped
    }

    /// The generation of the build in force (tests, the paste window).
    pub fn build_gen(&self) -> Option<u64> {
        self.build.as_ref().map(|b| b.gen)
    }

    /// The paste window gave up waiting for generation `gen` (review item 1): its late answer is
    /// never adopted or written, and the engine is brought back to the stored build.
    pub fn abandon_build(&mut self, gen: u64) {
        let before = self.pending_builds.len();
        self.pending_builds.retain(|p| p.0 != gen);
        if self.pending_builds.len() != before {
            self.log(
                LogCategory::Error,
                "pasted build not saved: no answer in time",
            );
            self.restore_engine_build();
        }
    }

    /// A pasted build the engine may now hold was not adopted: the stored build is loaded again
    /// under a new generation (its line unchanged), a calculating compare follows it with the
    /// chosen group (phase 3a, edit 6); without a stored build the engine is stopped.
    fn restore_engine_build(&mut self) {
        use compare::BuildState;
        let Some(b) = self.build.as_ref() else {
            self.stop_engine_without_build();
            return;
        };
        if !matches!(b.state, BuildState::Ready(_) | BuildState::Loading) {
            return;
        }
        let code = b.code.clone();
        let gen = self.new_gen();
        if let Some(b) = self.build.as_mut() {
            b.gen = gen;
        }
        self.engine_submit(compare::Job::Load {
            code,
            gen,
            reply: None,
        });
        self.submit_compare(true);
    }

    /// Hands the calculating compare to the engine worker once the build is ready, with the
    /// main group in force (phase 3a, edit 6); `again`: also when it was sent before (the build's
    /// generation changed).
    fn submit_compare(&mut self, again: bool) {
        let Some(gen) = self
            .build
            .as_ref()
            .filter(|b| matches!(b.state, compare::BuildState::Ready(_)))
            .map(|b| b.gen)
        else {
            return;
        };
        let group = self.compare_group();
        let starting = self.engine_idle_stopped;
        let Some((raw, id)) = self
            .compare
            .as_ref()
            .filter(|c| c.state == compare::CompareState::Calculating && (again || !c.submitted))
            .map(|c| (c.text.clone(), c.id))
        else {
            return;
        };
        self.engine_submit(compare::Job::Compare {
            raw,
            id,
            gen,
            group,
        });
        if let Some(c) = self.compare.as_mut() {
            c.submitted = true;
            // edit 7: the engine stopped for idleness starts again for this compare
            c.starting = starting;
        }
    }

    /// No build stored and no paste waiting: no engine process (CP6).
    fn stop_engine_without_build(&mut self) {
        if self.build.is_none() && self.pending_builds.is_empty() {
            if let Some(h) = &self.engine {
                h.submit(compare::Job::Stop);
            }
        }
    }

    /// The build changed (pasted, or its main skill chosen): an open item is compared again.
    fn build_changed(&mut self) {
        let text = self.panel_item_text().map(str::to_string);
        self.compare_id += 1;
        self.compare = None;
        if let Some(t) = text {
            self.start_compare(&t);
        }
    }

    /// The text of the item the panel shows.
    fn panel_item_text(&self) -> Option<&str> {
        self.session
            .as_ref()
            .map(|s| s.item_text())
            .or(self.placeholder.as_ref().map(|p| p.1.as_str()))
    }

    /// An item opened (captured or pasted): its compare starts (edit 5).
    fn start_compare(&mut self, text: &str) {
        use compare::{BuildState, CompareState};
        self.compare_id += 1;
        self.compare = None;
        let Some((build_state, code)) = self
            .build
            .as_ref()
            .map(|b| (b.state.clone(), b.code.clone()))
        else {
            return;
        };
        let zh = appraiser_core::lang::detect(text) == Some(appraiser_core::lang::Language::ZhTw);
        let state = if zh {
            CompareState::ZhTw
        } else {
            match build_state {
                BuildState::Ready(_) | BuildState::Loading => CompareState::Calculating,
                // the next item tries again (the client restarts the engine)
                BuildState::Failed => {
                    let gen = self.new_gen();
                    if let Some(b) = self.build.as_mut() {
                        b.gen = gen;
                        b.state = BuildState::Loading;
                    }
                    self.engine_submit(compare::Job::Load {
                        code,
                        gen,
                        reply: None,
                    });
                    CompareState::Calculating
                }
                BuildState::Unreadable
                | BuildState::TooLarge
                | BuildState::Unavailable
                | BuildState::Newer(_) => CompareState::Build,
            }
        };
        self.compare = Some(compare::Compare {
            id: self.compare_id,
            text: text.to_string(),
            state,
            starting: false,
            submitted: false,
        });
        // a loading build sends it when it is ready (phase 3a)
        self.submit_compare(false);
    }

    /// An item captured or pasted: the panel opens (`open_text`) and its compare starts.
    pub fn open_item(&mut self, text: &str) -> Result<(), ErrorState> {
        self.open_text(text)?;
        self.start_compare(text);
        Ok(())
    }

    /// The panel's compare section, when a build is saved and the panel shows the item it is
    /// for (CP9: no build, no section).
    pub fn compare_view(&self) -> Option<serde_json::Value> {
        let b = self.build.as_ref()?;
        let c = self.compare.as_ref()?;
        if self.panel_item_text() != Some(c.text.as_str()) {
            return None;
        }
        Some(compare::view_json(self.language(), c, b))
    }

    /// "Remove build" (edit 8): `build.txt` deleted, the engine told to stop; returns at once.
    /// Phase 3a: the main-skill choice goes with it.
    pub fn remove_build(&mut self) {
        if let Err(e) = compare::remove_build(&self.cfg.settings_dir) {
            self.log(
                LogCategory::Error,
                &format!("build.txt not deleted: {}", e.kind()),
            );
        }
        if let Err(e) = compare::remove_choice(&self.cfg.settings_dir) {
            self.log(
                LogCategory::Error,
                &format!("build-main.txt not deleted: {}", e.kind()),
            );
        }
        self.build = None;
        self.pending_builds.clear();
        self.new_gen();
        self.compare_id += 1;
        self.compare = None;
        self.engine_idle_stopped = false;
        if let Some(h) = &self.engine {
            h.submit(compare::Job::Stop);
        }
        self.log(LogCategory::Settings, "build removed");
    }

    /// Quit (edit 7): the engine worker, for the caller to stop without the state lock.
    pub fn take_engine(&mut self) -> Option<compare::EngineHandle> {
        self.engine.take()
    }

    /// Whether the engine worker has been started (CP6: never without a build).
    pub fn engine_started(&self) -> bool {
        self.engine.is_some()
    }

    /// Tests: the open item's compare answered with `result` (edit 9's cases rendered through
    /// the same path as an engine answer).
    #[cfg(feature = "test-support")]
    pub fn set_compare_result_for_test(&mut self, result: serde_json::Value) {
        if let Some(c) = self.compare.as_mut() {
            c.state = compare::CompareState::Done(result);
        }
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
            release: Default::default(),
            engine: None,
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

/// B10-5: an application state holding the layout fixture: a Traditional Chinese rare with
/// every block present, in a temporary folder (feature `layout-check` only).
#[cfg(feature = "layout-check")]
pub fn layout_fixture_state(lang: &str, variant: Option<&str>) -> Result<AppState, String> {
    use appraiser_core::pack::{Meta, SCHEMA_VERSION};
    let dir = std::env::temp_dir().join(format!("appraiser-layout-{}-{lang}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let data = dir.join("data");
    appraiser_data::write_pack_full(
        &data,
        &appraiser_data::testpack::stats(),
        &appraiser_data::testpack::mods(),
        &appraiser_data::testpack::bases(),
        &[],
        &Meta {
            schema_version: SCHEMA_VERSION,
            pob_commit: "layout".into(),
            generated_at: "layout".into(),
        },
    )
    .map_err(|e| e.to_string())?;
    let cache = dir.join("cache");
    let entries: Vec<serde_json::Value> = appraiser_data::testpack::zh_stats()
        .iter()
        .chain(
            appraiser_data::testpack::stats()
                .iter()
                .filter(|s| s.id.starts_with("pseudo.")),
        )
        .map(|s| serde_json::json!({"id": s.id, "text": s.text, "type": s.kind}))
        .collect();
    let body = serde_json::json!({"result": [{"id": "all", "entries": entries}]}).to_string();
    appraiser_data::refresh::save(&cache, "tw", "stats", &body, 0).map_err(|e| e.to_string())?;
    let settings_dir = dir.join("settings");
    // the spirit spec (SP12): `spirit`, `spirit-error` and `spirit-details`, each optionally
    // `:360` for the bubble's width
    let spirit = variant.and_then(|v| v.strip_prefix("spirit"));
    let (spirit_kind, spirit_width) = match spirit.map(|r| r.split_once(':').unwrap_or((r, "420")))
    {
        Some((k, w)) => (Some(k), w.parse::<f32>().unwrap_or(420.0)),
        None => (None, 420.0),
    };
    let mut s = Settings {
        ui_language: lang.into(),
        panel_width: spirit_width,
        ..Settings::default()
    };
    s.leagues.insert("intl".into(), "Layout League".into());
    settings::save(&settings_dir, &s).map_err(|e| e.to_string())?;
    let no_network: TransportFactory = Arc::new(|| Err("the layout check makes no request".into()));
    let platform: Box<dyn Platform> = if spirit_kind.is_some() {
        let mut p = appraiser_shell::fake::FakePlatform::with_game("");
        p.spirit = true;
        Box::new(p)
    } else {
        Box::new(dev::DevPlatform)
    };
    let mut app = AppState::new(
        AppConfig {
            settings_dir,
            cache_dir: Some(cache),
            data_dir: Some(data),
            transport: no_network,
            clock: Arc::new(appraiser_net::SystemClock),
            trade_base: None,
            ninja_base: None,
            release: Default::default(),
            engine: None,
        },
        platform,
    );
    // round 5 C2: a waystone with every row: the tier, all eight property rows ticked, and an
    // unbound line, in the interface language under test
    if variant == Some("waystone") {
        app.open_text(include_str!(
            "../../../tests/fixtures/items/waystone_rare.txt"
        ))
        .map_err(|e| e.text())?;
        if let Some(sess) = app.session.as_mut() {
            for name in appraiser_core::endgame::MAP_FILTERS {
                sess.apply(&PanelAction::SetFilter {
                    name: name.into(),
                    on: true,
                });
            }
        }
        return Ok(app);
    }
    let text = "物品種類: 戒指\n稀有度: 稀有\n幽暗之環幽暗之環幽暗之環幽暗之環\n藍玉戒指\n--------\n品質: +20%\n護甲值: 120\n閃避值: 80\n能量護盾: 40\n--------\n插槽: S S\n--------\n物品等級: 79\n--------\n+24% 冰冷抗性 (implicit)\n--------\n+35 命中值\n+52 最大生命\n+31% 火焰抗性\n這是一行很長很長的無法對應文字用來測試換行行為與寬度限制是否正確\n";
    app.open_text(text).map_err(|e| e.text())?;
    if let Some(kind) = spirit_kind {
        // a long Chinese item name (the fixture's), a long error line, or the whole panel
        match kind {
            "-error" => {
                if let Some(sess) = app.session.as_mut() {
                    sess.set_error(Some(ErrorState::TooComplex {
                        message: "too complex".into(),
                        repeat: false,
                        link: "https://www.pathofexile.com/trade2".into(),
                    }));
                }
            }
            "-details" => app.spirit_details(true)?,
            _ => {}
        }
        return Ok(app);
    }
    if let Some(sess) = app.session.as_mut() {
        let long = "a".repeat(60);
        sess.add_note(Msg::new("note.not_in_static"));
        // (m) C2: the round-2 notes in the fixture too
        sess.set_patch_day(Some((
            vec![
                Msg::new("ul.age_fetched")
                    .k("list", "list.stats")
                    .p("date", "2026-12-01"),
                Msg::new("ul.age_pack")
                    .k("list", "list.items")
                    .p("date", "2026-11-30"),
                Msg::new("ul.age_none").k("list", "list.static"),
            ],
            "intl".to_string(),
        )));
        sess.set_unreadable(3, 10);
        sess.set_newer_version(true);
        // (n) C2: the item-filter block open, with its rows and the corrupted choice
        for name in ["ilvl", "quality", "sockets", "ar", "ev", "es"] {
            sess.apply(&PanelAction::SetFilter {
                name: name.into(),
                on: true,
            });
        }
        sess.apply(&PanelAction::SetCorrupted(Some(false)));
        // (o) XR5: one listing row expanded with a 60-line detail of long lines
        let zh_line = "這是一行很長的詞綴文字用來測試換行與寬度限制是否正確".repeat(4);
        let detail = appraiser_core::detail::ListingDetail {
            name: Some("幽暗之環".into()),
            base_type: Some("藍玉戒指".into()),
            rarity: Some("Rare".into()),
            item_level: Some(82),
            corrupted: true,
            identified: true,
            sockets: Some(2),
            properties: vec![appraiser_core::detail::DetailProperty {
                name: "品質".into(),
                value: "+20%".into(),
            }],
            mods: (0..59)
                .map(|i| appraiser_core::detail::DetailMod {
                    kind: if i < 2 { "implicit" } else { "explicit" }.into(),
                    text: format!("{zh_line} {i}"),
                    tier: Some(format!("P{}", i % 6 + 1)),
                    level: Some(70 + (i % 10) as u32),
                    stat: None,
                })
                .collect(),
            ..Default::default()
        };
        sess.set_listing_rows(vec![(2, 0)]);
        sess.set_expanded(Some((0, Some(detail))));
        sess.set_expanded_age(Some(Msg::new("xr.listed").p("n", 3).k("unit", "age.hours")));
        sess.push_price(PriceBlock {
            kind: PriceKind::Listings,
            lines: vec![
                Msg::new("price.fetched").p("fetched", 10).p("total", 1234),
                Msg::new("price.per_currency"),
                Msg::new("price.listing_converted")
                    .p("amount", "1")
                    .p("currency", &long)
                    .p("value", "0.0115")
                    .k("unit", "unit.exalted"),
            ],
        });
        sess.push_price(PriceBlock {
            kind: PriceKind::Converted,
            lines: vec![Msg::new("price.converted_common")
                .p("value", "0.2")
                .k("unit", "unit.exalted")
                .p("amount", "1")
                .p("currency", "regal")],
        });
    }
    // item compare edit 13: the same panel with the compare section under the prices: the
    // reference's two-slot ring result plus the two-handed result (its off-hand note) and a
    // skipped line
    // phase 3a: the compare section with a chosen main skill (its header), and `settings`: the
    // settings window with the main-skill picker under the build line
    // phase 3b: `jewel` shows a jewel result of five rows (two item sockets, three tree sockets)
    if variant == Some("compare") || variant == Some("settings") || variant == Some("jewel") {
        let reference: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../harness/tests/data/engine_reference.json"
        ))
        .map_err(|e| e.to_string())?;
        let calls = reference["calls"].as_array().cloned().unwrap_or_default();
        let (ring, two) = (&calls[3]["result"], &calls[4]["result"]);
        let mut result = ring.clone();
        let mut slots = ring["slots"].as_array().cloned().unwrap_or_default();
        slots.extend(two["slots"].as_array().cloned().unwrap_or_default());
        result["slots"] = serde_json::json!(slots);
        result["skipped"] = two["skipped"].clone();
        if variant == Some("jewel") {
            result = calls[8]["result"].clone();
            let mut rows = result["slots"].as_array().cloned().unwrap_or_default();
            for i in 1..=2u8 {
                let mut x = rows.first().cloned().unwrap_or_default();
                x["slot"] = serde_json::json!(format!("Body Armour Jewel Socket {i}"));
                x["equipped"] = serde_json::json!("Grim Spark, Ruby");
                x["socket"] =
                    serde_json::json!({"kind": "item", "parent": "Body Armour", "index": i});
                rows.insert(usize::from(i) - 1, x);
            }
            result["slots"] = serde_json::json!(rows);
        }
        app.build = Some(compare::SavedBuild {
            code: String::new(),
            gen: 1,
            state: compare::BuildState::Ready(compare::BuildFacts {
                class_name: "Mercenary".into(),
                ascendancy: Some("Gemling Legionnaire".into()),
                level: Some(95),
                main: Some((6, "Sunder".into())),
                groups: compare::groups_of(&calls[2]["result"]),
                weapon_set: 1,
                pob_version: reference["ready"]["version"].as_str().map(str::to_string),
            }),
            saved_ms: Some(0),
            choice: None,
            choice_note: false,
        });
        // the longest header: a chosen group
        let groups = compare::groups_of(&calls[2]["result"]);
        let chosen = reference["second"]["index"].as_i64().unwrap_or(0);
        if let (Some(b), Some(g)) = (
            app.build.as_mut(),
            groups.iter().find(|g| g.index == chosen),
        ) {
            b.choice = Some(compare::Choice::of(g));
        }
        app.compare = Some(compare::Compare {
            id: 1,
            text: text.to_string(),
            state: compare::CompareState::Done(result),
            starting: false,
            submitted: true,
        });
    }
    Ok(app)
}
