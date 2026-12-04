//! The spirit (docs/research/2026-12-04-appraiser-spirit.md) in the shell: SP5 (visibility and
//! position), SP6 (the cursor check and size reports), SP8 (the linger rule), SP9 (the pause
//! timer) and SP11 (the three settings).

use appraiser_shell::overlay::PanelMode;
use appraiser_shell::patch::apply_patch;
use appraiser_shell::platform::{Point, Rect};
use appraiser_shell::settings::{self, Settings};
use appraiser_shell::spirit::*;
use serde_json::json;
use std::path::{Path, PathBuf};

const FHD: Rect = Rect {
    left: 0,
    top: 0,
    right: 1920,
    bottom: 1040,
};
const QHD: Rect = Rect {
    left: 1920,
    top: 0,
    right: 4480,
    bottom: 1400,
};

fn inside(r: Rect, work: Rect) -> bool {
    r.left >= work.left && r.top >= work.top && r.right <= work.right && r.bottom <= work.bottom
}

#[test]
fn sp5_presenter_is_the_spirit_only_in_windows_overlay_mode() {
    assert_eq!(
        Presenter::choose(true, PanelMode::Overlay),
        Presenter::Spirit
    );
    assert_eq!(Presenter::choose(true, PanelMode::Window), Presenter::Panel);
    assert_eq!(
        Presenter::choose(false, PanelMode::Overlay),
        Presenter::Panel
    );
    assert_eq!(
        Presenter::choose(false, PanelMode::Window),
        Presenter::Panel
    );
}

#[test]
fn sp5_five_anchors_inside_the_work_area_at_both_sizes_and_scales() {
    for work in [FHD, QHD] {
        for scale in [1.0, 1.5] {
            for a in ANCHORS {
                let anchor = Anchor::parse(a);
                assert_eq!(anchor.name(), a);
                let s = spirit_rect(anchor, work, scale);
                assert!(inside(s, work), "{a} {scale} {s:?}");
                assert_eq!(s.width(), (f64::from(SPIRIT_W) * scale).round() as i32);
                let e = (f64::from(EDGE) * scale).round() as i32;
                match anchor {
                    Anchor::Tl => assert_eq!((s.left, s.top), (work.left + e, work.top + e)),
                    Anchor::Tr => assert_eq!((s.right, s.top), (work.right - e, work.top + e)),
                    Anchor::Bl => {
                        assert_eq!((s.left, s.bottom), (work.left + e, work.bottom - e))
                    }
                    Anchor::Br => {
                        assert_eq!((s.right, s.bottom), (work.right - e, work.bottom - e))
                    }
                    Anchor::Rm => {
                        assert_eq!(s.right, work.right - e);
                        let mid = work.top + work.height() / 2;
                        assert!((s.top + s.height() / 2 - mid).abs() <= 1, "{s:?}");
                    }
                }
                // the bubble, collapsed and as Details, grows toward the centre and stays inside
                for bubble in [(420, 160), (420, 560), (360, 900)] {
                    let l = layout(anchor, work, scale, Some(bubble));
                    assert!(inside(l.window, work), "{a} {scale} {bubble:?} {l:?}");
                    let b = l.bubble.unwrap();
                    assert!(inside(b, l.window) && inside(l.spirit, l.window));
                    if anchor.right() {
                        assert!(b.right <= l.spirit.left, "{a}: bubble left of the spirit");
                        assert_eq!(l.window.right, l.spirit.right);
                    } else {
                        assert!(b.left >= l.spirit.right, "{a}: bubble right of the spirit");
                        assert_eq!(l.window.left, l.spirit.left);
                    }
                    match anchor {
                        Anchor::Tl | Anchor::Tr => assert_eq!(l.window.top, l.spirit.top),
                        Anchor::Bl | Anchor::Br => {
                            assert_eq!(l.window.bottom, l.spirit.bottom)
                        }
                        Anchor::Rm => {}
                    }
                    // the spirit stays where it was when nothing had to be clamped
                    if l.window.height() < work.height() - 2 * EDGE {
                        assert_eq!(l.spirit, s, "{a} {scale} {bubble:?}");
                    }
                }
            }
        }
    }
    // Details taller than a short work area is clamped into it
    let short = Rect::new(0, 0, 1280, 500);
    let l = layout(Anchor::Rm, short, 1.0, Some((420, 560)));
    assert!(inside(l.window, short), "{l:?}");
}

