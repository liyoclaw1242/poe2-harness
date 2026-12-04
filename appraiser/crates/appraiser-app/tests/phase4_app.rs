//! Phase 4 in the app: C4 (commands and per-window capabilities), E4 (embedded folder,
//! generated permissions), N4-1, LK5/UI9 windows, FM (menu), RA2 (appearance in the view),
//! LG2 (nothing private in the log), LH at the app level, UI4x (front-end files), UI4x-3.

use appraiser_app::bridge;
use appraiser_app::{AppConfig, AppState, TransportFactory};
use appraiser_core::pack::{Meta, SCHEMA_VERSION};
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::{ReqwestTransport, SystemClock, Transport};
use appraiser_shell::fake::FakePlatform;
use appraiser_shell::settings::{self, Settings};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const L: &str = "Test League";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
fn ui_dir() -> PathBuf {
    crate_dir().join("ui")
}
fn fixtures() -> PathBuf {
    crate_dir().join("../../tests/fixtures")
}
fn item_text(name: &str) -> String {
    std::fs::read_to_string(fixtures().join("items").join(format!("{name}.txt"))).unwrap()
}
fn http(name: &str) -> String {
    std::fs::read_to_string(fixtures().join("http").join(name)).unwrap()
}
fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}
fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p4a-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn data_dir() -> PathBuf {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        let d = tmp("pack");
        appraiser_data::write_pack_full(
            &d,
            &appraiser_data::testpack::stats(),
            &appraiser_data::testpack::mods(),
            &appraiser_data::testpack::bases(),
            &[],
            &Meta {
                schema_version: SCHEMA_VERSION,
                pob_commit: "0".repeat(40),
                generated_at: "x".into(),
            },
        )
        .unwrap();
        d
    })
    .clone()
}

fn real_transport() -> TransportFactory {
    // loopback only: a test never reaches a real site, whatever base it was given
    struct LoopbackOnly(ReqwestTransport);
    impl Transport for LoopbackOnly {
        fn send(
            &self,
            req: &appraiser_net::transport::HttpRequest,
        ) -> Result<appraiser_net::transport::HttpResponse, appraiser_net::transport::TransportError>
        {
            if req.url.starts_with("http://127.0.0.1:") || req.url.starts_with("http://localhost:")
            {
                self.0.send(req)
            } else {
                Err(appraiser_net::transport::TransportError::Connect(format!(
                    "a test refused a request off loopback: {}",
                    req.url
                )))
            }
        }
    }
    Arc::new(|| {
        ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10))
            .map(|t| Box::new(LoopbackOnly(t)) as Box<dyn Transport>)
            .map_err(|e| e.to_string())
    })
}

struct Setup {
    settings_dir: PathBuf,
    cache: PathBuf,
}

fn setup(name: &str) -> Setup {
    let settings_dir = tmp(&format!("{name}-settings"));
    let cache = tmp(&format!("{name}-cache"));
    // the owner's zh-TW default (deliberate update): these tests read English texts
    let mut s = Settings {
        ui_language: "en".into(),
        ..Settings::default()
    };
    s.leagues.insert("intl".into(), L.into());
    settings::save(&settings_dir, &s).unwrap();
    // the stored league list (as Refresh leagues writes it)
    std::fs::write(
        cache.join("leagues.json"),
        json!({"intl": [L, "Other League", "<b>bold</b>"]}).to_string(),
    )
    .unwrap();
    Setup {
        settings_dir,
        cache,
    }
}

/// N3 (deliberate update): the app records only scheme and host of the local page, so tests
/// that need the full URL read the fake platform's own record.
fn app_logged(
    s: &Setup,
    transport: TransportFactory,
    trade: Option<String>,
) -> (AppState, Arc<std::sync::Mutex<Vec<String>>>) {
    let p = FakePlatform::default();
    let log = p.opened_log.clone();
    let a = AppState::new(
        AppConfig {
            settings_dir: s.settings_dir.clone(),
            cache_dir: Some(s.cache.clone()),
            data_dir: Some(data_dir()),
            transport,
            clock: Arc::new(SystemClock),
            trade_base: trade,
            ninja_base: None,
            release: Default::default(),
            engine: None,
        },
        Box::new(p),
    );
    (a, log)
}

