//! The holdings ("I have") pricing spec (docs/research/2026-12-07-appraiser-holdings-pricing.md)
//! through the production paths with a fake screen reader and a loopback poe.ninja: HP2 (which
//! panel), HP4 (presses merged), HP5 (prices, budget, cache), HP6 (the spirit's words), review
//! edit 12 (privacy) and HP8's platform-neutral half (the smoke's holdings step).

use appraiser_app::reward::{Panel, Prices, Reward, RowState};
use appraiser_app::{bridge, i18n, AppConfig, AppState, TransportFactory};
use appraiser_core::exchange::StaticEntry;
use appraiser_core::msg::Msg;
use appraiser_core::pack::{Meta, SCHEMA_VERSION};
use appraiser_core::reward::{OcrLine, OcrRead, OcrWord};
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::{FakeClock, ReqwestTransport, Transport};
use appraiser_shell::fake::{FakePlatform, FakeReader};
use appraiser_shell::platform::HotkeySlot;
use appraiser_shell::settings::{self, Settings};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const L: &str = "Test League";

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("hp-{name}"));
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

fn save_static(cache: &Path, realm: &str, now: u64) {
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
    appraiser_data::refresh::save(
        cache,
        realm,
        "static",
        &json!({ "result": result }).to_string(),
        now,
    )
    .unwrap();
}

fn loopback() -> TransportFactory {
    struct LoopbackOnly(ReqwestTransport);
    impl Transport for LoopbackOnly {
        fn send(
            &self,
            req: &appraiser_net::transport::HttpRequest,
        ) -> Result<appraiser_net::transport::HttpResponse, appraiser_net::transport::TransportError>
        {
            if req.url.starts_with("http://127.0.0.1:") {
                self.0.send(req)
            } else {
                Err(appraiser_net::transport::TransportError::Connect(
                    "off loopback".into(),
                ))
            }
        }
    }
    Arc::new(|| {
        ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10))
            .map(|t| Box::new(LoopbackOnly(t)) as Box<dyn Transport>)
            .map_err(|e| e.to_string())
    })
}

/// One overview body for every type: 1 divine = 400 exalted.
const PRICES: &str = r#"{"core":{"primary":"divine","rates":{"exalted":400,"chaos":20},"items":[]},
 "lines":[{"id":"chaos","primaryValue":0.0025},{"id":"exalted","primaryValue":0.0025},{"id":"aug","primaryValue":0.00025},
 {"id":"divine","primaryValue":1.0},{"id":"runic-alloy","primaryValue":0.5},
 {"id":"verisium","primaryValue":0.05},{"id":"lady-hestras-rune-of-winter","primaryValue":0.01},
 {"id":"omen-of-refreshment","primaryValue":0.02},{"id":"essence-of-the-body","primaryValue":0.005},
 {"id":"preserved-jawbone","primaryValue":0.0125}]}"#;

fn ninja_with_delay(ms: u64) -> MockServer {
    MockServer::start(move |_, _| {
        if ms > 0 {
            std::thread::sleep(Duration::from_millis(ms));
        }
        MockResponse::json(200, PRICES)
    })
}

// ---------------------------------------------------------------------------------------------
// The grid as word boxes (the recognition's words; lines are derived from them by the fake).

const COLS: [f64; 3] = [570.0, 860.0, 1150.0];

fn w(text: &str, left: f64, top: f64, width: f64, height: f64, line: usize) -> OcrWord {
    OcrWord {
        text: text.into(),
        left,
        top,
        width,
        height,
        line,
    }
}

/// Cells `(column, row, quantity, name)` as the engine reads them: one line for the quantity, one
/// for the name; Chinese names one word per character.
fn grid(cells: &[(usize, usize, Option<&str>, &str)]) -> Vec<OcrWord> {
    let mut out = Vec::new();
    let mut line = 0;
    // a section header and a chat line, both read and never shown
    for (i, t) in ["通貨", "玩家甲：賣混沌石"].iter().enumerate() {
        let mut x = 1000.0 - 600.0 * i as f64;
        for c in t.chars() {
            out.push(w(
                &c.to_string(),
                x,
                150.0 + 1000.0 * i as f64,
                22.0,
                24.0,
                line,
            ));
            x += 22.0;
        }
        line += 1;
    }
    for (col, row, qty, name) in cells {
        let (x, y) = (COLS[*col], 220.0 + 110.0 * *row as f64);
        if let Some(q) = qty {
            out.push(w(q, x + 4.0, y + 2.0, 10.0 * q.len() as f64, 18.0, line));
            line += 1;
        }
        let mut nx = x + 80.0;
        if name.is_ascii() {
            for t in name.split_whitespace() {
                out.push(w(t, nx, y + 22.0, 9.0 * t.len() as f64, 24.0, line));
                nx += 9.0 * t.len() as f64 + 5.0;
            }
        } else {
            for c in name.chars() {
                out.push(w(&c.to_string(), nx, y + 22.0, 22.0, 24.0, line));
                nx += 22.0;
            }
        }
        line += 1;
    }
    out
}

/// Screen one: six types (more than the Remnant's three), one quantity unknown.
fn screen1() -> Vec<OcrWord> {
    grid(&[
        (0, 0, Some("56"), "混沌石"),
        (1, 0, Some("1779"), "增幅石"),
        (2, 0, Some("3"), "符文合金"),
        (0, 1, Some("2"), "赫絲緹菈女士的寒冬符文"),
        (1, 1, Some("5"), "刷新之兆"),
        (2, 1, None, "神聖石"),
        (0, 2, Some("8"), "肉體精髓"),
        (1, 2, Some("4"), "保存良好的顎骨"),
        (2, 2, Some("6"), "神秘碎片"),
    ])
}