#[test]
fn sp5_visible_with_the_game_or_an_own_window_hidden_otherwise() {
    let mut s = Spirit::new(Anchor::Rm, 6, FHD, 0);
    assert!(!s.is_visible(), "hidden before the first check");
    assert!(!s.note_foreground(Front::Other, 0));
    assert!(
        s.note_foreground(Front::Game, 250),
        "the game comes to the front"
    );
    assert!(s.is_visible());
    assert!(
        !s.note_foreground(Front::Own, 500),
        "an own window keeps it"
    );
    assert!(s.is_visible());
    assert!(
        !s.note_foreground(Front::Other, 750),
        "one check with another program in front is a blip"
    );
    assert!(s.is_visible());
    assert!(
        s.note_foreground(Front::Other, 1000),
        "a second check in a row hides it"
    );
    assert!(!s.is_visible());
    // an own window in front shows it (the paste window outside the game: finding 1)
    assert!(s.note_foreground(Front::Own, 1100));
    assert!(s.is_visible());
    // a bubble opening shows it at once, whatever is in front
    s.note_foreground(Front::Other, 1250);
    s.note_foreground(Front::Other, 1275);
    assert!(!s.is_visible());
    s.open_at(FHD, 1300);
    assert!(s.is_visible(), "a bubble opens: the spirit shows");
    assert!(!s.paused(1300 + PAUSE_AFTER_MS - 1), "and wakes");
}

#[test]
fn sp6_clicks_pass_through_except_over_the_spirit_or_the_bubble() {
    let mut s = Spirit::new(Anchor::Br, 6, FHD, 0);
    s.note_foreground(Front::Game, 0);
    assert!(s.ignores_cursor(), "clicks pass through at start");
    let l = s.layout(Some((420, 160)));
    let over_spirit = Point {
        x: l.spirit.left + 10,
        y: l.spirit.top + 10,
    };
    let b = l.bubble.unwrap();
    let over_bubble = Point {
        x: b.left + 5,
        y: b.bottom - 5,
    };
    // inside the window but over neither part: the transparent corner above the spirit (the
    // bubble is the taller part here)
    assert!(b.height() > l.spirit.height());
    let gap = Point {
        x: l.spirit.left + 5,
        y: l.window.top + 2,
    };
    assert!(l.window.contains(gap) && !l.hit(gap), "{l:?}");
    let away = Point { x: 10, y: 10 };
    assert_eq!(s.cursor_tick(away, &l), None, "already ignoring");
    assert_eq!(s.cursor_tick(over_spirit, &l), Some(false));
    assert_eq!(s.cursor_tick(over_bubble, &l), None, "still over a part");
    assert_eq!(s.cursor_tick(gap, &l), Some(true));
    assert_eq!(s.cursor_tick(over_bubble, &l), Some(false));
    assert_eq!(s.cursor_tick(away, &l), Some(true));
    // hidden: no change at all
    s.note_foreground(Front::Other, 100);
    s.note_foreground(Front::Other, 350);
    assert_eq!(s.cursor_tick(over_spirit, &l), None);
}

#[test]
fn sp6_size_reports_are_range_checked() {
    let mut s = Spirit::new(Anchor::Rm, 6, FHD, 0);
    for (w, h, sc) in [
        (f64::NAN, 100.0, 1.0),
        (420.0, f64::INFINITY, 1.0),
        (100.0, 100.0, 1.0),
        (900.0, 100.0, 1.0),
        (420.0, 10.0, 1.0),
        (420.0, 5000.0, 1.0),
        (420.0, 100.0, 0.0),
        (420.0, 100.0, 9.0),
        (0.0, 0.0, 99.0),
        (0.0, 100.0, 1.0),
    ] {
        assert!(s.report_size(w, h, sc).is_err(), "{w} {h} {sc}");
    }
    assert_eq!(s.bubble_size(420, 560), (420, BUBBLE_DEFAULT_H));
    s.report_size(420.0, 132.4, 1.5).unwrap();
    assert_eq!(s.scale, 1.5);
    assert_eq!(s.bubble_size(420, 560), (420, 132));
    s.report_size(0.0, 0.0, 1.25).unwrap();
    assert_eq!(s.scale, 1.25, "0 × 0 reports the scale alone");
    assert_eq!(s.bubble_size(420, 560), (420, 132));
    s.expanded = true;
    assert_eq!(
        s.bubble_size(420, 560),
        (420, 560),
        "Details: the panel height"
    );
    s.open_at(QHD, 0);
    assert!(!s.expanded, "a new capture starts collapsed");
    assert_eq!(s.work, QHD, "on the monitor of the capture");
    assert_eq!(s.bubble_size(420, 560), (420, BUBBLE_DEFAULT_H));
}