fn app(s: &Setup, transport: TransportFactory, trade: Option<String>) -> AppState {
    AppState::new(
        AppConfig {
            settings_dir: s.settings_dir.clone(),
            cache_dir: Some(s.cache.clone()),
            data_dir: Some(data_dir()),
            transport,
            clock: Arc::new(SystemClock),
            trade_base: trade,
            ninja_base: None,
            release: Default::default(),
            engine: None,
        },
        Box::new(FakePlatform::default()),
    )
}

/// A transport that records whether anything was sent.
fn tripwire() -> (TransportFactory, Arc<AtomicBool>) {
    let touched = Arc::new(AtomicBool::new(false));
    let t = touched.clone();
    (
        Arc::new(move || {
            t.store(true, Ordering::SeqCst);
            Err("no network in this test".into())
        }),
        touched,
    )
}

fn settle(a: &mut AppState) {
    let start = Instant::now();
    loop {
        a.tick();
        if a.idle() || start.elapsed() > Duration::from_secs(15) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    a.tick();
}

// F1-3 and the owner's background upload (deliberate update): eleven commands
const NINE: [&str; 11] = [
    "get_view",
    "act",
    "paste_parse",
    "get_settings",
    "refresh_leagues",
    "set_settings",
    "get_log",
    "menu_action",
    "localhost",
    "get_strings",
    "set_background",
];

// ---------------------------------------------------------------- C4 / E4

#[test]
fn c4_3_each_window_has_exactly_its_commands() {
    let want: [(&str, &[&str]); 6] = [
        // F1-3 (deliberate update): every window gets get_strings; the settings window alone
        // gets the owner's set_background
        ("panel", &["get_view", "act", "get_strings"]),
        ("paste", &["paste_parse", "get_strings"]),
        (
            "settings",
            &[
                "get_settings",
                "set_settings",
                "refresh_leagues",
                "localhost",
                "get_strings",
                "set_background",
                // round (s) (deliberate update): the update and project-page buttons
                "menu_action",
            ],
        ),
        ("log", &["get_log", "get_strings"]),
        ("menu", &["get_view", "menu_action", "get_strings"]),
        // the spirit spec SP10 (deliberate update): the spirit window has the panel's commands
        ("spirit", &["get_view", "act", "get_strings"]),
    ];
    let dir = crate_dir().join("capabilities");
    let mut seen = BTreeSet::new();
    for e in std::fs::read_dir(&dir).unwrap() {
        let cap: Value = serde_json::from_str(&read(&e.unwrap().path())).unwrap();
        let windows: Vec<&str> = cap["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w.as_str().unwrap())
            .collect();
        assert_eq!(windows.len(), 1, "one window per capability: {cap}");
        let w = windows[0];
        assert!(seen.insert(w.to_string()), "{w} twice");
        let (_, cmds) = want.iter().find(|(l, _)| *l == w).expect("known window");
        let mut got: Vec<String> = cap["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap().to_string())
            .filter(|p| p.starts_with("allow-"))
            .collect();
        got.sort();
        let mut exp: Vec<String> = cmds
            .iter()
            .map(|c| format!("allow-{}", c.replace('_', "-")))
            .collect();
        exp.sort();
        assert_eq!(got, exp, "{w}");
    }
    assert_eq!(seen.len(), 6);
}

#[test]
fn e4_generated_permissions_name_exactly_the_commands() {
    let dir = crate_dir().join("permissions/autogenerated");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .trim_end_matches(".toml")
                .to_string()
        })
        .collect();
    names.sort();
    let mut want: Vec<String> = NINE.iter().map(|s| s.to_string()).collect();
    want.sort();
    assert_eq!(names, want);
    for c in NINE {
        let t = read(&dir.join(format!("{c}.toml")));
        assert!(t.contains(&format!("commands.allow = [\"{c}\"]")), "{c}");
    }
}

/// Every embedded file is HTML, CSS or JavaScript reached from a page (src, href or import).
#[test]
fn e4_embedded_folder_holds_only_referenced_page_files() {
    let mut all = BTreeSet::new();
    for e in std::fs::read_dir(ui_dir()).unwrap() {
        let p = e.unwrap().path();
        assert!(p.is_file(), "no folder inside ui/: {}", p.display());
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            [".html", ".css", ".js"].iter().any(|x| name.ends_with(x)),
            "{name}"
        );
        all.insert(name);
    }
    let mut reached: BTreeSet<String> = all
        .iter()
        .filter(|n| n.ends_with(".html"))
        .cloned()
        .collect();
    let mut queue: Vec<String> = reached.iter().cloned().collect();
    while let Some(f) = queue.pop() {
        let t = read(&ui_dir().join(&f));
        for pat in ["src=\"", "href=\"", "from \"./", "import(\"./"] {
            for (i, _) in t.match_indices(pat) {
                let rest = &t[i + pat.len()..];
                let r = rest[..rest.find('"').unwrap()]
                    .trim_start_matches("./")
                    .to_string();
                if reached.insert(r.clone()) {
                    queue.push(r);
                }
            }
        }
    }
    let unreferenced: Vec<&String> = all.difference(&reached).collect();
    assert!(unreferenced.is_empty(), "{unreferenced:?}");
    assert!(!crate_dir().join("ui/tests").exists());
}

