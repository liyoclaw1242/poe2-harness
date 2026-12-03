//! Appraiser engine, phase 1 (docs/research/2026-12-03-appraiser-engine.md): `appraiser-tray
//! --engine <payload>` driven by `EngineClient`. EN2 (parity with the harness reference), EN6
//! (refusals and errors), EN7 (client), EN8 (no tray, no network, dispatch order), EN9 (read-only
//! payload under a non-ASCII folder). Builds: the sunder example only; items: written in
//! tests/test_engine_reference.py and read from the committed reference.

#[path = "../../appraiser-engine/tests/common/mod.rs"]
mod common;

use appraiser_engine::{EngineClient, EngineConfig, EngineError};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const CALL: Duration = Duration::from_secs(120);
const TRAY: &str = env!("CARGO_BIN_EXE_appraiser-tray");

fn sunder_code() -> String {
    std::fs::read_to_string(
        common::repo().join("examples/builds/sunder_gemling_pobbin_cbIdNpC1nKDX.code"),
    )
    .unwrap()
    .trim()
    .to_string()
}

fn client(payload: &Path) -> EngineClient {
    EngineClient::new(EngineConfig::new(PathBuf::from(TRAY), payload))
}

fn payload() -> PathBuf {
    common::payload("engine-payload-app")
}

/// The reference's calls through `c`: `load` gets the sunder code, `compare_item` the check-up's
/// main group (highest value, first on a tie) as the harness used it. Returns the first difference.
fn run_reference(c: &mut EngineClient, reference: &Value) -> Option<String> {
    let mut group: Option<i64> = None;
    for (i, call) in reference["calls"].as_array().unwrap().iter().enumerate() {
        let cmd = call["cmd"].as_str().unwrap();
        let mut args = call["args"].as_object().unwrap().clone();
        if cmd == "load" {
            args.insert("code".into(), json!(sunder_code()));
        }
        if call["group"] == "main" {
            if let Some(g) = group {
                args.insert("group".into(), json!(g));
            }
        }
        let res = c
            .call(cmd, Value::Object(args), CALL)
            .unwrap_or_else(|e| panic!("{cmd}: {e}"));
        if cmd == "checkup_groups" {
            let mut best: Option<(f64, i64)> = None;
            for g in res["groups"].as_array().unwrap() {
                let v = g["value"].as_f64().unwrap();
                if best.is_none_or(|(b, _)| v > b) {
                    best = Some((v, g["index"].as_i64().unwrap()));
                }
            }
            group = best.map(|(_, i)| i);
        }
        if let Some(d) = common::diff(&format!("calls[{i}] {cmd}"), &res, &call["result"]) {
            return Some(d);
        }
    }
    None
}

fn engine_luajit() -> String {
    let lua = appraiser_engine::host::new_state().unwrap();
    lua.load("return jit.version").eval().unwrap()
}

// ---------------------------------------------------------------- EN2 (and EN1's ready line)

#[test]
fn en2_engine_results_equal_the_harness_reference() {
    let reference = common::reference();
    println!(
        "engine LuaJIT: {}; harness reference LuaJIT: {}",
        engine_luajit(),
        reference["luajit"]
    );
    let mut c = client(&payload());
    let ready = c.start().expect("engine starts").clone();
    println!("engine ready in {} ms", ready.elapsed.as_millis());
    assert_eq!(
        ready.version.as_deref(),
        reference["ready"]["version"].as_str()
    );
    assert_eq!(
        ready.pinned_stats,
        reference["ready"]["pinnedStats"].as_i64()
    );
    let t = Instant::now();
    assert_eq!(run_reference(&mut c, &reference), None);
    println!("reference calls in {} ms", t.elapsed().as_millis());
    assert_eq!(c.starts(), 1);
}

// ---------------------------------------------------------------- EN6

