//! Item compare, phase 2 (docs/research/2026-12-03-appraiser-compare-ui.md): the in-process fake
//! engine (channel-driven, edit 12), an app with an engine factory, and the compare views the
//! JavaScript tests render (exported by tauri_gates.rs). Builds: the sunder example only; items:
//! the written ring and two-handed texts of the committed harness reference.

#![allow(dead_code)]

use appraiser_app::compare::{Engine, EngineFactory};
use appraiser_app::{bridge, AppConfig, AppState, TransportFactory};
use appraiser_core::pack::{Meta, SCHEMA_VERSION};
use appraiser_engine::EngineError;
use appraiser_net::SystemClock;
use appraiser_shell::fake::FakePlatform;
use appraiser_shell::settings::{self, Settings};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const L: &str = "Test League";

pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

pub fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cp-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub fn reference() -> &'static Value {
    static R: OnceLock<Value> = OnceLock::new();
    R.get_or_init(|| {
        let p = repo().join("harness/tests/data/engine_reference.json");
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    })
}

/// The reference's result of call `i` (0 load, 1 prepare, 2 groups, 3 ring, 4 two-handed, 5 the
/// ring with the chosen group of phase 3a; phase 3b: 6 the flask, 7 the For Utopia charm, 8 the
/// jewel).
pub fn ref_result(i: usize) -> Value {
    reference()["calls"][i]["result"].clone()
}

pub fn ring() -> String {
    reference()["calls"][3]["args"]["raw"]
        .as_str()
        .unwrap()
        .to_string()
}

pub fn two_hand() -> String {
    reference()["calls"][4]["args"]["raw"]
        .as_str()
        .unwrap()
        .to_string()
}

/// Phase 3b: the reference's written flask, charm and jewel texts.
pub fn ref_raw(i: usize) -> String {
    reference()["calls"][i]["args"]["raw"]
        .as_str()
        .unwrap()
        .to_string()
}

pub fn flask() -> String {
    ref_raw(6)
}

pub fn charm() -> String {
    ref_raw(7)
}

pub fn jewel() -> String {
    ref_raw(8)
}

pub fn sunder_code() -> String {
    std::fs::read_to_string(repo().join("examples/builds/sunder_gemling_pobbin_cbIdNpC1nKDX.code"))
        .unwrap()
        .trim()
        .to_string()
}

/// The sunder example's XML (phase 3a: edited in tests only, never committed as a build).
pub fn sunder_xml() -> String {
    let t: String = sunder_code()
        .chars()
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            c => c,
        })
        .collect();
    let z = appraiser_engine::base64::decode(t.as_bytes());
    String::from_utf8(appraiser_engine::zlib::inflate(&z).unwrap()).unwrap()
}

/// An export code of `xml`.
pub fn code_of(xml: &str) -> String {
    let z = appraiser_engine::zlib::deflate(xml.as_bytes(), false).unwrap();
    String::from_utf8(appraiser_engine::base64::encode(&z))
        .unwrap()
        .replace('+', "-")
        .replace('/', "_")
}

/// `find` replaced once in `xml` (it must occur exactly once).
pub fn edit_once(xml: &str, find: &str, replace: &str) -> String {
    assert_eq!(xml.matches(find).count(), 1, "{find}");
    xml.replacen(find, replace, 1)
}

/// Phase 3a, P3: the sunder build with the reference's `set2` edits (its Spark group on weapon
/// set 2 only).
pub fn set2_code() -> String {
    let mut xml = sunder_xml();
    for e in reference()["set2"]["edits"].as_array().unwrap() {
        xml = edit_once(&xml, e[0].as_str().unwrap(), e[1].as_str().unwrap());
    }
    code_of(&xml)
}

/// Phase 3a, P6: the sunder build with an unknown tree version, or another target version.
pub fn sunder_with(find: &str, replace: &str) -> String {
    code_of(&edit_once(&sunder_xml(), find, replace))
}

