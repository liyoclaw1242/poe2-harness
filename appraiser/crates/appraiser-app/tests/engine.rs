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

/// Phase 3a (edit 9): the group with the second-highest value, first on a tie (the reference's
/// chosen group).
fn second_group(groups: &Value) -> Option<i64> {
    let mut g = appraiser_app::compare::groups_of(groups);
    // a stable sort on the value, highest first, as the harness's `sorted(key=-value)`
    g.sort_by(|a, b| b.value.total_cmp(&a.value));
    g.get(1).map(|x| x.index)
}

/// The reference's calls through `c`: `load` gets the sunder code, `compare_item` the check-up's
/// main group (highest value, first on a tie) as the harness used it, or the second-highest for
/// phase 3a's chosen group. Returns the first difference.
fn run_reference(c: &mut EngineClient, reference: &Value) -> Option<String> {
    let mut group: Option<i64> = None;
    let mut second: Option<i64> = None;
    for (i, call) in reference["calls"].as_array().unwrap().iter().enumerate() {
        let cmd = call["cmd"].as_str().unwrap();
        let mut args = call["args"].as_object().unwrap().clone();
        if cmd == "load" {
            args.insert("code".into(), json!(sunder_code()));
        }
        let chosen = match call["group"].as_str() {
            Some("main") => group,
            Some("second") => second,
            _ => None,
        };
        if let Some(g) = chosen {
            args.insert("group".into(), json!(g));
        }
        let res = c
            .call(cmd, Value::Object(args), CALL)
            .unwrap_or_else(|e| panic!("{cmd}: {e}"));
        if cmd == "checkup_groups" {
            // item compare edit 4: the one selection function the panel uses too
            group = appraiser_engine::buildcode::main_group(&res).map(|m| m.0);
            second = second_group(&res);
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

// ---------------------------------------------------------------- item compare, phase 2 (CP2, CP3, CP1, edit 7)

#[path = "cp/mod.rs"]
mod cp;

use appraiser_app::compare::{self, Engine, EngineFactory};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// CP2 (edit 4): the shared selection function on the reference's groups equals the harness's
/// main group (committed by tests/test_engine_reference.py from checkup.compare_build).
#[test]
fn en2_cp2_main_group_equals_the_harness() {
    let reference = common::reference();
    let main = appraiser_engine::buildcode::main_group(&reference["calls"][2]["result"]);
    assert_eq!(
        main,
        Some((
            reference["main"]["index"].as_i64().unwrap(),
            reference["main"]["skill"].as_str().unwrap().to_string()
        ))
    );
    assert_eq!(main, Some((6, "Sunder".to_string())));
}

/// The real engine, each call timed and printed (edit 11), spawns counted.
struct Timed {
    inner: EngineClient,
    seen_starts: u32,
    log: Arc<std::sync::Mutex<Vec<(String, Duration)>>>,
}

impl Engine for Timed {
    fn call(&mut self, cmd: &str, args: Value, timeout: Duration) -> Result<Value, EngineError> {
        let t = Instant::now();
        let r = Engine::call(&mut self.inner, cmd, args, timeout);
        let took = t.elapsed();
        // a first call also starts the engine: its ready time is printed apart
        let ready = self.inner.ready().map(|r| r.elapsed).unwrap_or_default();
        let started = self.inner.starts() > self.seen_starts;
        self.seen_starts = self.inner.starts();
        if started {
            println!("engine start (spawn to ready): {} ms", ready.as_millis());
        }
        println!(
            "engine call {cmd}: {} ms{}",
            took.saturating_sub(if started { ready } else { Duration::ZERO })
                .as_millis(),
            if started { " (after the start)" } else { "" }
        );
        self.log.lock().unwrap().push((cmd.to_string(), took));
        r
    }
    fn shutdown(&mut self) {
        Engine::shutdown(&mut self.inner)
    }
    fn version(&self) -> Option<String> {
        Engine::version(&self.inner)
    }
}

fn timed_factory(
    spawns: Arc<AtomicUsize>,
    log: Arc<std::sync::Mutex<Vec<(String, Duration)>>>,
) -> EngineFactory {
    let p = payload();
    Arc::new(move || {
        spawns.fetch_add(1, Ordering::SeqCst);
        Box::new(Timed {
            inner: client(&p),
            seen_starts: 0,
            log: log.clone(),
        }) as Box<dyn Engine>
    })
}

/// CP3 (edits 8, 11, 12): the sunder build pasted and the written ring and two-handed texts
/// compared through the app with one real engine: the view's rows carry the reference's
/// `compare_item` numbers (edit 8's comparison) and their strings follow from them. Fails, never
/// skips, without a payload.
#[test]
fn en2_cp3_compare_rows_equal_the_reference() {
    let reference = common::reference();
    let spawns = Arc::new(AtomicUsize::new(0));
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut a = cp::app(
        "cp3-real",
        "en",
        Some(timed_factory(spawns.clone(), log.clone())),
    );
    let t = Instant::now();
    let r = appraiser_app::bridge::paste_parse(&mut a, sunder_code()).expect("the build loads");
    println!("paste to build saved: {} ms", t.elapsed().as_millis());
    assert_eq!(
        r["build"]["facts"]["class"],
        reference["calls"][0]["result"]["className"]
    );
    assert_eq!(
        r["build"]["facts"]["level"],
        reference["calls"][0]["result"]["level"]
    );
    assert_eq!(
        r["build"]["facts"]["main_skill"],
        reference["main"]["skill"]
    );
    for (i, raw) in [(3usize, cp::ring()), (4, cp::two_hand())] {
        let want = &reference["calls"][i]["result"];
        appraiser_app::bridge::paste_parse(&mut a, raw).unwrap();
        let v = cp::wait_compare(&mut a);
        assert_eq!(v["compare"]["state"], "rows", "{v}");
        let rows = v["compare"]["rows"].as_array().unwrap();
        let slots = want["slots"].as_array().unwrap();
        assert_eq!(rows.len(), slots.len());
        for (j, (row, x)) in rows.iter().zip(slots).enumerate() {
            let expect = json!({
                "mult": x["mult"], "full_dps_ratio": x["full_dps"]["ratio"],
                "ehp_before": x["ehp"]["before"], "ehp_after": x["ehp"]["after"],
                "life_delta": x["life"]["delta"], "es_delta": x["es"]["delta"],
                "str_delta": x["str"]["delta"], "dex_delta": x["dex"]["delta"], "int_delta": x["int"]["delta"],
                "resists": x["resists"].as_array().unwrap().iter().map(|r| json!({
                    "type": r["type"], "before": r["before"], "after": r["after"],
                    "below_max": r["below_max"], "max_after": r["max_after"],
                })).collect::<Vec<_>>(),
            });
            assert_eq!(
                common::diff(&format!("call {i} row {j}"), &row["values"], &expect),
                None
            );
            // the strings follow from the numbers
            let (slot, lines) = compare::row_msgs(x, Some("Sunder"));
            let en = |m: &appraiser_core::msg::Msg| appraiser_app::i18n::text("en", m).0;
            assert_eq!(row["slot"], en(&slot));
            assert_eq!(
                row["lines"],
                json!(lines.iter().map(en).collect::<Vec<_>>())
            );
        }
    }
    // the ring's figures as the panel prints them
    let v = {
        appraiser_app::bridge::paste_parse(&mut a, cp::ring()).unwrap();
        cp::wait_compare(&mut a)
    };
    let first = v["compare"]["rows"][0]["lines"].clone();
    assert_eq!(first[0], "Sunder <×1.01");
    assert_eq!(first[1], "Full DPS n/a");
    assert_eq!(first[2], "EHP -10.4%");
    // the printed format stays a literal; the number is the reference's (it moves with PoB data:
    // 1.0's Greater Body Rune moved sunder's life)
    let life = &reference["calls"][3]["result"]["slots"][0]["life"]["delta"];
    assert!(life.is_i64(), "{life}");
    assert_eq!(first[3], format!("Life +{life}"));
    assert!(first
        .as_array()
        .unwrap()
        .iter()
        .any(|l| l == "Chaos resistance 57% (below max 75%)"));
    assert!(first
        .as_array()
        .unwrap()
        .iter()
        .any(|l| l == "Strength +24"));
    assert_eq!(
        spawns.load(Ordering::SeqCst),
        1,
        "one engine for both items"
    );
    let calls = log.lock().unwrap().clone();
    let names: Vec<&str> = calls.iter().map(|c| c.0.as_str()).collect();
    assert_eq!(
        names,
        [
            "load",
            "checkup_prepare",
            "checkup_groups",
            "compare_item",
            "compare_item",
            "compare_item"
        ]
    );
    // edit 11: each call's time against its stated timeout (printed above; not tuned here)
    for (cmd, took) in calls {
        let limit = if cmd == "compare_item" {
            compare::COMPARE_TIMEOUT
        } else {
            compare::LOAD_TIMEOUT
        };
        assert!(took < limit, "{cmd} took {took:?}");
    }
}

/// CP1 with the real engine: `build.txt` survives a restart and is loaded at launch, before any
/// capture.
#[test]
fn cp1_real_engine_loads_the_saved_build_at_launch() {
    let dir = cp::fresh_settings("cp1-real", "en");
    std::fs::write(dir.join("build.txt"), sunder_code()).unwrap();
    let spawns = Arc::new(AtomicUsize::new(0));
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut a = cp::app_on(
        &dir,
        Some(timed_factory(spawns.clone(), log.clone())),
        appraiser_shell::fake::FakePlatform::default(),
    );
    assert!(a.engine_started());
    cp::wait_build(&mut a);
    assert_eq!(spawns.load(Ordering::SeqCst), 1);
    assert!(matches!(
        a.build_state(),
        Some(compare::BuildState::Ready(_))
    ));
    let line = appraiser_app::bridge::get_settings(&a)["build"]["line"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        line.contains("Mercenary") && line.contains("95") && line.contains("Sunder"),
        "{line}"
    );
    let h = a.take_engine().unwrap();
    assert!(
        h.quit(compare::QUIT_WAIT),
        "quit within two seconds when idle"
    );
}

/// Edit 7: after the tray process exits (killed, or exiting without stopping the engine) the
/// engine exits within 5 s because its stdin closed. The tray is this test binary re-run as a
/// helper that starts the real engine and prints its process id.
#[test]
fn cp6_the_engine_exits_after_the_tray_process() {
    for mode in ["kill", "exit"] {
        let mut helper = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "cp6_helper_holds_an_engine",
                "--exact",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("CP6_HELPER", mode)
            .env("APPRAISER_ENGINE_PAYLOAD", payload())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut out = std::io::BufReader::new(helper.stdout.take().unwrap());
        let mut pid = None;
        let mut line = String::new();
        while std::io::BufRead::read_line(&mut out, &mut line).unwrap() > 0 {
            // libtest prints the test's name on the same line
            if let Some(p) = line.split("ENGINE_PID ").nth(1) {
                pid = p.trim().parse::<u32>().ok();
                break;
            }
            line.clear();
        }
        let pid = pid.expect("the helper's engine pid");
        assert!(alive(pid), "{mode}: the engine runs while the tray runs");
        if mode == "kill" {
            helper.kill().unwrap();
        }
        let _ = helper.wait();
        let t = Instant::now();
        while alive(pid) && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let took = t.elapsed();
        println!(
            "{mode}: engine exited {} ms after the tray process",
            took.as_millis()
        );
        assert!(!alive(pid), "{mode}: the engine outlived the tray");
        assert!(took < Duration::from_secs(5), "{mode}: {took:?}");
    }
}

#[test]
#[ignore = "run by cp6_the_engine_exits_after_the_tray_process only"]
fn cp6_helper_holds_an_engine() {
    let Ok(mode) = std::env::var("CP6_HELPER") else {
        return;
    };
    let mut c = client(&payload());
    c.call("load", json!({ "code": sunder_code() }), CALL)
        .unwrap();
    println!("ENGINE_PID {}", c.pid().unwrap());
    use std::io::Write;
    std::io::stdout().flush().unwrap();
    if mode == "exit" {
        // the process ends without stopping the engine (no destructor runs)
        std::process::exit(0);
    }
    std::thread::sleep(Duration::from_secs(120));
}

fn alive(pid: u32) -> bool {
    if cfg!(windows) {
        std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()))
            .unwrap_or(false)
    } else {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
}

// ---------------------------------------------------------------- item compare, phase 3a (P1, P3, P6)

/// The view's rows against a reference `compare_item` result (edit 8's comparison), and their
/// strings from the numbers.
fn rows_equal(v: &Value, want: &Value, skill: &str, what: &str) {
    assert_eq!(v["compare"]["state"], "rows", "{what}: {v}");
    let rows = v["compare"]["rows"].as_array().unwrap();
    let slots = want["slots"].as_array().unwrap();
    assert_eq!(rows.len(), slots.len(), "{what}");
    for (j, (row, x)) in rows.iter().zip(slots).enumerate() {
        let expect = json!({
            "mult": x["mult"], "full_dps_ratio": x["full_dps"]["ratio"],
            "ehp_before": x["ehp"]["before"], "ehp_after": x["ehp"]["after"],
            "life_delta": x["life"]["delta"], "es_delta": x["es"]["delta"],
            "str_delta": x["str"]["delta"], "dex_delta": x["dex"]["delta"], "int_delta": x["int"]["delta"],
            "resists": x["resists"].as_array().unwrap().iter().map(|r| json!({
                "type": r["type"], "before": r["before"], "after": r["after"],
                "below_max": r["below_max"], "max_after": r["max_after"],
            })).collect::<Vec<_>>(),
        });
        assert_eq!(
            common::diff(&format!("{what} row {j}"), &row["values"], &expect),
            None
        );
        let (slot, lines) = compare::row_msgs(x, Some(skill));
        let en = |m: &appraiser_core::msg::Msg| appraiser_app::i18n::text("en", m).0;
        assert_eq!(row["slot"], en(&slot));
        assert_eq!(
            row["lines"],
            json!(lines.iter().map(en).collect::<Vec<_>>())
        );
    }
}

/// P1 (edit 11) with the real engine: load → prepare → groups through the app, the second-highest
/// group chosen in the settings window, then `compare_item{group: G}` on the ring: the rows carry
/// the reference's chosen-group numbers. Fails, never skips, without a payload.
#[test]
fn en2_p1_chosen_group_rows_equal_the_reference() {
    let reference = common::reference();
    let spawns = Arc::new(AtomicUsize::new(0));
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut a = cp::app("p1-real", "en", Some(timed_factory(spawns.clone(), log)));
    let r = appraiser_app::bridge::paste_parse(&mut a, sunder_code()).expect("the build loads");
    // edit 1 (f): the PoB version from the engine's ready line, carried through the worker
    let pob = reference["ready"]["version"].as_str().unwrap();
    assert_eq!(r["build"]["facts"]["pob"], pob);
    assert!(r["build"]["line"]
        .as_str()
        .unwrap()
        .contains(&format!("PoB {pob}")));
    // edit 9: G is the second-highest value of the reference's groups, and the engine's
    let groups = &reference["calls"][2]["result"];
    let g = second_group(groups).unwrap();
    assert_eq!(g, reference["second"]["index"].as_i64().unwrap());
    let skill = reference["second"]["skill"].as_str().unwrap();
    appraiser_app::bridge::menu_action(&mut a, json!({"action": "set_main_group", "index": g}))
        .expect("a measurable group");
    appraiser_app::bridge::paste_parse(&mut a, cp::ring()).unwrap();
    let v = cp::wait_compare(&mut a);
    assert_eq!(reference["calls"][5]["group"], "second");
    rows_equal(&v, &reference["calls"][5]["result"], skill, "chosen group");
    assert_eq!(
        v["compare"]["header"],
        format!("Measured with {skill} (chosen), weapon set 1")
    );
    assert_eq!(spawns.load(Ordering::SeqCst), 1);
}

/// P3 (edit 3) with the real engine: the sunder build with its Spark group on weapon set 2 only
/// (the reference's edits), Spark chosen: the two-handed weapon compares against weapon set 2, the
/// set-1 weapon slots are skipped as "other weapon set", and the rows equal the reference.
#[test]
fn en2_p3_a_set_2_group_compares_against_weapon_set_2() {
    let reference = common::reference();
    let set2 = &reference["set2"];
    let spawns = Arc::new(AtomicUsize::new(0));
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut a = cp::app("p3-real", "en", Some(timed_factory(spawns, log)));
    appraiser_app::bridge::paste_parse(&mut a, cp::set2_code()).expect("the build loads");
    let s = appraiser_app::bridge::get_settings(&a);
    let options = s["build"]["picker"]["options"].as_array().unwrap().clone();
    assert!(
        options
            .iter()
            .any(|o| o["label"] == "Spark · Set 2 · level 2"),
        "{options:?}"
    );
    let g = set2["group"].as_i64().unwrap();
    appraiser_app::bridge::menu_action(&mut a, json!({"action": "set_main_group", "index": g}))
        .expect("the Set 2 group is listed");
    appraiser_app::bridge::paste_parse(&mut a, cp::two_hand()).unwrap();
    let v = cp::wait_compare(&mut a);
    rows_equal(&v, &set2["calls"][3]["result"], "Spark", "set 2");
    assert_eq!(
        v["compare"]["header"],
        "Measured with Spark (chosen), weapon set 2"
    );
    // edit 3: the set-1 weapon slots are "other weapon set"
    let skipped = v["compare"]["skipped"].as_array().unwrap();
    assert!(
        skipped
            .iter()
            .any(|x| x == "Weapon 1: the other weapon set, not compared"),
        "{skipped:?}"
    );
    assert!(set2["calls"][3]["result"]["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["slot"] == "Weapon 1" && x["reason"] == "other weapon set"));
}

/// P6 (edit 1) with the real engine: (a) an unknown tree version gives the newer sentence and is
/// not saved; (c) the same engine then loads sunder with its reference facts; (d) a code whose
/// XML PoB cannot parse is "could not read" and not saved; (f) the PoB version on the build line.
#[test]
fn en2_p6_refused_and_unreadable_builds_with_the_real_engine() {
    let reference = common::reference();
    let pob = reference["ready"]["version"].as_str().unwrap();
    // the engine itself: refused before the build is touched, then sunder in the same process
    let mut c = client(&payload());
    let tree = cp::edit_once(
        &cp::sunder_xml(),
        "treeVersion=\"0_5\"",
        "treeVersion=\"9_9\"",
    );
    let target = cp::edit_once(
        &cp::sunder_xml(),
        "targetVersion=\"0_1\"",
        "targetVersion=\"0_2\"",
    );
    for (xml, newer) in [
        (&tree, true),
        (&target, true),
        (&"not xml".to_string(), false),
    ] {
        match c.call("load", json!({ "xml": xml }), CALL) {
            Err(EngineError::Failed(m)) => {
                assert_eq!(compare::refusal(&m), newer.then_some(true), "{m}")
            }
            other => panic!("{other:?}"),
        }
        let load = c
            .call("load", json!({ "code": sunder_code() }), CALL)
            .unwrap();
        assert_eq!(
            common::diff(
                "load after a refusal",
                &load,
                &reference["calls"][0]["result"]
            ),
            None
        );
    }
    assert_eq!(c.starts(), 1, "a refusal leaves the engine working");
    c.shutdown();
    // through the app
    let dir = cp::fresh_settings("p6-real", "en");
    let spawns = Arc::new(AtomicUsize::new(0));
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut a = cp::app_on(
        &dir,
        Some(timed_factory(spawns.clone(), log)),
        appraiser_shell::fake::FakePlatform::default(),
    );
    let newer = appraiser_app::i18n::text("en", &compare::newer_msg(Some(pob))).0;
    assert_eq!(
        appraiser_app::bridge::paste_parse(&mut a, cp::code_of(&tree)),
        Err(newer)
    );
    assert!(!dir.join("build.txt").exists());
    // a PathOfBuilding2 root the classifier accepts but PoB cannot parse
    let broken =
        cp::code_of("<?xml version=\"1.0\"?>\n<PathOfBuilding2><Build targetVersion=\"0_1\">");
    assert_eq!(
        appraiser_app::bridge::paste_parse(&mut a, broken),
        Err(appraiser_app::i18n::key("en", "build.not_read"))
    );
    assert!(!dir.join("build.txt").exists());
    assert_eq!(a.build_state(), None);
    let r = appraiser_app::bridge::paste_parse(&mut a, sunder_code()).expect("sunder loads");
    assert_eq!(r["build"]["facts"]["class"], "Mercenary");
    assert_eq!(r["build"]["facts"]["level"], 95);
    let line = r["build"]["line"].as_str().unwrap();
    assert!(
        line.contains(&format!("PoB {pob}")) && !line.contains("newer"),
        "{line}"
    );
    // the engine was shut down after each refusal: a fresh one per load
    assert_eq!(spawns.load(Ordering::SeqCst), 3);
}

// ---------------------------------------------------------------- item compare, phase 3b (J5)

/// J5 with the real engine: the sunder build pasted, then the reference's written flask, For
/// Utopia charm and jewel through the app with one engine: each view's rows carry the reference's
/// `compare_item` numbers (edit 8's comparison) and their strings follow from them; the toggle
/// headers and PoB's socket numbers. Fails, never skips, without a payload.
#[test]
fn en2_p3b_flask_charm_and_jewel_rows_equal_the_reference() {
    let reference = common::reference();
    let spawns = Arc::new(AtomicUsize::new(0));
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut a = cp::app("p3b-real", "en", Some(timed_factory(spawns.clone(), log)));
    appraiser_app::bridge::paste_parse(&mut a, sunder_code()).expect("the build loads");
    let mut heads = Vec::new();
    for (i, raw) in [(6usize, cp::flask()), (7, cp::charm()), (8, cp::jewel())] {
        assert_eq!(reference["calls"][i]["group"], "main");
        appraiser_app::bridge::paste_parse(&mut a, raw).unwrap();
        let v = cp::wait_compare(&mut a);
        rows_equal(
            &v,
            &reference["calls"][i]["result"],
            "Sunder",
            &format!("call {i}"),
        );
        heads.extend(
            v["compare"]["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["slot"].as_str().unwrap().to_string()),
        );
        assert_eq!(v["compare"]["skipped"], json!([]));
    }
    assert_eq!(
        heads,
        [
            "Activating this flask (Flask 1)",
            "Activating this charm",
            "Jewel socket 1: Carrion Spark, Ruby",
            "Jewel socket 2: Brood Ember, Ruby",
            "Jewel socket 3: Split Personality, Ruby"
        ]
    );
    assert_eq!(
        spawns.load(Ordering::SeqCst),
        1,
        "one engine for the three items"
    );
}