/// Edit 6: `save` writes the share code through the host's Deflate and base64; loading that code
/// gives the first load's stats (edit 8's comparison rule).
#[test]
fn edit6_save_round_trips_the_build() {
    let mut c = client(&payload());
    c.call("load", json!({ "code": sunder_code() }), CALL)
        .unwrap();
    let first = c.call("stats", Value::Null, CALL).unwrap();
    let saved = c.call("save", Value::Null, CALL).unwrap();
    let code = saved["code"].as_str().expect("save returns a code");
    assert!(!code.is_empty());
    assert!(
        !code.contains(['+', '/']),
        "the share code is URL-safe base64"
    );
    c.call("load", json!({ "code": code }), CALL).unwrap();
    let second = c.call("stats", Value::Null, CALL).unwrap();
    assert_eq!(common::diff("stats", &second, &first), None);
    c.shutdown();
}

#[test]
fn en6_refusals_and_errors_leave_the_engine_working() {
    let mut c = client(&payload());
    let ping = |c: &mut EngineClient| {
        let r = c
            .call("ping", Value::Null, CALL)
            .expect("ping after an error");
        assert_eq!(r["pong"], true);
    };
    c.call("load", json!({ "code": sunder_code() }), CALL)
        .unwrap();
    // eval does not exist in the engine
    match c.call("eval", json!({ "code": "return 1" }), CALL) {
        Err(EngineError::Failed(m)) => assert_eq!(m, "unknown cmd eval"),
        other => panic!("eval: {other:?}"),
    }
    ping(&mut c);
    // load reads no file path
    let path = common::repo().join("examples/builds/sunder_gemling_pobbin_cbIdNpC1nKDX.code");
    match c.call("load", json!({ "path": path }), CALL) {
        Err(EngineError::Failed(m)) => assert!(m.contains("not available in the engine"), "{m}"),
        other => panic!("load{{path}}: {other:?}"),
    }
    ping(&mut c);
    match c.call("no_such_command", Value::Null, CALL) {
        Err(EngineError::Failed(m)) => assert_eq!(m, "unknown cmd no_such_command"),
        other => panic!("unknown: {other:?}"),
    }
    ping(&mut c);
    let bad = c.call_raw("{not json", CALL).unwrap();
    assert_eq!(bad["ok"], false);
    assert!(
        bad["error"].as_str().unwrap().starts_with("bad json"),
        "{bad}"
    );
    ping(&mut c);
    // a share code that does not decode: the host's Inflate gives nil and the command fails
    match c.call("load", json!({ "code": "!!not a code!!" }), CALL) {
        Err(EngineError::Failed(m)) => assert!(m.contains("could not decode share code"), "{m}"),
        other => panic!("bad code: {other:?}"),
    }
    ping(&mut c);
    // the build loaded before is still there
    c.call("load", json!({ "code": sunder_code() }), CALL)
        .unwrap();
    // a base-less item: ok, parsed false
    let r = c
        .call(
            "compare_item",
            json!({ "raw": "Rarity: Rare\nNothing\nNot A Real Base" }),
            CALL,
        )
        .unwrap();
    assert_eq!(r["parsed"], false);
    assert_eq!(r["slots"], json!([]));
    ping(&mut c);
    // an error inside the calculator (a group index of the wrong type): compare_item reports it in
    // each slot's row (gate IC1 of the compare RPC), the engine keeps running
    let ring = "Item Class: Rings\nRarity: Rare\nTest Loop\nRuby Ring\n--------\n+10 to Strength";
    let r = c
        .call("compare_item", json!({ "raw": ring, "group": "x" }), CALL)
        .unwrap();
    let rows = r["slots"].as_array().unwrap();
    assert!(!rows.is_empty());
    for row in rows {
        assert!(
            row["error"]
                .as_str()
                .is_some_and(|e| e.contains("CalcSetup")),
            "{row}"
        );
    }
    ping(&mut c);
    let ok = c
        .call("compare_item", json!({ "raw": ring }), CALL)
        .unwrap();
    assert!(ok["slots"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r.get("error").is_none()));
    assert_eq!(c.starts(), 1, "never restarted");
}

// ---------------------------------------------------------------- EN7