/// A Path of Exile 2 export code the classifier accepts (its XML root is `PathOfBuilding2`) and
/// the fake engine refuses to load: build "B" of edit 6.
pub fn bad_code() -> String {
    let xml =
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<PathOfBuilding2><Build/></PathOfBuilding2>";
    let z = appraiser_engine::zlib::deflate(xml.as_bytes(), false).unwrap();
    String::from_utf8(appraiser_engine::base64::encode(&z))
        .unwrap()
        .replace('+', "-")
        .replace('/', "_")
}

/// A ring the price panel reads and the fake engine answers `parsed:false` for.
pub fn unparsed_item() -> String {
    ring().replace("Storm Coil", "Unread Loop")
}

/// Another Path of Exile 2 export code the fake loads (review item 1's late build).
pub fn other_code() -> String {
    let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<PathOfBuilding2><Build level=\"7\"/></PathOfBuilding2>";
    let z = appraiser_engine::zlib::deflate(xml.as_bytes(), false).unwrap();
    String::from_utf8(appraiser_engine::base64::encode(&z))
        .unwrap()
        .replace('+', "-")
        .replace('/', "_")
}

pub fn zh_ring() -> String {
    std::fs::read_to_string(repo().join("appraiser/tests/fixtures/items/zh/rare_ring.txt"))
        .unwrap_or_else(|_| {
            "物品種類: 戒指\n稀有度: 稀有\n幽暗之環\n藍玉戒指\n--------\n物品等級: 79\n--------\n+52 最大生命\n".into()
        })
}

// ---------------------------------------------------------------- the fake engine

/// The fake's controls, shared with the test: what was spawned and called, and the channel
/// that holds a call until the test releases it.
pub struct FakeCtl {
    pub spawns: AtomicUsize,
    pub shutdowns: AtomicUsize,
    /// Every call: `cmd`, and for compare_item `compare_item <item name line> <group>`.
    pub calls: Mutex<Vec<String>>,
    /// Calls of this command wait for `release` (after saying so on `entered`).
    pub hold: Mutex<Option<String>>,
    entered_tx: Mutex<Sender<String>>,
    pub entered: Mutex<Receiver<String>>,
    release_rx: Mutex<Receiver<()>>,
    release_tx: Mutex<Sender<()>>,
    /// Errors for the next calls of a command, in order.
    pub fail: Mutex<VecDeque<(String, EngineError)>>,
    /// Codes whose `load` fails (ok:false, with a message that must never reach the log).
    pub bad_codes: Mutex<Vec<String>>,
    /// The code the fake has loaded.
    pub loaded: Mutex<Option<String>>,
    /// compare_item answers `parsed:false` for raw texts containing this.
    pub unparsed_marker: &'static str,
    /// checkup_groups answers this instead of the reference's groups.
    pub groups: Mutex<Option<Value>>,
    /// Phase 3a: codes whose `load` PoB refuses, with the error's first line (a refusal token).
    pub refused: Mutex<Vec<(String, String)>>,
}

impl FakeCtl {
    pub fn new() -> Arc<FakeCtl> {
        let (etx, erx) = channel();
        let (rtx, rrx) = channel();
        Arc::new(FakeCtl {
            spawns: AtomicUsize::new(0),
            shutdowns: AtomicUsize::new(0),
            calls: Mutex::new(Vec::new()),
            hold: Mutex::new(None),
            entered_tx: Mutex::new(etx),
            entered: Mutex::new(erx),
            release_rx: Mutex::new(rrx),
            release_tx: Mutex::new(rtx),
            fail: Mutex::new(VecDeque::new()),
            bad_codes: Mutex::new(vec![bad_code()]),
            loaded: Mutex::new(None),
            unparsed_marker: "Unread Loop",
            groups: Mutex::new(None),
            refused: Mutex::new(Vec::new()),
        })
    }

    pub fn spawns(&self) -> usize {
        self.spawns.load(Ordering::SeqCst)
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    pub fn hold(&self, cmd: Option<&str>) {
        *self.hold.lock().unwrap() = cmd.map(str::to_string);
    }

    /// Waits until a held call has started; its command.
    pub fn wait_entered(&self) -> String {
        self.entered
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(20))
            .expect("a held call started")
    }

