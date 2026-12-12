//! Item compare, phase 3a (docs/research/2026-12-04-appraiser-compare-phase3a.md) with the
//! channel-driven in-process fake engine of tests/cp: the main-skill choice (P1, P2, edits 4-6,
//! 11), the weapon set header (P3), the idle stop (P5, edits 7-8), refused builds (P6, edit 1),
//! UI rules (P7, edit 10), privacy (P8) and docs (P11). The real-engine P1/P3/P6 tests are in
//! tests/engine.rs (`en2_` prefix).

#[path = "cp/mod.rs"]
mod cp;

use appraiser_app::bridge;
use appraiser_app::compare::{self, BuildState};
use appraiser_engine::EngineError;
use appraiser_net::FakeClock;
use appraiser_shell::fake::FakePlatform;
use cp::*;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;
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

fn second() -> (i64, String) {
    let s = &reference()["second"];
    (
        s["index"].as_i64().unwrap(),
        s["skill"].as_str().unwrap().to_string(),
    )
}

fn choose(a: &mut appraiser_app::AppState, index: Value) -> Result<Value, String> {
    bridge::menu_action(a, json!({"action": "set_main_group", "index": index}))
}

fn compares(ctl: &FakeCtl) -> Vec<String> {
    ctl.calls()
        .into_iter()
        .filter(|c| c.starts_with("compare_item"))
        .collect()
}

fn line(a: &appraiser_app::AppState) -> String {
    bridge::get_settings(a)["build"]["line"]
        .as_str()
        .unwrap_or("")
        .to_string()
}

fn shutdowns(ctl: &FakeCtl) -> usize {
    ctl.shutdowns.load(Ordering::SeqCst)
}

fn wait_shutdowns(ctl: &FakeCtl, n: usize) {
    let t = Instant::now();
    while shutdowns(ctl) < n && t.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(shutdowns(ctl), n);
}

// ---------------------------------------------------------------- P1, edits 5, 6, 11

