//! The Windows smoke test's logic (docs/research/2026-12-04-appraiser-windows-smoke.md): WS1
//! (feature isolation, the workflows) and WS2 (steps, checks, pixels, watchdog, report, the
//! foreground wrapper), on any platform.

use appraiser_app::smoke::*;
use appraiser_shell::fake::FakePlatform;
use appraiser_shell::platform::{ForegroundWindow, Platform, Point, Rect};
use appraiser_shell::spirit::Region;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap()
}

const RIGHT: Rect = Rect {
    left: 1000,
    top: 400,
    right: 1128,
    bottom: 560,
};

fn region() -> Region {
    Region {
        spirit: Rect::new(0, 0, 120, 150),
        bubble: None,
        radius: 10,
    }
}

fn good_obs() -> Observed {
    Observed {
        visible: true,
        ex_style: WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        rect: Some(RIGHT),
        region_box: Some(Rect::new(0, 0, 120, 150)),
        frame_bounds: Some(RIGHT),
        foreground_is_spirit: false,
        child_visible: true,
        painted: Some(true),
        tao_visible: Some(false),
    }
}

fn expected() -> Expected {
    Expected {
        visible: true,
        rect: RIGHT,
        region_box: Rect::new(0, 0, 120, 150),
        focus: false,
    }
}

#[test]
fn ws1_feature_is_isolated_and_never_in_a_release_build() {
    let app = read("crates/appraiser-app/Cargo.toml");
    assert!(app.contains("smoke = [\"dep:appraiser-smoke\"]"));
    assert!(app.contains("appraiser-smoke = { path = \"../appraiser-smoke\", optional = true }"));
    assert!(
        !app.contains("default = [\"smoke"),
        "smoke is not a default feature"
    );
    // the screen capture and the decoy live only in the smoke crate, all under cfg(windows)
    let smoke = read("crates/appraiser-smoke/src/lib.rs");
    assert!(smoke.contains("#![cfg(windows)]") && smoke.contains("BitBlt"));
    let main = read("crates/appraiser-app/src/main.rs");
    for line in main.lines().filter(|l| l.contains("smoke_run::")) {
        let i = main.find(line).unwrap();
        let above = &main[..i];
        let last = above
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        assert!(
            last.contains("#[cfg(feature = \"smoke\")]") || line.trim_start().starts_with("//"),
            "smoke code outside the feature: {line}"
        );
    }
    // the release workflow's builds carry no smoke feature; the publish job needs the smoke job
    let rel = read("../.github/workflows/appraiser-release.yml");
    let release = &rel[rel.find("- &release").unwrap()..rel.find("- &notices").unwrap()];
    assert!(!release.contains("smoke") && !release.contains("--all-features"));
    assert!(!rel.contains("--all-features"));
    let publish = &rel[rel.find("\n  publish:").unwrap()..];
    assert!(publish.contains("needs: smoke"));
    let job = &rel[rel.find("\n  smoke:").unwrap()..rel.find("\n  publish:").unwrap()];
    assert!(job.contains("--features smoke") && job.contains("--target-dir target/smoke"));
    // the CI job: lint with the feature, the run and every fault, no artifact
    let ci = read("../.github/workflows/appraiser.yml");
    let job = &ci[ci.find("\n  smoke:").unwrap()..];
    assert!(job.contains("--features appraiser-app/smoke") && job.contains("-D warnings"));
    for f in ["tao-flag", "layered", "hang"] {
        assert!(job.contains(f), "the CI job runs the {f} fault");
    }
    // the shadow fault cannot fail while the window has its region (DWM draws no shadow then)
    assert!(job.contains("for f in tao-flag layered hang; do"));
    // the green run must have read the pixels with the real decoy in front
    assert!(job.contains("pixels") && job.contains("decoy"));
    assert!(!ci.contains("upload-artifact"));
}

