//! Phase 4 in the shell: RB (settings patches and chords), LK (locked panel, window mode), FT
//! (focus toggle), LG (log), RA3 (background file), LH (localhost server), W4-2 / LH10 (opener).

use appraiser_shell::background::{load_background, Background, MAX_BACKGROUND_BYTES};
use appraiser_shell::capture::{Capture, CaptureOutcome};
use appraiser_shell::fake::{FakeClock, FakePlatform};
use appraiser_shell::focus::{Focus, FocusEffect, FocusState};
use appraiser_shell::hotkeys::{HotkeySet, HotkeySlot};
use appraiser_shell::keyplan::CopyMode;
use appraiser_shell::localhost::{LocalServer, SettingsApi, LOCAL_CSP};
use appraiser_shell::log::{Log, LogCategory, LogLevel, MAX_RING};
use appraiser_shell::opener::{folder_openable, set_local_page, url_openable};
use appraiser_shell::overlay::{CloseReason, Overlay, PanelMode};
use appraiser_shell::patch::{apply_patch, commit};
use appraiser_shell::platform::*;
use appraiser_shell::settings::{self, key_names, parse_hotkey, Settings};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p4-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn leagues() -> BTreeMap<String, Vec<String>> {
    let mut m = BTreeMap::new();
    m.insert(
        "intl".into(),
        vec!["Standard".into(), "Runes of Aldur".into()],
    );
    m.insert("tw".into(), vec!["標準模式".into()]);
    m
}

// ---------------------------------------------------------------- RB

#[test]
fn rb1_patch_fields_and_validation() {
    let s = Settings::default();
    let a = apply_patch(&s, &json!({"tolerance": 25}), &leagues()).unwrap();
    assert_eq!(a.settings.tolerance, 25);
    assert_eq!(a.changed, vec!["tolerance".to_string()]);
    assert!(a.restart.is_empty());
    let a = apply_patch(
        &s,
        &json!({"realm": "tw", "panel_mode": "window", "localhost": true}),
        &leagues(),
    )
    .unwrap();
    let mut r = a.restart.clone();
    r.sort();
    assert_eq!(r, ["localhost", "panel_mode", "realm"]);
    let good = json!({
        "leagues": {"intl": "Runes of Aldur", "tw": ""},
        "status": "online", "exchange_status": "onlineleague", "pseudo": false,
        "copy_mode": "advanced", "theme": "sand", "accent": "#3a7bd5", "font_size": 16,
        "panel_width": 500, "background": true, "background_brightness": 40,
        "panel_opacity": 80, "log_level": "verbose",
        "hotkey": "Ctrl+Shift+D", "locked_hotkey": "Alt+F5", "focus_hotkey": ""
    });
    let a = apply_patch(&s, &good, &leagues()).unwrap();
    assert_eq!(a.settings.theme, "sand");
    assert_eq!(a.settings.focus_hotkey, "");
    assert_eq!(a.settings.leagues["intl"], "Runes of Aldur");
    for (bad, field) in [
        (json!({"realm": "eu"}), "realm"),
        (json!({"leagues": {"intl": "Nope"}}), "leagues"),
        (json!({"leagues": {"xx": ""}}), "leagues"),
        (json!({"status": "everything"}), "status"),
        (json!({"exchange_status": "securable"}), "exchange_status"),
        (json!({"tolerance": 101}), "tolerance"),
        (json!({"tolerance": -1}), "tolerance"),
        (json!({"pseudo": "yes"}), "pseudo"),
        (json!({"copy_mode": "fancy"}), "copy_mode"),
        (json!({"panel_mode": "floating"}), "panel_mode"),
        (json!({"theme": "neon"}), "theme"),
        (json!({"accent": "red"}), "accent"),
        (json!({"accent": "#12345g"}), "accent"),
        (json!({"font_size": 9}), "font_size"),
        (json!({"font_size": 25}), "font_size"),
        (json!({"panel_width": 319}), "panel_width"),
        (json!({"panel_width": 721}), "panel_width"),
        (
            json!({"background_brightness": 19}),
            "background_brightness",
        ),
        (json!({"panel_opacity": 39}), "panel_opacity"),
        (json!({"localhost": 1}), "localhost"),
        (json!({"log_level": "debug"}), "log_level"),
        (json!({"hotkey": "Ctrl+C"}), "hotkey"),
        (json!({"hotkey": ""}), "hotkey"),
        // B5-1 (deliberate update): the price-check default is now Ctrl+F2
        (json!({"locked_hotkey": "Ctrl+F2"}), "locked_hotkey"),
        (json!({"surprise": 1}), "surprise"),
    ] {
        let e = apply_patch(&s, &bad, &leagues()).expect_err(&bad.to_string());
        assert!(e.iter().any(|f| f.field == field), "{bad}: {e:?}");
    }
    // nothing is partially applied
    let e = apply_patch(&s, &json!({"tolerance": 5, "theme": "neon"}), &leagues()).unwrap_err();
    assert_eq!(e.len(), 1);
    assert!(apply_patch(&s, &json!("x"), &leagues()).is_err());
}

