//! `EngineClient`: runs `<exe> --engine <payload>` as a child process and talks JSON lines to it.
//!
//! - Waits for the ready line (`{"id":0,"ok":true,"result":{"ready":true,...}}`).
//! - Each request carries an id; the response with that id is returned. A request that is not
//!   answered within its timeout kills the engine; the next request starts a new one and replays
//!   the last `load` and `checkup_prepare` first. An engine that exits is restarted the same way.
//!   A replay that fails kills the new engine and is reported; a `load` that fails or times out
//!   leaves no build to replay.
//! - stderr (PoB's chatter) is read and discarded on its own thread, so it can never stall the
//!   engine or reach the JSON channel. Lines may end in `\r\n`.
//! - The child never inherits `REGENERATE_MOD_CACHE`; on Windows it starts with
//!   `CREATE_NO_WINDOW`.

use serde_json::{json, Map, Value};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// The default wait for the ready line.
pub const READY_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// The program to start: `appraiser-tray` (the current exe in the app).
    pub exe: PathBuf,
    /// Its arguments: `--engine <payload>`.
    pub args: Vec<OsString>,
    pub ready_timeout: Duration,
}

impl EngineConfig {
    /// `exe --engine <payload>`.
    pub fn new(exe: PathBuf, payload: &Path) -> Self {
        Self {
            exe,
            args: vec![crate::ENGINE_ARG.into(), payload.as_os_str().to_owned()],
            ready_timeout: READY_TIMEOUT,
        }
    }

    /// The current exe as the engine, on `payload` (`engine/` beside the exe in a release).
    pub fn current_exe(payload: &Path) -> std::io::Result<Self> {
        Ok(Self::new(std::env::current_exe()?, payload))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum EngineError {
    /// The engine could not be started or did not send its ready line.
    Start(String),
    /// No response within the timeout; the engine was killed.
    Timeout { cmd: String, after: Duration },
    /// The engine exited (or closed stdout) before answering.
    Exited(String),
    /// The engine answered `ok:false`.
    Failed(String),
    /// A line on stdout that is not a JSON object.
    Protocol(String),
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineError::Start(m) => write!(f, "engine did not start: {m}"),
            EngineError::Timeout { cmd, after } => {
                write!(f, "engine did not answer {cmd} within {after:?}")
            }
            EngineError::Exited(m) => write!(f, "engine exited: {m}"),
            EngineError::Failed(m) => write!(f, "engine error: {m}"),
            EngineError::Protocol(m) => write!(f, "engine protocol error: {m}"),
        }
    }
}

impl std::error::Error for EngineError {}

struct Running {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
}

impl Running {
    fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What the ready line said.
#[derive(Debug, Clone, PartialEq)]
pub struct Ready {
    pub version: Option<String>,
    pub pinned_stats: Option<i64>,
    /// Time from spawn to the ready line.
    pub elapsed: Duration,
}

pub struct EngineClient {
    cfg: EngineConfig,
    running: Option<Running>,
    next_id: u64,
    last_load: Option<Map<String, Value>>,
    prepared: bool,
    ready: Option<Ready>,
    starts: u32,
}

/// One response line: `{"id":..,"ok":..,"result":..,"error":..}`, line ending already removed.
fn parse_line(line: &str) -> Result<Value, EngineError> {
    match serde_json::from_str::<Value>(line) {
        Ok(v) if v.is_object() => Ok(v),
        _ => Err(EngineError::Protocol(format!(
            "not a JSON object: {}",
            line.chars().take(200).collect::<String>()
        ))),
    }
}

impl EngineClient {
    pub fn new(cfg: EngineConfig) -> Self {
        Self {
            cfg,
            running: None,
            next_id: 1,
            last_load: None,
            prepared: false,
            ready: None,
            starts: 0,
        }
    }

    /// The last ready line (after the engine has started).
    pub fn ready(&self) -> Option<&Ready> {
        self.ready.as_ref()
    }

    /// How many times an engine process was started.
    pub fn starts(&self) -> u32 {
        self.starts
    }

    /// The running engine's process id.
    pub fn pid(&self) -> Option<u32> {
        self.running.as_ref().map(|r| r.child.id())
    }

    /// Whether an engine process is running (it is reaped if it has exited).
    pub fn is_running(&mut self) -> bool {
        if let Some(r) = self.running.as_mut() {
            if matches!(r.child.try_wait(), Ok(None)) {
                return true;
            }
            if let Some(r) = self.running.take() {
                r.kill();
            }
        }
        false
    }

    /// Starts the engine if none is running (replaying the last build), and waits for ready.
    pub fn start(&mut self) -> Result<&Ready, EngineError> {
        if !self.is_running() {
            self.spawn()?;
            // an engine whose replay failed has no build (or the wrong one): it is not kept
            if let Err(e) = self.replay() {
                self.drop_engine();
                return Err(e);
            }
        }
        Ok(self.ready.as_ref().expect("set by spawn"))
    }