#[test]
fn ws2_steps_in_order_with_the_fault_after_startup() {
    let s = steps(None);
    assert_eq!(s.first(), Some(&"startup"));
    assert_eq!(s.last(), Some(&"quit"));
    assert!(!s.contains(&FAULT_STEP));
    for want in [
        "bubble-open",
        "details-expanded",
        "details-collapsed",
        "bubble-replaced",
        "error-bubble",
        "close",
        "hidden",
        "shown-again",
        "anchor-tl",
        "anchor-tr",
        "anchor-bl",
        "anchor-br",
        "anchor-rm",
        "language-zh",
        "language-en",
        "focus",
        "focus-restored",
    ] {
        assert!(s.contains(&want), "{want}");
    }
    let f = steps(Some(Fault::Hang));
    assert_eq!(&f[..2], &["startup", FAULT_STEP]);
    assert_eq!(deadline_ms("startup"), FIRST_STEP_MS);
    assert_eq!(deadline_ms("close"), STEP_MS);
    for (name, f) in [
        ("tao-flag", Fault::TaoFlag),
        ("layered", Fault::Layered),
        ("hang", Fault::Hang),
        ("shadow", Fault::Shadow),
    ] {
        assert_eq!(Fault::parse(name), Some(f));
        assert_eq!(f.name(), name);
    }
    assert_eq!(Fault::parse("other"), None);
}

#[test]
fn ws2_checks_pass_for_a_good_window_and_name_each_failure() {
    let c = checks(&good_obs(), &expected());
    assert!(passed(&c), "{}", reason(&c));
    // tao's flag is recorded, never gating
    assert!(c
        .iter()
        .any(|x| x.name == "tao visible flag" && !x.pass && !x.gating));

    type Break = Box<dyn Fn(&mut Observed)>;
    let cases: Vec<(Break, &str)> = vec![
        (Box::new(|o| o.visible = false), "visible"),
        (
            Box::new(|o| o.ex_style |= WS_EX_LAYERED),
            "WS_EX_LAYERED absent",
        ),
        (
            Box::new(|o| o.ex_style |= WS_EX_TRANSPARENT),
            "WS_EX_TRANSPARENT absent",
        ),
        (
            Box::new(|o| o.ex_style |= WS_EX_APPWINDOW),
            "WS_EX_APPWINDOW absent",
        ),
        (
            Box::new(|o| o.ex_style &= !WS_EX_NOACTIVATE),
            "WS_EX_NOACTIVATE present",
        ),
        (
            Box::new(|o| o.ex_style &= !WS_EX_TOOLWINDOW),
            "WS_EX_TOOLWINDOW present",
        ),
        (
            Box::new(|o| o.rect = Some(Rect::new(990, 400, 128, 160))),
            "rect",
        ),
        (Box::new(|o| o.region_box = None), "region"),
        (
            Box::new(|o| o.frame_bounds = Some(Rect::new(992, 400, 144, 168))),
            "frame bounds",
        ),
        (
            Box::new(|o| o.child_visible = false),
            "web view child visible",
        ),
        (Box::new(|o| o.foreground_is_spirit = true), "foreground"),
        (Box::new(|o| o.painted = Some(false)), "painted"),
    ];
    for (bad, name) in cases {
        let mut o = good_obs();
        bad(&mut o);
        let c = checks(&o, &expected());
        assert!(!passed(&c), "{name} must fail");
        assert!(reason(&c).contains(name), "{name} in {}", reason(&c));
    }
    // within two pixels is the same place
    let mut o = good_obs();
    o.rect = Some(Rect::new(1002, 401, 128, 160));
    o.frame_bounds = o.rect;
    assert!(passed(&checks(&o, &expected())));
    // the focus step: the spirit may be in front and activatable
    let mut o = good_obs();
    o.foreground_is_spirit = true;
    o.ex_style &= !WS_EX_NOACTIVATE;
    let e = Expected {
        focus: true,
        ..expected()
    };
    assert!(passed(&checks(&o, &e)));
    // hidden: no geometry checks, but still the styles
    let mut o = good_obs();
    o.visible = false;
    o.rect = None;
    o.child_visible = false;
    let e = Expected {
        visible: false,
        ..expected()
    };
    assert!(passed(&checks(&o, &e)));
}

#[test]
fn ws2_region_box_covers_spirit_and_bubble() {
    let r = Region {
        spirit: Rect::new(440, 0, 120, 150),
        bubble: Some(Rect::new(0, 10, 432, 200)),
        radius: 10,
    };
    assert_eq!(region_box(&r), Rect::new(0, 0, 560, 210));
    assert_eq!(region_box(&region()), Rect::new(0, 0, 120, 150));
}

const BD: (u8, u8, u8) = (0x20, 0x60, 0xA0);
const BD_PX: u32 = 0x0020_60A0;