#[test]
fn rb2_chords_round_trip_and_reserved() {
    let names = key_names();
    assert!(names.contains(&"Space".to_string()) && names.contains(&"F24".to_string()));
    for k in &names {
        for (c, a, s) in [
            (true, false, false),
            (false, true, false),
            (false, false, true),
            (true, true, false),
            (true, false, true),
            (false, true, true),
            (true, true, true),
        ] {
            let h = Hotkey {
                ctrl: c,
                alt: a,
                shift: s,
                key: k.clone(),
            };
            let text = h.to_string();
            match parse_hotkey(&text) {
                Ok(back) => assert_eq!(back, h, "{text}"),
                Err(e) => assert!(
                    settings::RESERVED
                        .iter()
                        .any(|r| r.eq_ignore_ascii_case(&text)),
                    "{text}: {e}"
                ),
            }
        }
    }
    for bad in [
        "Ctrl+ScrollUp",
        "Ctrl+ScrollDown",
        "Ctrl+Alt+C",
        "Ctrl+Bogus",
        "Shift",
    ] {
        assert!(parse_hotkey(bad).is_err(), "{bad}");
    }
    assert!(parse_hotkey("Shift+Space").is_ok());
    // the three must differ
    let e = apply_patch(
        &Settings::default(),
        // B5-1 (deliberate update): the price-check default is now Ctrl+F2
        &json!({"focus_hotkey": "Ctrl+F2"}),
        &leagues(),
    )
    .unwrap_err();
    assert!(e.iter().any(|f| f.field == "focus_hotkey"));
}

#[test]
fn rb4_rebind_unregisters_then_registers_only_with_the_game_in_front() {
    let mut p = FakePlatform::with_game("x");
    let mut set = HotkeySet::new(
        parse_hotkey("Ctrl+D").unwrap(),
        parse_hotkey("Ctrl+Alt+D").unwrap(),
        Some(parse_hotkey("Shift+Space").unwrap()),
    );
    set.tick(&mut p);
    assert!(set.is_registered(HotkeySlot::Locked));
    p.slot_log.clear();
    set.rebind(
        HotkeySlot::Locked,
        Some(parse_hotkey("Alt+F5").unwrap()),
        &mut p,
    );
    assert_eq!(
        p.slot_log,
        vec![
            "unregister Locked".to_string(),
            "register Locked Alt+F5".to_string()
        ]
    );
    // another program in front: everything is released, a rebind registers nothing
    p.foreground = Some(ForegroundWindow {
        title: "Browser".into(),
        process_image: "browser.exe".into(),
    });
    set.tick(&mut p);
    for s in [HotkeySlot::Price, HotkeySlot::Locked, HotkeySlot::Focus] {
        assert!(!set.is_registered(s), "{s:?}");
    }
    p.slot_log.clear();
    set.rebind(
        HotkeySlot::Price,
        Some(parse_hotkey("Ctrl+Shift+D").unwrap()),
        &mut p,
    );
    assert!(p.slot_log.is_empty(), "{:?}", p.slot_log);
    // the focus hotkey can be disabled
    set.rebind(HotkeySlot::Focus, None, &mut p);
    p.foreground = FakePlatform::with_game("x").foreground;
    set.tick(&mut p);
    assert!(!set.is_registered(HotkeySlot::Focus));
    assert!(p
        .slot_log
        .contains(&"register Price Ctrl+Shift+D".to_string()));
}