#[test]
fn sp8_linger_closes_after_n_seconds_with_ctrl_up_and_the_cursor_away() {
    let mut s = Spirit::new(Anchor::Rm, 6, FHD, 0);
    s.note_foreground(Front::Game, 0);
    let l = s.layout(Some((420, 160)));
    let away = Point { x: 10, y: 10 };
    let over = Point {
        x: l.spirit.left + 5,
        y: l.spirit.top + 5,
    };
    assert!(!s.linger_tick(true, away, &l, 0), "Ctrl held");
    assert!(!s.linger_tick(false, away, &l, 1000), "the clock starts");
    assert!(!s.linger_tick(false, away, &l, 6999));
    assert!(s.linger_tick(false, away, &l, 7000), "6 s later");
    // the cursor coming back restarts the clock
    let mut s = Spirit::new(Anchor::Rm, 6, FHD, 0);
    assert!(!s.linger_tick(false, away, &l, 0));
    assert!(!s.linger_tick(false, over, &l, 5000));
    assert!(!s.linger_tick(false, away, &l, 5050));
    assert!(!s.linger_tick(false, away, &l, 11000));
    assert!(s.linger_tick(false, away, &l, 11050));
    // 0 keeps it until closed
    let mut s = Spirit::new(Anchor::Rm, 0, FHD, 0);
    assert!(!s.linger_tick(false, away, &l, 0));
    assert!(!s.linger_tick(false, away, &l, 10_000_000));
    // a skipped check (locked or focused) restarts the clock (finding 8)
    let mut s = Spirit::new(Anchor::Rm, 6, FHD, 0);
    assert!(!s.linger_tick(false, away, &l, 0));
    assert!(!s.linger_tick(false, away, &l, 5000));
    s.reset_linger();
    assert!(
        !s.linger_tick(false, away, &l, 6500),
        "the clock started again"
    );
    assert!(!s.linger_tick(false, away, &l, 12_499));
    assert!(s.linger_tick(false, away, &l, 12_500));
    // the range is capped at 60 s
    s.set_linger_s(600);
    assert_eq!(s.linger_ms, 60_000);
}

#[test]
fn sp9_paused_after_twenty_idle_seconds_and_while_hidden() {
    let mut s = Spirit::new(Anchor::Rm, 6, FHD, 0);
    assert!(s.paused(0), "hidden");
    s.note_foreground(Front::Game, 1000);
    assert!(!s.paused(1000));
    assert!(!s.paused(1000 + PAUSE_AFTER_MS - 1));
    assert!(s.paused(1000 + PAUSE_AFTER_MS));
    s.note_look(Look::Busy, 30_000);
    assert!(!s.paused(90_000), "busy never pauses");
    s.note_look(Look::Idle, 90_000);
    assert!(!s.paused(100_000));
    assert!(s.paused(110_000));
    s.note_look(Look::Attention, 120_000);
    assert!(!s.paused(200_000), "attention never pauses");
    s.note_foreground(Front::Other, 199_750);
    s.note_foreground(Front::Other, 200_000);
    assert!(s.paused(200_001), "hidden");
}

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("spirit-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn sp11_the_three_settings_validate_and_round_trip() {
    let s = Settings::default();
    assert_eq!(s.spirit_anchor, "rm", "owner D2");
    assert_eq!(s.spirit_motion, "calm");
    assert_eq!(s.spirit_linger_s, 6, "owner D3");
    let stored = std::collections::BTreeMap::new();
    for bad in [
        json!({"spirit_anchor": "center"}),
        json!({"spirit_anchor": 1}),
        json!({"spirit_motion": "full"}),
        json!({"spirit_linger_s": 61}),
        json!({"spirit_linger_s": -1}),
        json!({"spirit_linger_s": 1.5}),
        json!({"spirit_linger_s": "6"}),
        json!({"presenter": "panel"}),
    ] {
        assert!(apply_patch(&s, &bad, &stored).is_err(), "{bad}");
    }
    let a = apply_patch(
        &s,
        &json!({"spirit_anchor": "tl", "spirit_motion": "off", "spirit_linger_s": 0}),
        &stored,
    )
    .unwrap();
    assert_eq!(
        (
            a.settings.spirit_anchor.as_str(),
            a.settings.spirit_motion.as_str(),
            a.settings.spirit_linger_s
        ),
        ("tl", "off", 0)
    );
    assert!(a.restart.is_empty(), "they apply at once");
    let dir = tmp("roundtrip");
    settings::save(&dir, &a.settings).unwrap();
    let back = settings::load(&dir);
    assert_eq!(back.settings, a.settings);
    assert!(back.warnings.is_empty());
    // a hand-edited value falls back with a note; an old file's `presenter` key is accepted and
    // ignored (no such setting exists)
    let dir = tmp("fallback");
    std::fs::write(
        dir.join(settings::SETTINGS_FILE),
        json!({"spirit_anchor": "middle", "spirit_motion": "wild", "spirit_linger_s": 999, "presenter": "panel"})
            .to_string(),
    )
    .unwrap();
    let l = settings::load(&dir);
    assert_eq!(l.settings.spirit_anchor, "rm");
    assert_eq!(l.settings.spirit_motion, "calm");
    assert_eq!(l.settings.spirit_linger_s, 6);
    assert_eq!(l.warnings.len(), 3, "{:?}", l.warnings);
    assert!(l.messages.iter().all(|m| m.key == "warn.setting_fallback"));
}

