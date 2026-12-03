//! Item compare, phase 2 (docs/research/2026-12-03-appraiser-compare-ui.md): CP1, CP4–CP9 and
//! edits 1–10 with the channel-driven in-process fake engine of tests/cp (edit 12). CP2/CP3 with
//! the real engine are in tests/engine.rs (`en2_` prefix).

#[path = "cp/mod.rs"]
mod cp;

use appraiser_app::bridge;
use appraiser_app::compare::{BuildState, EngineHandle, Job};
use appraiser_engine::EngineError;
use appraiser_shell::fake::FakePlatform;
use cp::*;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn en(k: &str) -> String {
    appraiser_app::i18n::key("en", k)
}

fn crate_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(p: &std::path::Path) -> String {
    std::fs::read_to_string(p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        .replace("\r\n", "\n")
}

fn settle(a: &mut appraiser_app::AppState) {
    let start = Instant::now();
    loop {
        a.tick();
        if a.idle() || start.elapsed() > Duration::from_secs(10) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    a.tick();
}

/// The view without its compare section.
fn price_part(a: &appraiser_app::AppState) -> Value {
    let mut v = bridge::get_view(a);
    v.as_object_mut().unwrap().remove("compare");
    v
}

fn texts(v: &Value) -> String {
    v.to_string()
}

// ---------------------------------------------------------------- CP1

#[test]
fn cp1_a_pasted_code_is_stored_and_shows_the_build_line() {
    let ctl = FakeCtl::new();
    let dir = fresh_settings("cp1-store", "en");
    let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    let pasted = format!("  \n{}\n\n", sunder_code());
    let r = bridge::paste_parse(&mut a, pasted).expect("stored");
    // exact text, trimmed
    assert_eq!(
        std::fs::read_to_string(dir.join("build.txt")).unwrap(),
        sunder_code()
    );
    let facts = &r["build"]["facts"];
    assert_eq!(facts["class"], "Mercenary");
    assert_eq!(facts["ascendancy"], "Gemling Legionnaire");
    assert_eq!(facts["level"], 95);
    assert_eq!(facts["main_skill"], "Sunder");
    let line = r["build"]["line"].as_str().unwrap();
    for want in ["Mercenary", "Gemling Legionnaire", "95", "Sunder"] {
        assert!(line.contains(want), "{line}");
    }
    assert!(
        !r.to_string().contains(&sunder_code()[..40]),
        "no code in the answer"
    );
    // the settings window shows the same line
    assert_eq!(bridge::get_settings(&a)["build"]["line"], line);
    assert_eq!(
        ctl.calls(),
        ["load", "checkup_prepare", "checkup_groups"],
        "the harness's compare sequence"
    );
}

#[test]
fn cp1_non_codes_links_and_item_text_are_not_stored() {
    let ctl = FakeCtl::new();
    let dir = fresh_settings("cp1-refuse", "en");
    let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    let code = sunder_code();
    let poe1 = {
        let z = appraiser_engine::zlib::deflate(
            b"<?xml version=\"1.0\"?><PathOfBuilding><Build/></PathOfBuilding>",
            false,
        )
        .unwrap();
        String::from_utf8(appraiser_engine::base64::encode(&z)).unwrap()
    };
    let cases: [(String, String); 5] = [
        ("https://pobb.in/cbIdNpC1nKDX".into(), en("build.url")),
        (code[..code.len() / 2].to_string(), en("build.not_read")),
        (poe1, en("build.poe1")),
        // a code PoB itself cannot load (the fake's `load` answers ok:false)
        (bad_code(), en("build.not_read")),
        (
            format!("{code}{}", "A".repeat(bridge::MAX_PASTE)),
            appraiser_app::i18n::text(
                "en",
                &appraiser_core::msg::Msg::new("build.too_large").p("kb", 64),
            )
            .0,
        ),
    ];
    for (text, msg) in cases {
        let r = bridge::paste_parse(&mut a, text.clone());
        assert_eq!(r, Err(msg), "{}", &text[..text.len().min(30)]);
        assert!(!dir.join("build.txt").exists());
        assert_eq!(a.build_state(), None);
    }
    // a word: the item parser's own message, as before
    assert!(bridge::paste_parse(&mut a, "hello".into()).is_err());
    // item text still opens the price panel
    let v = bridge::paste_parse(&mut a, ring()).unwrap();
    assert_eq!(v["open"], true);
    assert!(v.get("compare").is_none());
    assert!(!dir.join("build.txt").exists());
    assert_eq!(
        ctl.calls(),
        ["load"],
        "only the code PoB refused reached it"
    );
}

#[test]
fn cp1_the_build_survives_a_restart_and_loads_at_launch() {
    let ctl = FakeCtl::new();
    let dir = fresh_settings("cp1-restart", "en");
    {
        let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
        bridge::paste_parse(&mut a, sunder_code()).unwrap();
    }
    let ctl2 = FakeCtl::new();
    let mut b = app_on(&dir, Some(ctl2.factory()), FakePlatform::default());
    // started at launch, before any capture
    assert!(b.engine_started());
    assert_eq!(b.build_state(), Some(BuildState::Loading));
    let line = bridge::get_settings(&b)["build"]["line"].clone();
    assert_eq!(line, en("build.loading"));
    wait_build(&mut b);
    assert_eq!(ctl2.spawns(), 1);
    assert_eq!(ctl2.calls(), ["load", "checkup_prepare", "checkup_groups"]);
    assert!(bridge::get_settings(&b)["build"]["line"]
        .as_str()
        .unwrap()
        .contains("Sunder"));
    bridge::paste_parse(&mut b, ring()).unwrap();
    let v = wait_compare(&mut b);
    assert_eq!(v["compare"]["state"], "rows");
}

#[test]
fn edit2_a_build_file_over_the_limit_is_not_loaded_and_is_reported() {
    let ctl = FakeCtl::new();
    let dir = fresh_settings("cp1-large", "en");
    std::fs::write(dir.join("build.txt"), "A".repeat(bridge::MAX_PASTE + 1)).unwrap();
    let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    assert_eq!(a.build_state(), Some(BuildState::TooLarge));
    bridge::paste_parse(&mut a, ring()).unwrap();
    a.tick();
    let v = bridge::get_view(&a);
    assert_eq!(v["compare"]["state"], "build");
    assert!(v["compare"]["line"].as_str().unwrap().contains("64 KB"));
    assert_eq!(ctl.spawns(), 0);
    let log = read(&dir.join("tray.log"));
    assert!(log.contains("larger than the paste limit"), "{log}");
}

#[test]
fn edit3_no_group_with_a_value_and_no_payload() {
    // no group with value > 0: compare_item without a group, headline n/a, "no main skill found"
    let ctl = FakeCtl::new();
    *ctl.groups.lock().unwrap() = Some(json!({"groups": []}));
    let mut a = app("edit3-nomain", "en", Some(ctl.factory()));
    let r = bridge::paste_parse(&mut a, sunder_code()).unwrap();
    assert!(r["build"]["line"]
        .as_str()
        .unwrap()
        .contains(&en("build.no_main_skill")));
    bridge::paste_parse(&mut a, ring()).unwrap();
    let v = wait_compare(&mut a);
    assert!(
        ctl.calls().iter().any(|c| c.ends_with(" null")),
        "{:?}",
        ctl.calls()
    );
    let first = &v["compare"]["rows"][0]["lines"][0];
    assert_eq!(
        first.as_str().unwrap(),
        format!("Main skill {}", en("cmp.na"))
    );
    // no engine payload: a pasted code is not stored, the message says compare is unavailable
    let dir = fresh_settings("edit3-nopayload", "en");
    let mut b = app_on(&dir, None, FakePlatform::default());
    assert_eq!(
        bridge::paste_parse(&mut b, sunder_code()),
        Err(en("build.unavailable_paste"))
    );
    assert!(!dir.join("build.txt").exists());
    assert!(!b.engine_started());
}

// ---------------------------------------------------------------- CP4 and edits 1, 5

#[test]
fn edit1_paste_parse_waits_for_the_load_without_the_state_lock() {
    let ctl = FakeCtl::new();
    let state = Arc::new(Mutex::new(app("edit1-async", "en", Some(ctl.factory()))));
    bridge::paste_parse(&mut state.lock().unwrap(), ring()).unwrap();
    ctl.hold(Some("load"));
    let s2 = state.clone();
    let paste = std::thread::spawn(move || bridge::paste_parse_shared(&s2, sunder_code()));
    assert_eq!(ctl.wait_entered(), "load");
    // the load is held: get_view and act answer meanwhile
    let t = Instant::now();
    let v = bridge::get_view(&state.lock().unwrap());
    assert_eq!(v["open"], true);
    let acted = bridge::act(&mut state.lock().unwrap(), json!({"action": "select_all"}));
    assert!(acted.is_ok(), "{acted:?}");
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    assert!(!paste.is_finished(), "paste_parse is still pending");
    ctl.hold(None);
    ctl.release();
    let r = paste.join().unwrap().expect("stored");
    assert_eq!(r["build"]["facts"]["main_skill"], "Sunder");
    // edit 5: the build changed, so the open item is compared with it
    let v = wait_compare(&mut state.lock().unwrap());
    assert_eq!(v["compare"]["state"], "rows");
}

#[test]
fn cp4_the_panel_answers_while_the_engine_calculates() {
    let (mut a, ctl) = app_with_build("cp4-calc", "en");
    ctl.hold(Some("compare_item"));
    bridge::paste_parse(&mut a, ring()).unwrap();
    ctl.wait_entered();
    let t = Instant::now();
    for _ in 0..20 {
        a.tick();
        let v = bridge::get_view(&a);
        assert_eq!(v["compare"]["state"], "calculating");
        assert_eq!(v["compare"]["line"], en("cmp.calculating"));
        assert_eq!(v["open"], true);
        assert!(
            !v["rows"].as_array().unwrap().is_empty(),
            "the price part is there"
        );
    }
    assert!(t.elapsed() < Duration::from_secs(2));
    ctl.release();
    let v = wait_compare(&mut a);
    assert_eq!(v["compare"]["state"], "rows");
}

#[test]
fn edit5_an_answer_for_an_older_item_is_dropped() {
    let (mut a, ctl) = app_with_build("edit5-stale", "en");
    ctl.hold(Some("compare_item"));
    bridge::paste_parse(&mut a, ring()).unwrap();
    ctl.wait_entered();
    ctl.hold(None);
    // a second item while the first is calculated
    bridge::paste_parse(&mut a, two_hand()).unwrap();
    ctl.release();
    let v = wait_compare(&mut a);
    let rows = v["compare"]["rows"].as_array().unwrap();
    assert_eq!(
        rows.len(),
        1,
        "the two-handed weapon's one row, not the ring's two"
    );
    assert!(rows[0]["slot"].as_str().unwrap().starts_with("Weapon 1"));
    // later ticks never bring the ring's rows back
    for _ in 0..20 {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        bridge::get_view(&a)["compare"]["rows"],
        v["compare"]["rows"]
    );
}

#[test]
fn edit5_a_panel_change_during_a_compare_still_fills_the_section() {
    let (mut a, ctl) = app_with_build("edit5-session", "en");
    ctl.hold(Some("compare_item"));
    bridge::paste_parse(&mut a, ring()).unwrap();
    ctl.wait_entered();
    // the same item parsed again (Reload data): a new panel session, the same compare
    a.reload_data();
    bridge::act(&mut a, json!({"action": "select_all"})).unwrap();
    ctl.release();
    let v = wait_compare(&mut a);
    assert_eq!(v["compare"]["state"], "rows");
    assert_eq!(v["compare"]["rows"].as_array().unwrap().len(), 2);
}

#[test]
fn edit5_two_quick_items_run_only_the_second_compare() {
    let ctl = FakeCtl::new();
    let dir = fresh_settings("edit5-quick", "en");
    std::fs::write(dir.join("build.txt"), sunder_code()).unwrap();
    ctl.hold(Some("load"));
    let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    ctl.wait_entered();
    // the worker is busy loading the build: two items open meanwhile
    bridge::paste_parse(&mut a, ring()).unwrap();
    bridge::paste_parse(&mut a, two_hand()).unwrap();
    ctl.hold(None);
    ctl.release();
    let v = wait_compare(&mut a);
    assert_eq!(v["compare"]["state"], "rows");
    let compares: Vec<String> = ctl
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("compare_item"))
        .collect();
    assert_eq!(compares, ["compare_item Doom Crusher 6"]);
}

// ---------------------------------------------------------------- CP5

#[test]
fn cp5_failure_states_each_give_one_line_and_leave_prices_alone() {
    let (mut a, ctl) = app_with_build("cp5", "en");
    let mut plain = app("cp5-plain", "en", None);
    let failures = [
        EngineError::Exited("while waiting for compare_item".into()),
        EngineError::Timeout {
            cmd: "compare_item".into(),
            after: Duration::from_secs(20),
        },
        EngineError::Failed("SECRET-LUA-MESSAGE attempt to call a nil value".into()),
        EngineError::Start("no ready line".into()),
    ];
    for e in failures {
        ctl.fail_next("compare_item", e.clone());
        bridge::paste_parse(&mut a, ring()).unwrap();
        let v = wait_compare(&mut a);
        assert_eq!(v["compare"]["state"], "failed", "{e:?}");
        assert_eq!(v["compare"]["line"], en("cmp.failed"));
        assert!(v["compare"]["rows"].as_array().unwrap().is_empty());
        // prices unaffected: the view without the section equals a build-less app's
        bridge::paste_parse(&mut plain, ring()).unwrap();
        settle(&mut a);
        settle(&mut plain);
        assert_eq!(price_part(&a), bridge::get_view(&plain), "{e:?}");
        // the next item works
        bridge::paste_parse(&mut a, ring()).unwrap();
        assert_eq!(wait_compare(&mut a)["compare"]["state"], "rows", "{e:?}");
    }
    // parsed:false: PoB could not read the item
    bridge::paste_parse(&mut a, unparsed_item()).unwrap();
    let v = wait_compare(&mut a);
    assert_eq!(v["compare"]["state"], "unparsed");
    assert_eq!(v["compare"]["line"], en("cmp.unparsed"));
    // a zh-TW item: its line, and no engine call
    let before = ctl.calls().len();
    bridge::paste_parse(&mut a, zh_ring()).unwrap();
    a.tick();
    let v = bridge::get_view(&a);
    assert_eq!(v["compare"]["state"], "zh");
    assert_eq!(v["compare"]["line"], en("cmp.zh"));
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(ctl.calls().len(), before);
    // no payload: one line, prices as without a build
    let dir = fresh_settings("cp5-nopayload", "en");
    std::fs::write(dir.join("build.txt"), sunder_code()).unwrap();
    let mut u = app_on(&dir, None, FakePlatform::default());
    bridge::paste_parse(&mut u, ring()).unwrap();
    let v = bridge::get_view(&u);
    assert_eq!(v["compare"]["line"], en("build.unavailable"));
    assert!(!u.engine_started());
}

#[test]
fn edit3_a_saved_build_pob_cannot_read_is_kept_and_said() {
    let ctl = FakeCtl::new();
    let dir = fresh_settings("edit3-unread", "en");
    std::fs::write(dir.join("build.txt"), bad_code()).unwrap();
    let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    wait_build(&mut a);
    assert_eq!(a.build_state(), Some(BuildState::Unreadable));
    assert!(dir.join("build.txt").exists(), "the file is kept");
    assert_eq!(
        bridge::get_settings(&a)["build"]["line"],
        en("build.unreadable_saved")
    );
    bridge::paste_parse(&mut a, ring()).unwrap();
    let v = bridge::get_view(&a);
    assert_eq!(v["compare"]["line"], en("build.unreadable_saved"));
    // review item 8: the line once, not also as the build line
    assert_eq!(v["compare"]["build"], Value::Null);
}

#[test]
fn cp5_a_failed_load_at_launch_is_tried_again_by_the_next_item() {
    let ctl = FakeCtl::new();
    let dir = fresh_settings("cp5-relaunch", "en");
    std::fs::write(dir.join("build.txt"), sunder_code()).unwrap();
    ctl.fail_next("load", EngineError::Exited("while waiting for load".into()));
    let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    wait_build(&mut a);
    assert_eq!(a.build_state(), Some(BuildState::Failed));
    bridge::paste_parse(&mut a, ring()).unwrap();
    let v = wait_compare(&mut a);
    assert_eq!(v["compare"]["state"], "rows");
}

// ---------------------------------------------------------------- CP6, edits 6 and 7

#[test]
fn cp6_no_build_means_no_engine_ever() {
    let ctl = FakeCtl::new();
    let mut a = app("cp6-none", "en", Some(ctl.factory()));
    for item in [ring(), two_hand(), zh_ring()] {
        bridge::paste_parse(&mut a, item).unwrap();
        settle(&mut a);
        assert!(bridge::get_view(&a).get("compare").is_none());
    }
    assert_eq!(ctl.spawns(), 0);
    assert!(!a.engine_started());
    assert_eq!(bridge::get_settings(&a)["build"], Value::Null);
}

#[test]
fn cp6_remove_build_deletes_the_file_and_stops_the_engine() {
    let (mut a, ctl) = app_with_build("cp6-remove", "en");
    let dir = a.settings_dir().to_path_buf();
    assert_eq!(ctl.spawns(), 1);
    assert!(dir.join("build.txt").exists());
    bridge::menu_action(&mut a, json!({"action": "remove_build"})).unwrap();
    assert!(!dir.join("build.txt").exists());
    let t = Instant::now();
    while ctl.shutdowns.load(std::sync::atomic::Ordering::SeqCst) == 0
        && t.elapsed() < Duration::from_secs(5)
    {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(ctl.shutdowns.load(std::sync::atomic::Ordering::SeqCst), 1);
    bridge::paste_parse(&mut a, ring()).unwrap();
    settle(&mut a);
    assert!(bridge::get_view(&a).get("compare").is_none());
    assert_eq!(bridge::get_settings(&a)["build"], Value::Null);
}

#[test]
fn edit6_remove_during_a_compare_returns_at_once_and_no_old_row_appears() {
    let (mut a, ctl) = app_with_build("edit6-remove", "en");
    ctl.hold(Some("compare_item"));
    bridge::paste_parse(&mut a, ring()).unwrap();
    ctl.wait_entered();
    let t = Instant::now();
    bridge::menu_action(&mut a, json!({"action": "remove_build"})).unwrap();
    assert!(
        t.elapsed() < Duration::from_millis(500),
        "{:?}",
        t.elapsed()
    );
    ctl.release();
    let t = Instant::now();
    while ctl.shutdowns.load(std::sync::atomic::Ordering::SeqCst) == 0
        && t.elapsed() < Duration::from_secs(5)
    {
        a.tick();
        assert!(bridge::get_view(&a).get("compare").is_none());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(ctl.shutdowns.load(std::sync::atomic::Ordering::SeqCst), 1);
    for _ in 0..20 {
        a.tick();
        assert!(bridge::get_view(&a).get("compare").is_none());
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn edit6_a_failed_paste_keeps_the_stored_build() {
    let (mut a, ctl) = app_with_build("edit6-keep", "en");
    let dir = a.settings_dir().to_path_buf();
    assert_eq!(
        bridge::paste_parse(&mut a, bad_code()),
        Err(en("build.not_read"))
    );
    assert_eq!(
        read(&dir.join("build.txt")),
        sunder_code(),
        "build.txt is still A"
    );
    bridge::paste_parse(&mut a, ring()).unwrap();
    let v = wait_compare(&mut a);
    assert_eq!(v["compare"]["state"], "rows");
    // A was loaded and prepared again before the compare (the fake refuses a compare otherwise)
    let calls = ctl.calls();
    let n = calls.len();
    assert_eq!(
        calls[n - 4..],
        [
            "load",
            "checkup_prepare",
            "checkup_groups",
            "compare_item Storm Coil 6"
        ]
    );
    let reference = ref_result(3);
    for (row, want) in v["compare"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .zip(reference["slots"].as_array().unwrap())
    {
        assert_eq!(row["values"]["mult"], want["mult"]);
        assert_eq!(row["values"]["ehp_after"], want["ehp"]["after"]);
    }
}

#[test]
fn edit7_quit_stops_the_worker_and_waits_at_most_two_seconds() {
    // busy in a held call: quit gives up after two seconds
    let (mut a, ctl) = app_with_build("edit7-quit-busy", "en");
    ctl.hold(Some("compare_item"));
    bridge::paste_parse(&mut a, ring()).unwrap();
    ctl.wait_entered();
    let h = a.take_engine().expect("a worker");
    let t = Instant::now();
    let finished = h.quit(appraiser_app::compare::QUIT_WAIT);
    let took = t.elapsed();
    assert!(!finished);
    assert!(
        took >= Duration::from_secs(2) && took < Duration::from_millis(2600),
        "{took:?}"
    );
    ctl.release();
    let t = Instant::now();
    while ctl.shutdowns.load(std::sync::atomic::Ordering::SeqCst) == 0
        && t.elapsed() < Duration::from_secs(5)
    {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(ctl.shutdowns.load(std::sync::atomic::Ordering::SeqCst), 1);
    // idle: quit returns as soon as the engine is stopped
    let (mut b, ctl) = app_with_build("edit7-quit-idle", "en");
    let t = Instant::now();
    assert!(b
        .take_engine()
        .unwrap()
        .quit(appraiser_app::compare::QUIT_WAIT));
    assert!(t.elapsed() < Duration::from_secs(1));
    assert_eq!(ctl.shutdowns.load(std::sync::atomic::Ordering::SeqCst), 1);
    // a worker without a job still answers Stop
    let ctl = FakeCtl::new();
    let h = EngineHandle::spawn(ctl.factory());
    h.submit(Job::Stop);
    assert!(h.quit(Duration::from_secs(2)));
    assert_eq!(ctl.spawns(), 0, "stopping never starts an engine");
}

#[test]
fn edit7_quit_handler_and_payload_source() {
    let main = read(&crate_dir().join("src/main.rs"));
    let quit = &main[main.find("\"quit\" => {").unwrap()..];
    let quit = &quit[..quit.find("app.exit(0)").unwrap()];
    assert!(quit.contains("take_engine()"), "{quit}");
    assert!(quit.contains("h.quit(appraiser_app::compare::QUIT_WAIT)"));
    // the lock is released before the wait
    assert!(quit.find("};").unwrap() < quit.find("h.quit(").unwrap());
    // APPRAISER_ENGINE_PAYLOAD only in a non-release build
    assert!(main.contains("!cfg!(debug_assertions)"));
}

// ---------------------------------------------------------------- CP7, edit 10

#[test]
fn cp7_edit10_the_log_holds_no_code_no_item_line_and_no_lua_message() {
    let ctl = FakeCtl::new();
    let dir = fresh_settings("cp7-log", "en");
    {
        let mut s: Value = serde_json::from_str(&read(&dir.join("settings.json"))).unwrap();
        s["log_level"] = json!("verbose");
        std::fs::write(dir.join("settings.json"), s.to_string()).unwrap();
    }
    let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::with_game(&ring()));
    bridge::paste_parse(&mut a, sunder_code()).unwrap();
    // the locked hotkey: a locked panel stays open while the test ticks (LK1)
    let out = a.hotkey_slot_pressed(appraiser_shell::hotkeys::HotkeySlot::Locked);
    assert!(
        matches!(out, appraiser_shell::capture::CaptureOutcome::Item(_)),
        "{out:?}"
    );
    let v = wait_compare(&mut a);
    assert_eq!(
        v["compare"]["state"], "rows",
        "the captured ring is compared"
    );
    ctl.fail_next(
        "compare_item",
        EngineError::Failed("SECRET-LUA-MESSAGE in compare_item".into()),
    );
    bridge::paste_parse(&mut a, ring()).unwrap();
    assert_eq!(wait_compare(&mut a)["compare"]["state"], "failed");
    let _ = bridge::paste_parse(&mut a, bad_code());
    settle(&mut a);
    let log = read(&dir.join("tray.log"));
    assert!(log.contains("engine error: failed (compare_item)"), "{log}");
    assert!(
        !log.contains(&sunder_code()[..40]),
        "the build code is logged"
    );
    assert!(!log.contains(&bad_code()[..20]), "a pasted code is logged");
    assert!(!log.contains("SECRET-LUA"), "a Lua message is logged");
    for line in ring()
        .lines()
        .filter(|l| l.trim().len() > 3 && !l.starts_with("---"))
    {
        assert!(!log.contains(line), "item line {line:?} in the log");
    }
}

#[test]
fn cp7_build_txt_lives_in_the_settings_folder_only() {
    let (a, _ctl) = app_with_build("cp7-file", "en");
    let dir = a.settings_dir().to_path_buf();
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert!(names.contains(&"build.txt".to_string()), "{names:?}");
    assert!(!names.iter().any(|n| n.ends_with(".tmp")), "{names:?}");
    let cache = dir.with_extension("cache");
    assert!(!walk(&cache).iter().any(|p| p.ends_with("build.txt")));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.join("build.txt"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    // the code only in that file: never in the settings view nor in settings.json
    let code = sunder_code();
    assert!(!bridge::get_settings(&a).to_string().contains(&code[..40]));
    assert!(!read(&dir.join("settings.json")).contains(&code[..40]));
    // build is not a settings field and cannot be patched
    let mut a = a;
    assert!(a.set_settings(&json!({"build": "x"})).is_err());
    assert!(bridge::get_settings(&a)["values"].get("build").is_none());
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd {
            let p = e.unwrap().path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

#[test]
fn cp7_privacy_lists_build_txt_in_both_languages() {
    let p = read(&crate_dir().join("../../PRIVACY.md"));
    assert!(
        p.matches("build.txt").count() >= 2,
        "both languages name build.txt"
    );
    assert!(p.contains("appraiser-tray --engine") || p.contains("second `appraiser-tray`"));
    assert!(p.contains("組建"), "the Chinese part says it too");
}

// ---------------------------------------------------------------- CP8, CP9

#[test]
fn cp8_remove_build_is_one_closed_menu_action_and_build_code_is_a_tray_entry() {
    let (mut a, _ctl) = app_with_build("cp8", "en");
    assert!(bridge::menu_action(&mut a, json!({"action": "remove_build", "path": "x"})).is_err());
    assert!(
        a.build_state().is_some(),
        "a refused action removes nothing"
    );
    for lang in ["en", "zh-TW"] {
        let (b, _) = app_with_build(&format!("cp8-labels-{lang}"), lang);
        let labels = b.tray_labels();
        let want = appraiser_app::i18n::key(lang, "tray.build");
        assert!(
            labels.iter().any(|(id, l)| id == "build" && *l == want),
            "{lang}: {labels:?}"
        );
    }
    assert_eq!(bridge::COMMANDS.len(), 11, "no new command");
    // the localhost page keeps menuAction unavailable and hides "Remove build"
    let web = read(&crate_dir().join("web/web-bridge.js"));
    assert!(web.contains("export const menuAction = unavailable;"));
    let render = read(&crate_dir().join("ui/render.js"));
    assert!(render.contains("if (!opts.web && s && s.build) buildRow.push(button(\"btn.remove_build\", \"remove_build\"));"));
    // the paste window keeps its one command
    let caps = read(&crate_dir().join("capabilities/paste.json"));
    let cap: Value = serde_json::from_str(&caps).unwrap();
    assert_eq!(
        cap["permissions"],
        json!(["allow-paste-parse", "allow-get-strings"])
    );
}

#[test]
fn cp9_without_a_build_the_view_has_no_compare_key() {
    let mut a = app("cp9", "en", None);
    bridge::paste_parse(&mut a, ring()).unwrap();
    settle(&mut a);
    let v = bridge::get_view(&a);
    assert_eq!(v["open"], true);
    assert!(v.get("compare").is_none());
    assert!(!texts(&v).contains(&en("cmp.title")));
}

// ---------------------------------------------------------------- CP4 (source)

#[test]
fn cp4_engine_calls_only_in_the_engine_worker() {
    for f in ["src/lib.rs", "src/bridge.rs", "src/main.rs"] {
        let s = read(&crate_dir().join(f));
        assert!(!s.contains(".call("), "{f} calls something with .call(");
        assert!(!s.contains("EngineClient"), "{f} names EngineClient");
    }
    let c = read(&crate_dir().join("src/compare.rs"));
    let begin = c.find("// ENGINE CALLS BEGIN").unwrap();
    let end = c.find("// ENGINE CALLS END").unwrap();
    for (i, _) in c.match_indices(".call(") {
        assert!(
            begin < i && i < end,
            "an engine call outside the worker at byte {i}"
        );
    }
    // the worker is its own thread; the state only submits and polls
    assert!(c[begin..end].contains("fn run(factory: EngineFactory"));
    assert!(c.contains(".spawn(move || run(factory, jobs, events))"));
}

// ---------------------------------------------------------------- code review fixes

/// Review item 1: a load answered after the paste window gave up is not saved or adopted, and
/// the stored build stays in force for compares.
#[test]
fn review1_a_load_answered_after_the_paste_wait_is_not_saved() {
    let (mut a, ctl) = app_with_build("review1", "en");
    let dir = a.settings_dir().to_path_buf();
    let line = bridge::get_settings(&a)["build"]["line"].clone();
    ctl.hold(Some("load"));
    let bridge::PasteStep::Wait(gen, _rx) = bridge::paste_begin(&mut a, other_code()) else {
        panic!("a build code waits for the engine");
    };
    ctl.wait_entered();
    // PASTE_WAIT ran out
    assert_eq!(
        bridge::paste_finish(&mut a, gen, None),
        Err(en("build.load_failed"))
    );
    ctl.hold(None);
    ctl.release();
    let t = Instant::now();
    while ctl.calls().iter().filter(|c| *c == "load").count() < 3
        && t.elapsed() < Duration::from_secs(10)
    {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    for _ in 0..20 {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        read(&dir.join("build.txt")),
        sunder_code(),
        "build.txt unchanged"
    );
    assert_eq!(
        bridge::get_settings(&a)["build"]["line"],
        line,
        "build line unchanged"
    );
    bridge::paste_parse(&mut a, ring()).unwrap();
    let v = wait_compare(&mut a);
    // the fake answers compare_item only on the sunder build
    assert_eq!(v["compare"]["state"], "rows", "{}", v["compare"]);
}

/// Review item 2: an item captured while an unreadable saved build loads keeps the saved-build
/// line; the worker's no-build answer does not replace it.
#[test]
fn review2_an_unreadable_saved_build_keeps_its_line_through_a_capture() {
    let ctl = FakeCtl::new();
    let dir = fresh_settings("review2", "en");
    std::fs::write(dir.join("build.txt"), bad_code()).unwrap();
    ctl.hold(Some("load"));
    let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    ctl.wait_entered();
    bridge::paste_parse(&mut a, ring()).unwrap();
    assert_eq!(bridge::get_view(&a)["compare"]["state"], "calculating");
    ctl.hold(None);
    ctl.release();
    wait_build(&mut a);
    for _ in 0..40 {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    let v = bridge::get_view(&a);
    assert_eq!(v["compare"]["state"], "build");
    assert_eq!(v["compare"]["line"], en("build.unreadable_saved"));
}

/// Review item 3: a temporary file left behind with a wider mode does not give build.txt that
/// mode.
#[cfg(unix)]
#[test]
fn review3_a_leftover_temporary_file_does_not_keep_its_mode() {
    use std::os::unix::fs::PermissionsExt;
    let ctl = FakeCtl::new();
    let dir = fresh_settings("review3", "en");
    let tmp = dir.join(".build.txt.tmp");
    std::fs::write(&tmp, "old").unwrap();
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)).unwrap();
    let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    bridge::paste_parse(&mut a, sunder_code()).unwrap();
    let mode = std::fs::metadata(dir.join("build.txt"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(!tmp.exists());
}

/// Review item 4: build.txt that cannot be written: the window says not saved and the build is
/// not adopted.
#[cfg(unix)]
#[test]
fn review4_an_unwritable_settings_folder_means_not_saved() {
    use std::os::unix::fs::PermissionsExt;
    let ctl = FakeCtl::new();
    let dir = fresh_settings("review4", "en");
    let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    let r = bridge::paste_parse(&mut a, sunder_code());
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(r, Err(en("build.not_saved")));
    assert_eq!(a.build_state(), None);
    assert!(!dir.join("build.txt").exists());
    assert_eq!(bridge::get_settings(&a)["build"], Value::Null);
}

/// Review item 5: a build.txt that is not text is an unreadable saved build, not a large one.
#[test]
fn review5_a_build_file_that_is_not_text_is_unreadable() {
    let ctl = FakeCtl::new();
    let dir = fresh_settings("review5", "en");
    std::fs::write(dir.join("build.txt"), [0xff, 0xfe, 0x00, 0x80]).unwrap();
    let a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    assert_eq!(a.build_state(), Some(BuildState::Unreadable));
    assert_eq!(
        bridge::get_settings(&a)["build"]["line"],
        en("build.unreadable_saved")
    );
    assert_eq!(ctl.spawns(), 0);
}