    fn spawn(&mut self) -> Result<(), EngineError> {
        let started = Instant::now();
        let mut cmd = Command::new(&self.cfg.exe);
        cmd.args(&self.cfg.args)
            .env_remove("REGENERATE_MOD_CACHE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| EngineError::Start(format!("{}: {e}", self.cfg.exe.display())))?;
        self.starts += 1;
        let stdin = child.stdin.take().expect("piped");
        let stdout = child.stdout.take().expect("piped");
        let mut stderr = child.stderr.take().expect("piped");
        // stderr: drained and discarded
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            while matches!(stderr.read(&mut buf), Ok(n) if n > 0) {}
        });
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                match r.read_until(b'\n', &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let line = String::from_utf8_lossy(&buf)
                            .trim_end_matches(['\r', '\n'])
                            .to_string();
                        if !line.trim().is_empty() && tx.send(line).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        let mut run = Running {
            child,
            stdin,
            lines: rx,
        };
        let line = match run.lines.recv_timeout(self.cfg.ready_timeout) {
            Ok(l) => l,
            Err(e) => {
                let status = run.child.try_wait().ok().flatten();
                run.kill();
                return Err(EngineError::Start(match e {
                    RecvTimeoutError::Timeout => {
                        format!("no ready line within {:?}", self.cfg.ready_timeout)
                    }
                    RecvTimeoutError::Disconnected => {
                        format!("exited before the ready line ({status:?})")
                    }
                }));
            }
        };
        let v = match parse_line(&line) {
            Ok(v) => v,
            Err(e) => {
                run.kill();
                return Err(EngineError::Start(e.to_string()));
            }
        };
        if v["ok"] != json!(true) || v["result"]["ready"] != json!(true) {
            run.kill();
            return Err(EngineError::Start(format!("unexpected first line {v}")));
        }
        self.ready = Some(Ready {
            version: v["result"]["version"].as_str().map(str::to_string),
            pinned_stats: v["result"]["pinnedStats"].as_i64(),
            elapsed: started.elapsed(),
        });
        self.running = Some(run);
        Ok(())
    }

    /// After a restart: the last build is loaded and prepared again.
    fn replay(&mut self) -> Result<(), EngineError> {
        let timeout = self.cfg.ready_timeout;
        if let Some(load) = self.last_load.clone() {
            self.send("load", &load, timeout)?;
            if self.prepared {
                self.send("checkup_prepare", &Map::new(), timeout)?;
            }
        }
        Ok(())
    }

    /// Sends one request and returns its `result`. `args` is a JSON object (or null).
    pub fn call(
        &mut self,
        cmd: &str,
        args: Value,
        timeout: Duration,
    ) -> Result<Value, EngineError> {
        let args = match args {
            Value::Object(m) => m,
            Value::Null => Map::new(),
            other => {
                return Err(EngineError::Protocol(format!(
                    "arguments must be an object, not {other}"
                )))
            }
        };
        // `load` and `new` replace the build: the previous one is forgotten first, so a restart
        // after a failed or timed-out `load` never brings it back, and is not replayed before them
        if matches!(cmd, "load" | "new") {
            self.last_load = None;
            self.prepared = false;
        }
        self.start()?;
        let res = self.send(cmd, &args, timeout);
        match (cmd, &res) {
            ("load", Ok(_)) => self.last_load = Some(args),
            ("checkup_prepare", Ok(_)) => self.prepared = true,
            ("checkup_prepare", Err(_)) => self.prepared = false,
            _ => {}
        }
        res
    }

    /// Sends a raw line (for tests of the engine's own error handling) and returns the response.
    pub fn call_raw(&mut self, line: &str, timeout: Duration) -> Result<Value, EngineError> {
        self.start()?;
        let run = self.running.as_mut().expect("started");
        if let Err(e) = writeln!(run.stdin, "{line}").and_then(|_| run.stdin.flush()) {
            self.drop_engine();
            return Err(EngineError::Exited(e.to_string()));
        }
        self.receive(None, "raw", timeout)
    }

    fn send(
        &mut self,
        cmd: &str,
        args: &Map<String, Value>,
        timeout: Duration,
    ) -> Result<Value, EngineError> {
        let id = self.next_id;
        self.next_id += 1;
        let mut req = args.clone();
        req.insert("id".into(), json!(id));
        req.insert("cmd".into(), json!(cmd));
        let line = Value::Object(req).to_string();
        let run = self.running.as_mut().expect("started");
        if let Err(e) = run
            .stdin
            .write_all(line.as_bytes())
            .and_then(|_| run.stdin.write_all(b"\n"))
            .and_then(|_| run.stdin.flush())
        {
            self.drop_engine();
            return Err(EngineError::Exited(e.to_string()));
        }
        let v = self.receive(Some(id), cmd, timeout)?;
        if v["ok"] == json!(true) {
            Ok(v.get("result").cloned().unwrap_or(Value::Null))
        } else {
            Err(EngineError::Failed(
                v["error"].as_str().unwrap_or("unknown error").to_string(),
            ))
        }
    }

    /// The response with `id` (any id when `None`); lines for other ids are skipped.
    fn receive(
        &mut self,
        id: Option<u64>,
        cmd: &str,
        timeout: Duration,
    ) -> Result<Value, EngineError> {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let run = self.running.as_mut().expect("started");
            match run.lines.recv_timeout(left) {
                Ok(line) => {
                    let v = parse_line(&line)?;
                    if id.is_none() || v["id"].as_u64() == id {
                        return Ok(v);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.drop_engine();
                    return Err(EngineError::Timeout {
                        cmd: cmd.to_string(),
                        after: timeout,
                    });
                }
                Err(RecvTimeoutError::Disconnected) => {
                    self.drop_engine();
                    return Err(EngineError::Exited(format!("while waiting for {cmd}")));
                }
            }
        }
    }

    fn drop_engine(&mut self) {
        if let Some(r) = self.running.take() {
            r.kill();
        }
    }

    /// Stops the engine: stdin closed, then killed if it has not exited within two seconds.
    pub fn shutdown(&mut self) {
        if let Some(mut r) = self.running.take() {
            drop(r.stdin);
            let until = Instant::now() + Duration::from_secs(2);
            while Instant::now() < until {
                if matches!(r.child.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let _ = r.child.kill();
            let _ = r.child.wait();
        }
    }
}

impl Drop for EngineClient {
    fn drop(&mut self) {
        self.drop_engine();
    }
}