/// Windows fix 4 (owner's 0.3.0 log: hidden and shown every few seconds without switching
/// windows): an unknown foreground keeps the spirit as it is, a one-check blip of another
/// window does not hide it, two checks in a row do; the game or an own window in between
/// starts the count again.
#[test]
fn winfix4_foreground_blips_and_unknown_do_not_hide() {
    let mut s = Spirit::new(Anchor::Rm, 6, FHD, 0);
    assert!(s.note_foreground(Front::Game, 0));
    for t in [250, 500, 750, 1000] {
        assert!(!s.note_foreground(Front::Unknown, t), "unknown keeps it");
        assert!(s.is_visible());
    }
    assert!(!s.note_foreground(Front::Other, 1250));
    assert!(!s.note_foreground(Front::Game, 1500));
    assert!(
        !s.note_foreground(Front::Other, 1750),
        "the count started again"
    );
    assert!(
        !s.note_foreground(Front::Unknown, 2000),
        "unknown neither counts nor resets"
    );
    assert!(
        s.note_foreground(Front::Other, 2250),
        "two checks with another program"
    );
    assert!(!s.is_visible());
    // hidden, an unknown foreground keeps it hidden too
    assert!(!s.note_foreground(Front::Unknown, 2500));
    assert!(!s.is_visible());
    assert_eq!(HIDE_AFTER_POLLS, 2);
    // the log names a file, never a folder
    assert_eq!(
        image_file_name(r"C:\Users\someone\explorer.exe"),
        "explorer.exe"
    );
    assert_eq!(image_file_name("explorer.exe"), "explorer.exe");
}

/// Windows fix 5 (a hang: reading an own window's title sends our main thread a message while
/// the reader holds the state lock): an own window's title is never read; others are read with
/// InternalGetWindowText, which sends no message. A new bubble also clears the away count.
#[test]
fn winfix5_own_window_titles_are_never_read() {
    assert!(!appraiser_shell::game::reads_title(42, 42), "own process");
    assert!(appraiser_shell::game::reads_title(7, 42), "another process");
    let win = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../appraiser-win/src/platform.rs"),
    )
    .unwrap();
    assert!(!win.contains("GetWindowTextW"));
    let fg = win.split("fn foreground(&self)").nth(1).unwrap();
    assert!(fg.contains("appraiser_shell::game::reads_title(pid, me)"));
    assert!(fg.contains("InternalGetWindowText(hwnd, &mut buf)"));
    // a bubble opening clears a half-counted hide
    let mut s = Spirit::new(Anchor::Rm, 6, FHD, 0);
    s.note_foreground(Front::Game, 0);
    s.note_foreground(Front::Other, 250);
    s.open_at(FHD, 300);
    assert!(
        !s.note_foreground(Front::Other, 500),
        "the count started again"
    );
    assert!(s.is_visible());
}
