//! 0.4.1 (docs/research/2026-12-13-zh-unique-names-and-league-refresh.md) in the tray: a zh
//! unique named from the table in the data folder (Z4, R2, R4, R5, R11), and the league list
//! fetched once at start (L1–L3 as revised by R8, R9, R14). Every request goes to the loopback
//! mock; the clock is a fake one.

#[path = "f1/mod.rs"]
mod f1_views;

use appraiser_app::update::ReleaseConfig;
use appraiser_app::{bridge, AppConfig, AppState};
use appraiser_core::pack::{Meta, SCHEMA_VERSION};
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::FakeClock;
use appraiser_shell::fake::FakePlatform;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const NOW: u64 = 1_765_584_000_000;
const L: &str = "Test League";

fn ws() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("r041-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn pack_dir(name: &str, with_table: bool) -> PathBuf {
    let d = tmp(&format!("{name}-pack"));
    appraiser_data::write_pack_full(
        &d,
        &appraiser_data::testpack::stats(),
        &appraiser_data::testpack::mods(),
        &appraiser_data::testpack::bases(),
        &appraiser_data::testpack::uniques(),
        &Meta {
            schema_version: SCHEMA_VERSION,
            pob_commit: "0".repeat(40),
            generated_at: "x".into(),
        },
    )
    .unwrap();
    if with_table {
        std::fs::copy(
            ws().join("tests/fixtures/zh/unique_names.json"),
            d.join("unique_names_zh_tw.json"),
        )
        .unwrap();
    }
    d
}

fn refreshed(cache: &Path, realm: &str) {
    let stats: Vec<_> = if realm == "tw" {
        appraiser_data::testpack::zh_stats()
    } else {
        appraiser_data::testpack::stats()
    };
    let entries: Vec<Value> = stats
        .iter()
        .map(|s| json!({"id": s.id, "text": s.text, "type": s.kind}))
        .collect();
    appraiser_data::refresh::save(
        cache,
        realm,
        "stats",
        &json!({"result": [{"id": "all", "entries": entries}]}).to_string(),
        NOW,
    )
    .unwrap();
}

struct Setup {
    league: Option<&'static str>,
    stored: Option<Vec<&'static str>>,
    league_refresh: bool,
    auto_leagues: bool,
    table: bool,
    ninja: Option<String>,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            league: Some(L),
            stored: Some(vec![L, "Standard"]),
            league_refresh: true,
            auto_leagues: true,
            table: false,
            ninja: None,
        }
    }
}

fn app(name: &str, s: Setup, trade: Option<String>, clock: FakeClock) -> AppState {
    let settings_dir = tmp(&format!("{name}-settings"));
    let cache = tmp(&format!("{name}-cache"));
    refreshed(&cache, "intl");
    refreshed(&cache, "tw");
    let mut st = appraiser_shell::settings::Settings {
        ui_language: "en".into(),
        ..Default::default()
    };
    if let Some(l) = s.league {
        st.leagues.insert("intl".into(), l.into());
    }
    appraiser_shell::settings::save(&settings_dir, &st).unwrap();
    if !s.league_refresh {
        // as the settings window saves it
        let p = settings_dir.join("settings.json");
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        v["league_refresh"] = json!(false);
        std::fs::write(&p, v.to_string()).unwrap();
    }
    if let Some(list) = s.stored {
        std::fs::write(
            cache.join("leagues.json"),
            json!({ "intl": list }).to_string(),
        )
        .unwrap();
    }
    AppState::new(
        AppConfig {
            settings_dir,
            cache_dir: Some(cache),
            data_dir: Some(pack_dir(name, s.table)),
            transport: f1_views::real_transport(),
            clock: Arc::new(clock),
            trade_base: trade,
            ninja_base: s.ninja,
            release: ReleaseConfig {
                auto_leagues: s.auto_leagues,
                ..Default::default()
            },
            engine: None,
        },
        Box::new(FakePlatform::default()),
    )
}

fn settle(a: &mut AppState) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        a.tick();
        if a.idle() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    a.tick();
}