/// Screen two (scrolled): the bottom row again with new quantities, one cell clipped at the
/// scroll edge (its quantity unknown), and new items.
fn screen2() -> Vec<OcrWord> {
    grid(&[
        (0, 0, Some("9"), "肉體精髓"),
        (1, 0, None, "保存良好的顎骨"),
        (2, 0, Some("6"), "神秘碎片"),
        (0, 1, Some("1"), "維里西姆"),
        (1, 1, Some("2"), "神聖石"),
    ])
}

fn tw() -> Vec<StaticEntry> {
    appraiser_data::testpack::static_entries("tw")
}

fn read_of(words: Vec<OcrWord>) -> OcrRead {
    OcrRead {
        lines: FakeReader::lines_of(&words),
        words,
    }
}

struct Rig {
    app: AppState,
    reader: Arc<FakeReader>,
    settings_dir: PathBuf,
}

const GAME: u64 = 7;

fn rig(
    name: &str,
    reader: FakeReader,
    ninja: Option<&MockServer>,
    edit: impl Fn(&mut Settings),
) -> Rig {
    let settings_dir = tmp(&format!("{name}-settings"));
    let cache = tmp(&format!("{name}-cache"));
    let clock = FakeClock::new(1_000_000);
    save_static(&cache, "intl", 1_000_000);
    save_static(&cache, "tw", 1_000_000);
    let mut s = Settings {
        ui_language: "en".into(),
        reward_language: "zh-TW".into(),
        ..Settings::default()
    };
    s.leagues.insert("intl".into(), L.into());
    edit(&mut s);
    settings::save(&settings_dir, &s).unwrap();
    let reader = Arc::new(reader);
    let mut p = FakePlatform::with_game(appraiser_app::SELF_TEST_ITEM);
    p.spirit = true;
    p.foreground_handle = Some(GAME);
    p.reader = Some(reader.clone());
    let app = AppState::new(
        AppConfig {
            settings_dir: settings_dir.clone(),
            cache_dir: Some(cache),
            data_dir: Some(data_dir()),
            transport: if ninja.is_some() {
                loopback()
            } else {
                Arc::new(|| Err("no network in this test".into()))
            },
            clock: Arc::new(clock),
            trade_base: None,
            ninja_base: ninja.map(|n| n.url()),
            release: Default::default(),
            engine: None,
        },
        Box::new(p),
    );
    Rig {
        app,
        reader,
        settings_dir,
    }
}