#[test]
fn n4_1_about_blank_only() {
    use appraiser_app::nav::navigation_allowed as ok;
    assert!(ok("about:blank"));
    for bad in [
        "about:blank#x",
        "about:blank?x",
        "about:srcdoc",
        "ABOUT:BLANK#",
        "data:text/html,x",
        "blob:http://tauri.localhost/x",
    ] {
        assert!(!ok(bad), "{bad}");
    }
}

#[test]
fn ui9_lk5_window_definitions_by_mode() {
    use appraiser_app::winspec::window_defs_for;
    use appraiser_shell::overlay::PanelMode;
    let o = window_defs_for(PanelMode::Overlay);
    let labels: Vec<&str> = o.iter().map(|d| d.label).collect();
    assert_eq!(labels, ["panel", "paste", "settings", "log", "menu"]);
    let menu = o.iter().find(|d| d.label == "menu").unwrap();
    assert!(menu.always_on_top && menu.focusable && !menu.decorations && !menu.visible);
    let log = o.iter().find(|d| d.label == "log").unwrap();
    assert!(log.decorations && log.focusable && !log.always_on_top);
    for d in &o {
        assert!(ui_dir().join(d.url).is_file(), "{}", d.url);
    }
    let w = window_defs_for(PanelMode::Window);
    let panel = &w[0];
    assert_eq!(panel.label, "panel");
    assert!(panel.decorations && panel.focusable && !panel.always_on_top && !panel.skip_taskbar);
}

// ---------------------------------------------------------------- C4-2 / C4-4: hostile input

#[test]
fn c4_4_new_commands_refuse_hostile_input() {
    let s = setup("c44");
    let (t, touched) = tripwire();
    let mut a = app(&s, t, None);
    bridge::paste_parse(&mut a, item_text("rare_ring")).unwrap();
    // act: the three new tags and nothing else
    for bad in [
        json!({"action": "pin", "x": 1}),
        json!({"action": "focus_game", "window": 3}),
        json!({"action": "drag_to", "x": "1", "y": 2}),
        json!({"action": "drag_to", "x": 1}),
        json!({"action": "drag_to", "x": 1, "y": 2, "url": "x"}),
        json!({"action": "drag_to", "x": 1e300, "y": 2}),
        json!({"action": "focus"}),
    ] {
        assert!(bridge::act(&mut a, bad.clone()).is_err(), "{bad}");
    }
    assert!(bridge::act(&mut a, json!({"action": "pin"})).is_ok());
    assert!(bridge::act(&mut a, json!({"action": "drag_to", "x": 10.5, "y": 20})).is_ok());
    assert!(bridge::act(&mut a, json!({"action": "focus_game"})).is_ok());
    // set_settings: a patch for apply_patch, capped at 16 KB
    for bad in [
        json!({"theme": "neon"}),
        json!({"url": "https://example.com"}),
        json!({"leagues": {"intl": "Not Stored"}}),
        json!([1, 2]),
        json!("tolerance"),
        json!({"accent": "x".repeat(17 * 1024)}),
    ] {
        assert!(bridge::set_settings(&mut a, bad.clone()).is_err(), "{bad}");
    }
    let ok = bridge::set_settings(&mut a, json!({"tolerance": 15, "realm": "tw"})).unwrap();
    assert_eq!(ok["values"]["tolerance"], 15);
    assert!(ok["restart"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r == "realm"));
    assert_eq!(a.settings().realm, "intl", "realm waits for a restart");
    // get_log: category and text filter, 200 characters at most
    for bad in [
        json!({"category": "secrets", "text": ""}),
        json!({"category": null, "text": "x".repeat(201)}),
        json!({"category": null, "text": "", "path": "/etc/passwd"}),
        json!({"text": 5}),
    ] {
        assert!(bridge::get_log(&a, bad.clone()).is_err(), "{bad}");
    }
    assert!(bridge::get_log(&a, json!({"category": "settings", "text": ""})).is_ok());
    // menu_action: a closed set
    for bad in [
        json!({"action": "set_league", "league": "Elsewhere"}),
        json!({"action": "set_league"}),
        json!({"action": "open_url", "url": "https://example.com"}),
        json!({"action": "close", "extra": 1}),
        json!({"action": "open_paste", "path": "x"}),
    ] {
        assert!(bridge::menu_action(&mut a, bad.clone()).is_err(), "{bad}");
    }
    for ok in [
        json!({"action": "open_paste"}),
        json!({"action": "open_settings"}),
        json!({"action": "open_log"}),
        json!({"action": "close"}),
    ] {
        assert!(bridge::menu_action(&mut a, ok.clone()).is_ok(), "{ok}");
    }
    // localhost: start, stop, status; never a token or a URL back to the page
    for bad in [
        json!({"action": "start", "port": 80}),
        json!({"action": "bind", "host": "0.0.0.0"}),
        json!("start"),
    ] {
        assert!(bridge::localhost(&mut a, bad.clone()).is_err(), "{bad}");
    }
    let off = bridge::localhost(&mut a, json!({"action": "start"}));
    assert!(off.is_err(), "the setting is off by default");
    assert!(
        !touched.load(Ordering::SeqCst),
        "none of this sent a request"
    );
}