/// A capture around `window` (12 px margin) of the backdrop, with `paint` drawn on top.
fn image(window: Rect, paint: impl Fn(i32, i32) -> Option<u32>) -> Image {
    let m = 12;
    let origin = Point {
        x: window.left - m,
        y: window.top - m,
    };
    let (w, h) = (window.width() + 2 * m, window.height() + 2 * m);
    let mut px = Vec::new();
    for y in 0..h {
        for x in 0..w {
            px.push(paint(origin.x + x, origin.y + y).unwrap_or(BD_PX));
        }
    }
    Image {
        origin,
        width: w,
        height: h,
        px,
    }
}

fn spirit_window() -> Rect {
    Rect::new(1000, 400, 120, 150)
}

fn find<'a>(c: &'a [Check], name: &str) -> &'a Check {
    c.iter().find(|x| x.name == name).unwrap()
}

#[test]
fn ws2_pixels_drawn_no_box_hidden_and_capture_unavailable() {
    let w = spirit_window();
    let core = |x: i32, y: i32| {
        let (cx, cy) = (1060, 475);
        ((x - cx).pow(2) + (y - cy).pow(2) < 30 * 30).then_some(0x0060_E0D0)
    };
    // drawn, nothing outside the shape
    let c = pixel_checks(&image(w, core), w, &region(), true, BD);
    assert!(passed(&c), "{}", reason(&c));
    assert!(find(&c, "capture").pass);
    // not drawn at all (the layered-window bug)
    let c = pixel_checks(&image(w, |_, _| None), w, &region(), true, BD);
    assert!(!find(&c, "spirit drawn").pass);
    // a box: the window's corners painted (border, shadow or opaque background)
    let boxed = |x: i32, y: i32| {
        let edge = x == w.left || x == w.right - 1 || y == w.top || y == w.bottom - 1;
        if edge && w.contains(Point { x, y }) {
            Some(0x00FF_FFFF)
        } else {
            core(x, y)
        }
    };
    let c = pixel_checks(&image(w, boxed), w, &region(), true, BD);
    assert!(!find(&c, "no box").pass, "{}", reason(&c));
    // hidden: nothing in the window's area
    let c = pixel_checks(&image(w, |_, _| None), w, &region(), false, BD);
    assert!(passed(&c));
    let c = pixel_checks(&image(w, core), w, &region(), false, BD);
    assert!(!find(&c, "hidden not drawn").pass);
    // a shadow just outside the window: "no shadow" fails, the capture still counts
    let shadow = |x: i32, y: i32| {
        let p = Point { x, y };
        let near = Rect {
            left: w.left - 6,
            top: w.top - 6,
            right: w.right + 6,
            bottom: w.bottom + 6,
        };
        if near.contains(p) && !w.contains(p) {
            Some(0x0010_3050)
        } else {
            core(x, y)
        }
    };
    let c = pixel_checks(&image(w, shadow), w, &region(), true, BD);
    assert!(find(&c, "capture").pass, "{}", find(&c, "capture").detail);
    assert!(!find(&c, "no shadow").pass);
    assert!(fault_run_ok(Fault::Shadow, &{
        let mut r = Report::default();
        r.record(StepRecord {
            name: FAULT_STEP.into(),
            pass: false,
            ms: 1,
            checks: c.clone(),
        });
        r.to_json()
    })
    .is_ok());
    // a black capture (no composition): one warning, nothing gates
    let c = pixel_checks(&image(w, |_, _| Some(0)), w, &region(), true, BD);
    assert_eq!(c.len(), 1);
    assert!(!c[0].pass && !c[0].gating && c[0].detail.contains("capture unavailable"));
    assert!(passed(&c));
}

#[test]
fn ws2_placed_again_burst_and_game_front() {
    assert!(placed_again(0).pass && placed_again(1).pass && !placed_again(2).pass);
    assert!(burst(50, 50).pass && burst(57, 50).pass && !burst(49, 50).pass);
    assert!(game_keeps_front(true, "the decoy").pass);
    let k = game_keeps_front(false, "window 'menu'");
    assert!(!k.pass && k.gating && k.detail.contains("menu"));
}

#[test]
fn ws2_stable_needs_three_equal_samples() {
    let r = Some(RIGHT);
    assert!(stable(&[r, r, r]).pass);
    assert!(!stable(&[r, r]).pass);
    assert!(!stable(&[r, Some(Rect::new(1000, 400, 136, 160)), r]).pass);
    // settling once is fine: the last three agree
    let moved = Some(Rect::new(1000, 401, 128, 160));
    assert!(stable(&[r, moved, moved, moved]).pass);
    assert!(!stable(&[r, moved, r, moved, r]).pass);
}

