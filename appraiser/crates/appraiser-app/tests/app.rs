//! PM1, PM2, PM5–PM8, OV4, UI4 against mocks, with the fake platform.

use appraiser_app::{AppConfig, AppState, TransportFactory};
use appraiser_core::pack::{Meta, UniqueEntry, SCHEMA_VERSION};
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::{Clock, FakeClock, ReqwestTransport, SystemClock, Transport};
use appraiser_shell::fake::FakePlatform;
use appraiser_shell::model::{ErrorState, PanelAction, RateState};
use appraiser_shell::settings::{self, Settings};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const L: &str = "Test League";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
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
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("app-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn data_dir() -> PathBuf {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        let d = tmp("pack");
        let uniques = vec![UniqueEntry {
            name: "Test Band".into(),
            base_type: "Sapphire Ring".into(),
            league: None,
            source: None,
            lines: Vec::new(),
            implicits: 0,
        }];
        appraiser_data::write_pack_full(
            &d,
            &appraiser_data::testpack::stats(),
            &appraiser_data::testpack::mods(),
            &appraiser_data::testpack::bases(),
            &uniques,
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

/// Refreshed lists for a realm in a cache folder (as `data refresh` would write them).
fn refreshed(cache: &Path, realm: &str) {
    let now = SystemClock.now_ms();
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
        .map(|s| serde_json::json!({"id": s.id, "text": s.text, "type": s.kind}))
        .collect();
    appraiser_data::refresh::save(
        cache,
        realm,
        "stats",
        &serde_json::json!({"result": [{"id": "all", "entries": entries}]}).to_string(),
        now,
    )
    .unwrap();
    let mut groups: HashMap<String, Vec<Value>> = HashMap::new();
    for e in appraiser_data::testpack::static_entries(realm) {
        groups
            .entry(e.group.clone())
            .or_default()
            .push(serde_json::json!({"id": e.id, "text": e.text}));
    }
    let result: Vec<Value> = groups
        .into_iter()
        .map(|(g, es)| serde_json::json!({"id": g, "entries": es}))
        .collect();
    appraiser_data::refresh::save(
        cache,
        realm,
        "static",
        &serde_json::json!({"result": result}).to_string(),
        now,
    )
    .unwrap();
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

fn setup(name: &str, realm: &str) -> Setup {
    let settings_dir = tmp(&format!("{name}-settings"));
    let cache = tmp(&format!("{name}-cache"));
    let mut s = Settings {
        realm: realm.into(),
        ..Settings::default()
    };
    s.leagues.insert(
        realm.into(),
        if realm == "tw" {
            "標準模式".into()
        } else {
            L.into()
        },
    );
    settings::save(&settings_dir, &s).unwrap();
    Setup {
        settings_dir,
        cache,
    }
}

fn app(
    s: &Setup,
    transport: TransportFactory,
    clock: Arc<dyn Clock>,
    trade: Option<String>,
    ninja: Option<String>,
) -> AppState {
    AppState::new(
        AppConfig {
            settings_dir: s.settings_dir.clone(),
            cache_dir: Some(s.cache.clone()),
            data_dir: Some(data_dir()),
            transport,
            clock,
            trade_base: trade,
            ninja_base: ninja,
            release: Default::default(),
            engine: None,
        },
        Box::new(FakePlatform::default()),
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

fn trade_mock() -> MockServer {
    MockServer::start(|r, _| {
        if r.method == "POST" && r.path.contains("/search/") {
            MockResponse::json(200, &http("search_ring.json"))
        } else if r.method == "POST" && r.path.contains("/exchange/") {
            MockResponse::json(200, &http("exchange_object.json"))
        } else if r.path.contains("/fetch/") {
            MockResponse::json(200, &http("fetch_ring.json"))
        } else {
            MockResponse::json(200, &http("leagues.json"))
        }
    })
}

fn ninja_mock() -> MockServer {
    MockServer::start(|r, _| {
        if r.path.contains("type=Currency") {
            MockResponse::json(200, &http("ninja/exchange_currency.json"))
        } else {
            MockResponse::json(200, &http("ninja/items_accessories.json"))
        }
    })
}

/// The CLI's view of the same fixture: (filters, pseudo, notes).
fn cli_view(text: &str, realm: &str, cache: &Path) -> (Value, Value, Vec<String>) {
    let league = if realm == "tw" { "標準模式" } else { L };
    let argv: Vec<String> = [
        "appraiser",
        "price",
        "-",
        "--league",
        league,
        "--realm",
        realm,
        "--data-dir",
        &data_dir().to_string_lossy(),
        "--dry-run",
        "--json",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut vars = HashMap::new();
    vars.insert(
        "APPRAISER_CACHE_DIR".to_string(),
        cache.to_string_lossy().into_owned(),
    );
    let env = appraiser_cli::Env {
        vars,
        transport: Box::new(|| Err("no network".into())),
        clock: Arc::new(SystemClock),
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = appraiser_cli::run(&argv, &mut text.as_bytes(), &mut out, &mut err, &env);
    let err = String::from_utf8_lossy(&err).into_owned();
    assert_eq!(code, 0, "{err}");
    let v: Value = serde_json::from_slice(&out).unwrap();
    let notes = err
        .lines()
        .filter_map(|l| l.strip_prefix("note: "))
        .filter(|l| !l.starts_with("basic query"))
        .map(str::to_string)
        .collect();
    (
        v["filters"].clone(),
        v.get("pseudo").cloned().unwrap_or(Value::Array(vec![])),
        notes,
    )
}

#[test]
fn pm1_view_model_matches_the_cli_for_every_fixture() {
    let en = [
        "rare_ring",
        "rare_body_armour",
        "rare_weapon",
        "magic_wand",
        "normal_base",
        "unique_amulet",
        "unique_unidentified",
        "rare_desecrated",
        "jewel",
        "currency_stack",
        "gem",
        "waystone",
        "advanced_rare",
        "advanced_unique",
        "crlf_and_note",
    ];
    let zh = [
        "rare_ring",
        "rare_body_armour",
        "rare_weapon",
        "magic_wand",
        "unique_amulet",
        "unique_unidentified",
        "advanced_rare",
    ];
    let no_net: TransportFactory = Arc::new(|| Err("no network in this test".into()));
    let mut compared = 0;
    for (realm, names, text_of) in [
        ("intl", &en[..], item_text as fn(&str) -> String),
        ("tw", &zh[..], zh_text as fn(&str) -> String),
    ] {
        let s = setup(&format!("pm1-{realm}"), realm);
        if realm == "tw" {
            refreshed(&s.cache, "tw");
        }
        let mut a = app(
            &s,
            no_net.clone(),
            Arc::new(SystemClock),
            Some("http://127.0.0.1:9".into()),
            Some("http://127.0.0.1:9".into()),
        );
        for name in names {
            let text = text_of(name);
            let (filters, pseudo, notes) = cli_view(&text, realm, &s.cache);
            a.open_text(&text)
                .unwrap_or_else(|e| panic!("{realm} {name}: {e:?}"));
            let m = a.panel().expect("panel").clone();
            let rows: Vec<Value> = m.rows.iter().filter(|r| r.checked).map(|r| serde_json::json!({"index": r.index, "id": r.stat_id, "min": r.min, "max": r.max})).collect();
            let cli_rows: Vec<Value> = filters.as_array().unwrap().iter().map(|f| serde_json::json!({"index": f["index"], "id": f["id"], "min": f.get("min").and_then(Value::as_f64), "max": f.get("max").and_then(Value::as_f64)})).collect();
            assert_eq!(rows, cli_rows, "{realm} {name} filters");
            let ps: Vec<Value> = m
                .pseudo
                .iter()
                .map(|p| serde_json::json!({"id": p.id, "min": p.min, "max": p.max}))
                .collect();
            let cli_ps: Vec<Value> = pseudo.as_array().unwrap().iter().map(|p| serde_json::json!({"id": p["id"], "min": p.get("min").and_then(Value::as_f64), "max": p.get("max").and_then(Value::as_f64)})).collect();
            assert_eq!(ps, cli_ps, "{realm} {name} pseudo");
            // F1 (deliberate update): notes are messages; their English rendering is the CLI's
            let en_notes: Vec<String> = m
                .notes
                .iter()
                .map(|x| appraiser_app::i18n::render("en", x).unwrap())
                .collect();
            for n in &notes {
                assert!(
                    en_notes.iter().any(|e| e
                        .trim_end_matches('.')
                        .eq_ignore_ascii_case(n.trim_end_matches('.'))),
                    "{realm} {name}: note {n} not in {:?}",
                    m.notes
                );
            }
            a.act(PanelAction::Close);
            compared += 1;
        }
    }
    assert_eq!(compared, 22);
}

#[test]
fn pm2_request_ceilings_and_reopen_within_five_minutes() {
    let (t, n) = (trade_mock(), ninja_mock());
    let s = setup("pm2", "intl");
    let mut a = app(
        &s,
        real_transport(),
        Arc::new(SystemClock),
        Some(t.url()),
        Some(n.url()),
    );
    a.open_text(&item_text("unique_amulet")).unwrap();
    settle(&mut a);
    let tr = t.requests();
    assert_eq!(
        tr.iter().filter(|r| r.method == "POST").count(),
        1,
        "one search"
    );
    assert_eq!(
        tr.iter().filter(|r| r.path.contains("/fetch/")).count(),
        1,
        "one fetch"
    );
    assert!(
        n.requests().len() <= 2,
        "poe.ninja item type and Currency at most"
    );
    let m = a.panel().unwrap();
    assert!(
        m.prices
            .iter()
            // F1 (deliberate update): price lines are messages, rendered here in English
            .any(
                |b| b.lines.iter().any(|l| appraiser_app::i18n::render("en", l)
                    .unwrap()
                    .contains("0.5"))
            ),
        "poe.ninja price shown: {:?}",
        m.prices
    );
    a.act(PanelAction::Close);
    let (t0, n0) = (t.requests().len(), n.requests().len());
    a.open_text(&item_text("unique_amulet")).unwrap();
    settle(&mut a);
    assert_eq!(
        (t.requests().len(), n.requests().len()),
        (t0, n0),
        "reopen within five minutes sends nothing"
    );
    // a rare waits for Search
    a.open_text(&item_text("rare_ring")).unwrap();
    settle(&mut a);
    assert_eq!(t.requests().len(), t0, "no request until Search");
    a.act(PanelAction::Search);
    settle(&mut a);
    assert_eq!(
        t.requests().len(),
        t0 + 2,
        "Search: one search and one fetch"
    );
    // stackable currency: poe.ninja only on intl
    let (t2, n2) = (trade_mock(), ninja_mock());
    let mut b = app(
        &setup("pm2b", "intl"),
        real_transport(),
        Arc::new(SystemClock),
        Some(t2.url()),
        Some(n2.url()),
    );
    b.open_text(&item_text("currency_stack")).unwrap();
    settle(&mut b);
    assert_eq!((t2.requests().len(), n2.requests().len()), (0, 1));
    // on tw: one exchange request
    let (t3, n3) = (trade_mock(), ninja_mock());
    let s3 = setup("pm2c", "tw");
    refreshed(&s3.cache, "tw");
    let mut c = app(
        &s3,
        real_transport(),
        Arc::new(SystemClock),
        Some(t3.url()),
        Some(n3.url()),
    );
    c.open_text(&zh_text("currency_stack")).unwrap();
    settle(&mut c);
    assert_eq!(n3.requests().len(), 0);
    let r3 = t3.requests();
    assert_eq!(r3.len(), 1);
    assert!(r3[0].path.contains("/exchange/"));
}

#[test]
fn pm5_interface_never_blocks_on_the_network() {
    let slow = MockServer::start(|r, _| {
        std::thread::sleep(Duration::from_secs(2));
        if r.method == "POST" {
            MockResponse::json(200, &http("search_ring.json"))
        } else {
            MockResponse::json(200, &http("fetch_ring.json"))
        }
    });
    let s = setup("pm5", "intl");
    let mut a = app(
        &s,
        real_transport(),
        Arc::new(SystemClock),
        Some(slow.url()),
        None,
    );
    a.open_text(&item_text("rare_ring")).unwrap();
    a.act(PanelAction::Search);
    let start = Instant::now();
    let mut ticks = 0;
    let mut slowest = Duration::ZERO;
    while start.elapsed() < Duration::from_millis(1_500) {
        let t = Instant::now();
        a.tick();
        let _model = a.panel().cloned();
        slowest = slowest.max(t.elapsed());
        ticks += 1;
        std::thread::sleep(Duration::from_millis(10));
    }
    // The mock answers after 2 s, so every tick above ran while the request was in flight;
    // a slow CI runner may fit fewer than 150 ten-millisecond iterations into 1.5 s, so the
    // floor is a count no blocking interface could reach (a blocked tick would return once).
    assert!(
        a.panel().unwrap().search_id.is_none(),
        "the search answered before the loop ended, so the ticks did not all run during the wait"
    );
    assert!(ticks >= 10, "{ticks} updates during the wait");
    assert!(
        slowest < Duration::from_millis(100),
        "a tick took {slowest:?}"
    );
    settle(&mut a);
    assert!(a.panel().unwrap().search_id.is_some());
}

#[test]
fn pm6_waits_count_down_then_send_once_long_waits_block() {
    let t = MockServer::start(|r, n| {
        let rl = |m: MockResponse| {
            m.with_header("X-Rate-Limit-Policy", "p")
                .with_header("X-Rate-Limit-Rules", "Ip")
                .with_header("X-Rate-Limit-Ip", "2:4:60")
                .with_header("X-Rate-Limit-Ip-State", &format!("{}:4:0", n + 1))
        };
        if r.method == "POST" {
            rl(MockResponse::json(200, &http("search_ring.json")))
        } else {
            rl(MockResponse::json(200, &http("fetch_ring.json")))
        }
    });
    let clock = FakeClock::new(SystemClock.now_ms());
    let s = setup("pm6", "intl");
    let mut a = app(
        &s,
        real_transport(),
        Arc::new(clock.clone()),
        Some(t.url()),
        None,
    );
    a.open_text(&item_text("rare_ring")).unwrap();
    a.act(PanelAction::Search);
    settle(&mut a);
    let before = t.requests().len();
    assert_eq!(before, 2);
    a.act(PanelAction::Toggle(2));
    a.act(PanelAction::Search);
    settle(&mut a);
    let log = a.rate_log();
    let waits: Vec<&(RateState, usize)> = log
        .iter()
        .filter(|(r, _)| matches!(r, RateState::Waiting { .. }))
        .collect();
    assert!(!waits.is_empty(), "{log:?}");
    assert_eq!(waits[0].1, before, "no request during the wait");
    assert_eq!(t.requests().len(), before + 2, "sent once after the wait");
    assert!(matches!(log.last().unwrap().0, RateState::Idle), "{log:?}");
    // a 429 with a long Retry-After: blocked, no automatic retry
    let blocked =
        MockServer::start(|_, _| MockResponse::json(429, "{}").with_header("Retry-After", "120"));
    let mut b = app(
        &setup("pm6b", "intl"),
        real_transport(),
        Arc::new(clock.clone()),
        Some(blocked.url()),
        None,
    );
    b.open_text(&item_text("rare_ring")).unwrap();
    b.act(PanelAction::Search);
    settle(&mut b);
    assert!(
        matches!(b.panel().unwrap().rate, RateState::Blocked { .. }),
        "{:?}",
        b.panel().unwrap().rate
    );
    assert_eq!(blocked.requests().len(), 1);
    clock.advance(60_000);
    for _ in 0..20 {
        b.tick();
    }
    assert_eq!(blocked.requests().len(), 1, "no automatic retry");
    clock.advance(61_000);
    b.act(PanelAction::Search);
    settle(&mut b);
    assert_eq!(blocked.requests().len(), 2, "Search after the time works");
}

#[test]
fn pm7_error_states() {
    let no_net: TransportFactory = Arc::new(|| Err("no network".into()));
    // no data pack
    let s = setup("pm7a", "intl");
    let mut a = AppState::new(
        AppConfig {
            settings_dir: s.settings_dir.clone(),
            cache_dir: Some(s.cache.clone()),
            data_dir: Some(tmp("pm7-nopack")),
            transport: no_net.clone(),
            clock: Arc::new(SystemClock),
            trade_base: None,
            ninja_base: None,
            release: Default::default(),
            engine: None,
        },
        Box::new(FakePlatform::default()),
    );
    let e = a.open_text(&item_text("rare_ring")).unwrap_err();
    assert!(
        matches!(&e, ErrorState::NoDataPack(t) if t.contains("appraiser-datagen")),
        "{e:?}"
    );
    // unsupported realm/language
    let s2 = setup("pm7b", "intl");
    refreshed(&s2.cache, "tw");
    let mut b = app(
        &s2,
        no_net.clone(),
        Arc::new(SystemClock),
        Some("http://127.0.0.1:9".into()),
        None,
    );
    // phase 4.3 B12b (deliberate update): a zh unique on intl is no longer refused; it is
    // identified from its modifiers or searched by them, and the panel says which
    assert!(b.open_text(&zh_text("unique_amulet")).is_ok());
    assert!(b
        .panel()
        .is_some_and(|m| m.search_options.zh_unique.is_some()));
    // challenge: browser link, no retry
    let ch = MockServer::start(|_, _| {
        MockResponse::html(403, "<html>c</html>").with_header("cf-mitigated", "challenge")
    });
    let mut c = app(
        &setup("pm7c", "intl"),
        real_transport(),
        Arc::new(SystemClock),
        Some(ch.url()),
        None,
    );
    c.open_text(&item_text("rare_ring")).unwrap();
    c.act(PanelAction::Search);
    settle(&mut c);
    assert!(
        matches!(&c.panel().unwrap().error, Some(ErrorState::Challenge { link, .. }) if link.contains("/trade2/search/poe2/")),
        "{:?}",
        c.panel().unwrap().error
    );
    assert_eq!(ch.requests().len(), 1);
    // three invalid requests
    let bad = MockServer::start(|_, n| {
        MockResponse::json(400, &http("error_400.json"))
            .with_header("X-Rate-Limit-Policy", "p")
            .with_header("X-Rate-Limit-Rules", "Ip")
            .with_header("X-Rate-Limit-Ip", "8:10:60")
            .with_header("X-Rate-Limit-Ip-State", &format!("{}:10:0", n + 1))
    });
    let mut d = app(
        &setup("pm7d", "intl"),
        real_transport(),
        Arc::new(SystemClock),
        Some(bad.url()),
        None,
    );
    d.open_text(&item_text("rare_ring")).unwrap();
    for i in 0..4 {
        d.act(PanelAction::Toggle(2 + i % 2));
        d.act(PanelAction::Search);
        settle(&mut d);
    }
    assert!(
        matches!(d.panel().unwrap().error, Some(ErrorState::InvalidLimit(_))),
        "{:?}",
        d.panel().unwrap().error
    );
    assert_eq!(bad.requests().len(), 3);
    // network failure
    let mut f = app(
        &setup("pm7e", "intl"),
        real_transport(),
        Arc::new(SystemClock),
        Some("http://127.0.0.1:1".into()),
        None,
    );
    f.open_text(&item_text("rare_ring")).unwrap();
    f.act(PanelAction::Search);
    settle(&mut f);
    assert!(
        matches!(f.panel().unwrap().error, Some(ErrorState::Network(_))),
        "{:?}",
        f.panel().unwrap().error
    );
}

#[test]
fn pm8_start_up_and_idle_make_no_request() {
    let touched = Arc::new(AtomicBool::new(false));
    let t = touched.clone();
    let guard: TransportFactory = Arc::new(move || {
        t.store(true, Ordering::SeqCst);
        Err("network touched".into())
    });
    let clock = FakeClock::new(1_000_000);
    let s = setup("pm8", "intl");
    let mut a = AppState::new(
        AppConfig {
            settings_dir: s.settings_dir.clone(),
            cache_dir: Some(s.cache.clone()),
            data_dir: Some(data_dir()),
            transport: guard,
            clock: Arc::new(clock.clone()),
            trade_base: None,
            ninja_base: None,
            release: Default::default(),
            engine: None,
        },
        Box::new(FakePlatform::with_game("x")),
    );
    for _ in 0..1_200 {
        a.tick();
        clock.advance(50);
    }
    assert!(
        !touched.load(Ordering::SeqCst),
        "start-up and idling sent nothing"
    );
    assert!(
        a.leagues().is_empty(),
        "the league list is fetched only on request"
    );
}

#[test]
fn ov4_closing_drops_unsent_work_keeps_the_result_of_work_in_flight() {
    let slow = MockServer::start(|r, _| {
        std::thread::sleep(Duration::from_millis(700));
        if r.method == "POST" {
            MockResponse::json(200, &http("search_ring.json"))
        } else {
            MockResponse::json(200, &http("fetch_ring.json"))
        }
    });
    let s = setup("ov4", "intl");
    let mut a = app(
        &s,
        real_transport(),
        Arc::new(SystemClock),
        Some(slow.url()),
        None,
    );
    a.open_text(&item_text("rare_ring")).unwrap();
    a.act(PanelAction::Search);
    std::thread::sleep(Duration::from_millis(100));
    a.tick();
    a.act(PanelAction::Toggle(2));
    a.act(PanelAction::Search);
    a.act(PanelAction::Close);
    settle(&mut a);
    assert_eq!(
        slow.requests().len(),
        2,
        "only the search in flight and its fetch were sent"
    );
    a.open_text(&item_text("rare_ring")).unwrap();
    a.act(PanelAction::Search);
    settle(&mut a);
    assert_eq!(slow.requests().len(), 2, "its result was kept in the cache");
}

#[test]
fn ui4_self_test_library_and_binary() {
    let r = appraiser_app::self_test();
    assert!(r.is_ok(), "{r:?}");
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_appraiser-tray"))
        .arg("--self-test")
        // X2: self-test.txt goes to a temporary settings folder, never the real one
        .env("HOME", x2_home("ui4"))
        .env("APPDATA", x2_home("ui4"))
        .env("XDG_CONFIG_HOME", x2_home("ui4"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("self-test ok"));
}

/// X2: a fresh temporary home for a `--self-test` run.
fn x2_home(name: &str) -> std::path::PathBuf {
    let d = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("x2-{name}"));
    let _ = std::fs::create_dir_all(&d);
    d
}
