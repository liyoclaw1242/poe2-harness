//! Phase 4.1 in the shell: B5 (hotkey defaults and warnings), B6 (a blocked key send), N1
//! (request deadline), N2 (the token is not public API).

use appraiser_shell::capture::{Capture, CaptureOutcome};
use appraiser_shell::fake::{FakeClock, FakePlatform};
use appraiser_shell::keyplan::CopyMode;
use appraiser_shell::localhost::{LocalServer, SettingsApi};
use appraiser_shell::patch::apply_patch;
use appraiser_shell::settings::{self, hotkey_warning, Settings};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
fn b5_1_new_default_hotkeys() {
    let s = Settings::default();
    assert_eq!(
        (
            s.hotkey.as_str(),
            s.locked_hotkey.as_str(),
            s.focus_hotkey.as_str()
        ),
        ("Ctrl+F2", "Ctrl+F3", "Ctrl+F1")
    );
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join("p41-b5");
    let _ = std::fs::remove_dir_all(&d);
    let l = settings::load(&d);
    assert_eq!(l.hotkey.to_string(), "Ctrl+F2");
    assert_eq!(l.locked_hotkey.unwrap().to_string(), "Ctrl+F3");
    assert_eq!(l.focus_hotkey.unwrap().to_string(), "Ctrl+F1");
    // B5-2: an existing file keeps what it holds
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join(settings::SETTINGS_FILE), r#"{"hotkey": "Ctrl+D"}"#).unwrap();
    assert_eq!(settings::load(&d).hotkey.to_string(), "Ctrl+D");
}

#[test]
fn b5_3_game_keys_warn_but_are_accepted() {
    assert!(hotkey_warning("Ctrl+D").is_some_and(|w| w.contains("often bound in the game")));
    for k in [
        "Ctrl+W",
        "Alt+Q",
        "Shift+Space",
        "Ctrl+5",
        "Ctrl+F",
        "Ctrl+T",
    ] {
        assert!(hotkey_warning(k).is_some(), "{k}");
    }
    for k in ["Ctrl+F2", "Ctrl+F3", "Ctrl+F1", "Ctrl+Shift+P", ""] {
        assert!(hotkey_warning(k).is_none(), "{k}");
    }
    let a = apply_patch(
        &Settings::default(),
        &json!({"hotkey": "Ctrl+D"}),
        &BTreeMap::new(),
    )
    .expect("accepted with a warning");
    assert_eq!(a.settings.hotkey, "Ctrl+D");
    assert!(
        a.warnings.iter().any(|w| w.field == "hotkey"),
        "{:?}",
        a.warnings
    );
    let a = apply_patch(
        &Settings::default(),
        &json!({"hotkey": "Ctrl+F4"}),
        &BTreeMap::new(),
    )
    .unwrap();
    assert!(a.warnings.is_empty());
}

#[test]
fn b6_1_a_failed_key_send_is_input_blocked_and_reads_nothing() {
    let mut p = FakePlatform::with_game("Item Class: Rings\nRarity: Rare\nX\nRing\n");
    p.send_error = Some("inserted 0 of 4 events".into());
    let before = p.clipboard.clone();
    let out = Capture::new().press(&mut p, &FakeClock::new(0), CopyMode::Plain);
    assert!(
        matches!(&out, CaptureOutcome::InputBlocked(r) if r.contains("0 of 4")),
        "{out:?}"
    );
    assert_eq!(p.text_reads, 0, "no clipboard text read");
    assert!(p.text_writes.is_empty(), "clipboard left as it was");
    assert_eq!(p.clipboard, before);
}

struct Api;
impl SettingsApi for Api {
    fn get(&self) -> Value {
        json!({"ok": true})
    }
    fn post(&self, _patch: Value) -> Result<Value, Value> {
        Ok(json!({}))
    }
}

#[test]
fn n1_a_trickling_request_is_dropped_by_the_deadline() {
    let s = LocalServer::start(Arc::new(Api), Arc::new(FakeClock::new(0)), vec![]).unwrap();
    let port = s.local_addr().port();
    let token = s.token_for_test();
    let start = Instant::now();
    let trickle = std::thread::spawn(move || {
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let req = format!(
            "GET /{token}/api/settings HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Pad: {}\r\n\r\n",
            "a".repeat(40)
        );
        for b in req.bytes() {
            if c.write_all(&[b]).is_err() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(1000));
            if start.elapsed() > Duration::from_secs(14) {
                break;
            }
        }
        let mut out = Vec::new();
        let _ = c.read_to_end(&mut out);
        !String::from_utf8_lossy(&out).contains(" 200 ")
    });
    // a normal request served meanwhile
    std::thread::sleep(Duration::from_millis(500));
    let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let t = s.token_for_test();
    c.write_all(
        format!("GET /{t}/api/settings HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").as_bytes(),
    )
    .unwrap();
    let mut out = String::new();
    c.read_to_string(&mut out).unwrap();
    assert!(out.starts_with("HTTP/1.1 200"), "{out}");
    assert!(
        trickle.join().unwrap(),
        "the trickling client was dropped, not served"
    );
    assert!(
        start.elapsed() < Duration::from_secs(14),
        "dropped by the 10 s deadline"
    );
    s.stop();
}

#[test]
fn n2_no_public_function_returns_the_token_but_page() {
    let src =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/localhost.rs"))
            .unwrap();
    let lines: Vec<&str> = src.lines().collect();
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim_start();
        if !t.starts_with("pub fn ") {
            continue;
        }
        let gated = lines[i.saturating_sub(3)..i]
            .iter()
            .any(|p| p.contains("cfg(") && p.contains("test-support"));
        let name: String = t[7..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let body_end = lines[i..]
            .iter()
            .position(|x| {
                x.trim_start().starts_with("}")
                    && x.len() - x.trim_start().len() == l.len() - t.len()
            })
            .unwrap_or(0)
            + i;
        let body = lines[i..=body_end].join("\n");
        let returns_token = body.contains("self.token");
        if returns_token {
            assert!(name == "page" || gated, "pub fn {name} returns the token");
        }
    }
    assert!(!src.contains("pub fn url("), "no public URL with the token");
}