#[test]
fn rb5_a_failed_write_changes_nothing() {
    let d = tmp("rb5");
    let mut s = Settings::default();
    settings::save(&d, &s).unwrap();
    let before = std::fs::read_to_string(d.join(settings::SETTINGS_FILE)).unwrap();
    let applied = apply_patch(&s, &json!({"tolerance": 30}), &leagues()).unwrap();
    // a directory where the temporary file must go makes the write fail
    std::fs::create_dir_all(d.join(".settings.json.tmp")).unwrap();
    assert!(commit(&d, &mut s, applied.clone()).is_err());
    assert_eq!(s.tolerance, 10, "in-memory settings unchanged");
    assert_eq!(
        std::fs::read_to_string(d.join(settings::SETTINGS_FILE)).unwrap(),
        before
    );
    std::fs::remove_dir_all(d.join(".settings.json.tmp")).unwrap();
    commit(&d, &mut s, applied).unwrap();
    assert_eq!(s.tolerance, 30);
    assert_eq!(settings::load(&d).settings.tolerance, 30);
}

// ---------------------------------------------------------------- LK

#[test]
fn lk1_lk2_lk3_locked_panel() {
    let r = Rect::new(100, 100, 400, 500);
    let mut o = Overlay::default();
    o.open_locked(r);
    assert!(o.is_locked());
    let mut p = FakePlatform::with_game("x");
    p.cursor = Point { x: 1500, y: 900 };
    for _ in 0..200 {
        assert_eq!(
            o.watch(&p),
            None,
            "a locked panel does not close on Ctrl/cursor"
        );
    }
    assert_eq!(p.modifier_reads.get(), 0, "LK3: no key-state read");
    // a new capture replaces the content; the panel stays locked
    assert_eq!(o.open(r), Some(CloseReason::Replaced));
    assert!(o.is_locked());
    assert_eq!(o.close(), Some(CloseReason::CloseButton));
    // LK2: pin a transient one; it never becomes transient again
    o.open(r);
    assert!(!o.is_locked());
    assert!(
        o.watch(&p).is_some(),
        "transient closes with Ctrl up outside"
    );
    assert!(p.modifier_reads.get() > 0);
    o.open(r);
    o.pin();
    assert_eq!(o.watch(&p), None);
    o.open(r);
    assert!(o.is_locked(), "replacing content keeps it locked");
    // LK1: the locked hotkey with no item under the cursor closes a locked panel
    assert!(o.locked_hotkey_outcome(&CaptureOutcome::NoItem).is_some());
    assert!(!o.is_open());
}

#[test]
fn lk4_positions_are_clamped_to_a_visible_work_area() {
    let mut p = FakePlatform::with_game("x");
    p.monitors = vec![Rect::new(0, 0, 1920, 1080)];
    let mut o = Overlay::default();
    o.open_locked(Rect::new(100, 100, 400, 500));
    let r = o.drag_to(5000.0, -300.0, &p).unwrap();
    assert_eq!((r.left, r.top), (1520, 0));
    assert!(o.drag_to(f64::NAN, 1.0, &p).is_none());
    // a remembered position on a monitor that is gone
    let back = Overlay::restore((-2500, 400), 400, 500, &p);
    assert!(p.monitors[0].contains(Point {
        x: back.left,
        y: back.top
    }));
}