fn settle(a: &mut AppState) {
    let start = Instant::now();
    loop {
        a.tick();
        let busy = a.reward().is_some_and(|r| r.pending());
        if (!busy && a.idle()) || start.elapsed() > Duration::from_secs(10) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Ticks until the scan has answered (prices may still be on their way).
fn scanned(a: &mut AppState) {
    let start = Instant::now();
    while a
        .reward()
        .is_some_and(|r| r.status == appraiser_app::reward::Status::Scanning)
        && start.elapsed() < Duration::from_secs(10)
    {
        a.tick();
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn spirit(a: &AppState) -> Value {
    bridge::get_view(a)["spirit"].clone()
}

fn texts(sp: &Value) -> Vec<String> {
    sp["reward"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["text"].as_str().unwrap().to_string())
        .collect()
}

// ---------------------------------------------------------------------------------------------
// HP2

#[test]
fn hp2_a_holdings_screen_reads_as_holdings() {
    let n = ninja_with_delay(0);
    let mut r = rig(
        "hold",
        FakeReader::with_words(400, 300, screen1()),
        Some(&n),
        |_| {},
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let rw = r.app.reward().unwrap();
    assert_eq!(rw.panel, Panel::Holdings);
    assert_eq!(rw.rows.len(), 9);
    let sp = spirit(&r.app);
    assert_eq!(sp["look"], "idle");
    assert!(
        texts(&sp).contains(&"56x 混沌石".to_string()),
        "{:?}",
        texts(&sp)
    );
    assert!(
        texts(&sp).contains(&"?x 神聖石".to_string()),
        "the unknown quantity"
    );
    // the read region is the left 60% (review edit 1): 400 × 0.6, doubled
    let (img, _) = r.reader.last_read.lock().unwrap().clone().unwrap();
    assert_eq!(img.width, 480);
}

#[test]
fn hp2_panel_choice_remnant_first_then_holdings_then_none() {
    let tw = tw();
    // a Remnant list at the left wins over everything
    let mut words = screen1();
    let n = words.iter().map(|x| x.line).max().unwrap() + 1;
    words.push(w("3x", 40.0, 60.0, 20.0, 24.0, n));
    for (i, c) in "點金石".chars().enumerate() {
        words.push(w(
            &c.to_string(),
            65.0 + 22.0 * i as f64,
            60.0,
            22.0,
            24.0,
            n,
        ));
    }
    let mut r = Reward::scanning(1, "exalted");
    r.read_scan(&read_of(words), 160.0, &tw, &[], Prices::NoRealm);
    assert_eq!(r.panel, Panel::Remnant);
    assert_eq!(r.rows.len(), 1);
    // holdings
    let mut r = Reward::scanning(1, "exalted");
    r.read_scan(&read_of(screen1()), 160.0, &tw, &[], Prices::NoRealm);
    assert_eq!(r.panel, Panel::Holdings);
    // neither: the none sentence, which names both panels
    let mut r = Reward::scanning(1, "exalted");
    r.read_scan(&read_of(grid(&[])), 160.0, &tw, &[], Prices::NoRealm);
    assert!(r.rows.is_empty());
    assert_eq!(r.decide("en").1.key, "spirit.line.reward.none");
    for lang in i18n::LANGS {
        let none = i18n::key(lang, "spirit.line.reward.none");
        let (a, b) = if lang == "en" {
            ("Remnant", "I have")
        } else {
            ("符形組合", "我擁有的")
        };
        assert!(none.contains(a) && none.contains(b), "{lang}: {none}");
    }
    // only unrecognised Remnant rows and no holdings cell: the Remnant rows as today
    let mut r = Reward::scanning(1, "exalted");
    r.read_scan(
        &OcrRead {
            lines: vec![OcrLine {
                text: "2x 神秘碎片".into(),
                left: 40.0,
                top: 60.0,
                width: 100.0,
                height: 24.0,
            }],
            words: vec![],
        },
        160.0,
        &tw,
        &[],
        Prices::NoRealm,
    );
    assert_eq!(r.panel, Panel::Remnant);
    assert_eq!(r.rows[0].state, RowState::Unrecognised);
}

#[test]
fn hp2_an_english_cell_beginning_with_x_is_no_remnant_row() {
    let intl = appraiser_data::testpack::static_entries("intl");
    let words = vec![
        w("12", 40.0, 100.0, 20.0, 24.0, 0),
        w("Xopec's", 65.0, 100.0, 63.0, 24.0, 0),
        w("Soul", 133.0, 100.0, 36.0, 24.0, 0),
        w("Core", 174.0, 100.0, 36.0, 24.0, 0),
        w("of", 215.0, 100.0, 18.0, 24.0, 0),
        w("Power", 238.0, 100.0, 45.0, 24.0, 0),
    ];
    let mut r = Reward::scanning(1, "exalted");
    r.read_scan(
        &read_of(words.clone()),
        400.0,
        &intl,
        &intl,
        Prices::NoRealm,
    );
    assert_eq!(r.panel, Panel::Holdings, "{:?}", r.rows);
    assert_eq!(r.rows.len(), 1);
    assert_eq!(r.rows[0].qty, Some(12));
    assert_eq!(r.rows[0].name, "Xopec's Soul Core of Power");
    // through the key's own path, English
    let mut rg = rig(
        "xopec",
        FakeReader::with_words(400, 300, words),
        None,
        |s| {
            s.reward_language = "en".into();
        },
    );
    rg.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut rg.app);
    assert_eq!(
        texts(&spirit(&rg.app)),
        vec!["12x Xopec's Soul Core of Power"]
    );
}

// ---------------------------------------------------------------------------------------------
// HP4

fn priced(r: &mut Reward) {
    let ov = appraiser_core::ninja::parse_exchange_overview(PRICES).unwrap();
    for k in r.types.clone() {
        r.overview(k, &ov);
    }
}

fn qty_of(r: &Reward, name: &str) -> Option<Option<u32>> {
    r.rows.iter().find(|x| x.name == name).map(|x| x.qty)
}

#[test]
fn hp4_presses_merge_latest_quantity_new_items_unknown_never_overwrites() {
    let tw = tw();
    let mut a = Reward::scanning(1, "exalted");
    a.read_scan(&read_of(screen1()), 160.0, &tw, &[], Prices::Priced);
    priced(&mut a);
    assert_eq!(a.presses, 1);
    let mut b = Reward::scanning(2, "exalted");
    let resubmit = b.carry(a);
    assert!(
        resubmit.is_empty(),
        "every type answered: nothing to ask again"
    );
    assert_eq!(
        b.rows.len(),
        9,
        "the list stays on show while the next read runs"
    );
    let asked = b.read_scan(&read_of(screen2()), 160.0, &tw, &[], Prices::Priced);
    assert_eq!(b.panel, Panel::Holdings);
    assert_eq!(b.presses, 2);
    assert_eq!(qty_of(&b, "肉體精髓"), Some(Some(9)), "the latest quantity");
    assert_eq!(
        qty_of(&b, "保存良好的顎骨"),
        Some(Some(4)),
        "an unknown quantity never overwrites a known one"
    );
    assert_eq!(
        qty_of(&b, "神聖石"),
        Some(Some(2)),
        "a known one fills an unknown"
    );
    assert_eq!(qty_of(&b, "維里西姆"), Some(Some(1)), "a new item is added");
    assert_eq!(
        b.rows.iter().filter(|x| x.name == "神秘碎片").count(),
        1,
        "keyed by text"
    );
    assert_eq!(b.rows.len(), 10);
    // the merged rows keep their prices; the essence's total follows its new quantity
    let essence = b.rows.iter().find(|x| x.name == "肉體精髓").unwrap();
    match essence.state {
        RowState::Priced(p) => assert_eq!(p.total, 18.0),
        ref s => panic!("{s:?}"),
    }
    let god = b.rows.iter().find(|x| x.name == "神聖石").unwrap();
    assert!(matches!(god.state, RowState::Priced(p) if p.total == 800.0));
    // only types not yet asked in this session are asked (Verisium is new)
    assert_eq!(asked, vec!["Verisium"]);
    priced(&mut b);
    let (_, m) = b.decide("en");
    assert_eq!(m.key, "spirit.line.holdings.summary_merged");
    // a failed or empty press keeps the list and shows its sentence
    let mut c = Reward::scanning(3, "exalted");
    c.carry(b.clone());
    c.fail(Msg::new("spirit.line.reward.capture_failed"));
    assert_eq!(c.rows.len(), 10);
    assert_eq!(c.decide("en").1.key, "spirit.line.reward.capture_failed");
    assert_eq!(c.view_json("en")["rows"].as_array().unwrap().len(), 10);
    let mut d = Reward::scanning(3, "exalted");
    d.carry(b.clone());
    d.read_scan(&read_of(grid(&[])), 160.0, &tw, &[], Prices::Priced);
    assert_eq!(d.rows.len(), 10);
    assert_eq!(d.decide("en").1.key, "spirit.line.reward.none");
    assert_eq!(d.presses, 2, "an empty press merges nothing");
    // a Remnant result replaces it
    let mut e = Reward::scanning(4, "exalted");
    e.carry(b.clone());
    e.read_scan(
        &OcrRead {
            lines: vec![OcrLine {
                text: "3x 點金石".into(),
                left: 40.0,
                top: 60.0,
                width: 100.0,
                height: 24.0,
            }],
            words: vec![],
        },
        160.0,
        &tw,
        &[],
        Prices::Priced,
    );
    assert_eq!(e.panel, Panel::Remnant);
    assert_eq!(e.rows.len(), 1);
    assert_eq!(e.presses, 1);
}

#[test]
fn hp4_a_press_while_types_are_pending_carries_them_over() {
    let tw = tw();
    let mut a = Reward::scanning(1, "exalted");
    let asked = a.read_scan(&read_of(screen1()), 160.0, &tw, &[], Prices::Priced);
    assert_eq!(asked.len(), 6);
    let ov = appraiser_core::ninja::parse_exchange_overview(PRICES).unwrap();
    a.overview("Currency", &ov);
    let mut b = Reward::scanning(2, "exalted");
    let mut waiting = b.carry(a);
    waiting.sort();
    assert_eq!(
        waiting,
        vec!["Abyss", "Essences", "Ritual", "Runes", "Verisium"],
        "the types still waiting"
    );
    assert!(b
        .rows
        .iter()
        .any(|x| x.name == "混沌石" && matches!(x.state, RowState::Priced(_))));
    // asked again under the new session once the read says which panel it is (fix 9)
    let mut asked = b.read_scan(&read_of(screen1()), 160.0, &tw, &[], Prices::Priced);
    asked.sort();
    assert_eq!(asked, waiting);
    let again = b.read_scan(&read_of(screen1()), 160.0, &tw, &[], Prices::Priced);
    assert!(
        again.is_empty(),
        "nothing asked twice while in flight: {again:?}"
    );
}

#[test]
fn fix1_a_new_item_of_a_type_answered_before_the_read_is_asked_for() {
    let tw = tw();
    let ov = appraiser_core::ninja::parse_exchange_overview(PRICES).unwrap();
    let mut a = Reward::scanning(1, "exalted");
    a.read_scan(&read_of(screen1()), 160.0, &tw, &[], Prices::Priced);
    let mut b = Reward::scanning(2, "exalted");
    b.carry(a);
    // a Currency answer for the new session lands before the read
    b.overview("Currency", &ov);
    let mut cells = vec![(0, 0, Some("4"), "崇高石")];
    cells.push((1, 0, Some("56"), "混沌石"));
    let asked = b.read_scan(&read_of(grid(&cells)), 160.0, &tw, &[], Prices::Priced);
    assert!(asked.contains(&"Currency"), "{asked:?}");
}

#[test]
fn fix1_through_the_app_no_row_stays_pending() {
    let n = ninja_with_delay(100);
    let mut reader = FakeReader::with_words(400, 300, screen1());
    reader.delay_ms = 400;
    let mut r = rig("fix1", reader, Some(&n), |_| {});
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    scanned(&mut r.app);
    let mut s2 = screen2();
    let more = grid(&[(2, 2, Some("4"), "崇高石")]);
    let base = s2.iter().map(|x| x.line).max().unwrap() + 1;
    s2.extend(more.into_iter().map(|mut x| {
        x.line += base;
        x
    }));
    r.reader.set_words(s2);
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let rw = r.app.reward().unwrap();
    assert!(
        rw.rows.iter().all(|x| x.state != RowState::Pending),
        "{:?}",
        rw.rows
    );
    let ex = rw.rows.iter().find(|x| x.name == "崇高石").unwrap();
    assert!(matches!(ex.state, RowState::Priced(_)), "{ex:?}");
}

#[test]
fn fix2_a_failed_type_is_asked_again_on_the_next_press() {
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let c2 = calls.clone();
    let n = MockServer::start(move |q, _| {
        if q.path.contains("type=Verisium")
            && c2.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0
        {
            MockResponse::json(500, "{}")
        } else {
            MockResponse::json(200, PRICES)
        }
    });
    let mut r = rig(
        "fix2",
        FakeReader::with_words(400, 300, screen1()),
        Some(&n),
        |_| {},
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let alloy = |a: &AppState| {
        a.reward()
            .unwrap()
            .rows
            .iter()
            .find(|x| x.name == "符文合金")
            .unwrap()
            .state
    };
    assert!(!matches!(alloy(&r.app), RowState::Priced(_)));
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert!(
        matches!(alloy(&r.app), RowState::Priced(p) if p.total == 600.0),
        "{:?}",
        alloy(&r.app)
    );
}

#[test]
fn fix3_an_unmatched_remnant_shaped_line_keeps_the_holdings() {
    let tw = tw();
    let mut a = Reward::scanning(1, "exalted");
    a.read_scan(&read_of(screen1()), 160.0, &tw, &[], Prices::NoRealm);
    let mut b = Reward::scanning(2, "exalted");
    b.carry(a);
    b.read_scan(
        &OcrRead {
            lines: vec![OcrLine {
                text: "3x 神秘碎片".into(),
                left: 40.0,
                top: 60.0,
                width: 100.0,
                height: 24.0,
            }],
            words: vec![],
        },
        160.0,
        &tw,
        &[],
        Prices::NoRealm,
    );
    assert_eq!(b.panel, Panel::Holdings);
    assert_eq!(b.rows.len(), 9);
    assert_eq!(b.decide("en").1.key, "spirit.line.reward.none");
}

#[test]
fn fix5_6_details_raw_follows_the_rows_and_occluded_is_per_press() {
    let tw = tw();
    let mut a = Reward::scanning(1, "exalted");
    a.read_scan(&read_of(screen1()), 160.0, &tw, &[], Prices::NoRealm);
    a.occluded = true;
    let mut b = Reward::scanning(2, "exalted");
    b.carry(a);
    assert!(!b.occluded, "the note is about this press's read");
    b.read_scan(&read_of(screen2()), 160.0, &tw, &[], Prices::NoRealm);
    assert!(
        b.raw
            .iter()
            .any(|x| x.starts_with("9 ") && x.contains("肉體精髓")),
        "{:?}",
        b.raw
    );
    assert!(
        !b.raw
            .iter()
            .any(|x| x.starts_with("8 ") && x.contains("肉體精髓")),
        "{:?}",
        b.raw
    );
    assert_eq!(b.raw.len(), b.rows.len());
}

#[test]
fn fix9_a_remnant_after_pending_holdings_asks_only_its_own_types() {
    let n = ninja_with_delay(200);
    let mut r = rig(
        "fix9",
        FakeReader::with_words(400, 300, screen1()),
        Some(&n),
        |_| {},
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    scanned(&mut r.app);
    *r.reader.lines.lock().unwrap() = Ok(vec![
        OcrLine {
            text: "3x 點金石".into(),
            left: 40.0,
            top: 60.0,
            width: 100.0,
            height: 24.0,
        },
        OcrLine {
            text: "1x 氣旋合金".into(),
            left: 40.0,
            top: 100.0,
            width: 100.0,
            height: 24.0,
        },
    ]);
    *r.reader.words.lock().unwrap() = vec![];
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert_eq!(r.app.reward().unwrap().panel, Panel::Remnant);
    let paths: Vec<String> = n.requests().iter().map(|q| q.path.clone()).collect();
    assert!(
        paths.len() <= 3,
        "the one in flight and the Remnant's two: {paths:?}"
    );
}

#[test]
fn hp4_merge_through_the_app_close_resets_and_remnant_never_merges() {
    let n = ninja_with_delay(0);
    let mut r = rig(
        "merge",
        FakeReader::with_words(400, 300, screen1()),
        Some(&n),
        |_| {},
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    r.reader.set_words(screen2());
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let rw = r.app.reward().unwrap();
    assert_eq!((rw.presses, rw.rows.len()), (2, 10));
    let line = spirit(&r.app)["line"].as_str().unwrap().to_string();
    assert!(line.contains("2 reads"), "{line}");
    // a failed press keeps the list
    *r.reader.image.lock().unwrap() = Err("no picture".into());
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert_eq!(r.app.reward().unwrap().rows.len(), 10);
    assert_eq!(
        spirit(&r.app)["line"],
        i18n::key("en", "spirit.line.reward.capture_failed")
    );
    // HP7 on this path: one capture per press (the failed one too), one read per capture
    // that gave a picture
    let reads = || r.reader.reads.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(r.reader.captures(), 3);
    assert_eq!(reads(), 2);
    // closing the bubble starts afresh
    bridge::act(&mut r.app, json!({"action": "close"})).unwrap();
    *r.reader.image.lock().unwrap() = FakeReader::new(400, 300, vec![])
        .image
        .into_inner()
        .unwrap();
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert_eq!(r.app.reward().unwrap().presses, 1);
    assert_eq!(r.app.reward().unwrap().rows.len(), 5);
    // a Remnant scan replaces it, and the next holdings press starts afresh
    *r.reader.lines.lock().unwrap() = Ok(vec![OcrLine {
        text: "3x 點金石".into(),
        left: 40.0,
        top: 60.0,
        width: 100.0,
        height: 24.0,
    }]);
    *r.reader.words.lock().unwrap() = vec![];
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert_eq!(r.app.reward().unwrap().panel, Panel::Remnant);
    r.reader.set_words(screen1());
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let rw = r.app.reward().unwrap();
    assert_eq!(
        (rw.panel, rw.presses, rw.rows.len()),
        (Panel::Holdings, 1, 9)
    );
    // a change of the reading language starts afresh too
    bridge::set_settings(&mut r.app, json!({"reward_language": "en"})).unwrap();
    r.reader.set_words(vec![
        w("3", 574.0, 222.0, 10.0, 18.0, 0),
        w("Chaos", 650.0, 242.0, 45.0, 24.0, 1),
        w("Orb", 700.0, 242.0, 27.0, 24.0, 1),
    ]);
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let rw = r.app.reward().unwrap();
    assert_eq!((rw.presses, rw.rows.len()), (1, 1), "{:?}", rw.rows);
}

// ---------------------------------------------------------------------------------------------
// HP5

#[test]
fn hp5_every_type_asked_once_through_the_cache_sorted_by_total() {
    let n = ninja_with_delay(0);
    let mut r = rig(
        "price",
        FakeReader::with_words(400, 300, screen1()),
        Some(&n),
        |_| {},
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let paths: Vec<String> = n.requests().iter().map(|q| q.path.clone()).collect();
    assert_eq!(
        paths.len(),
        6,
        "one per type present, no cap of three: {paths:?}"
    );
    for t in [
        "Currency", "Verisium", "Runes", "Ritual", "Essences", "Abyss",
    ] {
        assert!(
            paths.iter().any(|p| p.contains(&format!("type={t}"))),
            "{t}"
        );
    }
    let sp = spirit(&r.app);
    let rows = sp["reward"]["rows"].as_array().unwrap().clone();
    let t: Vec<&str> = rows.iter().map(|x| x["text"].as_str().unwrap()).collect();
    // 3 runic alloys 600, 1779 aug 177.9 → 178, 56 chaos 56, 5 omens 40, 8 essences 16, 2 runes
    // 8, 4 jawbones 20; then the unknown quantity (a divine orb) and the unrecognised row
    assert_eq!(
        t,
        vec![
            "3x 符文合金",
            "1779x 增幅石",
            "56x 混沌石",
            "5x 刷新之兆",
            "4x 保存良好的顎骨",
            "8x 肉體精髓",
            "2x 赫絲緹菈女士的寒冬符文",
            "?x 神聖石",
            "6x 神秘碎片",
        ]
    );
    assert_eq!(rows[0]["value"], "600 exalted");
    assert_eq!(rows[0]["best"], true);
    assert_eq!(rows[8]["value"], "not recognised");
    // the unknown quantity is left out of the total: 600+178+56+40+20+16+8 = 918
    let line = sp["line"].as_str().unwrap();
    assert_eq!(
        line,
        "9 items seen; the priced ones total about 918 exalted; the largest is 符文合金 (about 600 exalted)."
    );
    assert_eq!(sp["reward"]["total"], "Priced total: about 918 exalted");
    // every number of the sentence is on show
    let shown = sp["reward"].to_string();
    for num in ["918", "600"] {
        assert!(shown.contains(num), "{num}");
    }
    assert_eq!(rows.len(), 9);
    // a second press within 30 minutes asks nothing
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert_eq!(n.requests().len(), 6, "nothing new to ask");
    assert!(r
        .app
        .reward()
        .unwrap()
        .rows
        .iter()
        .all(|x| x.state != RowState::Pending));
    // closed and read afresh: every type asked again of the worker, answered from its cache
    bridge::act(&mut r.app, json!({"action": "close"})).unwrap();
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert_eq!(r.app.reward().unwrap().presses, 1);
    assert_eq!(n.requests().len(), 6, "served from the 30-minute cache");
    assert_eq!(spirit(&r.app)["line"].as_str().unwrap(), line);
}

#[test]
fn hp5_a_press_during_pending_prices_repeats_no_request() {
    let n = ninja_with_delay(150);
    let mut r = rig(
        "pending",
        FakeReader::with_words(400, 300, screen1()),
        Some(&n),
        |_| {},
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    scanned(&mut r.app);
    assert!(
        r.app.reward().unwrap().pending(),
        "prices still on their way"
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let rw = r.app.reward().unwrap();
    assert_eq!(rw.presses, 2);
    assert!(
        rw.rows.iter().all(|x| x.state != RowState::Pending),
        "{:?}",
        rw.rows
    );
    let mut paths: Vec<String> = n.requests().iter().map(|q| q.path.clone()).collect();
    paths.sort();
    paths.dedup();
    assert_eq!(n.requests().len(), paths.len(), "no type asked twice");
    assert_eq!(paths.len(), 6);
    assert_eq!(spirit(&r.app)["look"], "idle");
}

#[test]
fn hp5_more_than_twelve_rows_go_to_details_and_realm_rules_hold() {
    let tw = tw();
    let mut a = Reward::scanning(1, "exalted");
    a.read_scan(&read_of(screen1()), 160.0, &tw, &[], Prices::Priced);
    let mut b = Reward::scanning(2, "exalted");
    b.carry(a);
    // one known cell and eight unrecognised ones: 17 rows
    let names = [
        "混沌石",
        "甲物",
        "乙物",
        "丙物",
        "丁物",
        "戊物",
        "己物",
        "庚物",
        "辛物",
    ];
    let more: Vec<(usize, usize, Option<&str>, &str)> = (0..9)
        .map(|i| (i % 3, i / 3, Some("1"), names[i]))
        .collect();
    b.read_scan(&read_of(grid(&more)), 160.0, &tw, &[], Prices::Priced);
    priced(&mut b);
    assert_eq!(b.rows.len(), 17);
    let v = b.view_json("en");
    assert_eq!(v["rows"].as_array().unwrap().len(), 12);
    assert_eq!(v["more"], "5 more rows in Details.");
    let notes = b.detail_notes("en");
    let all: Vec<String> = notes.iter().map(|m| i18n::text("en", m).0).collect();
    assert!(
        all.iter().any(|x| x.contains("辛物")),
        "every row in Details"
    );
    assert!(
        all.iter()
            .any(|x| x.contains("1779x 增幅石: 0.1 exalted each, 178 exalted in all")),
        "{all:?}"
    );
    // the Taiwan realm and no league: names and quantities, no price, nothing asked
    let mut t = Reward::scanning(1, "exalted");
    let asked = t.read_scan(&read_of(screen1()), 160.0, &tw, &[], Prices::NoRealm);
    assert!(asked.is_empty());
    assert!(t.rows.iter().all(|x| matches!(
        x.state,
        RowState::NoRealm | RowState::Unrecognised | RowState::NoType
    )));
    assert_eq!(t.decide("en").1.key, "spirit.line.holdings.unpriced");
    let mut t = Reward::scanning(1, "exalted");
    assert!(t
        .read_scan(&read_of(screen1()), 160.0, &tw, &[], Prices::NoLeague)
        .is_empty());
}

// ---------------------------------------------------------------------------------------------
// HP6

#[test]
fn hp6_holdings_sentences_in_both_tables_facts_only_every_slot_filled() {
    let en_bad = [
        "worth",
        "deal",
        "cheap",
        "expensive",
        "should",
        "recommend",
        "good",
        "bad",
        "junk",
        "upgrade",
        "i think",
        "i feel",
        "i believe",
        "maybe",
    ];
    let zh_bad = [
        "划算",
        "值得",
        "便宜",
        "太貴",
        "建議",
        "推薦",
        "很好",
        "不錯",
        "爛",
        "垃圾",
        "升級",
        "我覺得",
        "我想",
        "我認為",
        "也許",
    ];
    let keys = |l: &str| -> Vec<String> {
        i18n::table(l)
            .keys()
            .filter(|k| k.contains("holdings"))
            .cloned()
            .collect()
    };
    assert_eq!(keys("en"), keys("zh-TW"));
    for k in [
        "spirit.line.holdings.summary",
        "spirit.line.holdings.summary_merged",
        "spirit.line.holdings.pricing",
        "spirit.line.holdings.unpriced",
        "holdings.total",
        "holdings.more",
        "holdings.detail_unknown",
    ] {
        assert!(keys("en").contains(&k.to_string()), "{k}");
    }
    for lang in i18n::LANGS {
        for (k, v) in i18n::table(lang) {
            if !k.contains("holdings") && k != "spirit.line.reward.none" {
                continue;
            }
            let low = v.to_lowercase();
            let words: Vec<&str> = low
                .split(|c: char| !c.is_alphanumeric() && c != '\'')
                .collect();
            for b in en_bad {
                if b.contains(' ') {
                    assert!(!low.contains(b), "{lang} {k}: {b}");
                } else {
                    assert!(!words.contains(&b), "{lang} {k}: {b}");
                }
            }
            for b in zh_bad {
                assert!(!v.contains(b), "{lang} {k}: {b}");
            }
        }
    }
    // every holdings sentence is reachable and fills every slot
    let tw = tw();
    let mut msgs: Vec<Msg> = Vec::new();
    let mut a = Reward::scanning(1, "exalted");
    a.read_scan(&read_of(screen1()), 160.0, &tw, &[], Prices::Priced);
    msgs.push(a.decide("en").1);
    priced(&mut a);
    msgs.push(a.decide("en").1);
    let mut b = Reward::scanning(2, "exalted");
    b.carry(a.clone());
    b.read_scan(&read_of(screen2()), 160.0, &tw, &[], Prices::Priced);
    priced(&mut b);
    msgs.push(b.decide("en").1);
    let mut c = Reward::scanning(1, "exalted");
    c.read_scan(&read_of(screen1()), 160.0, &tw, &[], Prices::NoRealm);
    msgs.push(c.decide("en").1);
    msgs.extend(a.detail_notes("en"));
    msgs.extend(b.detail_notes("en"));
    let v = b.view_json("en");
    let seen: Vec<String> = msgs.iter().map(|m| m.key.clone()).collect();
    for k in i18n::table("en")
        .keys()
        .filter(|k| k.starts_with("spirit.line.holdings."))
    {
        assert!(seen.contains(k), "{k} is never chosen");
    }
    assert!(
        seen.contains(&"holdings.detail_unknown".to_string()),
        "{seen:?}"
    );
    assert!(v["total"].is_string());
    for lang in i18n::LANGS {
        for m in &msgs {
            let (text, err) = i18n::text(lang, m);
            assert!(
                err.is_none() && !text.contains('{'),
                "{lang} {}: {text}",
                m.key
            );
        }
        let v = b.view_json(lang);
        assert!(!v["total"].as_str().unwrap().contains('{'));
    }
}

// ---------------------------------------------------------------------------------------------
// Review edit 12: privacy

#[test]
fn edit12_holdings_never_reach_the_log_the_disk_or_a_report() {
    let n = ninja_with_delay(0);
    let mut r = rig(
        "private",
        FakeReader::with_words(400, 300, screen1()),
        Some(&n),
        |_| {},
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    r.reader.set_words(screen2());
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let log = std::fs::read_to_string(r.settings_dir.join("tray.log")).unwrap_or_default();
    assert!(log.contains("holdings scan: 9 rows read in"), "{log}");
    for secret in ["混沌石", "1779x", "神秘碎片", "玩家甲"] {
        assert!(!log.contains(secret), "{secret} in the log");
    }
    // the bubble offers no report, and a report action opens nothing with the rows
    bridge::act(&mut r.app, json!({"action": "report"})).ok();
    for u in r.app.opened_urls() {
        assert!(!u.contains("1779") && !u.contains("%E6%B7%B7"), "{u}");
    }
    // nothing in the settings or cache folders holds the rows
    let cache = Path::new(env!("CARGO_TARGET_TMPDIR")).join("hp-private-cache");
    let mut stack = vec![r.settings_dir.clone(), cache];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let t = String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).to_string();
            if p.file_name().is_some_and(|n| n == "static.json") {
                continue;
            }
            assert!(
                !t.contains("1779") && !t.contains("神秘碎片"),
                "{}",
                p.display()
            );
        }
    }
    // Details: the words of paired and unrecognised cells, never the chat line or the header
    let notes = bridge::get_view(&r.app)["notes"].to_string();
    assert!(notes.contains("神秘碎片"), "{notes}");
    assert!(
        !notes.contains("玩家甲") && !notes.contains("通貨"),
        "{notes}"
    );
    // the source: the holdings log line carries counts and time only
    let lib =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs")).unwrap();
    let at = lib.find("holdings scan: ").unwrap();
    let call = &lib[lib[..at].rfind("self.log(").unwrap()..at + 120];
    assert!(call.contains("{rows} rows read in {} ms"), "{call}");
}

// ---------------------------------------------------------------------------------------------
// HP8, the platform-neutral half: the smoke's holdings step and its checks

#[test]
fn hp8_the_smoke_holdings_step_and_its_checks() {
    use appraiser_app::smoke::*;
    let s = steps(None);
    let i = s
        .iter()
        .position(|x| *x == "holdings")
        .expect("a holdings step");
    let r = s.iter().position(|x| *x == "reward").unwrap();
    assert_eq!(s[r + 1], "close", "the Remnant step unchanged");
    assert!(i > r + 1);
    assert_eq!(s[i + 1], "holdings-close");
    assert!(deadline_ms("holdings") > STEP_MS);
    // the grid lies in the left 60% of a 1024×768 runner, left of the spirit's own window at
    // that step (the scan blanks it: CI run 47736637080 read "Exal" and "Orb" where it began),
    // clear of the corner spirits; digits at 20 px or more
    let g = HOLDINGS_GRID_AT;
    // round 2 (review edit 13): digits about 0.75 of the name box (holdings2_app h2_6), no
    // longer 20 px or more
    assert!(g.name_px > g.digit_px);
    for (col, row, _, lines) in HOLDINGS_GRID {
        let x = g.cols[col];
        let y = g.top + g.row_step * row as i32;
        assert!(
            x >= 16 && x + g.name_dx + 180 < SPIRIT_LEFT_AT_HOLDINGS,
            "{lines:?}"
        );
        assert!(f64::from(x + g.name_dx + 180) < 1024.0 * 0.6);
        assert!(
            y > 16 + 150 + 12 && y + g.row_step < 768 - 16 - 150 - 12,
            "{lines:?}"
        );
    }
    assert!(
        HOLDINGS_GRID.iter().any(|c| c.3.len() == 2),
        "one wrapped name"
    );
    // the wrapped line's step stays within the continuation rule for the box the recognition
    // gives a 24 px Segoe UI line (13 px, measured in CI run 47740717919), with a margin
    assert!(f64::from(g.wrap_step) <= 0.9 * appraiser_core::reward::WRAP_TOP * 13.0);
    assert!(HOLDINGS_HEADER.is_ascii());
    // the checks pass on the grid as the parser reads it from boxes modelled on the drawing
    let intl = appraiser_data::testpack::static_entries("intl");
    let mut words = Vec::new();
    for (i, (col, row, qty, lines)) in HOLDINGS_GRID.iter().enumerate() {
        let x = f64::from(g.cols[*col]);
        let y = f64::from(g.top + g.row_step * *row as i32);
        let q = qty.to_string();
        words.push(w(&q, x + 4.0, y, 11.0 * q.len() as f64, 14.0, 3 * i));
        for (k, l) in lines.iter().enumerate() {
            let mut nx = x + f64::from(g.name_dx);
            let ny = y + f64::from(g.name_dy + g.wrap_step * k as i32) + 4.0;
            for t in l.split_whitespace() {
                words.push(w(t, nx, ny, 11.0 * t.len() as f64, 18.0, 3 * i + 1 + k));
                nx += 11.0 * t.len() as f64 + 6.0;
            }
        }
    }
    let mut rw = Reward::scanning(1, "exalted");
    rw.read_scan(
        &read_of(words.clone()),
        409.6,
        &intl,
        &intl,
        Prices::NoRealm,
    );
    // the rows and names pass; the gate also wants every quantity from the quantity pass,
    // which a panel-only read never gives (round 2: holdings2_app h2_6 covers the pass)
    let cs = holdings_checks(Some(&rw));
    for c in cs
        .iter()
        .filter(|c| c.gating && c.name != "holdings quantities from the tiles")
    {
        assert!(c.pass, "{c:?}");
    }
    assert!(!passed(&cs));
    let mut wrong = Reward::scanning(1, "exalted");
    wrong.read_scan(
        &read_of(words[..4].to_vec()),
        409.6,
        &intl,
        &intl,
        Prices::NoRealm,
    );
    assert!(!passed(&holdings_checks(Some(&wrong))));
    assert!(!passed(&holdings_checks(None)));
    // the run draws it and gates on it through the key's own path
    let run =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/smoke_run.rs"))
            .unwrap();
    assert!(run.contains("appraiser_smoke::set_holdings(") && run.contains("holdings_checks("));
    assert!(run.contains("smoke::DECOY_SHOW_FILE"));
    let decoy = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../appraiser-smoke/src/lib.rs"),
    )
    .unwrap();
    assert!(decoy.contains("fn paint_holdings("));
}