#[test]
fn lh_app_start_opens_the_browser_and_returns_no_token() {
    let s = setup("lhapp");
    let mut st = settings::load(&s.settings_dir).settings;
    st.localhost = true;
    settings::save(&s.settings_dir, &st).unwrap();
    let (t, _) = tripwire();
    let (mut a, platform_log) = app_logged(&s, t, None);
    let r = bridge::localhost(&mut a, json!({"action": "start"})).unwrap();
    let text = r.to_string();
    assert_eq!(a.opened_urls(), vec!["http://127.0.0.1".to_string()]);
    let opened = platform_log.lock().unwrap().clone();
    assert_eq!(opened.len(), 1, "{opened:?}");
    let url = &opened[0];
    assert!(url.starts_with("http://127.0.0.1:"), "{url}");
    let token = url.trim_end_matches('/').rsplit('/').next().unwrap();
    assert_eq!(token.len(), 32);
    assert!(
        !text.contains(token) && !text.contains("127.0.0.1"),
        "{text}"
    );
    assert_eq!(r["running"], true);
    let st = bridge::localhost(&mut a, json!({"action": "status"})).unwrap();
    assert_eq!(st["running"], true);
    bridge::localhost(&mut a, json!({"action": "stop"})).unwrap();
    assert!(
        !appraiser_shell::opener::url_openable(url),
        "old URL useless"
    );
    let log = a.log_lines(None, "").join("\n");
    assert!(!log.contains(token), "token not logged");
}

// ---------------------------------------------------------------- FM

#[test]
fn fm3_opening_the_menu_sends_nothing_and_reads_the_cache_only() {
    let s = setup("fm3");
    let (t, touched) = tripwire();
    let mut a = app(&s, t, None);
    let v = a.open_menu();
    assert_eq!(v["menu"]["league"], L);
    assert!(v["menu"]["leagues"].as_array().unwrap().len() >= 2);
    assert!(
        v["menu"]["rate"]
            .as_str()
            .unwrap()
            .contains("first price check"),
        "{v}"
    );
    for _ in 0..20 {
        a.tick();
    }
    assert!(!touched.load(Ordering::SeqCst));
    // with a poe.ninja cache: the divine rate and its 7-day change, still no request
    let ninja = s.cache.join("ninja/poe2").join(L.replace(' ', "%20"));
    std::fs::create_dir_all(&ninja).unwrap();
    let body: Value = serde_json::from_str(&http("ninja/exchange_currency.json")).unwrap();
    std::fs::write(
        ninja.join("Currency.json"),
        json!({"fetched_at": SystemClock_now() - 3 * 3_600_000, "response": body}).to_string(),
    )
    .unwrap();
    let mut b = app(&s, tripwire().0, None);
    let v = b.open_menu();
    let rate = v["menu"]["rate"].as_str().unwrap();
    assert!(rate.contains("exalted") && rate.contains('%'), "{rate}");
    assert_eq!(b.requests_sent(), 0);
    // Refresh leagues is the one entry that sends, only when chosen
    let m = MockServer::start(|_, _| MockResponse::json(200, &http("leagues.json")));
    let mut c = app(&s, real_transport(), Some(m.url()));
    c.open_menu();
    settle(&mut c);
    assert_eq!(m.requests().len(), 0);
    bridge::menu_action(&mut c, json!({"action": "refresh_leagues"})).unwrap();
    settle(&mut c);
    assert_eq!(m.requests().len(), 1);
}