#[test]
fn lk5_window_mode_never_checks_and_never_closes_by_itself() {
    let mut o = Overlay::default();
    o.set_mode(PanelMode::Window);
    let mut p = FakePlatform::with_game("x");
    p.cursor = Point { x: 3000, y: 3000 };
    o.open(Rect::new(0, 0, 400, 500));
    for _ in 0..200 {
        assert_eq!(o.watch(&p), None);
    }
    assert_eq!(p.modifier_reads.get(), 0);
    assert_eq!(o.locked_hotkey_outcome(&CaptureOutcome::NoItem), None);
    assert!(o.is_open());
}

#[test]
fn lk6_locked_hotkey_capture_is_one_plan_and_one_read() {
    let mut p = FakePlatform::with_game("Item Class: Rings\nRarity: Rare\nX\nRing\n");
    p.held = Modifiers {
        ctrl: true,
        alt: true,
        shift: false,
    };
    let clock = FakeClock::new(0);
    let c = Capture::new();
    assert!(matches!(
        c.press(&mut p, &clock, CopyMode::Plain),
        CaptureOutcome::Item(_)
    ));
    assert_eq!((p.key_sends(), p.text_reads), (1, 1));
}

// ---------------------------------------------------------------- FT

#[test]
fn ft_focus_toggle_state_machine() {
    let mut p = FakePlatform::with_game("x");
    p.foreground_handle = Some(77);
    p.windows = vec![77];
    let mut f = Focus::default();
    f.note_foreground(&p);
    assert_eq!(f.game_window(), Some(77));
    // FT5: opening a panel never enters Panel
    assert_eq!(f.state(), FocusState::Game);
    // panel open, game focused → panel
    assert_eq!(f.toggle(true, &mut p), FocusEffect::FocusPanel);
    assert_eq!(f.state(), FocusState::Panel);
    // panel focused → game
    assert_eq!(f.toggle(true, &mut p), FocusEffect::RestoreNoActivate);
    assert_eq!(f.state(), FocusState::Game);
    assert_eq!(p.focused, vec![77]);
    // Esc in a focused transient panel: back to the game and close
    f.toggle(true, &mut p);
    assert_eq!(f.escape(false, &mut p), FocusEffect::ClosePanel);
    assert_eq!(p.focused, vec![77, 77]);
    // closing a focused panel returns focus to the game
    f.toggle(true, &mut p);
    f.panel_closed(&mut p);
    assert_eq!(f.state(), FocusState::Game);
    assert_eq!(p.focused.len(), 3);
    // no panel → menu; again → back to the game
    assert_eq!(f.toggle(false, &mut p), FocusEffect::OpenMenu);
    assert_eq!(f.state(), FocusState::Menu);
    assert_eq!(f.toggle(false, &mut p), FocusEffect::CloseMenu);
    assert_eq!(p.focused.len(), 4);
    // the game window is gone: focus is simply released
    p.windows.clear();
    f.toggle(true, &mut p);
    f.toggle(true, &mut p);
    assert_eq!(
        p.focused.len(),
        4,
        "no focus call for a window that no longer exists"
    );
    // FT3: never a key send
    assert_eq!(p.key_sends(), 0);
}

#[test]
fn ft1_focus_hotkey_follows_the_same_registration_rule() {
    let mut p = FakePlatform::with_game("x");
    let mut set = HotkeySet::new(
        parse_hotkey("Ctrl+D").unwrap(),
        parse_hotkey("Ctrl+Alt+D").unwrap(),
        Some(parse_hotkey("Shift+Space").unwrap()),
    );
    set.tick(&mut p);
    assert!(set.is_registered(HotkeySlot::Focus));
    p.foreground = None;
    p.own_in_front = true;
    set.tick(&mut p);
    assert!(set.is_registered(HotkeySlot::Focus), "own window keeps it");
}

// ---------------------------------------------------------------- LG