#[test]
fn p1_choosing_a_group_sends_it_stores_it_and_survives_a_restart() {
    let (mut a, ctl) = app_with_build("p1-choose", "en");
    let dir = a.settings_dir().to_path_buf();
    let (g, skill) = second();
    // automatic: the build line and the section say so
    assert!(line(&a).contains("Sunder (automatic)"), "{}", line(&a));
    bridge::paste_parse(&mut a, ring()).unwrap();
    let v = wait_compare(&mut a);
    assert_eq!(
        v["compare"]["header"],
        "Measured with Sunder (automatic), weapon set 1"
    );
    assert_eq!(compares(&ctl), ["compare_item Storm Coil 6"]);
    // choose the second group: compare_id bumps and the open item is compared again with it
    let before = a.compare_id();
    choose(&mut a, json!(g)).unwrap();
    assert!(
        a.compare_id() > before,
        "edit 11: a choice bumps compare_id"
    );
    let v = wait_compare(&mut a);
    assert_eq!(
        compares(&ctl).last().unwrap(),
        &format!("compare_item Storm Coil {g}"),
        "sent args {{raw, group: G}}"
    );
    let want = ref_result(5);
    let rows = v["compare"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), want["slots"].as_array().unwrap().len());
    for (row, x) in rows.iter().zip(want["slots"].as_array().unwrap()) {
        assert_eq!(row["values"]["mult"], x["mult"]);
        assert_eq!(row["values"]["ehp_after"], x["ehp"]["after"]);
        assert!(row["lines"][0].as_str().unwrap().starts_with(&skill));
    }
    assert_eq!(
        v["compare"]["header"],
        format!("Measured with {skill} (chosen), weapon set 1")
    );
    assert!(
        line(&a).contains(&format!("{skill} (chosen)")),
        "{}",
        line(&a)
    );
    // build-main.txt: the index, the skill name and the weapon-set label only (P8)
    let stored: Value = serde_json::from_str(&read(&dir.join("build-main.txt"))).unwrap();
    assert_eq!(
        stored,
        json!({"index": g, "skill": skill, "weaponSet": "Both"})
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.join("build-main.txt"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    // choosing again bumps compare_id again
    let before = a.compare_id();
    choose(&mut a, json!(g)).unwrap();
    assert!(a.compare_id() > before);
    wait_compare(&mut a);
    drop(a);
    // a restart keeps it: the first compare after launch carries it
    let ctl2 = FakeCtl::new();
    let mut b = app_on(&dir, Some(ctl2.factory()), FakePlatform::default());
    wait_build(&mut b);
    assert_eq!(b.main_choice().map(|c| c.index), Some(g));
    assert!(line(&b).contains(&format!("{skill} (chosen)")));
    bridge::paste_parse(&mut b, ring()).unwrap();
    wait_compare(&mut b);
    assert_eq!(compares(&ctl2), [format!("compare_item Storm Coil {g}")]);
    // 0 is automatic and deletes the file
    choose(&mut b, json!(0)).unwrap();
    assert!(!dir.join("build-main.txt").exists());
    assert_eq!(b.main_choice(), None);
    wait_compare(&mut b);
    assert_eq!(compares(&ctl2).last().unwrap(), "compare_item Storm Coil 6");
}

#[test]
fn p1_a_new_paste_and_remove_clear_the_choice() {
    let (mut a, _ctl) = app_with_build("p1-clear", "en");
    let dir = a.settings_dir().to_path_buf();
    let (g, _) = second();
    choose(&mut a, json!(g)).unwrap();
    assert!(dir.join("build-main.txt").exists());
    bridge::paste_parse(&mut a, sunder_code()).expect("pasted again");
    assert!(
        !dir.join("build-main.txt").exists(),
        "a new paste clears it"
    );
    assert_eq!(a.main_choice(), None);
    assert!(line(&a).contains("(automatic)"));
    choose(&mut a, json!(g)).unwrap();
    assert!(dir.join("build-main.txt").exists());
    bridge::menu_action(&mut a, json!({"action": "remove_build"})).unwrap();
    assert!(!dir.join("build-main.txt").exists(), "Remove clears it");
    assert!(!dir.join("build.txt").exists());
    // with no build the choice is refused
    assert!(choose(&mut a, json!(g)).is_err());
}

#[test]
fn p1_edit5_refused_inputs() {
    let (mut a, ctl) = app_with_build("p1-refuse", "en");
    let dir = a.settings_dir().to_path_buf();
    let (g, _) = second();
    let before = compares(&ctl).len();
    for bad in [
        json!(99),
        json!(2),
        json!(-1),
        json!(1.0),
        json!(4.5),
        json!("4"),
        json!(true),
        Value::Null,
    ] {
        assert!(choose(&mut a, bad.clone()).is_err(), "{bad} accepted");
        assert!(!dir.join("build-main.txt").exists(), "{bad} stored");
    }
    assert!(bridge::menu_action(&mut a, json!({"action": "set_main_group"})).is_err());
    assert!(
        bridge::menu_action(
            &mut a,
            json!({"action": "set_main_group", "index": g, "skill": "x"})
        )
        .is_err(),
        "an extra field"
    );
    assert_eq!(a.main_choice(), None);
    assert_eq!(
        compares(&ctl).len(),
        before,
        "a refused choice compares nothing"
    );
    // refused while the build is not ready
    let dir = fresh_settings("p1-refuse-loading", "en");
    std::fs::write(dir.join("build.txt"), sunder_code()).unwrap();
    let ctl = FakeCtl::new();
    ctl.hold(Some("load"));
    let mut b = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    ctl.wait_entered();
    assert_eq!(b.build_state(), Some(BuildState::Loading));
    assert!(choose(&mut b, json!(g)).is_err());
    ctl.hold(None);
    ctl.release();
    wait_build(&mut b);
    assert!(choose(&mut b, json!(g)).is_ok());
}

#[test]
fn edit6_the_chosen_group_survives_an_engine_restart() {
    let (mut a, ctl) = app_with_build("edit6-group", "en");
    let (g, _) = second();
    choose(&mut a, json!(g)).unwrap();
    bridge::paste_parse(&mut a, ring()).unwrap();
    wait_compare(&mut a);
    // the engine dies under the next compare; the one after still carries the choice
    ctl.fail_next(
        "compare_item",
        EngineError::Exited("while waiting for compare_item".into()),
    );
    bridge::paste_parse(&mut a, ring()).unwrap();
    assert_eq!(wait_compare(&mut a)["compare"]["state"], "failed");
    bridge::paste_parse(&mut a, ring()).unwrap();
    assert_eq!(wait_compare(&mut a)["compare"]["state"], "rows");
    let c = compares(&ctl);
    assert!(c.iter().all(|x| x.ends_with(&format!(" {g}"))), "{c:?}");
    assert_eq!(c.len(), 3);
    // a failed paste reloads the stored build: the compare after it still carries the choice
    assert!(bridge::paste_parse(&mut a, bad_code()).is_err());
    bridge::paste_parse(&mut a, ring()).unwrap();
    assert_eq!(wait_compare(&mut a)["compare"]["state"], "rows");
    assert_eq!(
        compares(&ctl).last().unwrap(),
        &format!("compare_item Storm Coil {g}")
    );
}

// ---------------------------------------------------------------- P2, edit 4

#[test]
fn p2_a_stale_choice_falls_back_to_automatic_with_a_note() {
    let (g, skill) = second();
    let cases = [
        // the build was re-pasted with its groups reordered: another skill at that index
        json!({"index": g, "skill": "Spark", "weaponSet": "Both"}).to_string(),
        // the same skill on another weapon set
        json!({"index": g, "skill": skill, "weaponSet": "Set 2"}).to_string(),
        // an index the build no longer has
        json!({"index": 99, "skill": skill, "weaponSet": "Both"}).to_string(),
        // not a choice at all
        "not json".to_string(),
    ];
    for (i, text) in cases.iter().enumerate() {
        let ctl = FakeCtl::new();
        let dir = fresh_settings(&format!("p2-stale-{i}"), "en");
        std::fs::write(dir.join("build.txt"), sunder_code()).unwrap();
        std::fs::write(dir.join("build-main.txt"), text).unwrap();
        let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
        wait_build(&mut a);
        assert!(!dir.join("build-main.txt").exists(), "{text}: deleted");
        assert_eq!(a.main_choice(), None, "{text}");
        let l = line(&a);
        assert!(l.contains("Sunder (automatic)"), "{l}");
        assert!(l.contains(&en("build.main_stale")), "{text}: the note: {l}");
        bridge::paste_parse(&mut a, ring()).unwrap();
        wait_compare(&mut a);
        assert_eq!(compares(&ctl), ["compare_item Storm Coil 6"], "{text}");
        // the note stays until the next choice
        assert!(line(&a).contains(&en("build.main_stale")));
        choose(&mut a, json!(0)).unwrap();
        assert!(!line(&a).contains(&en("build.main_stale")));
        let log = read(&dir.join("tray.log"));
        assert!(
            !log.contains("Spark") && !log.contains(&skill),
            "kinds only: {log}"
        );
    }
    // a choice that still matches is kept as it is
    let ctl = FakeCtl::new();
    let dir = fresh_settings("p2-kept", "en");
    std::fs::write(dir.join("build.txt"), sunder_code()).unwrap();
    let kept = json!({"index": g, "skill": skill, "weaponSet": "Both"}).to_string();
    std::fs::write(dir.join("build-main.txt"), &kept).unwrap();
    let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    wait_build(&mut a);
    assert_eq!(read(&dir.join("build-main.txt")), kept);
    assert!(!line(&a).contains(&en("build.main_stale")));
}

#[test]
fn edit4_the_choice_is_checked_after_a_retry_and_an_idle_restart() {
    let (g, skill) = second();
    // a failed load at launch, then the retry: checked once the build loads
    let ctl = FakeCtl::new();
    let dir = fresh_settings("edit4-retry", "en");
    std::fs::write(dir.join("build.txt"), sunder_code()).unwrap();
    std::fs::write(
        dir.join("build-main.txt"),
        json!({"index": g, "skill": "Spark", "weaponSet": "Both"}).to_string(),
    )
    .unwrap();
    ctl.fail_next("load", EngineError::Exited("while waiting for load".into()));
    let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    wait_build(&mut a);
    assert_eq!(a.build_state(), Some(BuildState::Failed));
    assert!(
        dir.join("build-main.txt").exists(),
        "not checked without a load"
    );
    bridge::paste_parse(&mut a, ring()).unwrap();
    wait_compare(&mut a);
    assert!(!dir.join("build-main.txt").exists());
    assert_eq!(compares(&ctl), ["compare_item Storm Coil 6"]);
    // an idle restart reloads the build: its groups are checked again (here: changed)
    let clock = FakeClock::new(1_000_000);
    let ctl = FakeCtl::new();
    let dir = idle_settings("edit4-idle", 10);
    let mut a = app_on_clock(
        &dir,
        Some(ctl.factory()),
        FakePlatform::default(),
        Arc::new(clock.clone()),
    );
    bridge::paste_parse(&mut a, sunder_code()).unwrap();
    choose(&mut a, json!(g)).unwrap();
    clock.advance(10 * 60_000);
    a.tick();
    assert!(a.engine_idle_stopped());
    // the build comes back with other groups: the stored choice no longer matches
    let mut groups = ref_result(2);
    for x in groups["groups"].as_array_mut().unwrap() {
        if x["index"] == json!(g) {
            x["skill"] = json!("Spark");
        }
    }
    *ctl.groups.lock().unwrap() = Some(groups);
    bridge::paste_parse(&mut a, ring()).unwrap();
    wait_compare(&mut a);
    assert_eq!(a.main_choice(), None);
    assert!(line(&a).contains(&en("build.main_stale")));
    assert!(!dir.join("build-main.txt").exists());
    assert_eq!(
        compares(&ctl).last().unwrap(),
        "compare_item Storm Coil 6",
        "the section was compared again with the automatic group"
    );
    let _ = skill;
}

// ---------------------------------------------------------------- P3

#[test]
fn p3_the_header_names_the_weapon_set_of_the_chosen_group() {
    let ctl = FakeCtl::new();
    // the reference's sunder build with its Spark group on weapon set 2 only
    let set2 = &reference()["set2"];
    *ctl.groups.lock().unwrap() = Some(set2["calls"][2]["result"].clone());
    let mut a = app("p3-header", "en", Some(ctl.factory()));
    bridge::paste_parse(&mut a, sunder_code()).unwrap();
    let s = bridge::get_settings(&a);
    let picker = &s["build"]["picker"];
    let labels: Vec<&str> = picker["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels[0], "Automatic (Sunder)");
    assert!(
        labels.contains(&"Mace Strike · Set 1 · level 20"),
        "{labels:?}"
    );
    assert!(labels.contains(&"Spark · Set 2 · level 2"), "{labels:?}");
    assert!(
        labels.contains(&"Sunder · Set 1 · level 20 (automatic)"),
        "{labels:?}"
    );
    assert!(
        labels.contains(&"Seismic Cry · Both (uses set 1) · level 17"),
        "{labels:?}"
    );
    assert_eq!(picker["choice"], 0);
    let g = set2["group"].as_i64().unwrap();
    choose(&mut a, json!(g)).unwrap();
    assert_eq!(bridge::get_settings(&a)["build"]["picker"]["choice"], g);
    bridge::paste_parse(&mut a, two_hand()).unwrap();
    let v = wait_compare(&mut a);
    assert_eq!(
        v["compare"]["header"],
        "Measured with Spark (chosen), weapon set 2"
    );
    assert_eq!(
        compares(&ctl).last().unwrap(),
        &format!("compare_item Doom Crusher {g}")
    );
    assert_eq!(bridge::get_settings(&a)["build"]["facts"]["weapon_set"], 2);
    // "Both" follows the build's active weapon set
    assert_eq!(compare::weapon_set_number("Both", 2), 2);
    assert_eq!(compare::weapon_set_number("Both", 1), 1);
    assert_eq!(compare::weapon_set_number("Set 2", 1), 2);
    assert_eq!(compare::weapon_set_number("Set 1", 2), 1);
}

/// Round 2 (PoB 1.0): a third weapon set. The RPC's `weaponSet` (1-3) is the active set; labels
/// "Set 3", "All" and "Sets a, b" follow PoB's rule (`SkillsTab.lua:1425-1436`): the active set
/// when the group is on it, else the group's lowest set.
#[test]
fn r2_third_weapon_set_labels_numbers_and_header() {
    let ws = compare::weapon_set_number;
    assert_eq!(compare::active_weapon_set(&json!({"weaponSet": 3})), 3);
    assert_eq!(
        compare::active_weapon_set(&json!({"weaponSet": 3, "useSecondWeaponSet": false})),
        3
    );
    // a 0.5 engine: no weaponSet
    assert_eq!(
        compare::active_weapon_set(&json!({"useSecondWeaponSet": true})),
        2
    );
    assert_eq!(compare::active_weapon_set(&json!({})), 1);
    assert_eq!(ws("Set 3", 1), 3);
    assert_eq!(ws("Set 3", 3), 3);
    assert_eq!(ws("All", 3), 3);
    assert_eq!(ws("All", 1), 1);
    assert_eq!(ws("Both", 3), 3);
    assert_eq!(ws("Sets 1, 3", 3), 3);
    assert_eq!(ws("Sets 1, 3", 1), 1);
    assert_eq!(ws("Sets 1, 3", 2), 1);
    assert_eq!(ws("Sets 2, 3", 1), 2);
    assert_eq!(ws("Sets 1, 2", 3), 1);
    let en = |m: &appraiser_core::msg::Msg| appraiser_app::i18n::text("en", m).0;
    assert_eq!(en(&compare::weapon_set_msg("Set 3", 1)), "Set 3");
    assert_eq!(en(&compare::weapon_set_msg("All", 3)), "All (uses set 3)");
    assert_eq!(
        en(&compare::weapon_set_msg("Sets 1, 3", 2)),
        "Sets 1, 3 (uses set 1)"
    );
    // the other weapon sets' slots are named, not "Another slot"
    assert_eq!(
        en(&compare::skip_msg(
            &json!({"slot": "Weapon 1 Set 3", "reason": "other weapon set"})
        )),
        "Weapon 1 (set 3): the other weapon set, not compared"
    );
    // a three-set build with set 3 active: the header names set 3
    let facts = |label: &str| compare::BuildFacts {
        class_name: "Witch".into(),
        ascendancy: None,
        level: Some(90),
        main: Some((1, "Spark".into())),
        groups: compare::groups_of(
            &json!({"groups": [{"index": 1, "skill": "Spark", "value": 10.0, "weaponSet": label}]}),
        ),
        weapon_set: 3,
        pob_version: None,
    };
    for (label, n) in [("All", 3), ("Set 3", 3), ("Sets 1, 3", 3), ("Sets 1, 2", 1)] {
        let b = compare::SavedBuild {
            code: String::new(),
            gen: 1,
            state: BuildState::Ready(facts(label)),
            saved_ms: None,
            choice: None,
            choice_note: false,
        };
        assert_eq!(b.weapon_set(), Some(n), "{label}");
        assert_eq!(
            compare::header("en", &b).unwrap(),
            format!("Measured with Spark (automatic), weapon set {n}"),
            "{label}"
        );
    }
}

// ---------------------------------------------------------------- P5, edits 7, 8

/// A settings folder with `engine_idle_minutes` set.
fn idle_settings(name: &str, minutes: u32) -> std::path::PathBuf {
    let dir = fresh_settings(name, "en");
    let mut s: Value = serde_json::from_str(&read(&dir.join("settings.json"))).unwrap();
    s["engine_idle_minutes"] = json!(minutes);
    std::fs::write(dir.join("settings.json"), s.to_string()).unwrap();
    dir
}

fn idle_app(name: &str, minutes: u32) -> (appraiser_app::AppState, Arc<FakeCtl>, FakeClock) {
    let clock = FakeClock::new(1_000_000);
    let ctl = FakeCtl::new();
    let dir = idle_settings(name, minutes);
    let mut a = app_on_clock(
        &dir,
        Some(ctl.factory()),
        FakePlatform::default(),
        Arc::new(clock.clone()),
    );
    bridge::paste_parse(&mut a, sunder_code()).expect("the build is saved");
    a.tick();
    (a, ctl, clock)
}

#[test]
fn p5_the_engine_stops_at_exactly_n_idle_minutes_and_keeps_the_build() {
    let (mut a, ctl, clock) = idle_app("p5-exact", 10);
    let facts = line(&a);
    clock.advance(10 * 60_000 - 1);
    a.tick();
    assert!(
        !a.engine_idle_stopped(),
        "not at N minutes less a millisecond"
    );
    assert_eq!(shutdowns(&ctl), 0);
    clock.advance(1);
    a.tick();
    assert!(a.engine_idle_stopped(), "at exactly N minutes");
    wait_shutdowns(&ctl, 1);
    assert_eq!(line(&a), facts, "the build line keeps its facts");
    assert!(matches!(a.build_state(), Some(BuildState::Ready(_))));
    // stopped once: more idle time sends nothing more
    clock.advance(60 * 60_000);
    a.tick();
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(shutdowns(&ctl), 1);
    assert_eq!(ctl.spawns(), 1);
    let log = read(&a.settings_dir().join("tray.log"));
    assert!(log.contains("engine stopped after idle minutes"), "{log}");
}

#[test]
fn p5_a_compare_just_before_n_defers_the_stop_and_zh_or_price_checks_do_not() {
    let (mut a, ctl, clock) = idle_app("p5-defer", 10);
    clock.advance(10 * 60_000 - 1);
    bridge::paste_parse(&mut a, ring()).unwrap();
    wait_compare(&mut a);
    clock.advance(1);
    a.tick();
    assert!(!a.engine_idle_stopped(), "the compare reset the idle time");
    // a zh-TW item and an item without a compare do not count as engine activity
    clock.advance(10 * 60_000 - 2);
    bridge::paste_parse(&mut a, zh_ring()).unwrap();
    a.tick();
    assert!(!a.engine_idle_stopped());
    clock.advance(1);
    a.tick();
    assert!(a.engine_idle_stopped(), "the zh-TW item did not defer it");
    wait_shutdowns(&ctl, 1);
}

#[test]
fn p5_the_next_compare_starts_pob_reloads_the_build_and_answers_with_rows() {
    let (mut a, ctl, clock) = idle_app("p5-restart", 10);
    let (g, _) = second();
    choose(&mut a, json!(g)).unwrap();
    clock.advance(10 * 60_000);
    a.tick();
    assert!(a.engine_idle_stopped());
    wait_shutdowns(&ctl, 1);
    let n = ctl.calls().len();
    // the next item: "starting PoB…" until that compare's answer
    ctl.hold(Some("load"));
    bridge::paste_parse(&mut a, ring()).unwrap();
    ctl.wait_entered();
    a.tick();
    let v = bridge::get_view(&a);
    assert_eq!(v["compare"]["state"], "calculating");
    assert_eq!(v["compare"]["line"], en("cmp.starting"));
    ctl.hold(None);
    ctl.release();
    let v = wait_compare(&mut a);
    assert_eq!(
        v["compare"]["state"], "rows",
        "answers normally, not 'compare failed'"
    );
    assert_eq!(ctl.spawns(), 2);
    assert_eq!(
        ctl.calls()[n..],
        [
            "load".to_string(),
            "checkup_prepare".into(),
            "checkup_groups".into(),
            format!("compare_item Storm Coil {g}")
        ],
        "load + prepare + the chosen group"
    );
    // the next compare is a plain one (held, so the line is seen while it calculates)
    ctl.hold(Some("compare_item"));
    bridge::paste_parse(&mut a, ring()).unwrap();
    ctl.wait_entered();
    a.tick();
    let v = bridge::get_view(&a);
    assert_eq!(v["compare"]["state"], "calculating");
    assert_eq!(v["compare"]["line"], en("cmp.calculating"));
    ctl.hold(None);
    ctl.release();
    assert_eq!(wait_compare(&mut a)["compare"]["state"], "rows");
}

#[test]
fn p5_a_compare_queued_right_after_idle_answers_with_rows() {
    let (mut a, ctl, clock) = idle_app("p5-queued", 10);
    clock.advance(10 * 60_000);
    a.tick();
    // no wait: the compare goes right behind the Idle job
    bridge::paste_parse(&mut a, ring()).unwrap();
    let v = wait_compare(&mut a);
    assert_eq!(v["compare"]["state"], "rows");
    assert_eq!(compares(&ctl), ["compare_item Storm Coil 6"]);
}

#[test]
fn p5_a_compare_in_flight_is_never_cut_and_zero_never_stops() {
    let (mut a, ctl, clock) = idle_app("p5-inflight", 10);
    ctl.hold(Some("compare_item"));
    bridge::paste_parse(&mut a, ring()).unwrap();
    ctl.wait_entered();
    clock.advance(10 * 60 * 60_000);
    a.tick();
    assert!(
        !a.engine_idle_stopped(),
        "a calculating compare is never cut"
    );
    ctl.hold(None);
    ctl.release();
    assert_eq!(wait_compare(&mut a)["compare"]["state"], "rows");
    assert_eq!(shutdowns(&ctl), 0);
    // 0: never
    let (mut b, ctl, clock) = idle_app("p5-never", 0);
    clock.advance(1000 * 60 * 60_000);
    b.tick();
    assert!(!b.engine_idle_stopped());
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(shutdowns(&ctl), 0);
}

#[test]
fn p5_remove_while_stopped_spawns_nothing_and_quit_during_the_restart_returns() {
    let (mut a, ctl, clock) = idle_app("p5-remove", 10);
    clock.advance(10 * 60_000);
    a.tick();
    wait_shutdowns(&ctl, 1);
    bridge::menu_action(&mut a, json!({"action": "remove_build"})).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    a.tick();
    assert_eq!(ctl.spawns(), 1, "Remove while stopped spawns nothing");
    // quit while the engine starts again for a compare
    let (mut b, ctl, clock) = idle_app("p5-quit", 10);
    clock.advance(10 * 60_000);
    b.tick();
    wait_shutdowns(&ctl, 1);
    ctl.hold(Some("load"));
    bridge::paste_parse(&mut b, ring()).unwrap();
    ctl.wait_entered();
    let h = b.take_engine().unwrap();
    let t = Instant::now();
    let finished = h.quit(compare::QUIT_WAIT);
    let took = t.elapsed();
    assert!(!finished);
    assert!(
        took < compare::QUIT_WAIT + Duration::from_millis(600),
        "{took:?}"
    );
    ctl.release();
    wait_shutdowns(&ctl, 2);
}

#[test]
fn edit7_a_change_of_the_setting_applies_at_the_next_tick_without_a_restart() {
    let (mut a, ctl, clock) = idle_app("edit7-change", 0);
    assert!(!appraiser_shell::patch::RESTART_FIELDS.contains(&"engine_idle_minutes"));
    let r = bridge::set_settings(&mut a, json!({"engine_idle_minutes": 10})).unwrap();
    assert_eq!(r["restart"], json!([]));
    clock.advance(10 * 60_000);
    a.tick();
    assert!(a.engine_idle_stopped(), "applied at the next tick");
    wait_shutdowns(&ctl, 1);
}

#[test]
fn edit8_the_setting_accepts_exactly_0_10_30_60_and_defaults_to_0() {
    let mut a = app("edit8-values", "en", None);
    assert_eq!(a.settings().engine_idle_minutes, 0, "default 0 (never)");
    for ok in [0, 10, 30, 60] {
        assert!(
            bridge::set_settings(&mut a, json!({"engine_idle_minutes": ok})).is_ok(),
            "{ok}"
        );
        assert_eq!(a.settings().engine_idle_minutes, ok);
    }
    for bad in [
        json!(7),
        json!(-10),
        json!(10.5),
        json!(30.0),
        json!("30"),
        json!(true),
        Value::Null,
        json!(1000),
    ] {
        assert!(
            bridge::set_settings(&mut a, json!({"engine_idle_minutes": bad})).is_err(),
            "{bad} accepted"
        );
    }
    // an older settings file (no such key) loads with the default
    let dir = fresh_settings("edit8-old", "en");
    let mut s: Value = serde_json::from_str(&read(&dir.join("settings.json"))).unwrap();
    s.as_object_mut().unwrap().remove("engine_idle_minutes");
    std::fs::write(dir.join("settings.json"), s.to_string()).unwrap();
    let b = app_on(&dir, None, FakePlatform::default());
    assert_eq!(b.settings().engine_idle_minutes, 0);
    // in the settings field list and both tables
    let render = read(&crate_dir().join("ui/render.js"));
    assert!(render.contains("name: \"engine_idle_minutes\""));
    for lang in ["en", "zh-TW"] {
        let t = appraiser_app::i18n::table(lang);
        for k in [
            "set.engine_idle_minutes",
            "help.engine_idle_minutes",
            "opt.engine_idle.0",
            "opt.engine_idle.10",
            "opt.engine_idle.30",
            "opt.engine_idle.60",
        ] {
            assert!(t.contains_key(k), "{lang}: {k}");
        }
    }
    // the localhost page reads it through the settings API (the hub's view), with a change
    assert_eq!(b.hub_view_for_test()["values"]["engine_idle_minutes"], 0);
    bridge::set_settings(&mut a, json!({"engine_idle_minutes": 30})).unwrap();
    assert_eq!(a.hub_view_for_test()["values"]["engine_idle_minutes"], 30);
}

// ---------------------------------------------------------------- P6, edit 1

const TREE: (&str, &str) = ("treeVersion=\"0_5\"", "treeVersion=\"9_9\"");

#[test]
fn p6_a_newer_build_is_not_saved_and_says_so_with_the_pob_version() {
    let pob = reference()["ready"]["version"]
        .as_str()
        .unwrap()
        .to_string();
    let newer = appraiser_app::i18n::text("en", &compare::newer_msg(Some(&pob))).0;
    assert!(newer.contains(&format!("(PoB {pob})")), "{newer}");
    let ctl = FakeCtl::new();
    let tree = sunder_with(TREE.0, TREE.1);
    let target = sunder_with("targetVersion=\"0_1\"", "targetVersion=\"0_2\"");
    let old = sunder_with("targetVersion=\"0_1\"", "targetVersion=\"0_0\"");
    let none = sunder_with("targetVersion=\"0_1\" ", "");
    {
        let mut r = ctl.refused.lock().unwrap();
        r.push((tree.clone(), compare::REFUSALS[0].0.into()));
        r.push((target.clone(), compare::REFUSALS[1].0.into()));
        r.push((old.clone(), compare::REFUSALS[2].0.into()));
        r.push((none.clone(), compare::REFUSALS[2].0.into()));
    }
    let dir = fresh_settings("p6-newer", "en");
    let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    // (a) newer: the sentence, not saved; the engine is shut down after it
    for (i, code) in [&tree, &target].into_iter().enumerate() {
        assert_eq!(
            bridge::paste_parse(&mut a, code.clone()),
            Err(newer.clone())
        );
        assert!(!dir.join("build.txt").exists());
        assert_eq!(a.build_state(), None);
        wait_shutdowns(&ctl, i + 1);
    }
    // (b) an older or missing target: "could not read"
    for (i, code) in [&old, &none].into_iter().enumerate() {
        assert_eq!(
            bridge::paste_parse(&mut a, code.clone()),
            Err(en("build.not_read"))
        );
        assert!(!dir.join("build.txt").exists());
        wait_shutdowns(&ctl, i + 3);
    }
    // (e) sunder: no sentence; (f) the PoB version from the engine's ready line
    let r = bridge::paste_parse(&mut a, sunder_code()).unwrap();
    let l = r["build"]["line"].as_str().unwrap();
    assert!(!l.contains(&newer) && !l.contains("newer"), "{l}");
    assert!(l.contains(&format!("PoB {pob}")), "{l}");
    assert_eq!(r["build"]["facts"]["pob"], pob);
    // a refused paste keeps the saved build in force
    assert_eq!(
        bridge::paste_parse(&mut a, target.clone()),
        Err(newer.clone())
    );
    assert_eq!(read(&dir.join("build.txt")), sunder_code());
    bridge::paste_parse(&mut a, ring()).unwrap();
    assert_eq!(wait_compare(&mut a)["compare"]["state"], "rows");
    // the log says kinds only
    let log = read(&dir.join("tray.log"));
    assert!(log.contains("pasted build refused: newer PoB"), "{log}");
    assert!(!log.contains("build refused: tree_version"), "{log}");
}

#[test]
fn p6_a_saved_build_from_a_newer_pob_is_kept_and_said() {
    let ctl = FakeCtl::new();
    let code = sunder_with(TREE.0, TREE.1);
    ctl.refused
        .lock()
        .unwrap()
        .push((code.clone(), compare::REFUSALS[0].0.into()));
    let dir = fresh_settings("p6-saved", "en");
    std::fs::write(dir.join("build.txt"), &code).unwrap();
    let mut a = app_on(&dir, Some(ctl.factory()), FakePlatform::default());
    wait_build(&mut a);
    assert!(matches!(a.build_state(), Some(BuildState::Newer(Some(_)))));
    assert!(dir.join("build.txt").exists(), "the file is kept");
    let pob = reference()["ready"]["version"].as_str().unwrap();
    let newer = appraiser_app::i18n::text("en", &compare::newer_msg(Some(pob))).0;
    assert_eq!(line(&a), newer);
    bridge::paste_parse(&mut a, ring()).unwrap();
    a.tick();
    let v = bridge::get_view(&a);
    assert_eq!(v["compare"]["state"], "build");
    assert_eq!(v["compare"]["line"], newer);
    wait_shutdowns(&ctl, 1);
}

#[test]
fn edit1_after_any_failed_load_the_engine_is_shut_down() {
    // Unreadable
    let (mut a, ctl) = app_with_build("edit1-shut-unread", "en");
    assert!(bridge::paste_parse(&mut a, bad_code()).is_err());
    wait_shutdowns(&ctl, 1);
    // the next compare starts a fresh engine and loads the stored build first
    bridge::paste_parse(&mut a, ring()).unwrap();
    assert_eq!(wait_compare(&mut a)["compare"]["state"], "rows");
    assert_eq!(ctl.spawns(), 2);
    // Failed (timeout)
    let (mut b, ctl) = app_with_build("edit1-shut-failed", "en");
    ctl.fail_next(
        "checkup_prepare",
        EngineError::Timeout {
            cmd: "checkup_prepare".into(),
            after: Duration::from_secs(1),
        },
    );
    assert!(bridge::paste_parse(&mut b, other_code()).is_err());
    wait_shutdowns(&ctl, 1);
    // the refusal tokens match exactly, on the error's first line only
    assert_eq!(compare::refusal("build refused: tree_version"), Some(true));
    assert_eq!(
        compare::refusal("build refused: target_version\nstack traceback:"),
        Some(true)
    );
    assert_eq!(
        compare::refusal("build refused: target_version_old"),
        Some(false)
    );
    assert_eq!(compare::refusal("x build refused: tree_version"), None);
    assert_eq!(compare::refusal("build refused: tree_version2"), None);
    assert_eq!(compare::refusal("could not read the build"), None);
    // the same strings as the harness's `load` raises
    let rpc = read(&crate_dir().join("../../../harness/lua/rpc.lua"));
    for (token, _) in compare::REFUSALS {
        assert!(
            rpc.contains(&format!("\"{token}\"")),
            "{token} not in rpc.lua"
        );
    }
}

// ---------------------------------------------------------------- P7, edit 10

#[test]
fn p7_edit10_set_main_group_is_one_closed_menu_action_and_not_on_the_localhost_page() {
    assert_eq!(bridge::COMMANDS.len(), 11, "no new command");
    let src = read(&crate_dir().join("src/bridge.rs"));
    assert!(src.contains("(\"set_main_group\", &[\"index\"]),"));
    // the localhost page: menuAction unavailable, its settings API refuses a main-group key
    let web = read(&crate_dir().join("web/web-bridge.js"));
    assert!(web.contains("export const menuAction = unavailable;"));
    let (mut a, _ctl) = app_with_build("p7-web", "en");
    let (g, _) = second();
    for key in [
        "main_group",
        "set_main_group",
        "build_main",
        "main_skill",
        "index",
    ] {
        assert!(
            bridge::set_settings(&mut a, json!({ key: g })).is_err(),
            "{key} patched"
        );
        let hub = appraiser_shell::patch::apply_patch(
            &a.settings().clone(),
            &json!({ key: g }),
            &Default::default(),
        );
        assert!(hub.is_err(), "{key} through apply_patch");
    }
    assert_eq!(a.main_choice(), None);
    // the localhost page's view (the settings hub) shows the build line, never the picker
    a.tick();
    let page = a.hub_view_for_test();
    assert!(page["build"]["line"]
        .as_str()
        .unwrap()
        .contains("Sunder (automatic)"));
    assert!(page["build"].get("picker").is_none(), "{page}");
    assert!(!page.to_string().contains(&sunder_code()[..40]));
    // the settings window (the app) has it
    assert!(bridge::get_settings(&a)["build"]["picker"].is_object());
    // settings.js sends the closed variant with a whole-number index
    let js = read(&crate_dir().join("ui/settings.js"));
    assert!(js.contains("menuAction({ action: \"set_main_group\", index })"));
    assert!(js.contains("Number.isInteger(index)"));
    let render = read(&crate_dir().join("ui/render.js"));
    assert!(render.contains("if (opts.web || !b || !b.picker) return [];"));
}

#[test]
fn p7_every_new_label_in_both_tables() {
    for k in [
        "build.main_auto",
        "build.main_chosen",
        "build.main_stale",
        "build.newer",
        "build.pick_auto",
        "build.pick_label",
        "build.pick_row",
        "build.pick_row_auto",
        "cmp.header",
        "cmp.starting",
        "help.build_main",
        "ws.set1",
        "ws.set2",
        "ws.set3",
        "ws.both",
        "ws.all",
        "ws.sets",
        "cmp.slot.weapon1_set3",
        "cmp.slot.weapon2_set3",
        "build.skill_mark",
    ] {
        for lang in ["en", "zh-TW"] {
            assert!(
                appraiser_app::i18n::table(lang).contains_key(k),
                "{lang}: {k}"
            );
        }
    }
}

// ---------------------------------------------------------------- P8, P9, P11

#[test]
fn p8_privacy_lists_build_main_txt_in_both_languages() {
    let p = read(&crate_dir().join("../../PRIVACY.md"));
    assert!(p.matches("build-main.txt").count() >= 2, "both languages");
    for want in ["index", "weapon"] {
        assert!(p.contains(want), "{want}");
    }
    assert!(
        p.contains("武器組"),
        "the Chinese part names the weapon set"
    );
}

#[test]
fn p9_without_a_choice_nothing_moves() {
    // no choice: the automatic group, as phase 2; no build-main.txt is ever written
    let (mut a, ctl) = app_with_build("p9", "en");
    let dir = a.settings_dir().to_path_buf();
    for item in [ring(), two_hand()] {
        bridge::paste_parse(&mut a, item).unwrap();
        wait_compare(&mut a);
    }
    assert_eq!(
        compares(&ctl),
        ["compare_item Storm Coil 6", "compare_item Doom Crusher 6"]
    );
    assert!(!dir.join("build-main.txt").exists());
}

#[test]
fn p11_changelog_and_readme_describe_the_choice_idle_stop_and_note() {
    let ch = read(&crate_dir().join("../../CHANGELOG.md"));
    // the entries above 0.1.0: Unreleased while in progress, then its release
    let top = &ch[..ch.find("## 0.1.0").expect("0.1.0 entry")];
    for want in [
        "main skill",
        "主要技能",
        "idle",
        "閒置",
        "newer",
        "較新",
        "weapon set",
        "武器組",
    ] {
        assert!(top.contains(want), "the notes above 0.1.0 lack {want}");
    }
    let readme = read(&crate_dir().join("../../README.md"));
    for want in [
        "main skill",
        "engine_idle_minutes",
        "newer Path of Building",
    ] {
        assert!(readme.contains(want), "README lacks {want}");
    }
}

/// Code review item 4: the mark is part of the skill text (no stray space without a main skill),
/// in both languages; the idle help quotes its "Never" option.
#[test]
fn review4_the_build_line_has_no_stray_space_and_the_help_quotes_never() {
    for lang in ["en", "zh-TW"] {
        let ctl = FakeCtl::new();
        *ctl.groups.lock().unwrap() = Some(json!({"groups": []}));
        let mut a = app(&format!("review4-nomain-{lang}"), lang, Some(ctl.factory()));
        let r = bridge::paste_parse(&mut a, sunder_code()).unwrap();
        let l = r["build"]["line"].as_str().unwrap().to_string();
        let none = appraiser_app::i18n::key(lang, "build.no_main_skill");
        assert!(l.contains(&none), "{l}");
        assert!(
            !l.contains(" ;") && !l.contains(" ；") && !l.contains("  "),
            "{lang}: {l}"
        );
        // with a main skill: the skill, a space, its mark
        let (b, _) = app_with_build(&format!("review4-main-{lang}"), lang);
        let mark = appraiser_app::i18n::key(lang, "build.main_auto");
        assert!(line(&b).contains(&format!("Sunder {mark}")), "{}", line(&b));
    }
    assert!(en("help.engine_idle_minutes").contains("\"Never\" keeps it running"));
    assert!(en("help.engine_idle_minutes").contains(&format!("\"{}\"", en("opt.engine_idle.0"))));
}