#[test]
fn en7_ready_time_timeout_restart_and_exit() {
    let mut c = client(&payload());
    let ready = c.start().unwrap().clone();
    println!(
        "engine start (spawn to ready): {} ms",
        ready.elapsed.as_millis()
    );
    if cfg!(target_os = "macos") {
        assert!(
            ready.elapsed < Duration::from_secs(10),
            "{:?}",
            ready.elapsed
        );
    }
    c.call("load", json!({ "code": sunder_code() }), CALL)
        .unwrap();
    c.call("checkup_prepare", Value::Null, CALL).unwrap();
    let before = c.call("stats", Value::Null, CALL).unwrap();
    let pid = c.pid().unwrap();
    // past its timeout: killed
    let ring = "Item Class: Rings\nRarity: Rare\nTest Loop\nRuby Ring\n--------\n+10 to Strength";
    match c.call(
        "compare_item",
        json!({ "raw": ring }),
        Duration::from_millis(1),
    ) {
        Err(EngineError::Timeout { cmd, .. }) => assert_eq!(cmd, "compare_item"),
        other => panic!("expected a timeout: {other:?}"),
    }
    assert!(!c.is_running(), "killed after the timeout");
    // the next request starts a new engine with the build loaded and prepared again
    let after = c.call("stats", Value::Null, CALL).unwrap();
    assert_eq!(c.starts(), 2);
    assert_ne!(c.pid(), Some(pid));
    assert_eq!(common::diff("stats", &after, &before), None);
    // an engine that exits is restarted
    let pid = c.pid().unwrap();
    kill(pid);
    let t = Instant::now();
    while c.is_running() && t.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let again = c.call("stats", Value::Null, CALL).unwrap();
    assert_eq!(c.starts(), 3);
    assert_eq!(common::diff("stats", &again, &before), None);
    c.shutdown();
    assert!(!c.is_running());
}

fn kill(pid: u32) {
    let status = if cfg!(windows) {
        std::process::Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .output()
            .map(|o| o.status)
    } else {
        std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status()
    };
    assert!(status.unwrap().success());
}

/// A stand-in engine (Python): 2 MB of stderr before the ready line and on request, `\r\n` line
/// ends, a stale id before each answer, and each answer lists the commands it has seen. `load`
/// fails while a file `fail_load` is beside the script, and `load` of the code "hang" never answers.
const FAKE: &str = r#"
import json, os, sys
out = sys.stdout.buffer
fail_load = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fail_load")
def send(obj):
    out.write(json.dumps(obj).encode() + b"\r\n")
    out.flush()
sys.stderr.write("x" * (2 * 1024 * 1024)); sys.stderr.flush()
send({"id": 0, "ok": True, "result": {"ready": True, "version": "fake", "pinnedStats": 7}})
seen = []
for line in sys.stdin.buffer:
    req = json.loads(line)
    seen.append(req["cmd"])
    if req["cmd"] == "hang" or (req["cmd"] == "load" and req.get("code") == "hang"):
        continue
    if req["cmd"] == "load" and os.path.exists(fail_load):
        send({"id": req["id"], "ok": False, "error": "could not decode share code"})
        continue
    if req["cmd"] == "exit":
        sys.exit(3)
    if req["cmd"] == "chatter":
        sys.stderr.write("y" * (2 * 1024 * 1024)); sys.stderr.flush()
    send({"id": req["id"] + 1000, "ok": True, "result": "stale"})
    send({"id": req["id"], "ok": True, "result": {"seen": seen}})
"#;

fn fake_client(name: &str) -> EngineClient {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let _ = std::fs::remove_file(dir.join("fail_load"));
    let script = dir.join("fake_engine.py");
    std::fs::write(&script, FAKE).unwrap();
    let py = common::python();
    let mut cfg = EngineConfig::new(PathBuf::from(py.get_program()), &dir);
    cfg.args = vec!["-I".into(), script.into_os_string()];
    cfg.ready_timeout = Duration::from_secs(30);
    EngineClient::new(cfg)
}