    pub fn release(&self) {
        self.release_tx.lock().unwrap().send(()).unwrap();
    }

    pub fn fail_next(&self, cmd: &str, e: EngineError) {
        self.fail.lock().unwrap().push_back((cmd.to_string(), e));
    }

    pub fn factory(self: &Arc<Self>) -> EngineFactory {
        let ctl = self.clone();
        Arc::new(move || {
            ctl.spawns.fetch_add(1, Ordering::SeqCst);
            Box::new(FakeEngine { ctl: ctl.clone() }) as Box<dyn Engine>
        })
    }
}

pub struct FakeEngine {
    ctl: Arc<FakeCtl>,
}

impl Engine for FakeEngine {
    fn call(&mut self, cmd: &str, args: Value, _timeout: Duration) -> Result<Value, EngineError> {
        let c = &self.ctl;
        let name = args["raw"]
            .as_str()
            .and_then(|r| r.lines().nth(2))
            .unwrap_or("")
            .to_string();
        let entry = if cmd == "compare_item" {
            format!("compare_item {name} {}", args["group"])
        } else {
            cmd.to_string()
        };
        c.calls.lock().unwrap().push(entry);
        if c.hold.lock().unwrap().as_deref() == Some(cmd) {
            c.entered_tx.lock().unwrap().send(cmd.to_string()).unwrap();
            c.release_rx
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(60))
                .expect("released");
        }
        {
            let mut fail = c.fail.lock().unwrap();
            if let Some(i) = fail.iter().position(|(k, _)| k == cmd) {
                let (_, e) = fail.remove(i).unwrap();
                return Err(e);
            }
        }
        match cmd {
            "load" => {
                let code = args["code"].as_str().unwrap_or("").to_string();
                let bad = c.bad_codes.lock().unwrap().contains(&code);
                let refused = c
                    .refused
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|r| r.0 == code)
                    .map(|r| r.1.clone());
                if let Some(token) = refused {
                    // PoB refuses before touching the loaded build (phase 3a, edit 1)
                    return Err(EngineError::Failed(format!(
                        "{token}\nstack traceback:\n\t[C]: in function 'error'"
                    )));
                }
                *c.loaded.lock().unwrap() = Some(code);
                if bad {
                    return Err(EngineError::Failed(
                        "SECRET-LUA-MESSAGE could not decode share code".into(),
                    ));
                }
                Ok(ref_result(0))
            }
            "checkup_prepare" => Ok(ref_result(1)),
            "checkup_groups" => Ok(c
                .groups
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| ref_result(2))),
            "compare_item" => {
                if c.loaded.lock().unwrap().as_deref() != Some(sunder_code().as_str()) {
                    return Err(EngineError::Failed("compare on the wrong build".into()));
                }
                let raw = args["raw"].as_str().unwrap_or("");
                if raw.contains(c.unparsed_marker) {
                    return Ok(
                        json!({"parsed": false, "slots": [], "skipped": [], "unparsed_lines": []}),
                    );
                }
                let second = reference()["second"]["index"].as_i64();
                Ok(if raw.contains("Two Hand") {
                    ref_result(4)
                } else if raw == flask() {
                    ref_result(6)
                } else if raw == charm() {
                    ref_result(7)
                } else if raw == jewel() {
                    ref_result(8)
                } else if args["group"].as_i64().is_some() && args["group"].as_i64() == second {
                    ref_result(5)
                } else {
                    ref_result(3)
                })
            }
            _ => Err(EngineError::Failed(format!("unknown cmd {cmd}"))),
        }
    }

    fn shutdown(&mut self) {
        self.ctl.shutdowns.fetch_add(1, Ordering::SeqCst);
    }

    fn version(&self) -> Option<String> {
        reference()["ready"]["version"].as_str().map(str::to_string)
    }
}

// ---------------------------------------------------------------- apps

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

pub fn no_net() -> TransportFactory {
    Arc::new(|| Err("the compare tests make no request".into()))
}

