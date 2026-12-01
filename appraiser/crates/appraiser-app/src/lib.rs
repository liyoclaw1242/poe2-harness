//! The tray application's state and its pricing worker. The binary `appraiser-tray` wires this
//! to Tauri, the tray and the platform; tests drive it with a fake platform and mocks.

pub mod bridge;
pub mod catalog;
pub mod dev;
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
use appraiser_shell::capture::{Capture, CaptureOutcome};
use appraiser_shell::hotkeys::{HotkeyGuard, FOREGROUND_CHECK_MS};
use appraiser_shell::model::{
    open_plan, ErrorState, NinjaRequest, PanelAction, PanelEffect, PanelModel, PanelSession,
    PriceBlock, PriceKind, RateState,
};
use appraiser_shell::overlay::{place, Overlay, OPEN_CHECK_MS};
use appraiser_shell::platform::Platform;
use appraiser_shell::settings::{self, Settings};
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

/// Default panel height used to place it before the first frame.
pub const PANEL_HEIGHT: i32 = 560;

pub struct AppState {
    cfg: AppConfig,
    settings: Settings,
    hotkeys: HotkeyGuard,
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
        let loaded = settings::load(&cfg.settings_dir);
        AppState {
            hotkeys: HotkeyGuard::new(loaded.hotkey.clone()),
            settings: loaded.settings,
            notes: loaded.warnings,
            cfg,
            platform,
            capture: Capture::new(),
            overlay: Overlay::default(),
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
        }
    }

    fn now(&self) -> u64 {
        self.cfg.clock.now_ms()
    }

    fn realm(&self) -> Realm {
        appraiser_core::query::parse_realm(&self.settings.realm).unwrap_or(Realm::Intl)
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
        }
        if self.overlay.is_open() && now.saturating_sub(self.last_overlay_check) >= OPEN_CHECK_MS {
            self.last_overlay_check = now;
            let ctrl = self.platform.modifiers().ctrl;
            let cursor = self.platform.cursor();
            if self.overlay.tick(ctrl, cursor).is_some() {
                self.close_session();
            }
        }
        while let Some(ev) = self.worker.as_ref().and_then(|w| w.poll()) {
            self.on_event(ev);
        }
    }

    fn on_event(&mut self, ev: Event) {
        let current = self.session_id;
        match ev {
            Event::Done { .. } => self.pending = self.pending.saturating_sub(1),
            Event::Leagues(l) => self.leagues = l,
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
        self.ninja_request = None;
        self.exchange_body = None;
        self.exchange_pair = None;
    }

    /// The price-check hotkey fired.
    pub fn hotkey_pressed(&mut self) -> CaptureOutcome {
        let clock = ShellClock(self.cfg.clock.clone());
        let out = self
            .capture
            .press(self.platform.as_mut(), &clock, self.settings.copy_mode);
        if let CaptureOutcome::Item(text) = &out {
            let text = text.clone();
            if let Err(e) = self.open_text(&text) {
                self.notes.push(e.text());
            }
        }
        out
    }

    /// The paste window's Parse button (OV5), or a successful capture.
    pub fn open_text(&mut self, text: &str) -> Result<(), ErrorState> {
        let realm = self.realm();
        let league = self
            .settings
            .leagues
            .get(realm.name())
            .cloned()
            .unwrap_or_default();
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
        if league.is_empty() {
            session.add_note("Choose a league in the settings file before searching.".into());
        }
        for n in self.notes.clone() {
            session.add_note(n);
        }
        let plan = open_plan(session.item(), realm, group.as_ref().map(|g| g.1.as_str()));
        self.close_session();
        self.session_id += 1;
        let cursor = self.platform.cursor();
        let work = self.platform.work_area_at(cursor);
        let width = self.settings.panel_width as i32;
        self.overlay.open(place(cursor, width, PANEL_HEIGHT, work));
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
                let body = exchange::build_exchange(want, have, exchange::DEFAULT_EXCHANGE_STATUS)
                    .to_string();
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
        let Some(s) = self.session.as_mut() else {
            return;
        };
        match s.apply(&a) {
            PanelEffect::Nothing => {}
            PanelEffect::Search { league, body } => {
                if let RateState::Blocked { until_ms } = s.model().rate {
                    if self.cfg.clock.now_ms() < until_ms {
                        return;
                    }
                }
                s.set_error(None);
                let (id, base) = (self.session_id, self.trade_base());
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
            }
        }
    }

    pub fn panel(&self) -> Option<&PanelModel> {
        self.session.as_ref().map(|s| s.model())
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
        self.session.is_some()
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
        Ok(format!(
            "self-test ok: view of {} bytes, {rows} filters, get_view and act answered, no window, no request",
            text.len()
        ))
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}