#[test]
fn en7_client_drains_stderr_reads_crlf_matches_ids_and_replays() {
    let mut c = fake_client("engine-fake");
    let ready = c
        .start()
        .expect("ready despite 2 MB of stderr first")
        .clone();
    assert_eq!(ready.version.as_deref(), Some("fake"));
    assert_eq!(ready.pinned_stats, Some(7));
    let r = c
        .call("chatter", Value::Null, Duration::from_secs(30))
        .unwrap();
    assert_eq!(r["seen"], json!(["chatter"]), "the stale id was skipped");
    c.call("load", json!({ "code": "x" }), CALL).unwrap();
    c.call("checkup_prepare", Value::Null, CALL).unwrap();
    // a hang: killed at the timeout; the next request replays load then checkup_prepare first
    assert!(matches!(
        c.call("hang", Value::Null, Duration::from_millis(300)),
        Err(EngineError::Timeout { .. })
    ));
    let r = c.call("stats", Value::Null, CALL).unwrap();
    assert_eq!(r["seen"], json!(["load", "checkup_prepare", "stats"]));
    assert_eq!(c.starts(), 2);
    // an exit while answering: reported, and the next request restarts with the replay
    assert!(matches!(
        c.call("exit", Value::Null, CALL),
        Err(EngineError::Exited(_))
    ));
    let r = c.call("ping", Value::Null, CALL).unwrap();
    assert_eq!(r["seen"], json!(["load", "checkup_prepare", "ping"]));
    assert_eq!(c.starts(), 3);
}

/// A replay that fails kills the new engine and is reported; a `load` that fails or times out is
/// never replayed, and neither is the build before it.
#[test]
fn en7_failed_replay_and_failed_load_leave_no_stale_build() {
    let mut c = fake_client("engine-fake-replay");
    let marker = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("engine-fake-replay")
        .join("fail_load");
    let short = Duration::from_millis(300);
    c.call("load", json!({ "code": "x" }), CALL).unwrap();
    c.call("checkup_prepare", Value::Null, CALL).unwrap();
    assert!(matches!(
        c.call("hang", Value::Null, short),
        Err(EngineError::Timeout { .. })
    ));
    // the replayed load fails: reported, and the engine without the build is not kept
    std::fs::write(&marker, "").unwrap();
    match c.call("stats", Value::Null, CALL) {
        Err(EngineError::Failed(m)) => assert!(m.contains("decode"), "{m}"),
        other => panic!("expected the replayed load's error: {other:?}"),
    }
    assert!(!c.is_running(), "killed after the failed replay");
    assert_eq!(c.starts(), 2);
    // a new load that fails: the old build is not replayed before it, nor after it
    match c.call("load", json!({ "code": "y" }), CALL) {
        Err(EngineError::Failed(_)) => {}
        other => panic!("expected the load to fail: {other:?}"),
    }
    std::fs::remove_file(&marker).unwrap();
    assert!(matches!(
        c.call("hang", Value::Null, short),
        Err(EngineError::Timeout { .. })
    ));
    let r = c.call("stats", Value::Null, CALL).unwrap();
    assert_eq!(r["seen"], json!(["stats"]), "nothing replayed");
    // a load that times out: the build before it is not replayed either
    c.call("load", json!({ "code": "x" }), CALL).unwrap();
    assert!(matches!(
        c.call("load", json!({ "code": "hang" }), short),
        Err(EngineError::Timeout { .. })
    ));
    let r = c.call("stats", Value::Null, CALL).unwrap();
    assert_eq!(r["seen"], json!(["stats"]), "nothing replayed");
    c.shutdown();
}

/// The engine's own stdout: one JSON object per line ending in "\n" (binary stdio on Windows).
#[test]
fn en7_engine_lines_end_in_newline_only() {
    use std::io::{BufRead, BufReader, Write};
    let mut child = std::process::Command::new(TRAY)
        .arg("--engine")
        .arg(payload())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut line = Vec::new();
    out.read_until(b'\n', &mut line).unwrap();
    assert!(
        line.ends_with(b"}\n") && !line.ends_with(b"\r\n"),
        "{line:?}"
    );
    stdin.write_all(b"{\"id\":5,\"cmd\":\"ping\"}\r\n").unwrap();
    stdin.flush().unwrap();
    line.clear();
    out.read_until(b'\n', &mut line).unwrap();
    let v: Value = serde_json::from_slice(&line).unwrap();
    assert_eq!(v["id"], 5, "a CRLF request is read");
    assert!(!line.ends_with(b"\r\n"));
    drop(stdin);
    assert!(
        child.wait().unwrap().success(),
        "stdin closed: the engine exits 0"
    );
}