fn trade(leagues: &'static str) -> MockServer {
    MockServer::start(move |r, _| {
        if r.path.contains("/data/leagues") {
            MockResponse::json(200, leagues)
        } else if r.method == "POST" {
            MockResponse::json(200, r#"{"id":"Q","result":[],"total":0}"#)
        } else {
            MockResponse::json(200, r#"{"result":[]}"#)
        }
    })
}

const LEAGUES: &str = r#"{"result":[{"id":"Test League","realm":"poe2","text":"Test League"},{"id":"Standard","realm":"poe2","text":"Standard"}]}"#;
const NEW_LEAGUES: &str = r#"{"result":[{"id":"Conquerors of Wraeclast","realm":"poe2","text":"Conquerors of Wraeclast"},{"id":"Standard","realm":"poe2","text":"Standard"}]}"#;

fn league_gets(m: &MockServer) -> usize {
    m.requests()
        .iter()
        .filter(|r| r.path.contains("/data/leagues"))
        .count()
}

fn searches(m: &MockServer) -> Vec<Value> {
    m.requests()
        .iter()
        .filter(|r| r.method == "POST" && r.path.contains("/search/"))
        .map(|r| serde_json::from_str(&r.body).unwrap())
        .collect()
}

fn zh_ring() -> String {
    std::fs::read_to_string(ws().join("tests/fixtures/items/zh/unique_ring_andvarius.txt")).unwrap()
}

// ---------------------------------------------------------------- part A in the panel

#[test]
fn tz8_the_panel_names_the_zh_ring_searches_its_name_only_and_can_return_to_it() {
    let m = trade(LEAGUES);
    let s = Setup {
        table: true,
        auto_leagues: false,
        ..Default::default()
    };
    let mut a = app("tz8", s, Some(m.url()), FakeClock::new(NOW));
    a.open_text(&zh_ring()).unwrap();
    settle(&mut a);
    let s = searches(&m);
    assert_eq!(s.len(), 1, "a named unique searches on open");
    assert_eq!(s[0]["query"]["name"], "Andvarius");
    assert!(s[0]["query"].get("type").is_none(), "{}", s[0]);
    let v = bridge::get_view(&a);
    let u = &v["search"]["zh_unique"];
    assert_eq!(u["state"], "named", "{u}");
    assert!(
        u["text"]
            .as_str()
            .unwrap()
            .contains("Matched by name: Andvarius"),
        "{u}"
    );
    let choices = u["choices"].as_array().unwrap();
    assert!(choices[0]["text"].as_str().unwrap().contains("Andvarius"));
    // choose another, then back to the named one: searched by name only again
    let other = choices
        .iter()
        .position(|c| c["text"].as_str().unwrap().contains("Thief's Torment"))
        .expect("the tie's other unique is a candidate");
    bridge::act(&mut a, json!({"action": "choose_unique", "index": other})).unwrap();
    settle(&mut a);
    bridge::act(&mut a, json!({"action": "choose_unique", "index": 0})).unwrap();
    settle(&mut a);
    let s = searches(&m);
    assert_eq!(s[1]["query"]["name"], "Thief's Torment");
    // back to the named one: the open's name-only search again, answered from the search cache
    assert_eq!(s.len(), 2, "{s:?}");
    assert_eq!(
        bridge::get_view(&a)["search"]["zh_unique"]["state"],
        "named"
    );
}

#[test]
fn tz9_a_name_only_unique_asks_poe_ninja_by_its_name_with_no_base() {
    let m = trade(LEAGUES);
    // the ring's poe.ninja line is on another base than the pack's: found by name alone
    let n = MockServer::start(|r, _| {
        let body = if r.path.contains("type=Currency") {
            r#"{"core":{"items":[],"rates":{},"primary":"divine"},"lines":[]}"#
        } else {
            r#"{"core":{"items":[],"rates":{},"primary":"divine"},"lines":[{"name":"Andvarius","baseType":"Not The Pack Base","primaryValue":7.5,"listingCount":30}]}"#
        };
        MockResponse::json(200, body)
    });
    let s = Setup {
        table: true,
        auto_leagues: false,
        ninja: Some(n.url()),
        ..Default::default()
    };
    let mut a = app("tz9", s, Some(m.url()), FakeClock::new(NOW));
    a.open_text(&zh_ring()).unwrap();
    settle(&mut a);
    let prices: Vec<String> = a
        .panel()
        .unwrap()
        .prices
        .iter()
        .flat_map(|b| b.lines.iter())
        .map(|l| appraiser_app::i18n::render("en", l).unwrap())
        .collect();
    assert!(
        prices.iter().any(|l| l.contains("7.5")),
        "the name-only line is priced: {prices:?}"
    );
}

#[test]
fn tz10_the_named_unique_with_no_modifier_matched_shows_no_n_of_m_on_its_button() {
    let m = trade(LEAGUES);
    let s = Setup {
        table: true,
        auto_leagues: false,
        ..Default::default()
    };
    let mut a = app("tz10", s, Some(m.url()), FakeClock::new(NOW));
    // the ring with its modifier lines removed: named by its name alone, nothing to agree
    let ring: String = zh_ring()
        .lines()
        .filter(|l| !(l.contains('%') || l.starts_with('+')))
        .map(|l| format!("{l}\n"))
        .collect();
    a.open_text(&ring).unwrap();
    settle(&mut a);
    let u = bridge::get_view(&a)["search"]["zh_unique"].clone();
    assert_eq!(u["state"], "named", "{u}");
    let first = u["choices"][0]["text"].as_str().unwrap();
    assert_eq!(first, "Andvarius", "{u}");
}

#[test]
fn tz8b_without_the_table_in_the_data_folder_the_ring_is_offered_as_in_0_4_0() {
    let m = trade(LEAGUES);
    let s = Setup {
        auto_leagues: false,
        ..Default::default()
    };
    let mut a = app("tz8b", s, Some(m.url()), FakeClock::new(NOW));
    a.open_text(&zh_ring()).unwrap();
    settle(&mut a);
    assert!(searches(&m).is_empty(), "offered: nothing until a choice");
    assert_eq!(
        bridge::get_view(&a)["search"]["zh_unique"]["state"],
        "offered"
    );
}

// ---------------------------------------------------------------- part B: the start fetch

#[test]
fn tl1_one_league_fetch_per_start_from_the_timer_after_5_s() {
    let m = trade(LEAGUES);
    let clock = FakeClock::new(NOW);
    let mut a = app("tl1", Setup::default(), Some(m.url()), clock.clone());
    settle(&mut a);
    assert_eq!(league_gets(&m), 0, "nothing in the first 5 s");
    clock.advance(4_999);
    settle(&mut a);
    assert_eq!(league_gets(&m), 0);
    clock.advance(1);
    settle(&mut a);
    assert_eq!(
        league_gets(&m),
        1,
        "one fetch on the first tick 5 s after start"
    );
    for _ in 0..3 {
        clock.advance(60_000);
        settle(&mut a);
    }
    assert_eq!(league_gets(&m), 1, "once per process");
    // gates: the setting off, no saved league, a build without the start fetch (tests, smoke)
    for (name, s) in [
        (
            "tl1-off",
            Setup {
                league_refresh: false,
                ..Default::default()
            },
        ),
        (
            "tl1-first",
            Setup {
                league: None,
                stored: None,
                ..Default::default()
            },
        ),
        (
            "tl1-cfg",
            Setup {
                auto_leagues: false,
                ..Default::default()
            },
        ),
    ] {
        let m = trade(LEAGUES);
        let clock = FakeClock::new(NOW);
        let mut a = app(name, s, Some(m.url()), clock.clone());
        clock.advance(10_000);
        settle(&mut a);
        clock.advance(10_000);
        settle(&mut a);
        assert_eq!(league_gets(&m), 0, "{name}: nothing is requested");
    }
}

#[test]
fn tl1b_league_refresh_is_a_setting_on_by_default() {
    let d = appraiser_shell::settings::Settings::default();
    assert!(d.league_refresh);
    let m = trade(LEAGUES);
    let mut a = app("tl1b", Setup::default(), Some(m.url()), FakeClock::new(NOW));
    let v = bridge::set_settings(&mut a, json!({"league_refresh": false})).unwrap();
    assert_eq!(v["values"]["league_refresh"], false);
    assert!(bridge::set_settings(&mut a, json!({"league_refresh": "no"})).is_err());
}

#[test]
fn tl2_a_saved_league_missing_from_the_fresh_list_is_noticed_and_kept() {
    let m = trade(NEW_LEAGUES);
    let clock = FakeClock::new(NOW);
    let mut a = app("tl2", Setup::default(), Some(m.url()), clock.clone());
    clock.advance(5_000);
    settle(&mut a);
    assert_eq!(league_gets(&m), 1);
    let want = "The chosen league \u{201c}Test League\u{201d} is no longer in the latest list; choose a new league in the settings";
    let s = bridge::get_settings(&a);
    assert_eq!(s["league_saved_missing"], want, "{s}");
    // never changed automatically
    assert_eq!(
        a.settings().leagues.get("intl").map(String::as_str),
        Some(L)
    );
    assert_eq!(
        appraiser_shell::settings::load(a.settings_dir())
            .settings
            .leagues
            .get("intl")
            .map(String::as_str),
        Some(L)
    );
    // the next check shows it once; the one after does not
    let ring = "Item Class: Rings\nRarity: Unique\nTest Band\nSapphire Ring\n--------\nItem Level: 70\n--------\n+52 to maximum Life\n";
    a.open_text(ring).unwrap();
    assert!(
        bridge::get_view(&a)["notes"].to_string().contains(want),
        "{}",
        bridge::get_view(&a)["notes"]
    );
    a.open_text(ring).unwrap();
    assert!(!bridge::get_view(&a)["notes"].to_string().contains(want));
    // a fresh list that has it clears the notice
    let m2 = trade(LEAGUES);
    let mut b = app("tl2b", Setup::default(), Some(m2.url()), clock.clone());
    clock.advance(5_000);
    settle(&mut b);
    assert!(bridge::get_settings(&b)["league_saved_missing"].is_null());
}

#[test]
fn tl2c_choosing_another_league_clears_the_notice_only_when_it_is_listed() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    // the start fetch answers the new list; later fetches fail (a typed league is then taken)
    let n = Arc::new(AtomicUsize::new(0));
    let k = n.clone();
    let m = MockServer::start(move |r, _| {
        if r.path.contains("/data/leagues") && k.fetch_add(1, Ordering::SeqCst) == 0 {
            MockResponse::json(200, NEW_LEAGUES)
        } else {
            MockResponse::json(500, r#"{"error":{"message":"x"}}"#)
        }
    });
    let clock = FakeClock::new(NOW);
    let mut a = app("tl2c", Setup::default(), Some(m.url()), clock.clone());
    clock.advance(5_000);
    settle(&mut a);
    let notice = |a: &AppState| bridge::get_settings(a)["league_saved_missing"].clone();
    assert!(notice(&a).as_str().unwrap().contains("Test League"));
    bridge::refresh_leagues(&mut a).unwrap();
    settle(&mut a);
    assert!(bridge::get_settings(&a)["leagues_error"].is_string());
    // a typed league the list lacks: the notice stays, naming it
    bridge::set_settings(&mut a, json!({"leagues": {"intl": "Typo League"}})).unwrap();
    let v = notice(&a);
    assert!(
        v.as_str().unwrap().contains("Typo League") && !v.as_str().unwrap().contains("Test League"),
        "{v}"
    );
    // a listed league: the notice goes
    bridge::set_settings(&mut a, json!({"leagues": {"intl": "Standard"}})).unwrap();
    assert!(notice(&a).is_null(), "{}", notice(&a));
}

#[test]
fn tl3_a_failed_start_fetch_keeps_the_stored_list_and_says_why() {
    let m = MockServer::start(|_, _| MockResponse::json(500, r#"{"error":{"message":"x"}}"#));
    let clock = FakeClock::new(NOW);
    let mut a = app("tl3", Setup::default(), Some(m.url()), clock.clone());
    clock.advance(5_000);
    settle(&mut a);
    assert!(league_gets(&m) >= 1);
    assert_eq!(a.leagues(), &[L.to_string(), "Standard".to_string()]);
    let s = bridge::get_settings(&a);
    assert!(s["leagues_error"].is_string(), "{s}");
    assert!(s["league_saved_missing"].is_null());
}

#[test]
fn tl4_no_league_fetch_from_the_check_path() {
    let m = trade(LEAGUES);
    let clock = FakeClock::new(NOW);
    let mut a = app("tl4", Setup::default(), Some(m.url()), clock.clone());
    clock.advance(4_000);
    let ring = "Item Class: Rings\nRarity: Unique\nTest Band\nSapphire Ring\n--------\nItem Level: 70\n--------\n+52 to maximum Life\n";
    for _ in 0..3 {
        a.open_text(ring).unwrap();
        bridge::act(&mut a, json!({"action": "search"})).unwrap_or_default();
    }
    // the worker answers; no tick reaches the 5 s mark
    let start = Instant::now();
    while !a.idle() && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(5));
        a.tick();
    }
    assert!(!searches(&m).is_empty(), "the checks searched");
    assert_eq!(
        league_gets(&m),
        0,
        "the hotkey/check path never fetches leagues"
    );
}