#[test]
fn ws2_poll_until_stops_when_done_or_at_the_deadline() {
    let t = Cell::new(0u64);
    let now = || t.get();
    let sleep = |ms: u64| t.set(t.get() + ms);
    let mut n = 0;
    let (done, v, ms) = poll_until(&now, &sleep, 1000, 50, || {
        n += 1;
        (n == 4, n)
    });
    assert!(done && v == 4 && ms == 150);
    t.set(0);
    let (done, _, ms) = poll_until(&now, &sleep, 300, 50, || (false, ()));
    assert!(!done && ms == 300);
}

#[test]
fn ws2_watchdog_reports_a_stopped_timer_and_a_stuck_step() {
    let mut w = Watch::default();
    w.start_step("bubble-open", 0);
    assert_eq!(watchdog_verdict(&mut w, 100, 1), None);
    assert_eq!(watchdog_verdict(&mut w, 2_000, 30), None);
    // the timer stops ticking
    let why = watchdog_verdict(&mut w, 2_000 + HEARTBEAT_STALL_MS + 1, 30).unwrap();
    assert!(why.starts_with("hang at bubble-open") && why.contains("timer"));
    // a step past its deadline and grace while the timer ticks
    let mut w = Watch::default();
    w.start_step("close", 0);
    let mut beat = 0;
    let mut t = 0;
    let why = loop {
        t += 100;
        beat += 1;
        if let Some(why) = watchdog_verdict(&mut w, t, beat) {
            break why;
        }
    };
    assert!(why.starts_with("hang at close") && why.contains("not finished"));
    assert_eq!(t, STEP_MS + STEP_GRACE_MS + 100);
    // the first step has its longer deadline
    let mut w = Watch::default();
    w.start_step("startup", 0);
    assert_eq!(watchdog_verdict(&mut w, FIRST_STEP_MS, 1), None);
}

#[test]
fn ws2_report_json_and_fault_expectations() {
    let mut r = Report {
        foreground: "decoy".into(),
        ..Report::default()
    };
    r.record(StepRecord {
        name: "startup".into(),
        pass: true,
        ms: 900,
        checks: vec![Check {
            name: "capture".into(),
            pass: true,
            gating: false,
            detail: "100%".into(),
        }],
    });
    assert_eq!(r.exit_code(), 0);
    let j = r.to_json();
    assert_eq!(j["pass"], true);
    assert_eq!(j["pixels"], "ran");
    assert_eq!(j["steps"][0]["name"], "startup");
    // a failed step ends with its failed checks as the reason
    let mut o = good_obs();
    o.ex_style |= WS_EX_LAYERED;
    r.record(StepRecord {
        name: FAULT_STEP.into(),
        pass: false,
        ms: 50,
        checks: checks(&o, &expected()),
    });
    assert_eq!(r.exit_code(), 1);
    let j = r.to_json();
    assert_eq!(j["failed_step"], FAULT_STEP);
    assert!(fault_run_ok(Fault::Layered, &j).is_ok());
    assert!(fault_run_ok(Fault::TaoFlag, &j).is_err());
    // a hang
    let mut h = Report::default();
    h.fail(
        FAULT_STEP,
        "hang at fault: the timer has not ticked for 3100 ms",
    );
    assert!(fault_run_ok(Fault::Hang, &h.to_json()).is_ok());
    let mut v = Report::default();
    let mut o = good_obs();
    o.visible = false;
    v.record(StepRecord {
        name: FAULT_STEP.into(),
        pass: false,
        ms: 50,
        checks: checks(&o, &expected()),
    });
    assert!(fault_run_ok(Fault::TaoFlag, &v.to_json()).is_ok());
    // a run that failed elsewhere does not count as the fault
    let mut e = Report::default();
    e.fail("startup", "hang at startup");
    assert!(fault_run_ok(Fault::Hang, &e.to_json()).is_err());
    assert_eq!(Report::default().to_json()["pixels"], "capture unavailable");
}

fn other() -> ForegroundWindow {
    ForegroundWindow {
        title: "Untitled - Notepad".into(),
        process_image: "notepad.exe".into(),
    }
}

