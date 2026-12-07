//! Holdings round 2 (docs/research/2026-12-07-appraiser-holdings-pricing.md, "Round 2" and its
//! binding review) through the production paths with a fake screen reader: H2-4 (one capture, at
//! most two reads), H2-5 (small prices, "?x", Details), review edits 10 and 14, and H2-6's
//! platform-neutral half (the smoke's quantity-pass gate and decoy geometry).

use appraiser_app::reward::{Panel, Prices, Reward, RowState};
use appraiser_app::{bridge, i18n, AppConfig, AppState};
use appraiser_core::exchange::StaticEntry;
use appraiser_core::pack::{Meta, SCHEMA_VERSION};
use appraiser_core::reward::{
    CellName, HoldingCell, Image, OcrLine, OcrWord, PanelRead, QtySource,
};
use appraiser_net::FakeClock;
use appraiser_shell::fake::{FakePlatform, FakeReader};
use appraiser_shell::platform::{HotkeySlot, ReadError};
use appraiser_shell::settings::{self, Settings};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("h2-{name}"));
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

struct Rig {
    app: AppState,
    reader: Arc<FakeReader>,
    settings_dir: PathBuf,
}

fn rig(name: &str, reader: FakeReader) -> Rig {
    let settings_dir = tmp(&format!("{name}-settings"));
    let cache = tmp(&format!("{name}-cache"));
    save_static(&cache, "intl", 1_000_000);
    save_static(&cache, "tw", 1_000_000);
    let mut s = Settings {
        ui_language: "en".into(),
        reward_language: "zh-TW".into(),
        ..Settings::default()
    };
    s.leagues.insert("intl".into(), "Test League".into());
    settings::save(&settings_dir, &s).unwrap();
    let reader = Arc::new(reader);
    let mut p = FakePlatform::with_game(appraiser_app::SELF_TEST_ITEM);
    p.spirit = true;
    p.foreground_handle = Some(7);
    p.reader = Some(reader.clone());
    let app = AppState::new(
        AppConfig {
            settings_dir: settings_dir.clone(),
            cache_dir: Some(cache),
            data_dir: Some(data_dir()),
            transport: Arc::new(|| Err("no network in this test".into())),
            clock: Arc::new(FakeClock::new(1_000_000)),
            trade_base: None,
            ninja_base: None,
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

// ---------------------------------------------------------------------------------------------
// A capture of the picker (1000×600, read doubled): dark icons, white digit bars over their
// top-left corner, names right of them. The name box height is H in the capture.

const H: f64 = 12.0;
const COLS: [f64; 2] = [200.0, 450.0];
const ROWS: [f64; 2] = [120.0, 220.0];

fn fill(img: &mut Image, x0: f64, y0: f64, x1: f64, y1: f64, c: [u8; 3]) {
    for y in y0.max(0.0) as u32..(y1 as u32).min(img.height) {
        for x in x0.max(0.0) as u32..(x1 as u32).min(img.width) {
            let i = ((y * img.width + x) * 4) as usize;
            img.bgra[i..i + 3].copy_from_slice(&c);
        }
    }
}

/// The capture with these cells `(column, row, digits drawn)`, and the panel read's words for
/// their names (prepared pixels: twice the capture's), plus `panel_qty` words if given.
fn picker(
    cells: &[(usize, usize, usize, &str)],
    white: bool,
    panel_qty: &[(usize, usize, &str)],
) -> (Image, Vec<OcrWord>) {
    let (w, h) = (1000u32, 600u32);
    let mut img = Image {
        width: w,
        height: h,
        bgra: (0..w * h).flat_map(|_| [0xA0, 0x60, 0x20, 255]).collect(),
    };
    let mut words = Vec::new();
    for (line, (c, r, n, name)) in cells.iter().enumerate() {
        let (l, t) = (COLS[*c], ROWS[*r]);
        fill(
            &mut img,
            l - 3.0 * H,
            t - H,
            l - 0.2 * H,
            t + 1.5 * H,
            [0x80, 0x30, 0x40],
        );
        if white {
            for k in 0..*n {
                let x = l - 2.4 * H + 0.45 * H * k as f64;
                fill(
                    &mut img,
                    x,
                    t - 0.55 * H,
                    x + 0.25 * H,
                    t + 0.2 * H,
                    [0xF4, 0xF6, 0xF2],
                );
            }
        }
        for (i, ch) in name.chars().enumerate() {
            words.push(OcrWord {
                text: ch.to_string(),
                left: 2.0 * (l + H * i as f64),
                top: 2.0 * t,
                width: 2.0 * H,
                height: 2.0 * H,
                line,
            });
        }
    }
    for (k, (c, r, q)) in panel_qty.iter().enumerate() {
        let (l, t) = (COLS[*c], ROWS[*r]);
        words.push(OcrWord {
            text: q.to_string(),
            left: 2.0 * (l - 2.4 * H),
            top: 2.0 * (t - 0.55 * H),
            width: 2.0 * 0.45 * H * q.len() as f64,
            height: 2.0 * 0.75 * H,
            line: cells.len() + k,
        });
    }
    (img, words)
}

const GRID: [(usize, usize, usize, &str); 4] = [
    (0, 0, 2, "混沌石"),
    (1, 0, 4, "增幅石"),
    (0, 1, 1, "符文合金"),
    (1, 1, 1, "刷新之兆"),
];

fn reader_for(img: Image, words: Vec<OcrWord>, digits: &[&str]) -> FakeReader {
    let r = FakeReader::with_words(1000, 600, words);
    *r.image.lock().unwrap() = Ok(img);
    *r.digit_texts.lock().unwrap() = digits.iter().map(|s| s.to_string()).collect();
    r
}

fn rows(a: &AppState) -> Vec<(Option<u32>, String, QtySource)> {
    let mut v: Vec<_> = a
        .reward()
        .unwrap()
        .rows
        .iter()
        .map(|r| (r.qty, r.name.clone(), r.source))
        .collect();
    v.sort_by(|a, b| a.1.cmp(&b.1));
    v
}

// ---------------------------------------------------------------------------------------------
// H2-4

#[test]
fn h2_4_one_capture_two_reads_quantities_from_the_tiles() {
    let (img, words) = picker(&GRID, true, &[]);
    let mut r = rig("two", reader_for(img, words, &["56", "1779", "3", "5"]));
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let rw = r.app.reward().unwrap();
    assert_eq!(rw.panel, Panel::Holdings, "{:?}", rw.status);
    use QtySource::Tile;
    assert_eq!(
        rows(&r.app),
        vec![
            (Some(5), "刷新之兆".into(), Tile),
            (Some(1779), "增幅石".into(), Tile),
            (Some(56), "混沌石".into(), Tile),
            (Some(3), "符文合金".into(), Tile),
        ],
        "no quantity in the panel read (a scrolled screen): every cell from its tile"
    );
    assert_eq!(r.reader.captures(), 1);
    assert_eq!(
        r.reader.reads.load(Ordering::SeqCst),
        2,
        "the panel and the quantities"
    );
    assert_eq!(r.reader.digit_reads.load(Ordering::SeqCst), 1);
    // the second read is of the mosaic: black digits on white, never the capture again
    let (mosaic, tag) = r.reader.last_read.lock().unwrap().clone().unwrap();
    assert_eq!(tag, "zh-Hant-TW");
    assert!(
        mosaic
            .bgra
            .chunks_exact(4)
            .all(|p| p[0] == p[1] && p[1] == p[2]),
        "grey"
    );
    assert_eq!(mosaic.bgra[0], 255, "white paper");
    // a second press: again one capture, two reads
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert_eq!(
        (r.reader.captures(), r.reader.reads.load(Ordering::SeqCst)),
        (2, 4)
    );
}

#[test]
fn h2_4_no_tile_no_second_read_and_a_remnant_press_reads_once() {
    // icons without white: nothing to read in a second pass; the panel's quantity stands
    let (img, words) = picker(&GRID, false, &[(0, 0, "56")]);
    let mut r = rig("notile", reader_for(img, words, &[]));
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert_eq!(r.app.reward().unwrap().panel, Panel::Holdings);
    assert_eq!(r.reader.reads.load(Ordering::SeqCst), 1);
    assert_eq!(
        rows(&r.app)[2],
        (Some(56), "混沌石".into(), QtySource::Panel)
    );
    // a Remnant list: one read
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
    assert_eq!(r.reader.reads.load(Ordering::SeqCst), 2);
}

#[test]
fn edit10_a_failed_second_read_leaves_the_panel_result_standing() {
    let (img, words) = picker(&GRID, true, &[(0, 0, "56")]);
    let reader = reader_for(img, words, &[]);
    *reader.digit_error.lock().unwrap() = Some(ReadError::Failed("engine".into()));
    let mut r = rig("fail2", reader);
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let rw = r.app.reward().unwrap();
    assert_eq!(rw.panel, Panel::Holdings);
    assert_eq!(
        rw.status,
        appraiser_app::reward::Status::Read,
        "the press does not fail"
    );
    let got = rows(&r.app);
    assert!(
        got.contains(&(Some(56), "混沌石".into(), QtySource::Panel)),
        "{got:?}"
    );
    assert!(
        got.contains(&(None, "增幅石".into(), QtySource::Unknown)),
        "{got:?}"
    );
    assert_eq!(r.reader.reads.load(Ordering::SeqCst), 2);
    let log = std::fs::read_to_string(r.settings_dir.join("tray.log")).unwrap_or_default();
    assert!(log.contains("quantity pass failed"), "{log}");
}

// ---------------------------------------------------------------------------------------------
// H2-5

fn cellq(
    qty: Option<u32>,
    id: &str,
    text: &str,
    group: &str,
    source: QtySource,
    tile: Option<&str>,
    panel: Option<u32>,
) -> HoldingCell {
    HoldingCell {
        qty,
        name: CellName::Matched(StaticEntry {
            id: id.into(),
            text: text.into(),
            group: group.into(),
        }),
        raw: format!(
            "{} {text}",
            panel.map(|p| p.to_string()).unwrap_or_default()
        ),
        left: 0.0,
        top: 0.0,
        panel_qty: panel,
        tile_text: tile.map(str::to_string),
        source,
    }
}

const CHEAP: &str = r#"{"core":{"primary":"divine","rates":{"exalted":400},"items":[]},
 "lines":[{"id":"chaos","primaryValue":0.000075},{"id":"aug","primaryValue":0.00025}]}"#;

#[test]
fn h2_5_small_prices_unknown_quantity_and_details() {
    let mut r = Reward::scanning(1, "exalted");
    let asked = r.apply(
        PanelRead::Holdings(vec![
            cellq(
                Some(3),
                "chaos",
                "混沌石",
                "Currency",
                QtySource::Tile,
                Some("3"),
                Some(8),
            ),
            cellq(
                None,
                "aug",
                "增幅石",
                "Currency",
                QtySource::Unknown,
                None,
                None,
            ),
        ]),
        &[],
        &[],
        Prices::Priced,
    );
    assert_eq!(asked, vec!["Currency"]);
    let ov = appraiser_core::ninja::parse_exchange_overview(CHEAP).unwrap();
    r.overview("Currency", &ov);
    let v = r.view_json("en");
    let rows = v["rows"].as_array().unwrap();
    assert_eq!(rows[0]["text"], "3x 混沌石");
    assert_eq!(rows[0]["value"], "0.09 exalted", "0.03 each, not 0");
    assert_eq!(rows[1]["text"], "?x 增幅石");
    assert_eq!(v["total"], "Priced total: about 0.09 exalted");
    let (_, line) = r.decide("en");
    let said = i18n::text("en", &line).0;
    assert!(said.contains("0.09 exalted"), "{said}");
    for (lang, unknown, both) in [
        (
            "en",
            "增幅石: quantity not read; 0.1 exalted each",
            "混沌石: the quantity pass read 3; the screen read 8",
        ),
        (
            "zh-TW",
            "增幅石：數量未讀到，每個 0.1 崇高石",
            "混沌石：數量讀取為 3；畫面讀取為 8",
        ),
    ] {
        let notes: Vec<String> = r
            .detail_notes(lang)
            .iter()
            .map(|m| i18n::text(lang, m).0)
            .collect();
        assert!(notes.iter().any(|n| n == unknown), "{lang}: {notes:?}");
        assert!(notes.iter().any(|n| n == both), "{lang}: {notes:?}");
        assert!(
            notes.iter().any(|n| n.contains("0.03")),
            "{lang}: {notes:?}"
        );
    }
    // the Remnant path keeps its display (no RP assertion changes): 0.6 and 572 as before
    assert_eq!(
        appraiser_core::reward::fmt_amount(0.6000000000000001, "exalted"),
        "0.6"
    );
}

#[test]
fn edit15_a_tile_unknown_never_overwrites_and_details_is_per_press() {
    let mut a = Reward::scanning(1, "exalted");
    a.apply(
        PanelRead::Holdings(vec![cellq(
            Some(7),
            "chaos",
            "混沌石",
            "Currency",
            QtySource::Tile,
            Some("7"),
            Some(1),
        )]),
        &[],
        &[],
        Prices::NoRealm,
    );
    let mut b = Reward::scanning(2, "exalted");
    b.carry(a);
    b.apply(
        PanelRead::Holdings(vec![
            cellq(
                None,
                "chaos",
                "混沌石",
                "Currency",
                QtySource::Unknown,
                None,
                None,
            ),
            cellq(
                Some(2),
                "aug",
                "增幅石",
                "Currency",
                QtySource::Panel,
                None,
                Some(2),
            ),
        ]),
        &[],
        &[],
        Prices::NoRealm,
    );
    let chaos = b.rows.iter().find(|x| x.name == "混沌石").unwrap();
    assert_eq!((chaos.qty, chaos.source), (Some(7), QtySource::Tile));
    let notes: Vec<String> = b
        .detail_notes("en")
        .iter()
        .map(|m| i18n::text("en", m).0)
        .collect();
    assert!(
        !notes.iter().any(|n| n.contains("the screen read 1")),
        "last press only: {notes:?}"
    );
    assert!(b.rows.iter().all(|x| x.state == RowState::NoRealm));
}

// ---------------------------------------------------------------------------------------------
// Review edit 14: privacy

#[test]
fn edit14_the_mosaic_and_tiles_are_never_logged_or_carried() {
    let (img, words) = picker(&GRID, true, &[]);
    let mut r = rig(
        "private2",
        reader_for(img, words, &["56", "1779", "3", "5"]),
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let log = std::fs::read_to_string(r.settings_dir.join("tray.log")).unwrap_or_default();
    assert!(log.contains("holdings scan: 4 rows read in"), "{log}");
    assert!(log.contains("quantity pass: 4 tiles in"), "{log}");
    for secret in ["1779", "混沌石", "增幅石"] {
        assert!(!log.contains(secret), "{secret} in the log");
    }
    // the scan's answer carries no image; the second read lives in scan() alone
    let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/reward.rs"))
        .unwrap();
    let s = &src[src.find("pub struct ScanRead").unwrap()..];
    let s = &s[..s.find("\n}\n").unwrap()];
    assert!(!s.contains("Image") && !s.contains("Mosaic"), "{s}");
    assert_eq!(
        src.matches("reader.read_digits(").count(),
        1,
        "one quantity read, in scan()"
    );
    let lib =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs")).unwrap();
    assert!(!lib.contains("read_digits("));
    let at = lib.find("quantity pass: ").unwrap();
    let call = &lib[lib[..at].rfind("format!(").unwrap()..at + 60];
    assert!(call.contains("{tiles} tiles in {} ms"), "{call}");
    // Details: tile text is digits only
    let notes = bridge::get_view(&r.app)["notes"].to_string();
    assert!(notes.contains("the quantity pass read 1779"), "{notes}");
    // the docs say one capture, at most two recognitions
    for f in ["../../PRIVACY.md", "../../README.md"] {
        let t = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(f)).unwrap();
        assert!(t.contains("at most two"), "{f}");
    }
}

// ---------------------------------------------------------------------------------------------
// H2-6, the platform-neutral half

#[test]
fn h2_6_the_smoke_gates_on_tile_quantities_and_the_decoy_geometry() {
    use appraiser_app::smoke::*;
    let g = HOLDINGS_GRID_AT;
    let h = f64::from(g.box_h);
    // quantities about 0.75 of the name box, a four-digit cell, geometry in box-h units
    assert!(
        (f64::from(g.digit_glyph) / h - 0.75).abs() < 0.1,
        "{} {}",
        g.digit_glyph,
        h
    );
    assert!(
        HOLDINGS_GRID.iter().any(|c| c.2 >= 1000),
        "a four-digit cell"
    );
    for (col, row, q, lines) in HOLDINGS_GRID {
        let (x, y) = (g.cols[col], g.top + g.row_step * row as i32);
        let wrapped = lines.len() > 1;
        let left = f64::from(x + g.name_dx + g.box_dx);
        let top = f64::from(y + g.name_dy + g.box_dy);
        // a wrapped name's digits sit by the whole name (as in the game): half a wrap lower
        let last_top = top + if wrapped { f64::from(g.wrap_step) } else { 0.0 };
        let c = (top + last_top + h) / 2.0;
        let crop = (left - 2.6 * h, c - 1.25 * h, left - 0.2 * h, c - 0.05 * h);
        let digits = q.to_string().len() as i32;
        let dy = holdings_digit_dy(lines.len());
        assert_eq!(dy, g.digit_dy + if wrapped { g.wrap_step / 2 } else { 0 });
        let d = (
            f64::from(x + g.digit_dx),
            f64::from(y + dy + g.digit_top),
            f64::from(x + g.digit_dx + g.digit_adv * digits),
            f64::from(y + dy + g.digit_top + g.digit_glyph),
        );
        assert!(
            d.0 >= crop.0 + 1.5
                && d.2 <= crop.2 - 1.5
                && d.1 >= crop.1 + 1.5
                && d.3 <= crop.3 - 1.5,
            "{q}: digits {d:?} inside the crop {crop:?}, clear of the edge rule"
        );
        // the gold patch inside a one-line cell's crop (it must fail the mask); the tier mark
        // below the digits, reaching below the crop (below it, or cut by its bottom: dropped)
        let gold = (x + g.gold.0, y + g.gold.1, x + g.gold.2, y + g.gold.3);
        if !wrapped {
            assert!(
                f64::from(gold.0) > crop.0
                    && f64::from(gold.3) < crop.3
                    && f64::from(gold.1) > crop.1
            );
        }
        assert!(
            f64::from(y + g.tier.3) > crop.3 + 1.0,
            "the tier mark reaches below the crop"
        );
        assert!(f64::from(y + g.tier.1) > d.3, "below the digits");
    }
    assert!(
        HOLDINGS_GOLD.0 >= 0x80 && HOLDINGS_GOLD.2 < 0x80,
        "gold: red high, blue low"
    );
    // the gate: every cell's quantity from the tile pass
    let intl = appraiser_data::testpack::static_entries("intl");
    let cells: Vec<HoldingCell> = HOLDINGS_GRID
        .iter()
        .map(|(_, _, q, l)| {
            let name = l.join(" ");
            let e = intl.iter().find(|e| e.text == name).unwrap();
            cellq(
                Some(*q),
                &e.id,
                &e.text,
                &e.group,
                QtySource::Tile,
                Some(&q.to_string()),
                None,
            )
        })
        .collect();
    let mut rw = Reward::scanning(1, "exalted");
    rw.apply(
        PanelRead::Holdings(cells.clone()),
        &intl,
        &intl,
        Prices::NoRealm,
    );
    let cs = holdings_checks(Some(&rw));
    assert!(passed(&cs), "{cs:?}");
    let mut panel = cells.clone();
    panel[0].source = QtySource::Panel;
    let mut rw = Reward::scanning(1, "exalted");
    rw.apply(PanelRead::Holdings(panel), &intl, &intl, Prices::NoRealm);
    let cs = holdings_checks(Some(&rw));
    assert!(!passed(&cs), "a panel-sourced quantity fails the gate");
    assert!(cs.iter().any(|c| c.detail.contains("Panel")), "{cs:?}");
}

// ---------------------------------------------------------------------------------------------
// Code review (Fable) of 5b9b068

#[test]
fn review3_a_slow_panel_read_skips_the_quantity_pass() {
    let (img, words) = picker(&GRID, true, &[(0, 0, "56")]);
    let mut reader = reader_for(img, words, &["56", "1779", "3", "5"]);
    reader.delay_ms = 2_100;
    let mut r = rig("slowpanel", reader);
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let rw = r.app.reward().unwrap();
    assert_eq!(rw.status, appraiser_app::reward::Status::Read);
    assert_eq!(r.reader.reads.load(Ordering::SeqCst), 1, "no second read");
    assert!(rows(&r.app).contains(&(Some(56), "混沌石".into(), QtySource::Panel)));
}

#[test]
fn review3_a_quantity_pass_overrunning_the_scan_time_keeps_the_panel_result() {
    let (img, words) = picker(&GRID, true, &[(0, 0, "56")]);
    let mut reader = reader_for(img, words, &["56", "1779", "3", "5"]);
    reader.delay_ms = 1_600;
    let mut r = rig("overrun", reader);
    let t0 = Instant::now();
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert!(
        t0.elapsed()
            < Duration::from_millis(u64::from(appraiser_app::reward::READ_TIMEOUT_MS as u32)),
        "answered within the scan's time: {:?}",
        t0.elapsed()
    );
    let rw = r.app.reward().unwrap();
    assert_eq!(
        rw.status,
        appraiser_app::reward::Status::Read,
        "the press does not fail"
    );
    assert_eq!(rw.panel, Panel::Holdings);
    assert_eq!(
        r.reader.digit_reads.load(Ordering::SeqCst),
        1,
        "the second read was started"
    );
    let got = rows(&r.app);
    assert!(
        got.contains(&(Some(56), "混沌石".into(), QtySource::Panel)),
        "{got:?}"
    );
    let log = std::fs::read_to_string(r.settings_dir.join("tray.log")).unwrap_or_default();
    assert!(log.contains("quantity pass failed"), "{log}");
}

#[test]
fn review2_7_details_both_by_quantity_not_text() {
    let mut r = Reward::scanning(1, "exalted");
    r.apply(
        PanelRead::Holdings(vec![
            cellq(
                Some(1),
                "chaos",
                "混沌石",
                "Currency",
                QtySource::Tile,
                Some("l"),
                Some(1),
            ),
            cellq(
                None,
                "aug",
                "增幅石",
                "Currency",
                QtySource::Unknown,
                Some("56"),
                Some(50),
            ),
        ]),
        &[],
        &[],
        Prices::NoRealm,
    );
    let notes: Vec<String> = r
        .detail_notes("en")
        .iter()
        .map(|m| i18n::text("en", m).0)
        .collect();
    assert!(
        notes
            .iter()
            .any(|n| n == "混沌石: the quantity pass read l"),
        "{notes:?}"
    );
    assert!(
        !notes
            .iter()
            .any(|n| n.contains("混沌石: the quantity pass read l; the screen")),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n == "增幅石: the quantity pass read 56; the screen read 50"),
        "{notes:?}"
    );
}

#[test]
fn review6_remnant_best_compares_unrounded_totals() {
    // two rows whose totals both show as "10 exalted": the larger unrounded one is the best
    const TENS: &str = r#"{"core":{"primary":"divine","rates":{"exalted":400},"items":[]},
     "lines":[{"id":"regal","primaryValue":0.02575},{"id":"alch","primaryValue":0.026}]}"#;
    let tw = appraiser_data::testpack::static_entries("tw");
    let line = |text: &str, top: f64| OcrLine {
        text: text.into(),
        left: 40.0,
        top,
        width: 100.0,
        height: 24.0,
    };
    let mut r = Reward::scanning(1, "exalted");
    r.read(
        &[line("1x 富豪石", 60.0), line("1x 點金石", 100.0)],
        999.0,
        &tw,
        &[],
        Prices::Priced,
    );
    r.overview(
        "Currency",
        &appraiser_core::ninja::parse_exchange_overview(TENS).unwrap(),
    );
    let v = r.view_json("en");
    assert_eq!(v["rows"][0]["value"], "10 exalted");
    assert_eq!(v["rows"][1]["value"], "10 exalted");
    assert_eq!(r.best(), Some(1), "10.4 over 10.3, not the first on screen");
}
