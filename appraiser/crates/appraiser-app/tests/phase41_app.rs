//! Phase 4.1 in the app: B1 (no request without a league), B2 (zh lists on any realm), B3
//! (refreshed lists picked up), B6-3, B7 (one instance), N3, D5 (self-test.txt).

use appraiser_app::bridge;
use appraiser_app::{AppConfig, AppState, Startup, TransportFactory, WindowRequest};
use appraiser_core::pack::{Meta, UniqueEntry, SCHEMA_VERSION};
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::{Clock, ReqwestTransport, SystemClock, Transport};
use appraiser_shell::fake::FakePlatform;
use appraiser_shell::settings::{self, Settings};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const L: &str = "Test League";
const TW_L: &str = "標準模式";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
fn fixtures() -> PathBuf {
    crate_dir().join("../../tests/fixtures")
}
fn item_text(name: &str) -> String {
    std::fs::read_to_string(fixtures().join("items").join(format!("{name}.txt"))).unwrap()
}
fn zh_text(name: &str) -> String {
    std::fs::read_to_string(fixtures().join("items/zh").join(format!("{name}.txt"))).unwrap()
}
fn http(name: &str) -> String {
    std::fs::read_to_string(fixtures().join("http").join(name)).unwrap()
}
fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p41-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const UNIQUE: &str = "Item Class: Rings\nRarity: Unique\nTest Band\nSapphire Ring\n--------\nItem Level: 70\n--------\n+24% to Cold Resistance (implicit)\n--------\n+52 to maximum Life\n";