#[test]
fn lg1_ring_rotation_and_age() {
    let d = tmp("lg1");
    let path = d.join("tray.log");
    let day = 86_400_000u64;
    let now = 1_800_000_000_000u64;
    let old = format!(
        "{}\tprice\told line\n",
        appraiser_shell::log::format_time(now - 8 * day)
    );
    let recent = format!(
        "{}\tprice\trecent line\n",
        appraiser_shell::log::format_time(now - day)
    );
    std::fs::write(&path, format!("{old}{recent}")).unwrap();
    let mut log = Log::open(&path, LogLevel::Normal, now);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("old line") && text.contains("recent line"));
    for i in 0..(MAX_RING + 50) {
        log.log(
            now,
            LogCategory::Price,
            &format!("line {i} {}", "x".repeat(600)),
        );
    }
    assert_eq!(log.lines(None, "").len(), MAX_RING);
    assert!(path.with_extension("log.1").exists(), "rotated at 1 MB");
    assert!(std::fs::metadata(&path).unwrap().len() <= 1_000_000);
    assert_eq!(log.lines(Some(LogCategory::Error), "").len(), 0);
    assert_eq!(log.lines(None, "line 2049").len(), 1);
}

#[test]
fn lg4_levels() {
    let d = tmp("lg4");
    let mut e = Log::open(&d.join("tray.log"), LogLevel::Errors, 0);
    e.log(0, LogCategory::Price, "a");
    e.log(0, LogCategory::Error, "b");
    e.verbose(0, LogCategory::Net, "header line");
    assert_eq!(e.lines(None, "").len(), 1);
    let mut v = Log::open(&d.join("v.log"), LogLevel::Verbose, 0);
    v.verbose(0, LogCategory::Net, "header line");
    assert_eq!(v.lines(None, "").len(), 1);
    let mut n = Log::open(&d.join("n.log"), LogLevel::Normal, 0);
    n.verbose(0, LogCategory::Net, "header line");
    n.log(0, LogCategory::Hotkey, "pressed");
    assert_eq!(n.lines(None, "").len(), 1);
}

// ---------------------------------------------------------------- RA3

#[test]
fn ra3_background_file_checks() {
    let d = tmp("ra3");
    assert_eq!(load_background(&d), Background::None);
    let png = [
        &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..],
        &[0u8; 32],
    ]
    .concat();
    std::fs::write(d.join("background.png"), &png).unwrap();
    match load_background(&d) {
        Background::Image(url) => {
            assert!(url.starts_with(concat!("data:image/png;base64,", "iVBOR", "w0KGgo")))
        }
        other => panic!("{other:?}"),
    }
    std::fs::remove_file(d.join("background.png")).unwrap();
    std::fs::write(d.join("background.jpg"), [0xFF, 0xD8, 0xFF, 0xE0, 0, 0]).unwrap();
    assert!(
        matches!(load_background(&d), Background::Image(u) if u.starts_with("data:image/jpeg;base64,"))
    );
    std::fs::remove_file(d.join("background.jpg")).unwrap();
    let webp = [&b"RIFF"[..], &[1, 0, 0, 0], &b"WEBPVP8 "[..]].concat();
    std::fs::write(d.join("background.webp"), &webp).unwrap();
    assert!(
        matches!(load_background(&d), Background::Image(u) if u.starts_with("data:image/webp;base64,"))
    );
    std::fs::remove_file(d.join("background.webp")).unwrap();
    std::fs::write(d.join("background.png"), "just text").unwrap();
    assert!(matches!(load_background(&d), Background::Rejected(_)));
    let big = [&png[..], &vec![0u8; MAX_BACKGROUND_BYTES]].concat();
    std::fs::write(d.join("background.png"), big).unwrap();
    assert!(matches!(load_background(&d), Background::Rejected(n) if n.contains("2 MB")));
}

// ---------------------------------------------------------------- W4-2 / LH10