// ---------------------------------------------------------------- EN8

#[test]
fn en8_engine_crate_has_no_network_or_tauri_dependency() {
    let o = std::process::Command::new(env!("CARGO"))
        .args([
            "tree",
            "-p",
            "appraiser-engine",
            "-e",
            "normal",
            "--target",
            "all",
            "--prefix",
            "none",
            "--offline",
        ])
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let tree = String::from_utf8_lossy(&o.stdout);
    for bad in ["appraiser-net", "reqwest", "tauri", "hyper", "socket2"] {
        assert!(
            !tree.lines().any(|l| l.starts_with(&format!("{bad} "))),
            "{bad} in the engine's dependencies:\n{tree}"
        );
    }
    assert!(tree.lines().any(|l| l.starts_with("mlua ")), "{tree}");
}

#[test]
fn en8_engine_dispatch_comes_before_tauri_and_the_instance_lock() {
    let main = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs"))
        .unwrap()
        .replace("\r\n", "\n");
    let body = &main[main.find("fn main() {").unwrap()..];
    let dispatch = body.find("appraiser_engine::dispatch(&args)").unwrap();
    for later in [
        "tauri::generate_context!()",
        "appraiser_app::startup(",
        "tauri::Builder::default()",
        "make_platform()",
        "--self-test",
    ] {
        let at = body
            .find(later)
            .unwrap_or_else(|| panic!("{later} not in main"));
        assert!(dispatch < at, "--engine must be handled before {later}");
    }
}

/// The engine process owns no top-level window (it is a GUI-subsystem exe on Windows).
#[cfg(windows)]
#[test]
fn en8_engine_owns_no_window() {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId};
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = &mut *(lparam.0 as *mut (u32, u32));
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == state.0 {
            state.1 += 1;
        }
        BOOL(1)
    }
    let mut c = client(&payload());
    c.call("load", json!({ "code": sunder_code() }), CALL)
        .unwrap();
    let mut state = (c.pid().unwrap(), 0u32);
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut state as *mut _ as isize));
    }
    assert_eq!(state.1, 0, "top-level windows owned by the engine");
}

// ---------------------------------------------------------------- EN9

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(e.file_name()));
        } else {
            std::fs::copy(&p, to.join(e.file_name())).unwrap();
        }
    }
}

fn set_readonly(dir: &Path, ro: bool) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            set_readonly(&p, ro);
        } else {
            let mut perm = std::fs::metadata(&p).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(ro);
            std::fs::set_permissions(&p, perm).unwrap();
        }
    }
    let mut perm = std::fs::metadata(dir).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(ro);
    std::fs::set_permissions(dir, perm).unwrap();
}

#[test]
fn en9_read_only_payload_under_a_non_ascii_folder() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("Härjäsilta 測試 engine");
    if root.exists() {
        set_readonly(&root, false);
        std::fs::remove_dir_all(&root).unwrap();
    }
    let copy = root.join("engine");
    copy_dir(&payload(), &copy);
    set_readonly(&copy, true);
    let reference = common::reference();
    let mut c = client(&copy);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_reference(&mut c, &reference)
    }));
    c.shutdown();
    // nothing was written into the read-only payload
    let written: Vec<_> = walk(&copy)
        .into_iter()
        .filter(|p| !payload().join(p.strip_prefix(&copy).unwrap()).exists())
        .collect();
    set_readonly(&copy, false);
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(result.expect("engine run"), None);
    assert!(
        written.is_empty(),
        "files written into the payload: {written:?}"
    );
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}