/// The settings folder of `name`, made fresh (the app's English settings, a league).
pub fn fresh_settings(name: &str, lang: &str) -> PathBuf {
    let dir = tmp(&format!("{name}-settings"));
    let mut s = Settings {
        ui_language: lang.into(),
        ..Settings::default()
    };
    s.leagues.insert("intl".into(), L.into());
    settings::save(&dir, &s).unwrap();
    dir
}

/// An app on an existing settings folder (a restart keeps it), with an engine factory or none.
pub fn app_on(
    settings_dir: &Path,
    engine: Option<EngineFactory>,
    platform: FakePlatform,
) -> AppState {
    app_on_clock(settings_dir, engine, platform, Arc::new(SystemClock))
}

/// `app_on` with a clock (phase 3a: the idle stop under `FakeClock`).
pub fn app_on_clock(
    settings_dir: &Path,
    engine: Option<EngineFactory>,
    platform: FakePlatform,
    clock: Arc<dyn appraiser_net::Clock>,
) -> AppState {
    let cache = settings_dir.with_extension("cache");
    std::fs::create_dir_all(&cache).unwrap();
    AppState::new(
        AppConfig {
            settings_dir: settings_dir.to_path_buf(),
            cache_dir: Some(cache),
            data_dir: Some(data_dir()),
            transport: no_net(),
            clock,
            trade_base: None,
            ninja_base: None,
            release: Default::default(),
            engine,
        },
        Box::new(platform),
    )
}

pub fn app(name: &str, lang: &str, engine: Option<EngineFactory>) -> AppState {
    let dir = fresh_settings(name, lang);
    app_on(&dir, engine, FakePlatform::default())
}