#[test]
fn w4_2_only_the_settings_folder_opens() {
    let d = tmp("w42");
    assert!(folder_openable(&d, &d));
    assert!(folder_openable(&d.join("sub/.."), &d));
    assert!(folder_openable(
        &PathBuf::from(format!("{}/", d.display())),
        &d
    ));
    assert!(!folder_openable(&d.join("sub"), &d));
    assert!(!folder_openable(d.parent().unwrap(), &d));
    assert!(!folder_openable(Path::new("relative"), &d));
}

#[test]
fn lh10_opener_accepts_only_the_running_page() {
    let token = "ab".repeat(16);
    let url = format!("http://127.0.0.1:41234/{token}/");
    assert!(!url_openable(&url), "nothing running");
    set_local_page(Some((41234, token.clone())));
    assert!(url_openable(&url));
    assert!(url_openable(&format!(
        "http://127.0.0.1:41234/{token}/style.css"
    )));
    for bad in [
        format!("http://127.0.0.1:41235/{token}/"),
        format!("http://localhost:41234/{token}/"),
        format!("http://127.0.0.1:41234/{}/", "cd".repeat(16)),
        format!("http://127.0.0.1:41234/x/{token}/"),
        format!("http://user@127.0.0.1:41234/{token}/"),
        "http://www.pathofexile.com/".to_string(),
    ] {
        assert!(!url_openable(&bad), "{bad}");
    }
    set_local_page(None);
    assert!(!url_openable(&url));
}

// ---------------------------------------------------------------- LH

struct Store(Mutex<Value>, Mutex<usize>);

impl SettingsApi for Store {
    fn get(&self) -> Value {
        self.0.lock().unwrap().clone()
    }
    fn post(&self, patch: Value) -> Result<Value, Value> {
        *self.1.lock().unwrap() += 1;
        if patch.get("bad").is_some() {
            return Err(json!([{"field": "bad", "message": "no"}]));
        }
        let mut v = self.0.lock().unwrap();
        if let (Some(o), Some(p)) = (v.as_object_mut(), patch.as_object()) {
            for (k, x) in p {
                o.insert(k.clone(), x.clone());
            }
        }
        Ok(v.clone())
    }
}

fn files() -> Vec<(String, &'static str, Vec<u8>)> {
    vec![
        (
            "".into(),
            "text/html; charset=utf-8",
            b"<!doctype html><p>settings</p>".to_vec(),
        ),
        (
            "style.css".into(),
            "text/css; charset=utf-8",
            b"p{}".to_vec(),
        ),
    ]
}

fn server() -> (LocalServer, Arc<Store>, FakeClock) {
    let store = Arc::new(Store(Mutex::new(json!({"tolerance": 10})), Mutex::new(0)));
    let clock = FakeClock::new(1_000_000);
    let s = LocalServer::start(store.clone(), Arc::new(clock.clone()), files()).unwrap();
    (s, store, clock)
}

/// Sends raw bytes, returns (status, headers lowercased, body).
fn raw(port: u16, req: &str) -> (u16, Vec<(String, String)>, String) {
    let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    c.write_all(req.as_bytes()).unwrap();
    let mut out = Vec::new();
    let _ = c.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    (status, headers, body.to_string())
}

fn get(port: u16, path: &str, extra: &str) -> (u16, Vec<(String, String)>, String) {
    raw(
        port,
        &format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{extra}\r\n"),
    )
}

fn post(port: u16, path: &str, headers: &str, body: &str) -> (u16, Vec<(String, String)>, String) {
    raw(
        port,
        &format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{headers}Content-Length: {}\r\n\r\n{body}",
            body.len()
        ),
    )
}

fn header<'a>(h: &'a [(String, String)], k: &str) -> Option<&'a str> {
    h.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
}

