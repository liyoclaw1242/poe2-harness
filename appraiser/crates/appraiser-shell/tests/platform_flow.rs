//! SH1–SH8, KP1–KP3, OV1, OV3 with the fake platform and clock.

use appraiser_shell::capture::*;
use appraiser_shell::fake::{FakeClock, FakePlatform};
use appraiser_shell::game::*;
use appraiser_shell::hotkeys::*;
use appraiser_shell::keyplan::*;
use appraiser_shell::overlay::*;
use appraiser_shell::platform::*;

const ITEM: &str =
    "Item Class: Rings\nRarity: Rare\nGloom Loop\nSapphire Ring\n--------\n+52 to maximum Life\n";

fn fg(title: &str, image: &str) -> Option<ForegroundWindow> {
    Some(ForegroundWindow {
        title: title.into(),
        process_image: image.into(),
    })
}

fn hk() -> Hotkey {
    Hotkey {
        ctrl: true,
        alt: false,
        shift: false,
        key: "D".into(),
    }
}

#[test]
fn sh1_game_detection_by_image_and_title_only() {
    for image in POE_PROCESSES {
        assert_eq!(
            classify(fg("Path of Exile 2", image).as_ref()),
            GameState::Poe2,
            "{image}"
        );
        assert_eq!(
            classify(fg("Path of Exile 2", &image.to_uppercase()).as_ref()),
            GameState::Poe2,
            "case-insensitive"
        );
    }
    assert_eq!(
        classify(fg("Path of Exile", "PathOfExile_x64.exe").as_ref()),
        GameState::Poe1
    );
    assert_eq!(
        classify(fg("Path of Exile 2", "notepad.exe").as_ref()),
        GameState::Other
    );
    assert_eq!(
        classify(fg("Path of Exile 2 - Wiki", "PathOfExile.exe").as_ref()),
        GameState::Other
    );
    assert_eq!(classify(None), GameState::Other);
}

#[test]
fn sh2_hotkey_only_while_the_game_is_in_front() {
    assert_eq!(FOREGROUND_CHECK_MS, 250);
    let mut p = FakePlatform::with_game(ITEM);
    let mut g = HotkeyGuard::new(hk());
    assert_eq!(g.tick(&mut p), HotkeyChange::Registered);
    assert_eq!(p.registered, Some(hk()));
    assert_eq!(g.tick(&mut p), HotkeyChange::Unchanged, "no re-register");
    p.own_in_front = true;
    p.foreground = fg("appraiser", "appraiser-tray.exe");
    assert_eq!(
        g.tick(&mut p),
        HotkeyChange::Unchanged,
        "the app's own panel does not unregister"
    );
    p.own_in_front = false;
    p.foreground = fg("Mozilla Firefox", "firefox.exe");
    assert_eq!(
        g.tick(&mut p),
        HotkeyChange::Unregistered,
        "within one tick"
    );
    assert!(p.registered.is_none() && !g.is_registered());
    assert_eq!((p.register_calls, p.unregister_calls), (1, 1));
}

#[test]
fn sh3_one_capture_one_send_one_read_clipboard_restored() {
    let mut p = FakePlatform::with_game(ITEM);
    p.held = Modifiers {
        ctrl: true,
        alt: false,
        shift: false,
    };
    let clock = FakeClock::new(1_000);
    let c = Capture::new();
    let out = c.press(&mut p, &clock, CopyMode::Plain);
    assert_eq!(out, CaptureOutcome::Item(ITEM.to_string()));
    assert_eq!(p.key_sends(), 1);
    assert_eq!(p.text_reads, 1);
    assert_eq!(p.remembers, 1);
    assert_eq!(p.sent[0], key_plan(p.held, CopyMode::Plain));
    assert_eq!(
        p.text_writes,
        vec!["user text".to_string()],
        "previous text put back"
    );
    assert_eq!(p.clipboard.as_deref(), Some("user text"));
}

#[test]
fn sh3_nothing_outside_the_game_or_while_busy() {
    let mut p = FakePlatform::with_game(ITEM);
    p.foreground = fg("Mozilla Firefox", "firefox.exe");
    let clock = FakeClock::new(0);
    let c = Capture::new();
    assert_eq!(
        c.press(&mut p, &clock, CopyMode::Plain),
        CaptureOutcome::NotInGame
    );
    let mut q = FakePlatform::with_game(ITEM);
    let guard = c.begin().expect("first begin");
    assert_eq!(
        c.press(&mut q, &clock, CopyMode::Plain),
        CaptureOutcome::Busy,
        "a second press is dropped"
    );
    drop(guard);
    assert_eq!(
        (p.key_sends(), p.text_reads, q.key_sends(), q.text_reads),
        (0, 0, 0, 0)
    );
    assert!(
        matches!(
            c.press(&mut q, &clock, CopyMode::Plain),
            CaptureOutcome::Item(_)
        ),
        "free again"
    );
}

#[test]
fn sh4_timeout_reads_nothing_and_leaves_the_clipboard() {
    assert_eq!((SEQUENCE_POLL_MS, SEQUENCE_TIMEOUT_MS), (10, 300));
    let mut p = FakePlatform::with_game(ITEM);
    p.copy_after_checks = None;
    let clock = FakeClock::new(5_000);
    let out = Capture::new().press(&mut p, &clock, CopyMode::Plain);
    assert_eq!(out, CaptureOutcome::NoItem);
    assert_eq!((p.key_sends(), p.text_reads), (1, 0), "no retry, no read");
    assert!(p.text_writes.is_empty(), "clipboard left as it was");
    assert!(
        clock.now_ms() - 5_000 >= 300 && clock.now_ms() - 5_000 <= 320,
        "{}",
        clock.now_ms()
    );
    assert!(p.sequence_checks.get() >= 30 && p.sequence_checks.get() <= 32);
    assert!(NO_ITEM_TEXT.contains("No item"));
}

