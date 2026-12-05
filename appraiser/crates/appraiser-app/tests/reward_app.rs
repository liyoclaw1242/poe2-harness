//! The Remnant pricing spec in the tray, through the production paths with a fake screen
//! reader and a loopback poe.ninja: RP2 (names), RP3 (prices, budget, realm), RP4 (the spirit's
//! words), RP5 (one capture per press), RP8 (settings).

use appraiser_app::{bridge, i18n, reward, AppConfig, AppState, TransportFactory};
use appraiser_core::pack::{Meta, SCHEMA_VERSION};
use appraiser_core::reward::{Image, OcrLine};
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::{FakeClock, ReqwestTransport, Transport};
use appraiser_shell::fake::{FakePlatform, FakeReader};
use appraiser_shell::platform::{HotkeySlot, ReadError};
use appraiser_shell::settings::{self, Settings};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const L: &str = "Test League";

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("rp-{name}"));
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

/// The realm's static list as the site publishes it, saved into the cache.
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

const CURRENCY: &str = r#"{"core":{"primary":"divine","rates":{"exalted":400,"chaos":20},"items":[]},
 "lines":[{"id":"alch","primaryValue":0.0005},{"id":"exalted","primaryValue":0.0025},
 {"id":"regal","primaryValue":0.001},{"id":"bauble","primaryValue":0.004}]}"#;
const VERISIUM: &str = r#"{"core":{"primary":"divine","rates":{"exalted":400,"chaos":20},
 "items":[{"id":"cyclonic-alloy","name":"Cyclonic Alloy"}]},
 "lines":[{"id":"cyclonic-alloy","primaryValue":1.43}]}"#;

fn ninja() -> MockServer {
    MockServer::start(|r, _| {
        if r.path.contains("type=Verisium") {
            MockResponse::json(200, VERISIUM)
        } else {
            MockResponse::json(200, CURRENCY)
        }
    })
}

fn line(text: &str, top: f64) -> OcrLine {
    OcrLine {
        text: text.into(),
        left: 100.0,
        top,
        width: 200.0,
        height: 30.0,
    }
}

/// The owner's panel as the recognition reads it (zh-TW client).
fn owner_panel() -> Vec<OcrLine> {
    vec![
        line("符形組合", 20.0),
        line("1x 氣旋合金", 60.0),
        line("3x 點金石", 100.0),
        line("3x 玻璃彈珠", 140.0),
        line("1x 延展合金", 180.0),
        line("2x 玻璃彈珠", 220.0),
        line("3x 富豪石", 260.0),
        line("2x 崇高石", 300.0),
    ]
}

struct Rig {
    app: AppState,
    reader: Arc<FakeReader>,
    settings_dir: PathBuf,
}

fn rig(
    name: &str,
    reader: FakeReader,
    ninja: Option<&MockServer>,
    edit: impl Fn(&mut Settings),
) -> Rig {
    rig_on(name, reader, ninja, edit, |_| {})
}

/// The game window's handle on the fake platform.
const GAME: u64 = 7;