fn data_dir() -> PathBuf {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        let d = tmp("pack");
        appraiser_data::write_pack_full(
            &d,
            &appraiser_data::testpack::stats(),
            &appraiser_data::testpack::mods(),
            &appraiser_data::testpack::bases(),
            &[UniqueEntry {
                name: "Test Band".into(),
                base_type: "Sapphire Ring".into(),
                league: None,
                source: None,
                lines: Vec::new(),
                implicits: 0,
            }],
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

fn stats_body(realm: &str, drop_id: Option<&str>) -> String {
    let stats: Vec<_> = if realm == "tw" {
        appraiser_data::testpack::zh_stats()
            .into_iter()
            .chain(
                appraiser_data::testpack::stats()
                    .into_iter()
                    .filter(|s| s.id.starts_with("pseudo.")),
            )
            .collect()
    } else {
        appraiser_data::testpack::stats()
    };
    let entries: Vec<Value> = stats
        .iter()
        .filter(|s| Some(s.id.as_str()) != drop_id)
        .map(|s| json!({"id": s.id, "text": s.text, "type": s.kind}))
        .collect();
    json!({"result": [{"id": "all", "entries": entries}]}).to_string()
}

fn static_body(realm: &str) -> String {
    let mut groups: HashMap<String, Vec<Value>> = HashMap::new();
    for e in appraiser_data::testpack::static_entries(realm) {
        groups
            .entry(e.group.clone())
            .or_default()
            .push(json!({"id": e.id, "text": e.text}));
    }
    let result: Vec<Value> = groups
        .into_iter()
        .map(|(g, es)| json!({"id": g, "entries": es}))
        .collect();
    json!({"result": result}).to_string()
}

fn refreshed(cache: &Path, realm: &str, at: u64, drop_id: Option<&str>) {
    appraiser_data::refresh::save(cache, realm, "stats", &stats_body(realm, drop_id), at).unwrap();
    appraiser_data::refresh::save(cache, realm, "static", &static_body(realm), at).unwrap();
}

fn now() -> u64 {
    SystemClock.now_ms()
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

struct Setup {
    settings_dir: PathBuf,
    cache: PathBuf,
}

/// Settings with the given realm and league (None: fresh settings, no file at all).
fn setup(name: &str, realm: &str, league: Option<&str>) -> Setup {
    let settings_dir = tmp(&format!("{name}-settings"));
    let cache = tmp(&format!("{name}-cache"));
    if let Some(l) = league {
        // the owner's zh-TW default (deliberate update): these tests read English texts
        let mut s = Settings {
            realm: realm.into(),
            ui_language: "en".into(),
            ..Settings::default()
        };
        s.leagues.insert(realm.into(), l.into());
        settings::save(&settings_dir, &s).unwrap();
    }
    Setup {
        settings_dir,
        cache,
    }
}

fn store_leagues(s: &Setup, realm: &str, list: &[&str]) {
    std::fs::write(
        s.cache.join("leagues.json"),
        json!({ realm: list }).to_string(),
    )
    .unwrap();
}

fn app_with(s: &Setup, t: TransportFactory, trade: Option<String>, p: FakePlatform) -> AppState {
    AppState::new(
        AppConfig {
            settings_dir: s.settings_dir.clone(),
            cache_dir: Some(s.cache.clone()),
            data_dir: Some(data_dir()),
            transport: t,
            clock: Arc::new(SystemClock),
            trade_base: trade,
            ninja_base: None,
            release: Default::default(),
            engine: None,
        },
        Box::new(p),
    )
}

fn app(s: &Setup, t: TransportFactory, trade: Option<String>) -> AppState {
    app_with(s, t, trade, FakePlatform::default())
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

// ---------------------------------------------------------------- B1

#[test]
fn b1_2_no_request_without_a_league() {
    for (name, league) in [("fresh", None), ("unknown", Some("Not In The List"))] {
        let s = setup(&format!("b12-{name}"), "intl", league);
        store_leagues(&s, "intl", &[L]);
        refreshed(&s.cache, "intl", now(), None);
        let (t, touched) = tripwire();
        let mut a = app(&s, t, None);
        for text in [
            UNIQUE.to_string(),
            item_text("currency_stack"),
            item_text("rare_ring"),
        ] {
            bridge::paste_parse(&mut a, text).unwrap();
            let _ = bridge::act(&mut a, json!({"action": "search"}));
            for _ in 0..10 {
                a.tick();
            }
            let v = bridge::get_view(&a);
            // fresh settings start in the zh-TW default: compare in the view's own language
            let want =
                appraiser_app::i18n::key(v["language"].as_str().unwrap_or("en"), "err.need_league");
            assert_eq!(v["error"].as_str().unwrap_or(""), want, "{name}: {v}");
            assert!(v["need_league"].is_object(), "{v}");
            assert!(v["prices"].as_array().unwrap().is_empty());
            assert!(v["rows"].as_array().is_some());
        }
        assert!(
            !touched.load(Ordering::SeqCst),
            "{name}: a request was planned"
        );
        assert_eq!(a.requests_sent(), 0);
    }
}

#[test]
fn b1_3_choose_a_league_in_the_panel_then_price() {
    let s = setup("b13", "intl", None);
    let m = MockServer::start(|r, _| {
        if r.path.contains("/data/leagues") {
            MockResponse::json(200, &http("leagues.json"))
        } else if r.method == "POST" {
            MockResponse::json(200, &http("search_ring.json"))
        } else {
            MockResponse::json(200, &http("fetch_ring.json"))
        }
    });
    let mut a = app(&s, real_transport(), Some(m.url()));
    bridge::paste_parse(&mut a, item_text("rare_ring")).unwrap();
    assert!(bridge::get_view(&a)["need_league"]["leagues"]
        .as_array()
        .unwrap()
        .is_empty());
    // no list yet: the panel offers to get it; one request, only when pressed
    settle(&mut a);
    assert_eq!(m.requests().len(), 0);
    bridge::act(&mut a, json!({"action": "refresh_leagues"})).unwrap();
    settle(&mut a);
    assert_eq!(m.requests().len(), 1);
    let leagues: Vec<String> = bridge::get_view(&a)["need_league"]["leagues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_str().unwrap().to_string())
        .collect();
    assert!(!leagues.is_empty());
    for bad in [
        json!({"action": "set_league", "league": "Elsewhere"}),
        json!({"action": "set_league"}),
        json!({"action": "set_league", "league": leagues[0], "realm": "tw"}),
    ] {
        assert!(bridge::act(&mut a, bad.clone()).is_err(), "{bad}");
    }
    bridge::act(
        &mut a,
        json!({"action": "set_league", "league": leagues[0]}),
    )
    .unwrap();
    assert_eq!(
        settings::load(&s.settings_dir).settings.leagues.get("intl"),
        Some(&leagues[0])
    );
    let v = bridge::get_view(&a);
    assert!(v["need_league"].is_null(), "{v}");
    // a rare waits for Search (PM2), then prices
    settle(&mut a);
    assert_eq!(m.requests().len(), 1);
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    assert_eq!(m.requests().len(), 3, "search and fetch");
}

#[test]
fn b1_4_first_launch_opens_the_settings_window_once_and_sends_nothing() {
    let s = setup("b14", "intl", None);
    let (t, touched) = tripwire();
    let mut a = app(&s, t, None);
    let first = a.take_window_requests();
    assert_eq!(
        first
            .iter()
            .filter(|r| **r == WindowRequest::Show("settings"))
            .count(),
        1,
        "{first:?}"
    );
    for _ in 0..20 {
        a.tick();
    }
    assert!(!a
        .take_window_requests()
        .contains(&WindowRequest::Show("settings")));
    assert!(!touched.load(Ordering::SeqCst));
    // the settings view names the three hotkeys and the league step
    let v = bridge::get_settings(&a);
    assert_eq!(v["values"]["hotkey"], "Ctrl+F2");
    assert_eq!(v["first_launch"], true);
    // with a settings file: no window
    let s2 = setup("b14b", "intl", Some(L));
    let mut b = app(&s2, tripwire().0, None);
    assert!(!b
        .take_window_requests()
        .contains(&WindowRequest::Show("settings")));
}

// ---------------------------------------------------------------- B2

fn row_ids(v: &Value) -> Vec<String> {
    v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["stat_id"].as_str().map(str::to_string))
        .collect()
}

#[test]
fn b2_1_zh_text_uses_the_zh_list_on_both_realms() {
    let intl = setup("b21-intl", "intl", Some(L));
    let tw = setup("b21-tw", "tw", Some(TW_L));
    for s in [&intl, &tw] {
        refreshed(&s.cache, "tw", now(), None);
        refreshed(&s.cache, "intl", now(), None);
    }
    let mut a = app(&intl, tripwire().0, None);
    let mut b = app(&tw, tripwire().0, None);
    let text = zh_text("rare_ring");
    bridge::paste_parse(&mut a, text.clone()).unwrap();
    bridge::paste_parse(&mut b, text).unwrap();
    let (ia, ib) = (
        row_ids(&bridge::get_view(&a)),
        row_ids(&bridge::get_view(&b)),
    );
    assert!(!ia.is_empty());
    assert_eq!(ia, ib);
}

#[test]
fn b2_2_zh_text_without_the_list_says_so_on_both_realms() {
    for realm in ["intl", "tw"] {
        let s = setup(
            &format!("b22-{realm}"),
            realm,
            Some(if realm == "tw" { TW_L } else { L }),
        );
        refreshed(&s.cache, "intl", now(), None);
        let (t, touched) = tripwire();
        let mut a = app(&s, t, None);
        let _ = bridge::paste_parse(&mut a, zh_text("rare_ring"));
        let v = bridge::get_view(&a);
        assert_eq!(v["need_zh_data"], true, "{realm}: {v}");
        let e = v["error"].as_str().unwrap_or("");
        assert!(e.contains("appraiser data refresh --realm tw"), "{e}");
        assert!(
            v["unmatched"].as_array().unwrap().is_empty(),
            "nothing tried: {v}"
        );
        assert!(!touched.load(Ordering::SeqCst));
    }
}

#[test]
fn b2_3_download_them_now_makes_three_gets_only_when_pressed() {
    let s = setup("b23", "intl", Some(L));
    refreshed(&s.cache, "intl", now(), None);
    let m = MockServer::start(|r, _| {
        if r.path.ends_with("/data/stats") {
            MockResponse::json(200, &stats_body("tw", None))
        } else if r.path.ends_with("/data/static") {
            MockResponse::json(200, &static_body("tw"))
        } else if r.path.ends_with("/data/items") {
            MockResponse::json(200, "{\"result\": []}")
        } else {
            MockResponse::json(500, "{}")
        }
    });
    let mut a = app(&s, real_transport(), Some(m.url()));
    let _ = bridge::paste_parse(&mut a, zh_text("rare_ring"));
    settle(&mut a);
    assert_eq!(m.requests().len(), 0, "nothing before the press");
    for bad in [
        json!({"action": "refresh_data", "realm": "eu"}),
        json!({"action": "refresh_data"}),
        json!({"action": "refresh_data", "realm": "tw", "url": "x"}),
    ] {
        assert!(bridge::act(&mut a, bad.clone()).is_err(), "{bad}");
        assert!(bridge::menu_action(&mut a, bad.clone()).is_err(), "{bad}");
    }
    bridge::act(&mut a, json!({"action": "refresh_data", "realm": "tw"})).unwrap();
    settle(&mut a);
    let r = m.requests();
    assert_eq!(
        r.len(),
        3,
        "{:?}",
        r.iter().map(|x| x.path.clone()).collect::<Vec<_>>()
    );
    assert!(r
        .iter()
        .all(|x| x.method == "GET" && x.path.contains("/api/trade2/data/")));
    // B3-1: the item was parsed again with the new list
    let v = bridge::get_view(&a);
    assert!(
        v["need_zh_data"].is_null() || v["need_zh_data"] == false,
        "{v}"
    );
    assert!(!row_ids(&v).is_empty(), "{v}");
    assert!(appraiser_data::refresh::realm_dir(&s.cache, "tw")
        .join("stats.json")
        .is_file());
    // the menu has the same entry
    assert!(bridge::menu_action(&mut a, json!({"action": "refresh_data", "realm": "tw"})).is_ok());
}

// ---------------------------------------------------------------- B3

#[test]
fn b3_2_b3_3_a_list_refreshed_elsewhere_is_picked_up() {
    let s = setup("b32", "tw", Some(TW_L));
    let zh = appraiser_data::testpack::zh_stats();
    let dropped = zh[0].id.clone();
    let t0 = now() - 60_000;
    refreshed(&s.cache, "tw", t0, Some(&dropped));
    let mut a = app(&s, tripwire().0, None);
    let text = zh_text("rare_ring");
    bridge::paste_parse(&mut a, text.clone()).unwrap();
    let before = row_ids(&bridge::get_view(&a));
    // the command line refreshes while the tray runs: a later fetch time, the missing entry back
    refreshed(&s.cache, "tw", t0 + 30_000, None);
    bridge::paste_parse(&mut a, text.clone()).unwrap();
    let after = row_ids(&bridge::get_view(&a));
    assert!(
        after.len() > before.len() || after.contains(&dropped),
        "before {before:?} after {after:?}"
    );
    // B3-3: Reload data rebuilds without a changed fetch time and re-parses the open panel
    refreshed(&s.cache, "tw", t0 + 30_000, Some(&dropped));
    a.reload_data();
    let reloaded = row_ids(&bridge::get_view(&a));
    assert_eq!(reloaded, before, "reload picked up the rewritten list");
    assert_eq!(a.requests_sent(), 0);
}

// ---------------------------------------------------------------- B6-3

#[test]
fn b6_3_blocked_key_send_message_and_log() {
    let s = setup("b63", "intl", Some(L));
    let mut p = FakePlatform::with_game(&item_text("rare_ring"));
    p.send_error = Some("inserted 0 of 2 events".into());
    let mut a = app_with(&s, tripwire().0, None, p);
    let out = a.hotkey_pressed();
    assert!(matches!(
        out,
        appraiser_shell::capture::CaptureOutcome::InputBlocked(_)
    ));
    let v = bridge::get_view(&a);
    let msg = v["message"].as_str().unwrap_or("");
    assert!(msg.contains("The copy key could not be sent"), "{v}");
    assert!(msg.contains("administrator"), "{msg}");
    let log = a
        .log_lines(Some(appraiser_shell::log::LogCategory::Hotkey), "")
        .join("\n");
    assert!(log.contains("inserted 0 of 2 events"), "{log}");
}

// ---------------------------------------------------------------- B7

#[test]
fn b7_a_second_start_exits_before_any_platform_call() {
    let s = setup("b7", "intl", Some(L));
    let cfg = |s: &Setup| AppConfig {
        settings_dir: s.settings_dir.clone(),
        cache_dir: Some(s.cache.clone()),
        data_dir: Some(data_dir()),
        transport: tripwire().0,
        clock: Arc::new(SystemClock),
        trade_base: None,
        ninja_base: None,
        release: Default::default(),
        engine: None,
    };
    let first = appraiser_app::startup(cfg(&s), || Box::new(FakePlatform::default()));
    let Startup::Running(_state, _lock) = first else {
        panic!("the first start runs");
    };
    let called = Arc::new(Mutex::new(false));
    let c2 = called.clone();
    let second = appraiser_app::startup(cfg(&s), move || {
        *c2.lock().unwrap() = true;
        Box::new(FakePlatform::default())
    });
    assert!(matches!(second, Startup::AlreadyRunning));
    assert!(!*called.lock().unwrap(), "no platform was created");
    assert!(s.settings_dir.join("tray.lock").exists());
    // the second start wrote nothing to the first one's log
    let log = std::fs::read_to_string(s.settings_dir.join("tray.log")).unwrap_or_default();
    assert!(!log.contains("already running"), "{log}");
}

// ---------------------------------------------------------------- N3

#[test]
fn n3_the_app_records_scheme_and_host_only_for_the_local_page() {
    let s = setup("n3", "intl", Some(L));
    let mut st = settings::load(&s.settings_dir).settings;
    st.localhost = true;
    settings::save(&s.settings_dir, &st).unwrap();
    let p = FakePlatform::default();
    let full = p.opened_log.clone();
    let mut a = app_with(&s, tripwire().0, None, p);
    bridge::localhost(&mut a, json!({"action": "start"})).unwrap();
    assert_eq!(a.opened_urls(), vec!["http://127.0.0.1".to_string()]);
    let url = full.lock().unwrap().last().cloned().unwrap();
    assert!(
        url.starts_with("http://127.0.0.1:") && url.len() > 40,
        "{url}"
    );
    bridge::localhost(&mut a, json!({"action": "stop"})).unwrap();
}

// ---------------------------------------------------------------- D5

#[test]
fn d5_self_test_writes_its_result_file() {
    let home = tmp("d5-home");
    let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_appraiser-tray"));
    c.arg("--self-test")
        .env("HOME", &home)
        .env("APPDATA", &home)
        .env("XDG_CONFIG_HOME", &home);
    let o = c.output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let vars: HashMap<String, String> = [
        ("HOME", &home),
        ("APPDATA", &home),
        ("XDG_CONFIG_HOME", &home),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned()))
    .collect();
    let dir = settings::config_dir(&vars).unwrap();
    let text = std::fs::read_to_string(dir.join("self-test.txt")).expect("self-test.txt");
    assert!(text.contains("self-test ok"), "{text}");
    assert!(text.contains("exit 0"), "{text}");
    // B7-3: the self-test does not take the instance lock
    assert!(!dir.join("tray.lock").exists());
}