#[test]
fn sh5_non_item_text_is_discarded() {
    let mut p = FakePlatform::with_game("a private note, not an item");
    let out = Capture::new().press(&mut p, &FakeClock::new(0), CopyMode::Plain);
    assert_eq!(out, CaptureOutcome::NotAnItem);
    let mut z = FakePlatform::with_game("物品種類: 戒指\n稀有度: 稀有\n測試\n藍玉戒指\n");
    assert!(matches!(
        Capture::new().press(&mut z, &FakeClock::new(0), CopyMode::Plain),
        CaptureOutcome::Item(_)
    ));
}

#[test]
fn sh7_advanced_mode_sends_ctrl_alt_c() {
    let mut p = FakePlatform::with_game(ITEM);
    p.held = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    Capture::new().press(&mut p, &FakeClock::new(0), CopyMode::Advanced);
    assert_eq!(
        p.sent[0],
        vec![
            KeyEvent::down(Key::Alt),
            KeyEvent::down(Key::C),
            KeyEvent::up(Key::C),
            KeyEvent::up(Key::Alt)
        ]
    );
}

fn m(ctrl: bool, alt: bool, shift: bool) -> Modifiers {
    Modifiers { ctrl, alt, shift }
}

#[test]
fn kp2_table() {
    use Key::*;
    let d = KeyEvent::down;
    let u = KeyEvent::up;
    let cases = [
        (m(true, false, false), CopyMode::Plain, vec![d(C), u(C)]),
        (
            m(true, false, false),
            CopyMode::Advanced,
            vec![d(Alt), d(C), u(C), u(Alt)],
        ),
        (
            m(true, true, false),
            CopyMode::Plain,
            vec![u(Alt), d(C), u(C), d(Alt)],
        ),
        (m(true, true, false), CopyMode::Advanced, vec![d(C), u(C)]),
        (
            m(true, false, true),
            CopyMode::Plain,
            vec![u(Shift), d(C), u(C), d(Shift)],
        ),
        (
            m(false, false, false),
            CopyMode::Plain,
            vec![d(Ctrl), d(C), u(C), u(Ctrl)],
        ),
    ];
    for (held, mode, want) in cases {
        assert_eq!(key_plan(held, mode), want, "{held:?} {mode:?}");
    }
}

#[test]
fn kp3_plan_limits_over_all_inputs() {
    for bits in 0..8u8 {
        for mode in [CopyMode::Plain, CopyMode::Advanced] {
            let plan = key_plan(m(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0), mode);
            assert!(!plan.is_empty() && plan.len() <= MAX_PLAN, "{plan:?}");
            assert_eq!(plan.iter().filter(|e| e.key == Key::C && e.down).count(), 1);
        }
    }
}

#[test]
fn sh8_no_hotkey_event_means_no_send_and_no_read() {
    let mut p = FakePlatform::with_game(ITEM);
    let clock = FakeClock::new(0);
    let mut g = HotkeyGuard::new(hk());
    let mut o = Overlay::default();
    o.open(Rect::new(100, 100, 300, 200));
    while clock.now_ms() < 60_000 {
        g.tick(&mut p);
        o.tick(p.modifiers().ctrl, p.cursor());
        clock.sleep_ms(50);
    }
    assert_eq!((p.key_sends(), p.text_reads, p.remembers), (0, 0, 0));
    assert!(
        g.is_registered() && p.register_calls == 1,
        "the timers ran: the hotkey was registered once"
    );
}

#[test]
fn ov1_placement_corners_and_negative_monitor() {
    let work = Rect::new(0, 0, 1920, 1040);
    assert_eq!(
        place(Point { x: 100, y: 100 }, 400, 300, work),
        Rect::new(112, 112, 400, 300)
    );
    assert_eq!(
        place(Point { x: 1900, y: 100 }, 400, 300, work),
        Rect::new(1520, 112, 400, 300),
        "right edge"
    );
    assert_eq!(
        place(Point { x: 100, y: 1030 }, 400, 300, work),
        Rect::new(112, 740, 400, 300),
        "bottom edge"
    );
    assert_eq!(
        place(Point { x: 1910, y: 1030 }, 400, 300, work),
        Rect::new(1520, 740, 400, 300),
        "bottom-right"
    );
    assert_eq!(
        place(Point { x: 0, y: 0 }, 400, 300, work),
        Rect::new(12, 12, 400, 300),
        "top-left"
    );
    let left = Rect::new(-1280, -200, 1280, 1024);
    assert_eq!(
        place(Point { x: -50, y: -190 }, 400, 300, left),
        Rect::new(-400, -178, 400, 300),
        "second monitor"
    );
}

#[test]
fn ov3_closes_on_ctrl_up_and_cursor_outside_only() {
    assert_eq!(OPEN_CHECK_MS, 50);
    let mut o = Overlay::default();
    let r = Rect::new(100, 100, 300, 200);
    assert_eq!(o.open(r), None);
    let inside = Point { x: 150, y: 150 };
    let outside = Point { x: 50, y: 50 };
    assert_eq!(o.tick(true, outside), None, "Ctrl held");
    assert_eq!(o.tick(false, inside), None, "cursor inside");
    assert_eq!(
        o.tick(false, outside),
        Some(CloseReason::CtrlReleasedOutside)
    );
    assert!(!o.is_open());
    assert_eq!(o.tick(false, outside), None, "checks stop when closed");
    o.open(r);
    assert_eq!(
        o.open(Rect::new(0, 0, 10, 10)),
        Some(CloseReason::Replaced),
        "a new capture replaces it"
    );
    assert_eq!(o.close(), Some(CloseReason::CloseButton));
}