fn rig_on(
    name: &str,
    reader: FakeReader,
    ninja: Option<&MockServer>,
    edit: impl Fn(&mut Settings),
    platform: impl Fn(&mut FakePlatform),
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
    platform(&mut p);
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

/// Ticks until the reward list is neither scanning nor waiting for prices (or 10 s pass).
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

fn spirit(a: &AppState) -> Value {
    bridge::get_view(a)["spirit"].clone()
}

#[test]
fn rp3_the_owners_panel_is_priced_and_the_highest_total_named() {
    let n = ninja();
    let mut r = rig(
        "priced",
        FakeReader::new(400, 300, owner_panel()),
        Some(&n),
        |_| {},
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    assert_eq!(spirit(&r.app)["look"], "busy", "scanning");
    settle(&mut r.app);
    let sp = spirit(&r.app);
    let rows = sp["reward"]["rows"].as_array().unwrap().clone();
    let texts: Vec<&str> = rows.iter().map(|x| x["text"].as_str().unwrap()).collect();
    assert_eq!(
        texts,
        vec![
            "1x 氣旋合金",
            "3x 點金石",
            "3x 玻璃彈珠",
            "1x 延展合金",
            "2x 玻璃彈珠",
            "3x 富豪石",
            "2x 崇高石"
        ],
        "screen order, the title line is no row"
    );
    // 1 cyclonic alloy = 1.43 divine = 572 exalted; the expansive alloy has no poe.ninja line
    assert_eq!(rows[0]["value"], "572 exalted");
    assert_eq!(rows[0]["best"], true);
    assert_eq!(rows[1]["value"], "0.6 exalted");
    assert_eq!(rows[3]["value"], "no price");
    assert_eq!(rows[6]["value"], "2 exalted");
    assert_eq!(rows.iter().filter(|x| x["best"] == true).count(), 1);
    let line = sp["line"].as_str().unwrap();
    assert_eq!(
        line,
        "This list has 7 options; the highest total is 1x 氣旋合金, about 572 exalted."
    );
    assert_eq!(sp["look"], "idle");
    // every number said is a number of the rows (no new number)
    assert!(rows.iter().any(|x| x["value"] == "572 exalted"));
    // the budget: one request per type on the panel (Currency, Verisium), nothing else
    let paths: Vec<String> = n.requests().iter().map(|q| q.path.clone()).collect();
    assert_eq!(paths.len(), 2, "{paths:?}");
    assert!(paths.iter().any(|p| p.contains("type=Currency")));
    assert!(paths.iter().any(|p| p.contains("type=Verisium")));
    // Details: unit prices and the lines as read
    let notes = bridge::get_view(&r.app)["notes"].to_string();
    assert!(
        notes.contains("3x 點金石: 0.2 exalted each, 0.6 exalted in all"),
        "{notes}"
    );
    assert!(notes.contains("符形組合"), "the raw lines in Details");
    // the recognition read the language of the setting, once
    let (img, tag) = r.reader.last_read.lock().unwrap().clone().unwrap();
    assert_eq!(tag, "zh-Hant-TW");
    assert_eq!(img.width, 320, "the left 40%, doubled (small)");
    assert_eq!(r.reader.captures(), 1);
}

#[test]
fn rp3_the_taiwan_realm_shows_rows_without_prices_and_asks_nothing() {
    let n = ninja();
    let mut r = rig(
        "tw",
        FakeReader::new(400, 300, owner_panel()),
        Some(&n),
        |s| {
            s.realm = "tw".into();
            s.leagues.insert("tw".into(), "標準模式".into());
        },
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let sp = spirit(&r.app);
    let rows = sp["reward"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 7);
    assert!(
        rows.iter().all(|x| x["value"] == "no price on this realm"),
        "{rows:?}"
    );
    assert!(n.requests().is_empty());
    assert_eq!(
        sp["line"],
        "This list has 7 options; no price is available for them."
    );
}

#[test]
fn rp3_unrecognised_rows_are_shown_as_read_and_english_reads_english() {
    let lines = vec![line("3x Chaos Orb", 10.0), line("2x Mystery Shard", 50.0)];
    let mut r = rig("en", FakeReader::new(400, 300, lines), None, |s| {
        s.reward_language = "en".into();
    });
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let sp = spirit(&r.app);
    let rows = sp["reward"]["rows"].as_array().unwrap();
    assert_eq!(rows[0]["text"], "3x Chaos Orb");
    assert_eq!(rows[1]["text"], "2x Mystery Shard");
    assert_eq!(rows[1]["value"], "not recognised");
    let (_, tag) = r.reader.last_read.lock().unwrap().clone().unwrap();
    assert_eq!(tag, "en-US");
}

#[test]
fn rp4_errors_are_template_sentences() {
    // no rows
    let mut r = rig(
        "none",
        FakeReader::new(400, 300, vec![line("遊戲已暫停", 10.0)]),
        None,
        |_| {},
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert_eq!(
        spirit(&r.app)["line"],
        i18n::key("en", "spirit.line.reward.none")
    );
    assert_eq!(spirit(&r.app)["look"], "attention");
    // the language is missing
    let reader = FakeReader::new(400, 300, vec![]);
    *reader.lines.lock().unwrap() = Err(ReadError::LanguageMissing("zh-Hant-TW".into()));
    let mut r = rig("nolang", reader, None, |_| {});
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let l = spirit(&r.app)["line"].as_str().unwrap().to_string();
    assert!(
        l.contains("Traditional Chinese") && l.contains("optical character"),
        "{l}"
    );
    // a black frame (exclusive fullscreen)
    let reader = FakeReader::new(4, 4, vec![]);
    *reader.image.lock().unwrap() = Ok(Image {
        width: 2,
        height: 1,
        bgra: vec![0, 0, 0, 255, 0, 0, 0, 255],
    });
    let mut r = rig("black", reader, None, |_| {});
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert_eq!(
        spirit(&r.app)["line"],
        i18n::key("en", "spirit.line.reward.capture_failed")
    );
    assert_eq!(r.reader.reads.load(std::sync::atomic::Ordering::SeqCst), 0);
    // Traditional Chinese without the TW lists: the existing NeedZhData sentence
    let mut r = rig(
        "notw",
        FakeReader::new(400, 300, owner_panel()),
        None,
        |_| {},
    );
    let cache = Path::new(env!("CARGO_TARGET_TMPDIR")).join("rp-notw-cache");
    let _ = std::fs::remove_dir_all(cache.join("data").join("tw"));
    let _ = std::fs::remove_dir_all(cache.join("tw"));
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let l = spirit(&r.app)["line"].as_str().unwrap().to_string();
    assert!(l.contains("appraiser data refresh --realm tw"), "{l}");
}

#[test]
fn rp4_reward_sentences_carry_no_verdict_or_thinking_words() {
    let en = [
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
    let zh = [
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
    for lang in i18n::LANGS {
        for (k, v) in i18n::table(lang) {
            if !(k.starts_with("spirit.line.reward") || k.starts_with("reward.")) {
                continue;
            }
            let low = v.to_lowercase();
            for w in en {
                let words: Vec<&str> = low
                    .split(|c: char| !c.is_alphanumeric() && c != '\'')
                    .collect();
                if w.contains(' ') {
                    assert!(!low.contains(w), "{lang} {k}: {w}");
                } else {
                    assert!(!words.contains(&w), "{lang} {k}: {w}");
                }
            }
            for w in zh {
                assert!(!v.contains(w), "{lang} {k}: {w}");
            }
        }
    }
    // both tables hold every reward key
    let keys = |l: &str| -> Vec<String> {
        i18n::table(l)
            .keys()
            .filter(|k| k.contains("reward"))
            .cloned()
            .collect()
    };
    assert_eq!(keys("en"), keys("zh-TW"));
}

#[test]
fn rp5_one_capture_per_press_a_second_press_is_dropped_nothing_on_disk() {
    let mut reader = FakeReader::new(400, 300, owner_panel());
    reader.delay_ms = 300;
    let mut r = rig("once", reader, None, |_| {});
    let cache = Path::new(env!("CARGO_TARGET_TMPDIR")).join("rp-once-cache");
    let files = |d: &Path| -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut stack = vec![d.to_path_buf()];
        while let Some(x) = stack.pop() {
            for e in std::fs::read_dir(&x).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    out.push(p);
                }
            }
        }
        out
    };
    let before: Vec<_> = std::fs::read_dir(&r.settings_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    let cache_before = files(&cache);
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    std::thread::sleep(Duration::from_millis(50));
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert_eq!(r.reader.captures(), 1, "presses during a scan are dropped");
    assert_eq!(r.reader.reads.load(std::sync::atomic::Ordering::SeqCst), 1);
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert_eq!(r.reader.captures(), 2, "one more press, one more capture");
    let after: Vec<_> = std::fs::read_dir(&r.settings_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    let new: Vec<_> = after.iter().filter(|f| !before.contains(f)).collect();
    assert!(
        new.iter()
            .all(|f| f.to_string_lossy().starts_with("tray.log")),
        "no image written: {new:?}"
    );
    // the cache folder gains only the rate limiter's own state (the poe.ninja requests of the
    // rows), never an image or the read text
    let added: Vec<_> = files(&cache)
        .into_iter()
        .filter(|f| !cache_before.contains(f))
        .collect();
    assert!(
        added.iter().all(|f| f
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("limiter."))),
        "nothing else written to the cache folder: {added:?}"
    );
    for f in &added {
        let t = std::fs::read(f).unwrap_or_default();
        assert!(!String::from_utf8_lossy(&t).contains("點金石"));
    }
    let log = std::fs::read_to_string(r.settings_dir.join("tray.log")).unwrap_or_default();
    assert!(log.contains("reward scan: 7 rows read"), "{log}");
    assert!(!log.contains("點金石"), "no read text in the log");
}

#[test]
fn rp5_our_own_window_is_blanked_before_the_read() {
    // a top-left spirit with its bubble lies over the left of the game window
    let mut r = rig(
        "blank",
        FakeReader::new(800, 600, owner_panel()),
        None,
        |s| {
            s.spirit_anchor = "tl".into();
        },
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let (img, _) = r.reader.last_read.lock().unwrap().clone().unwrap();
    // the spirit's window starts 16 px from the work area's corner
    let px = |x: u32, y: u32| img.bgra[((y * img.width + x) * 4) as usize];
    assert_eq!(px(2 * 20, 2 * 20), 0, "under our window: black");
    assert!(r.app.reward().unwrap().occluded);
    assert!(spirit(&r.app)["reward"]["occluded"].is_string());
}

#[test]
fn rp5_the_capture_is_called_from_the_reward_scan_only() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let rs = |dir: PathBuf| -> Vec<(PathBuf, String)> {
        let mut out = Vec::new();
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let t = std::fs::read_to_string(&p).unwrap();
                    out.push((p, t));
                }
            }
        }
        out
    };
    // every crate's sources but the CI-only smoke crate
    let mut sources = Vec::new();
    for e in std::fs::read_dir(&root).unwrap() {
        let c = e.unwrap().path();
        if c.is_dir()
            && c.file_name().is_some_and(|n| n != "appraiser-smoke")
            && c.join("src").is_dir()
        {
            sources.extend(rs(c.join("src")));
        }
    }
    let rel = |p: &Path| {
        p.strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/")
    };
    // the exact lines allowed to name the capture: the trait's declaration, the fake's and the
    // Windows reader's implementations, and the one call in the scan
    let allowed = [
        (
            "appraiser-shell/src/platform.rs",
            "fn capture_game(&self, game: u64) -> Result<(appraiser_core::reward::Image, Point), String>;",
        ),
        (
            "appraiser-shell/src/fake.rs",
            "fn capture_game(&self, game: u64) -> Result<(appraiser_core::reward::Image, Point), String> {",
        ),
        (
            "appraiser-win/src/platform.rs",
            "fn capture_game(&self, game: u64) -> Result<(appraiser_core::reward::Image, Point), String> {",
        ),
        (
            "appraiser-app/src/reward.rs",
            "let (mut image, origin) = reader.capture_game(job.game).map_err(ScanFail::Capture)?;",
        ),
        (
            "appraiser-win/src/platform.rs",
            "crate::screen::capture_game_client(game)",
        ),
        (
            "appraiser-win/src/screen.rs",
            "pub fn capture_game_client(game: u64) -> Result<(Image, Point), String> {",
        ),
    ];
    let mut seen = Vec::new();
    for (p, t) in &sources {
        for l in t.lines() {
            let l = l.trim();
            if l.starts_with("//")
                || !(l.contains("capture_game(") || l.contains("capture_game_client("))
            {
                continue;
            }
            let at = (rel(p), l.to_string());
            assert!(
                allowed.iter().any(|(f, x)| at.0 == *f && at.1 == *x),
                "the capture named outside its places: {at:?}"
            );
            seen.push(at);
        }
    }
    assert_eq!(seen.len(), allowed.len(), "{seen:?}");
    // the scan is started only by the reward key: reward_pressed is called from the hotkey
    // dispatch alone (the smoke run presses the key through that same dispatch)
    let mut callers = Vec::new();
    for (p, t) in &sources {
        for l in t.lines() {
            if l.contains("reward_pressed(") && !l.trim_start().starts_with("//") {
                callers.push((rel(p), l.trim().to_string()));
            }
        }
    }
    callers.sort();
    assert_eq!(
        callers,
        vec![
            (
                "appraiser-app/src/lib.rs".to_string(),
                "pub fn reward_pressed(&mut self) {".to_string()
            ),
            (
                "appraiser-app/src/lib.rs".to_string(),
                "self.reward_pressed();".to_string()
            ),
        ]
    );
    assert_eq!(callers.len(), 2, "{callers:?}");
    let lib = std::fs::read_to_string(root.join("appraiser-app/src/lib.rs")).unwrap();
    let dispatch = &lib[lib.find("pub fn hotkey_slot_pressed").unwrap()..];
    let dispatch = &dispatch[..dispatch.find("\n    }\n").unwrap()];
    assert!(
        dispatch.contains("if slot == HotkeySlot::Reward {")
            && dispatch.contains("self.reward_pressed();"),
        "reward_pressed only from the hotkey dispatch"
    );
    // the block copy only in screen.rs
    let win = root.join("appraiser-win/src");
    for (p, t) in rs(win.clone()) {
        if !p.ends_with("screen.rs") {
            assert!(!t.contains("BitBlt"), "{}", p.display());
        }
    }
    // the Reward slot registers with MOD_NOREPEAT: slot 4 is Reward, every registration goes
    // through modifiers_for, which starts from MOD_NOREPEAT
    let plat = std::fs::read_to_string(win.join("platform.rs")).unwrap();
    assert!(
        plat.contains("HotkeySlot::Reward => 4,")
            && plat.contains("4 => Some(HotkeySlot::Reward),")
    );
    assert_eq!(
        plat.matches("RegisterHotKey(None, id, modifiers_for(h), vk)")
            .count(),
        1
    );
    assert_eq!(
        plat.matches("RegisterHotKey(").count(),
        1,
        "one registration path for every slot"
    );
    let keys = std::fs::read_to_string(win.join("keys.rs")).unwrap();
    let f = &keys[keys.find("pub fn modifiers_for").unwrap()..];
    let f = &f[..f.find("\n}").unwrap()];
    assert!(f.contains("let mut m = MOD_NOREPEAT;"), "{f}");
}

#[test]
fn rp5_no_capture_unless_the_game_is_in_front_and_still_is() {
    // another program in front: no capture, the capture sentence
    let mut r = rig_on(
        "notgame",
        FakeReader::new(400, 300, owner_panel()),
        None,
        |_| {},
        |p| p.foreground = None,
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert_eq!(r.reader.captures(), 0);
    assert!(r.reader.asked.lock().unwrap().is_empty());
    assert_eq!(
        spirit(&r.app)["line"],
        i18n::key("en", "spirit.line.reward.capture_failed")
    );
    // the game was in front at the press, another window by the capture: refused, nothing read
    let reader = FakeReader::new(400, 300, owner_panel());
    *reader.front_now.lock().unwrap() = Some(99);
    let mut r = rig("moved", reader, None, |_| {});
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert_eq!(
        *r.reader.asked.lock().unwrap(),
        vec![GAME],
        "the checked handle is passed"
    );
    assert_eq!(r.reader.captures(), 0);
    assert_eq!(r.reader.reads.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(
        spirit(&r.app)["line"],
        i18n::key("en", "spirit.line.reward.capture_failed")
    );
}

#[test]
fn rp5_the_bubble_before_the_press_is_blanked_too() {
    // an expanded item bubble at a left anchor, replaced by the (smaller) reward bubble
    let mut r = rig(
        "union",
        FakeReader::new(800, 1000, owner_panel()),
        None,
        |s| {
            s.spirit_anchor = "tl".into();
        },
    );
    r.app.open_item(appraiser_app::SELF_TEST_ITEM).unwrap();
    bridge::act(
        &mut r.app,
        json!({"action": "spirit_details", "open": true}),
    )
    .unwrap();
    let old = r.app.panel_rect().unwrap();
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    let new = r.app.panel_rect().unwrap();
    settle(&mut r.app);
    assert!(
        old.bottom > new.bottom + 40,
        "the old bubble was taller: {old:?} {new:?}"
    );
    let (img, _) = r.reader.last_read.lock().unwrap().clone().unwrap();
    // height 1000 is under the doubling height: image pixels are twice the screen's
    let px =
        |x: i32, y: i32| img.bgra[(((2 * y) as u32 * img.width + (2 * x) as u32) * 4) as usize];
    let (x, y) = (old.left + 150, new.bottom + 20);
    assert!(x < 320 && y < old.bottom);
    assert_eq!(px(x, y), 0, "under the old bubble only: black");
    assert_ne!(px(x, old.bottom + 20), 0, "below both: as captured");
}

#[test]
fn rp3_no_league_and_a_failed_type_have_their_own_rows() {
    // no league chosen
    let n = ninja();
    let mut r = rig(
        "noleague",
        FakeReader::new(400, 300, owner_panel()),
        Some(&n),
        |s| {
            s.leagues.clear();
        },
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let rows = spirit(&r.app)["reward"]["rows"].as_array().unwrap().clone();
    assert!(
        rows.iter().all(|x| x["value"] == "no league chosen"),
        "{rows:?}"
    );
    assert!(n.requests().is_empty());
    // poe.ninja fails for Verisium only: those rows have no price, the Currency rows are priced
    let n = MockServer::start(|r, _| {
        if r.path.contains("type=Verisium") {
            MockResponse::json(404, "{}")
        } else {
            MockResponse::json(200, CURRENCY)
        }
    });
    let mut r = rig(
        "onefails",
        FakeReader::new(400, 300, owner_panel()),
        Some(&n),
        |_| {},
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    let rows = spirit(&r.app)["reward"]["rows"].as_array().unwrap().clone();
    assert_eq!(rows[0]["value"], "no price", "the alloy (Verisium)");
    assert_eq!(
        rows[1]["value"], "0.6 exalted",
        "the alchemy orbs (Currency)"
    );
    assert_eq!(rows[6]["value"], "2 exalted");
}

#[test]
fn rp8_the_reward_key_and_language_settings() {
    let dir = tmp("rp8");
    let s = Settings::default();
    assert_eq!(s.reward_hotkey, "Ctrl+F4");
    assert_eq!(s.reward_language, "auto");
    settings::save(&dir, &s).unwrap();
    let l = settings::load(&dir);
    assert_eq!(
        l.reward_hotkey.map(|h| h.to_string()),
        Some("Ctrl+F4".into())
    );
    // equal to another hotkey: refused by a patch, disabled with a note on load
    let p = appraiser_shell::patch::apply_patch(
        &s,
        &json!({"reward_hotkey": "Ctrl+F2"}),
        &Default::default(),
    );
    assert!(p.is_err());
    let p =
        appraiser_shell::patch::apply_patch(&s, &json!({"reward_hotkey": ""}), &Default::default())
            .unwrap();
    assert_eq!(p.settings.reward_hotkey, "");
    let p = appraiser_shell::patch::apply_patch(
        &s,
        &json!({"reward_language": "zh-TW"}),
        &Default::default(),
    )
    .unwrap();
    assert_eq!(p.settings.reward_language, "zh-TW");
    assert!(appraiser_shell::patch::apply_patch(
        &s,
        &json!({"reward_language": "fr"}),
        &Default::default()
    )
    .is_err());
    std::fs::write(
        dir.join("settings.json"),
        r#"{"reward_hotkey":"Ctrl+F3","reward_language":"klingon"}"#,
    )
    .unwrap();
    let l = settings::load(&dir);
    assert_eq!(
        l.reward_hotkey, None,
        "equal to the locked hotkey: disabled"
    );
    assert_eq!(l.settings.reward_language, "auto");
    assert!(!l.warnings.is_empty());
    // the language tag the scan reads
    assert_eq!(reward::ocr_tag("auto", "zh-TW"), ("zh-TW", "zh-Hant-TW"));
    assert_eq!(reward::ocr_tag("auto", "en"), ("en", "en-US"));
    assert_eq!(reward::ocr_tag("en", "zh-TW"), ("en", "en-US"));
    // the settings window shows both rows, in both languages
    let render =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/render.js"))
            .unwrap();
    assert!(
        render.contains("name: \"reward_hotkey\"") && render.contains("name: \"reward_language\"")
    );
    for lang in i18n::LANGS {
        for k in [
            "set.reward_hotkey",
            "help.reward_hotkey",
            "set.reward_language",
            "help.reward_language",
        ] {
            assert!(i18n::table(lang).contains_key(k), "{lang} {k}");
        }
    }
}

#[test]
fn rp4_the_bubble_closes_like_any_bubble() {
    let mut r = rig(
        "close",
        FakeReader::new(400, 300, owner_panel()),
        None,
        |_| {},
    );
    r.app.hotkey_slot_pressed(HotkeySlot::Reward);
    settle(&mut r.app);
    assert!(r.app.panel_open());
    bridge::act(&mut r.app, json!({"action": "close"})).unwrap();
    assert!(!r.app.panel_open());
    assert!(r.app.reward().is_none());
    assert!(spirit(&r.app)["reward"].is_null());
}

#[test]
fn rp4_every_reward_sentence_is_reachable_and_fills_every_slot() {
    use appraiser_app::reward::{Prices, Reward, ScanFail};
    use appraiser_core::msg::Msg;
    let tw = appraiser_data::testpack::static_entries("tw");
    let intl = appraiser_data::testpack::static_entries("intl");
    let mut msgs: Vec<Msg> = Vec::new();
    let r = Reward::scanning(1, "exalted");
    msgs.push(r.decide("en").1);
    let mut r = Reward::scanning(1, "exalted");
    r.read(&[], 999.0, &tw, &intl, Prices::Priced);
    msgs.push(r.decide("en").1);
    let mut r = Reward::scanning(1, "exalted");
    r.read(&owner_panel(), 999.0, &tw, &intl, Prices::Priced);
    msgs.push(r.decide("en").1);
    let ov = appraiser_core::ninja::parse_exchange_overview(CURRENCY).unwrap();
    r.overview("Currency", &ov);
    r.type_failed("Verisium");
    msgs.push(r.decide("en").1);
    let mut r = Reward::scanning(1, "exalted");
    r.read(&owner_panel(), 999.0, &tw, &intl, Prices::NoRealm);
    msgs.push(r.decide("en").1);
    for f in [
        ScanFail::Capture("x".into()),
        ScanFail::Uniform,
        ScanFail::LanguageMissing("en-US".into()),
        ScanFail::Read("x".into()),
    ] {
        msgs.push(f.msg("en"));
    }
    for k in [
        "spirit.line.reward.timeout",
        "spirit.line.reward.no_reader",
        "spirit.line.reward.no_lists",
    ] {
        msgs.push(Msg::new(k));
    }
    let seen: Vec<String> = msgs.iter().map(|m| m.key.clone()).collect();
    for k in i18n::table("en")
        .keys()
        .filter(|k| k.starts_with("spirit.line.reward."))
    {
        assert!(seen.contains(k), "{k} is never chosen");
    }
    for lang in i18n::LANGS {
        for m in &msgs {
            let (text, err) = i18n::text(lang, m);
            assert!(
                err.is_none() && !text.contains('{'),
                "{lang} {}: {text}",
                m.key
            );
        }
    }
    // the timeout, the missing reader and lists are chosen in the app (lib.rs)
    let lib =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs")).unwrap();
    for k in [
        "spirit.line.reward.timeout",
        "spirit.line.reward.no_reader",
        "spirit.line.reward.no_lists",
    ] {
        assert!(lib.contains(k), "{k}");
    }
}