#[test]
fn lh1_lh2_bind_and_token() {
    let (s, _, _) = server();
    let addr = s.local_addr();
    assert_eq!(addr.ip().to_string(), "127.0.0.1");
    let port = addr.port();
    let token = s.token_for_test();
    assert_eq!(token.len(), 32);
    assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
    let (st, h, body) = get(port, &format!("/{token}/"), "");
    assert_eq!(st, 200);
    assert!(body.contains("settings"));
    assert!(header(&h, "content-type").unwrap().starts_with("text/html"));
    for bad in [
        format!("/{}/", "0".repeat(32)),
        "/".to_string(),
        format!("/{}/", &token[..31]),
        format!("/{token}x/"),
        format!("/x/{token}/"),
    ] {
        let (st, _, body) = get(port, &bad, "");
        assert_eq!((st, body.as_str()), (404, ""), "{bad}");
    }
    let (s2, _, _) = server();
    assert_ne!(s2.token_for_test(), token, "a new token at every start");
    s.stop();
    s2.stop();
}

#[test]
fn lh3_lh4_host_origin_method_and_body() {
    let (s, store, _) = server();
    let port = s.local_addr().port();
    let t = s.token_for_test();
    let p = format!("/{t}/api/settings");
    for host in [
        format!("Host: localhost:{port}\r\n"),
        "Host: 127.0.0.1\r\n".to_string(),
        format!("Host: 127.0.0.1:{port}\r\nHost: 127.0.0.1:{port}\r\n"),
        format!("Host: evil.example:{port}\r\n"),
        String::new(),
    ] {
        let (st, _, _) = raw(port, &format!("GET {p} HTTP/1.1\r\n{host}\r\n"));
        assert_eq!(st, 400, "{host:?}");
    }
    let origin = format!("Origin: http://127.0.0.1:{port}\r\n");
    let json_ct = "Content-Type: application/json\r\n";
    let (st, _, body) = get(port, &p, "");
    assert_eq!(st, 200);
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["tolerance"],
        10
    );
    let (st, _, _) = get(port, &p, "Origin: http://evil.example\r\n");
    assert_eq!(st, 403);
    let (st, _, _) = post(port, &p, json_ct, "{}");
    assert_eq!(st, 403, "POST without Origin");
    let (st, _, _) = post(
        port,
        &p,
        &format!("Origin: http://localhost:{port}\r\n{json_ct}"),
        "{}",
    );
    assert_eq!(st, 403);
    for ct in [
        "Content-Type: application/x-www-form-urlencoded\r\n",
        "Content-Type: text/plain\r\n",
        "Content-Type: application/json; charset=utf-8\r\n",
        "",
    ] {
        let (st, _, _) = post(port, &p, &format!("{origin}{ct}"), "{}");
        assert_eq!(st, 415, "{ct:?}");
    }
    let big = format!("{{\"a\":\"{}\"}}", "x".repeat(17 * 1024));
    let (st, _, _) = post(port, &p, &format!("{origin}{json_ct}"), &big);
    assert_eq!(st, 413);
    let (st, _, body) = post(
        port,
        &p,
        &format!("{origin}{json_ct}"),
        "{\"tolerance\": 20}",
    );
    assert_eq!(st, 200, "{body}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["tolerance"],
        20
    );
    let (st, _, body) = post(port, &p, &format!("{origin}{json_ct}"), "{\"bad\": 1}");
    assert_eq!(st, 422, "{body}");
    let (st, _, _) = post(port, &p, &format!("{origin}{json_ct}"), "not json");
    assert_eq!(st, 400);
    assert_eq!(
        *store.1.lock().unwrap(),
        2,
        "only valid JSON reaches the store"
    );
    for m in ["PUT", "DELETE", "OPTIONS", "PATCH", "HEAD"] {
        let (st, h, _) = raw(
            port,
            &format!("{m} {p} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{origin}\r\n"),
        );
        assert_eq!(st, 405, "{m}");
        assert!(h.iter().all(|(k, _)| !k.starts_with("access-control")));
    }
    s.stop();
}