#[allow(non_snake_case)]
fn SystemClock_now() -> u64 {
    use appraiser_net::Clock;
    SystemClock.now_ms()
}

#[test]
fn fm4_choosing_a_league_rebuilds_the_panel_without_a_request() {
    let s = setup("fm4");
    let m = MockServer::start(|_, _| MockResponse::json(200, &http("search_ring.json")));
    let mut a = app(&s, real_transport(), Some(m.url()));
    bridge::paste_parse(&mut a, item_text("rare_ring")).unwrap();
    let before = bridge::get_view(&a)["trade_link"]
        .as_str()
        .unwrap()
        .to_string();
    bridge::menu_action(
        &mut a,
        json!({"action": "set_league", "league": "Other League"}),
    )
    .unwrap();
    settle(&mut a);
    let after = bridge::get_view(&a)["trade_link"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(before, after);
    assert!(after.contains("Other%20League"), "{after}");
    assert_eq!(m.requests().len(), 0);
    assert_eq!(
        settings::load(&s.settings_dir).settings.leagues["intl"],
        "Other League"
    );
}

// ---------------------------------------------------------------- RA2 / RA3 in the view

#[test]
fn ra2_ra3_appearance_reaches_the_view_validated() {
    let s = setup("ra");
    let (t, _) = tripwire();
    let mut a = app(&s, t, None);
    bridge::set_settings(
        &mut a,
        json!({"accent": "#3a7bd5", "font_size": 16, "theme": "slate", "background": true}),
    )
    .unwrap();
    let v = bridge::get_view(&a);
    let ap = &v["appearance"];
    assert_eq!(ap["accent"], "#3a7bd5");
    assert_eq!(ap["font_size"], 16.0);
    assert_eq!(ap["theme"], "slate");
    assert!(ap["background"].is_null(), "no file: plain colour");
    assert!(v["notes"].as_array().is_some());
    let png = [
        &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..],
        &[0u8; 16],
    ]
    .concat();
    std::fs::write(s.settings_dir.join("background.png"), png).unwrap();
    bridge::set_settings(&mut a, json!({"background_brightness": 50})).unwrap();
    let v = bridge::get_view(&a);
    assert!(v["appearance"]["background"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,"));
}

// ---------------------------------------------------------------- LG2

#[test]
fn lg2_the_log_holds_nothing_private() {
    let s = setup("lg2");
    let mut st = settings::load(&s.settings_dir).settings;
    st.localhost = true;
    st.log_level = "verbose".into();
    settings::save(&s.settings_dir, &st).unwrap();
    let m = MockServer::start(|r, _| {
        if r.method == "POST" {
            MockResponse::json(200, &http("search_ring.json"))
        } else {
            MockResponse::json(200, &http("fetch_ring.json"))
        }
    });
    let (mut a, platform_log) = app_logged(&s, real_transport(), Some(m.url()));
    let text = item_text("rare_ring");
    bridge::paste_parse(&mut a, text.clone()).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    bridge::set_settings(&mut a, json!({"tolerance": 20})).unwrap();
    bridge::localhost(&mut a, json!({"action": "start"})).unwrap();
    let url = platform_log.lock().unwrap().last().unwrap().clone();
    let token = url
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap()
        .to_string();
    bridge::localhost(&mut a, json!({"action": "stop"})).unwrap();
    let ring = a.log_lines(None, "").join("\n");
    let file = read(&s.settings_dir.join("tray.log"));
    for log in [&ring, &file] {
        assert!(log.contains("price"), "the check was logged: {log}");
        assert!(log.contains("tolerance"), "setting name logged");
        for line in text
            .lines()
            .filter(|l| l.len() > 3 && !l.starts_with("---"))
        {
            assert!(!log.contains(line), "item line {line:?} in the log");
        }
        assert!(!log.contains(&token), "token in the log");
        assert!(!log.contains("q="), "a link in the log");
        assert!(!log.contains("\"query\""), "a search body in the log");
        assert!(!log.contains("tester_"), "an account name in the log");
    }
}

// ---------------------------------------------------------------- UI4x

#[test]
fn ui4x_1_bridges_and_fetch() {
    let web = read(&crate_dir().join("web/web-bridge.js"));
    let mut fetched = Vec::new();
    for (i, _) in web.match_indices("fetch(") {
        let rest = web[i + 6..].trim_start();
        assert!(rest.starts_with('"'), "fetch with a literal URL only");
        let u = &rest[1..rest[1..].find('"').unwrap() + 1];
        fetched.push(u.to_string());
    }
    assert!(!fetched.is_empty());
    for u in &fetched {
        assert!(
            !u.contains(':') && !u.starts_with('/') && !u.contains(".."),
            "relative under the token path: {u}"
        );
    }
    assert!(!web.contains("__TAURI__"));
    for e in std::fs::read_dir(ui_dir()).unwrap() {
        let p = e.unwrap().path();
        assert!(!read(&p).contains("fetch("), "{} fetches", p.display());
    }
    for page in ["menu.html", "log.html", "settings.html"] {
        assert!(ui_dir().join(page).is_file(), "{page}");
    }
}

/// UI3's scans over every front-end file, extended by RA2.
#[test]
fn ui4x_2_scans_over_every_file() {
    let mut files: Vec<PathBuf> = Vec::new();
    for d in ["ui", "web", "ui-tests"] {
        for e in std::fs::read_dir(crate_dir().join(d)).unwrap() {
            files.push(e.unwrap().path());
        }
    }
    for p in files
        .iter()
        .filter(|p| !p.to_string_lossy().contains("ui-tests"))
    {
        let t = read(p);
        for bad in [
            "innerHTML",
            "outerHTML",
            "insertAdjacentHTML",
            "document.write",
            "eval(",
            "new Function",
            "setAttribute(\"style\"",
            "setAttribute('style'",
            "cssText",
        ] {
            assert!(!t.contains(bad), "{bad} in {}", p.display());
        }
    }
    let theme = read(&ui_dir().join("render.js")) + &read(&ui_dir().join("mount.js"));
    assert!(
        theme.contains("setProperty"),
        "appearance through setProperty"
    );
}

#[test]
fn ui4x_3_self_test_includes_the_localhost_round_trip() {
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_appraiser-tray"))
        .arg("--self-test")
        // X2: self-test.txt goes to a temporary settings folder, never the real one
        .env("HOME", x2_home("ui4x3"))
        .env("APPDATA", x2_home("ui4x3"))
        .env("XDG_CONFIG_HOME", x2_home("ui4x3"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("localhost"), "{out}");
    assert!(out.contains("port closed"), "{out}");
    assert!(
        !out.contains("127.0.0.1:"),
        "no address with a token: {out}"
    );
}

#[test]
fn rb3_key_table_matches_the_chord_parser() {
    let js = read(&ui_dir().join("keys.js"));
    let mut names = BTreeSet::new();
    // entries look like  KeyA: "A",
    for line in js.lines() {
        if let Some((_, v)) = line.split_once(": \"") {
            if let Some(name) = v.split('"').next() {
                names.insert(name.to_string());
            }
        }
    }
    let rust: BTreeSet<String> = appraiser_shell::settings::key_names().into_iter().collect();
    assert_eq!(names, rust);
}

#[test]
fn settings_view_marks_restart_fields() {
    let s = setup("restart");
    let (t, _) = tripwire();
    let a = app(&s, t, None);
    let v = bridge::get_settings(&a);
    let r: Vec<&str> = v["restart_fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    let mut r2 = r.clone();
    r2.sort();
    assert_eq!(r2, ["localhost", "panel_mode", "realm"]);
    assert!(v["leagues_by_realm"]["intl"].as_array().unwrap().len() >= 2);
    let _ = HashMap::<String, String>::new();
}

/// X2: a fresh temporary home for a `--self-test` run.
fn x2_home(name: &str) -> std::path::PathBuf {
    let d = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("x2-{name}"));
    let _ = std::fs::create_dir_all(&d);
    d
}