/// Ticks until the view's compare section is not "calculating" (or 20 s).
pub fn wait_compare(a: &mut AppState) -> Value {
    let start = Instant::now();
    loop {
        a.tick();
        let v = bridge::get_view(a);
        let st = v["compare"]["state"].as_str().unwrap_or("").to_string();
        if (st != "calculating" && !st.is_empty()) || start.elapsed() > Duration::from_secs(20) {
            return v;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Ticks until the saved build is ready (or 20 s).
pub fn wait_build(a: &mut AppState) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        a.tick();
        if !matches!(
            a.build_state(),
            Some(appraiser_app::compare::BuildState::Loading)
        ) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// An app with the sunder build pasted through the fake (paste_parse waits for the load).
pub fn app_with_build(name: &str, lang: &str) -> (AppState, Arc<FakeCtl>) {
    let ctl = FakeCtl::new();
    let mut a = app(name, lang, Some(ctl.factory()));
    bridge::paste_parse(&mut a, sunder_code()).expect("the build is saved");
    (a, ctl)
}

// ---------------------------------------------------------------- views for ui-tests/compare.test.js

pub struct Shown {
    pub name: String,
    pub lang: String,
    pub view: Value,
}

/// Every compare state, in both languages: calculating, rows (ring, two-handed with its off-hand
/// note and skipped line), each failure line, the zh-TW item, an unreadable saved build, and a
/// slot error with a null multiple.
pub fn shown() -> Vec<Shown> {
    let mut out = Vec::new();
    for lang in ["en", "zh-TW"] {
        let mut push = |name: &str, view: Value| {
            assert!(
                view.get("compare").is_some(),
                "{name} {lang}: no compare section"
            );
            out.push(Shown {
                name: name.into(),
                lang: lang.into(),
                view,
            })
        };
        // calculating: the compare held in the fake
        let (mut a, ctl) = app_with_build(&format!("ui-calc-{lang}"), lang);
        ctl.hold(Some("compare_item"));
        bridge::paste_parse(&mut a, ring()).unwrap();
        ctl.wait_entered();
        a.tick();
        push("calculating", bridge::get_view(&a));
        ctl.hold(None);
        ctl.release();
        push("rows_ring", wait_compare(&mut a));
        bridge::paste_parse(&mut a, two_hand()).unwrap();
        push("rows_two_hand", wait_compare(&mut a));
        // an item PoB cannot read
        bridge::paste_parse(&mut a, unparsed_item()).unwrap();
        push("unparsed", wait_compare(&mut a));
        // engine failure
        ctl.fail_next(
            "compare_item",
            EngineError::Timeout {
                cmd: "compare_item".into(),
                after: Duration::from_secs(1),
            },
        );
        bridge::paste_parse(&mut a, ring()).unwrap();
        push("failed", wait_compare(&mut a));
        // a slot error and null multiples (edit 9)
        let mut r = ref_result(3);
        r["slots"][0]["error"] = json!("CalcSetup.lua:1229: attempt to index a nil value");
        r["slots"][1]["mult"] = Value::Null;
        r["slots"][1]["full_dps"]["ratio"] = json!(1.25);
        r["unparsed_lines"] = json!(["+3 to Something Unknown"]);
        r["skipped"] = json!([
            {"slot": "Weapon 2", "reason": "no valid slot with the current main hand"},
            {"slot": null, "reason": "no valid slot"},
            {"slot": "Mystery", "reason": "a reason PoB has not said before"}
        ]);
        a.set_compare_result_for_test(r);
        push("slot_error", bridge::get_view(&a));
        // a zh-TW item with a build saved
        if bridge::paste_parse(&mut a, zh_ring()).is_ok() {
            a.tick();
            push("zh", bridge::get_view(&a));
        }
        // no engine payload in this copy, with a saved build
        let dir = fresh_settings(&format!("ui-unavail-{lang}"), lang);
        std::fs::write(dir.join("build.txt"), sunder_code()).unwrap();
        let mut u = app_on(&dir, None, FakePlatform::default());
        bridge::paste_parse(&mut u, ring()).unwrap();
        push("unavailable", bridge::get_view(&u));
        // a saved build PoB cannot read
        let dir = fresh_settings(&format!("ui-unread-{lang}"), lang);
        std::fs::write(dir.join("build.txt"), bad_code()).unwrap();
        let ctl2 = FakeCtl::new();
        let mut b = app_on(&dir, Some(ctl2.factory()), FakePlatform::default());
        wait_build(&mut b);
        bridge::paste_parse(&mut b, ring()).unwrap();
        push("build_unreadable", bridge::get_view(&b));
    }
    out
}

pub fn export(dir: &Path) -> usize {
    let d = dir.join("cp");
    std::fs::create_dir_all(&d).unwrap();
    let all = shown();
    for (i, s) in all.iter().enumerate() {
        std::fs::write(
            d.join(format!("shown.{i:02}.{}.{}.json", s.lang, s.name)),
            json!({"name": s.name, "lang": s.lang, "view": s.view}).to_string(),
        )
        .unwrap();
    }
    // the settings view with a build (the app shows "Remove build"; the page never sees a code)
    for lang in ["en", "zh-TW"] {
        let (a, _) = app_with_build(&format!("ui-settings-{lang}"), lang);
        std::fs::write(
            d.join(format!("settings.{lang}.json")),
            json!({"lang": lang, "settings": bridge::get_settings(&a), "code_head": &sunder_code()[..40]}).to_string(),
        )
        .unwrap();
    }
    all.len() + 2 + export_3a(&d) + export_3b(&d)
}

/// Phase 3b's views for ui-tests/compare3b.test.js, in both languages: the flask (activate
/// header, no change), the For Utopia charm (equipped charms named), a charm at the build's limit
/// with an active same-named charm, the jewel in sunder's three tree sockets, item sockets with
/// the other weapon set's sockets skipped and an unknown socket, a jewel no allocated socket
/// takes, and five jewel rows (the 420 px layout fixture's).
pub fn export_3b(d: &Path) -> usize {
    let mut n = 0;
    for lang in ["en", "zh-TW"] {
        let (mut a, _ctl) = app_with_build(&format!("p3b-{lang}"), lang);
        let mut write = |name: &str, v: Value| {
            std::fs::write(
                d.join(format!("p3b.{lang}.{name}.json")),
                json!({"lang": lang, "name": name, "view": v}).to_string(),
            )
            .unwrap();
            n += 1;
        };
        for (name, raw) in [("flask", flask()), ("charm", charm()), ("jewel", jewel())] {
            bridge::paste_parse(&mut a, raw).unwrap();
            write(name, wait_compare(&mut a));
        }
        for (name, r) in views_3b() {
            a.set_compare_result_for_test(r);
            write(name, bridge::get_view(&a));
        }
    }
    n
}

/// Phase 3b: compare results built from the reference's for states sunder does not reach.
pub fn views_3b() -> Vec<(&'static str, Value)> {
    let mut full = ref_result(7);
    let row = &mut full["slots"][0];
    row["charms_empty"] = json!({"before": 0, "after": 0});
    row["equipped_items"][0]["active"] = json!(true);
    row["equipped_items"][1]["active"] = json!(true);
    row["already_active"] = json!("Charm 2");
    let mut items = ref_result(8);
    let tree = items["slots"][0].clone();
    let mut slots = Vec::new();
    for (i, socket) in [
        json!({"kind": "item", "parent": "Helmet", "index": 1}),
        json!({"kind": "item", "parent": "Helmet", "index": 2}),
        json!({"kind": "rune", "index": 9}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut x = tree.clone();
        x["slot"] = json!(format!("Helmet Jewel Socket {}", i + 1));
        x["equipped"] = Value::Null;
        x["socket"] = socket;
        slots.push(x);
    }
    items["slots"] = json!(slots);
    items["skipped"] = json!([
        {"slot": "Weapon 1 Swap Jewel Socket 1", "reason": "other weapon set"},
        {"slot": "Mystery Jewel Socket 1", "reason": "other weapon set"}
    ]);
    let mut none = ref_result(8);
    none["slots"] = json!([]);
    none["skipped"] = json!([{"slot": null, "reason": "no allocated socket"}]);
    let mut five = ref_result(8);
    let mut rows = five["slots"].as_array().cloned().unwrap();
    for i in 1..=2 {
        let mut x = rows[0].clone();
        x["slot"] = json!(format!("Body Armour Jewel Socket {i}"));
        x["equipped"] = json!("Grim Spark, Ruby");
        x["socket"] = json!({"kind": "item", "parent": "Body Armour", "index": i});
        rows.insert(i - 1, x);
    }
    five["slots"] = json!(rows);
    // code review item 1: a build with no charm slot (limit 0): PoB counts no charm
    let mut zero = ref_result(7);
    let row = &mut zero["slots"][0];
    row["charms_empty"] = json!({"before": 0, "after": 0});
    row["equipped_items"] = json!([]);
    // code review item 2: a jewel in a Weapon 1 item socket, the off-hand PoB drops for it
    let mut weapon = ref_result(8);
    let mut x = weapon["slots"][0].clone();
    x["slot"] = json!("Weapon 1 Jewel Socket 1");
    x["equipped"] = Value::Null;
    x["socket"] = json!({"kind": "item", "parent": "Weapon 1", "index": 1});
    x["offhand"] = json!({"slot": "Weapon 2", "name": "S, Splintered Tower Shield",
        "note": "not counted (PoB treats a jewel in this socket like a two-handed item)"});
    weapon["slots"] = json!([x]);
    vec![
        ("charm_zero", zero),
        ("weapon_socket", weapon),
        ("charm_full", full),
        ("item_sockets", items),
        ("no_socket", none),
        ("jewel_five", five),
    ]
}

/// Phase 3a's views for ui-tests/compare3a.test.js, in both languages: the main skill chosen and
/// automatic (panel, settings window, localhost page), a Set 2 group's header, "starting PoB…",
/// a newer build (saved and pasted), and a stale choice's note.
pub fn export_3a(d: &Path) -> usize {
    let mut n = 0;
    let mut write = |name: String, v: Value| {
        std::fs::write(d.join(format!("p3a.{name}.json")), v.to_string()).unwrap();
        n += 1;
    };
    let second = reference()["second"]["index"].as_i64().unwrap();
    let choose = |a: &mut AppState, g: i64| {
        bridge::menu_action(a, json!({"action": "set_main_group", "index": g})).unwrap();
    };
    for lang in ["en", "zh-TW"] {
        // automatic, then chosen
        let (mut a, _ctl) = app_with_build(&format!("p3a-auto-{lang}"), lang);
        bridge::paste_parse(&mut a, ring()).unwrap();
        let view = wait_compare(&mut a);
        a.tick();
        write(
            format!("{lang}.auto"),
            json!({"lang": lang, "view": view, "settings": bridge::get_settings(&a), "web": a.hub_view_for_test()}),
        );
        choose(&mut a, second);
        let view = wait_compare(&mut a);
        a.tick();
        write(
            format!("{lang}.chosen"),
            json!({"lang": lang, "view": view, "settings": bridge::get_settings(&a), "web": a.hub_view_for_test(), "code_head": &sunder_code()[..40]}),
        );
        // a Set 2 group chosen
        let ctl = FakeCtl::new();
        let set2 = &reference()["set2"];
        *ctl.groups.lock().unwrap() = Some(set2["calls"][2]["result"].clone());
        let mut b = app(&format!("p3a-set2-{lang}"), lang, Some(ctl.factory()));
        bridge::paste_parse(&mut b, sunder_code()).unwrap();
        choose(&mut b, set2["group"].as_i64().unwrap());
        bridge::paste_parse(&mut b, two_hand()).unwrap();
        write(
            format!("{lang}.set2"),
            json!({"lang": lang, "view": wait_compare(&mut b), "settings": bridge::get_settings(&b)}),
        );
        // "starting PoB…": the engine stopped for idleness, the next compare held in its load
        let clock = appraiser_net::FakeClock::new(1_000_000);
        let ctl = FakeCtl::new();
        let dir = fresh_settings(&format!("p3a-start-{lang}"), lang);
        let mut st: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("settings.json")).unwrap())
                .unwrap();
        st["engine_idle_minutes"] = json!(10);
        std::fs::write(dir.join("settings.json"), st.to_string()).unwrap();
        let mut c = app_on_clock(
            &dir,
            Some(ctl.factory()),
            FakePlatform::default(),
            Arc::new(clock.clone()),
        );
        bridge::paste_parse(&mut c, sunder_code()).unwrap();
        clock.advance(10 * 60_000);
        c.tick();
        ctl.hold(Some("load"));
        bridge::paste_parse(&mut c, ring()).unwrap();
        ctl.wait_entered();
        c.tick();
        write(
            format!("{lang}.starting"),
            json!({"lang": lang, "view": bridge::get_view(&c)}),
        );
        ctl.hold(None);
        ctl.release();
        wait_compare(&mut c);
        // a saved build made with a newer PoB, and the same code pasted
        let code = sunder_with("treeVersion=\"0_5\"", "treeVersion=\"9_9\"");
        let ctl = FakeCtl::new();
        ctl.refused
            .lock()
            .unwrap()
            .push((code.clone(), "build refused: tree_version".into()));
        let dir = fresh_settings(&format!("p3a-newer-{lang}"), lang);
        std::fs::write(dir.join("build.txt"), &code).unwrap();
        let mut e = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
        wait_build(&mut e);
        bridge::paste_parse(&mut e, ring()).unwrap();
        e.tick();
        let view = bridge::get_view(&e);
        let pasted = bridge::paste_parse(&mut e, code.clone()).unwrap_err();
        write(
            format!("{lang}.newer"),
            json!({"lang": lang, "view": view, "settings": bridge::get_settings(&e), "pasted": pasted}),
        );
        // a stale choice
        let dir = fresh_settings(&format!("p3a-stale-{lang}"), lang);
        std::fs::write(dir.join("build.txt"), sunder_code()).unwrap();
        std::fs::write(
            dir.join("build-main.txt"),
            json!({"index": second, "skill": "Spark", "weaponSet": "Both"}).to_string(),
        )
        .unwrap();
        let ctl = FakeCtl::new();
        let mut f = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
        wait_build(&mut f);
        write(
            format!("{lang}.stale"),
            json!({"lang": lang, "settings": bridge::get_settings(&f)}),
        );
    }
    n
}