#[test]
fn lh4_lh5_headers_on_every_response() {
    let (s, _, _) = server();
    let port = s.local_addr().port();
    let t = s.token_for_test();
    let reqs = [
        format!("GET /{t}/ HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
        format!("GET /{t}/style.css HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
        format!("GET /nope/ HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
        format!("GET /{t}/ HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n"),
        format!("DELETE /{t}/ HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
        format!("GET /{t}/ HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://x\r\n\r\n"),
    ];
    for r in &reqs {
        let (st, h, _) = raw(port, r);
        assert!(st > 0, "{r}");
        assert_eq!(header(&h, "cache-control"), Some("no-store"), "{r}");
        assert_eq!(header(&h, "x-content-type-options"), Some("nosniff"));
        assert_eq!(header(&h, "x-frame-options"), Some("DENY"));
        assert_eq!(header(&h, "referrer-policy"), Some("no-referrer"));
        assert_eq!(header(&h, "content-security-policy"), Some(LOCAL_CSP));
        assert_eq!(header(&h, "connection"), Some("close"));
        assert!(
            h.iter().all(|(k, _)| !k.starts_with("access-control")),
            "no CORS header: {h:?}"
        );
    }
    assert_eq!(
        LOCAL_CSP,
        "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    );
    s.stop();
}

#[test]
fn lh6_no_path_reaches_anything_outside_the_table() {
    let (s, _, _) = server();
    let port = s.local_addr().port();
    let t = s.token_for_test();
    for path in [
        format!("/{t}/../x"),
        format!("/{t}/%2e%2e/style.css"),
        format!("/{t}/..%2fstyle.css"),
        format!("//{t}/"),
        format!("/{t}//style.css"),
        format!("http://127.0.0.1:{port}/{t}/"),
        format!("/{t}/style.css/"),
        format!("/{t}/Cargo.toml"),
        format!("/{t}/api/log"),
        format!("/{t}/api/view"),
    ] {
        let (st, _, body) = get(port, &path, "");
        assert_eq!((st, body.as_str()), (404, ""), "{path}");
    }
    s.stop();
}

#[test]
fn lh7_limits_do_not_affect_the_server() {
    let (s, _, _) = server();
    let port = s.local_addr().port();
    let t = s.token_for_test();
    // a client that sends one byte and waits
    let mut slow = TcpStream::connect(("127.0.0.1", port)).unwrap();
    slow.write_all(b"G").unwrap();
    // oversized headers
    let (st, _, _) = raw(
        port,
        &format!(
            "GET /{t}/ HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Pad: {}\r\n\r\n",
            "a".repeat(9 * 1024)
        ),
    );
    assert!(st == 431 || st == 0, "{st}");
    // more than 8 idle connections: the server keeps serving after they go
    let idle: Vec<TcpStream> = (0..10)
        .map(|_| TcpStream::connect(("127.0.0.1", port)).unwrap())
        .collect();
    drop(idle);
    std::thread::sleep(Duration::from_millis(100));
    let (st, _, _) = get(port, &format!("/{t}/"), "");
    assert_eq!(st, 200);
    drop(slow);
    s.stop();
}

#[test]
fn lh9_stop_idle_timeout_and_closed_port() {
    let (s, _, clock) = server();
    let port = s.local_addr().port();
    let t = s.token_for_test();
    assert_eq!(get(port, &format!("/{t}/"), "").0, 200);
    clock.advance(9 * 60 * 1000);
    std::thread::sleep(Duration::from_millis(200));
    assert!(s.is_running());
    clock.advance(61 * 1000);
    let mut stopped = false;
    for _ in 0..100 {
        if !s.is_running() {
            stopped = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(stopped, "stops after 10 idle minutes");
    assert!(
        TcpStream::connect(("127.0.0.1", port)).is_err(),
        "port closed"
    );
    let (s2, _, _) = server();
    let p2 = s2.local_addr().port();
    s2.stop();
    assert!(!s2.is_running());
    assert!(TcpStream::connect(("127.0.0.1", p2)).is_err());
}