#[test]
fn ws2_the_wrapper_calls_the_real_platform_and_rewrites_only_when_forced() {
    let control = Arc::new(FrontControl::default());
    // the real game in front: seen, nothing injected
    let p = SmokePlatform {
        inner: Box::new(FakePlatform::with_game("")),
        control: control.clone(),
    };
    let f = p.front();
    assert_eq!(f.window.unwrap().title, "Path of Exile 2");
    assert!(control.real_game_seen() && !control.injected());
    // another program: the real answer unless forced
    let control = Arc::new(FrontControl::default());
    let mut fake = FakePlatform::with_game("");
    fake.foreground = Some(other());
    let p = SmokePlatform {
        inner: Box::new(fake),
        control: control.clone(),
    };
    assert_eq!(p.front().window, Some(other()));
    control.set(Force::Game);
    let f = p.front();
    assert_eq!(
        appraiser_shell::game::classify(f.window.as_ref()),
        appraiser_shell::game::GameState::Poe2
    );
    assert!(control.injected() && !control.real_game_seen());
    control.set(Force::Other);
    let f = p.front();
    assert!(!f.own);
    assert_eq!(
        appraiser_shell::game::classify(f.window.as_ref()),
        appraiser_shell::game::GameState::Other
    );
    // an own window in front is never replaced by the injected game
    let control = Arc::new(FrontControl::default());
    let mut fake = FakePlatform::with_game("");
    fake.foreground = None;
    fake.own_in_front = true;
    let p = SmokePlatform {
        inner: Box::new(fake),
        control: control.clone(),
    };
    control.set(Force::Game);
    let f = p.front();
    assert!(f.own && f.window.is_none() && !control.injected());
    // the rest is the real platform's
    assert_eq!(
        p.spirit_capable(),
        FakePlatform::with_game("").spirit_capable()
    );
    assert_eq!(p.cursor(), FakePlatform::with_game("").cursor());
}

#[test]
fn ws5_no_request_and_folders_under_the_smoke_folder() {
    let run = read("crates/appraiser-app/src/smoke_run.rs");
    for want in [
        "out.join(\"settings\")",
        "out.join(\"cache\")",
        "out.join(\"data\")",
        "out.join(\"webview\")",
        "update_check: false",
    ] {
        assert!(run.contains(want), "{want}");
    }
    assert!(!run.contains("APPDATA") && !run.contains("LOCALAPPDATA"));
    let main = read("crates/appraiser-app/src/main.rs");
    assert!(main.contains("the smoke test makes no request"));
    assert!(
        main.contains(".filter(|_| !quiet)"),
        "no engine in a smoke run"
    );
}

#[test]
fn rp7_the_reward_step_reads_the_decoys_panel() {
    use appraiser_app::reward::Reward;
    let s = steps(None);
    let i = s
        .iter()
        .position(|x| *x == "reward")
        .expect("a reward step");
    assert_eq!(s[i - 1], "error-bubble");
    assert_eq!(s[i + 1], "close");
    // the panel lies left of 40% of a 1024-wide runner screen, clear of every anchor's spirit
    let (left, top, step, size) = REWARD_PANEL_AT;
    assert!(left >= 0 && f64::from(left + 300) < 1024.0 * 0.4);
    let bottom = top + step * REWARD_PANEL.len() as i32 + size;
    assert!(
        top > 16 + 150 + 12 && bottom < 768 - 16 - 150 - 12,
        "clear of the corner spirits"
    );
    // the checks: the rows as drawn, each matched; prices reported only
    let intl = appraiser_data::testpack::static_entries("intl");
    let lines: Vec<appraiser_core::reward::OcrLine> = REWARD_PANEL
        .iter()
        .enumerate()
        .map(|(i, (q, n))| appraiser_core::reward::OcrLine {
            text: format!("{q}x {n}"),
            left: 40.0,
            top: 300.0 + 48.0 * i as f64,
            width: 200.0,
            height: 32.0,
        })
        .collect();
    let mut r = Reward::scanning(1, "exalted");
    r.read(
        &lines,
        900.0,
        &intl,
        &intl,
        appraiser_app::reward::Prices::NoRealm,
    );
    let cs = reward_checks(Some(&r));
    assert!(passed(&cs), "{cs:?}");
    let mut wrong = Reward::scanning(1, "exalted");
    wrong.read(
        &lines[..2],
        900.0,
        &intl,
        &intl,
        appraiser_app::reward::Prices::NoRealm,
    );
    assert!(!passed(&reward_checks(Some(&wrong))));
    assert!(!passed(&reward_checks(None)));
    // the decoy draws it, and the run gates on it
    let run = read("crates/appraiser-app/src/smoke_run.rs");
    assert!(run.contains("appraiser_smoke::set_panel(") && run.contains("reward_checks("));
    assert!(
        run.contains("hotkey_slot_pressed(HotkeySlot::Reward)"),
        "the key's own path"
    );
}
