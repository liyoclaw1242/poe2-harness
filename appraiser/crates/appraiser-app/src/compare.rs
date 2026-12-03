//! Appraiser item compare, phase 2 (docs/research/2026-12-03-appraiser-compare-ui.md): the saved
//! build (`build.txt` in the settings folder), the engine worker that owns the engine, and the
//! panel's compare section as the page sees it.
//!
//! The engine worker is a thread of its own: the timer thread and every command only send it jobs
//! and poll its events, so no engine call ever runs on the timer thread or under the state lock
//! (CP4). The build code is never written to the log or put in a view: only its facts are.

use crate::i18n;
use appraiser_core::msg::Msg;
use appraiser_engine::{EngineClient, EngineError};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The saved build, in the settings folder.
pub const BUILD_FILE: &str = "build.txt";

/// Measured by `en2_cp3_compare_rows_equal_the_reference` (it prints each call; macOS, Apple M4,
/// debug build, three runs, 2026-12-03): engine start 3.4–3.7 s (covered by the client's own
/// `READY_TIMEOUT`), then `load` 1.3–1.5 s, `checkup_prepare` 0.15–0.22 s, `checkup_groups`
/// 0.41–0.53 s. 30 s per call is twenty times the slowest; stated once and not tuned afterwards
/// (edit 11). CI run 47028366856 (debug build): windows-latest start 3.2 s, `load` 0.54 s,
/// `checkup_prepare` 0.07 s, `checkup_groups` 0.25 s, `compare_item` 0.19–0.25 s; macos-latest
/// start 8.6 s, `load` 3.9 s, `checkup_prepare` 0.48 s, `checkup_groups` 1.0 s, `compare_item`
/// 0.55–0.70 s. The slowest call is under a seventh of its timeout.
pub const LOAD_TIMEOUT: Duration = Duration::from_secs(30);
/// `compare_item` took 0.17–0.35 s in the same runs (ring: two slots; two-handed: one); 20 s,
/// stated once (edit 11).
pub const COMPARE_TIMEOUT: Duration = Duration::from_secs(20);
/// How long the paste window waits for a pasted build (edit 1): the engine's start, then the
/// three calls of a load.
pub const PASTE_WAIT: Duration = Duration::from_secs(
    appraiser_engine::client::READY_TIMEOUT.as_secs() + 3 * LOAD_TIMEOUT.as_secs(),
);
/// Quit waits this long for the engine worker (edit 7).
pub const QUIT_WAIT: Duration = Duration::from_secs(2);

// ---------------------------------------------------------------- the engine and its factory

/// What the worker needs of an engine: `EngineClient`, or a test's fake.
pub trait Engine: Send {
    fn call(&mut self, cmd: &str, args: Value, timeout: Duration) -> Result<Value, EngineError>;
    /// Stops the engine process (stdin closed, then killed after two seconds).
    fn shutdown(&mut self);
}

impl Engine for EngineClient {
    fn call(&mut self, cmd: &str, args: Value, timeout: Duration) -> Result<Value, EngineError> {
        EngineClient::call(self, cmd, args, timeout)
    }
    fn shutdown(&mut self) {
        EngineClient::shutdown(self)
    }
}

/// Makes an engine; called by the worker only when it first needs one (edit 7: spawns are
/// counted through it in tests).
pub type EngineFactory = Arc<dyn Fn() -> Box<dyn Engine> + Send + Sync>;

/// The engine payload (edit 7): `<exe_dir>/engine` in a release; in a non-release build
/// `APPRAISER_ENGINE_PAYLOAD` first. `None` when neither holds a payload.
pub fn payload_dir(
    exe_dir: Option<&Path>,
    env: Option<&std::ffi::OsStr>,
    release: bool,
) -> Option<PathBuf> {
    let is_payload = |p: &Path| p.join("manifest.xml").is_file() && p.join("src").is_dir();
    if !release {
        if let Some(p) = env.filter(|p| !p.is_empty()).map(PathBuf::from) {
            if is_payload(&p) {
                return Some(p);
            }
        }
    }
    exe_dir.map(|d| d.join("engine")).filter(|p| is_payload(p))
}

/// The real engine: this exe with `--engine <payload>`.
pub fn client_factory(exe: PathBuf, payload: PathBuf) -> EngineFactory {
    Arc::new(move || {
        Box::new(EngineClient::new(appraiser_engine::EngineConfig::new(
            exe.clone(),
            &payload,
        ))) as Box<dyn Engine>
    })
}

// ---------------------------------------------------------------- the worker

/// What the state asks of the engine worker.
pub enum Job {
    /// Load a build; `gen` is its generation (edit 6). `reply` answers the paste window.
    Load {
        code: String,
        gen: u64,
        reply: Option<Sender<LoadOutcome>>,
    },
    /// Compare an item on the build of generation `gen`; `id` is the state's `compare_id`.
    Compare { raw: String, id: u64, gen: u64 },
    /// Stop the engine and forget the build ("Remove build", quit).
    Stop,
}

/// A build's facts (edit 3): never its code.
#[derive(Clone, Debug, PartialEq)]
pub struct BuildFacts {
    pub class_name: String,
    pub ascendancy: Option<String>,
    pub level: Option<i64>,
    /// The check-up's main group: (index, skill name); `None` for no group with a value above 0.
    pub main: Option<(i64, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LoadOutcome {
    Loaded(BuildFacts),
    /// PoB could not read the code (`load` answered `ok:false`).
    Unreadable,
    /// The engine failed, timed out or exited: the kind and the command, never a message.
    Failed {
        kind: &'static str,
        cmd: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum CompareOutcome {
    Result(Value),
    Failed {
        kind: &'static str,
        cmd: String,
    },
    /// The worker holds no build of that generation.
    NoBuild,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Loaded {
        gen: u64,
        outcome: LoadOutcome,
    },
    Compared {
        id: u64,
        gen: u64,
        outcome: CompareOutcome,
    },
}

/// The kind of an engine error, for the log (edit 10: never the Lua message).
pub fn error_kind(e: &EngineError) -> &'static str {
    match e {
        EngineError::Start(_) => "start",
        EngineError::Timeout { .. } => "timeout",
        EngineError::Exited(_) => "exited",
        EngineError::Failed(_) => "failed",
        EngineError::Protocol(_) => "protocol",
    }
}

/// The interface thread's side of the engine worker.
pub struct EngineHandle {
    tx: Option<Sender<Job>>,
    rx: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
}

impl EngineHandle {
    pub fn spawn(factory: EngineFactory) -> EngineHandle {
        let (tx, jobs) = channel();
        let (events, rx) = channel();
        let thread = std::thread::Builder::new()
            .name("engine".into())
            .spawn(move || run(factory, jobs, events))
            .ok();
        EngineHandle {
            tx: Some(tx),
            rx,
            thread,
        }
    }

    /// Never blocks.
    pub fn submit(&self, job: Job) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(job);
        }
    }

    /// Never blocks.
    pub fn poll(&self) -> Option<Event> {
        self.rx.try_recv().ok()
    }

    /// Quit (edit 7): Stop, then the worker is told no more jobs come; waits at most `wait` for
    /// it to finish. Whether it finished.
    pub fn quit(mut self, wait: Duration) -> bool {
        self.submit(Job::Stop);
        self.tx = None;
        let until = Instant::now() + wait;
        let Some(t) = self.thread.take() else {
            return true;
        };
        while Instant::now() < until {
            if t.is_finished() {
                let _ = t.join();
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }
}

struct Current {
    code: String,
    gen: u64,
    group: Option<i64>,
}

// ENGINE CALLS BEGIN: the only place an engine is called (CP4 source test)
struct Worker {
    factory: EngineFactory,
    engine: Option<Box<dyn Engine>>,
    current: Option<Current>,
    /// The engine's build is not `current` (a load failed after it): load it again first.
    reload: bool,
}

fn run(factory: EngineFactory, jobs: Receiver<Job>, events: Sender<Event>) {
    let mut w = Worker {
        factory,
        engine: None,
        current: None,
        reload: false,
    };
    while let Ok(first) = jobs.recv() {
        let mut batch = vec![first];
        batch.extend(jobs.try_iter());
        // a Stop makes everything queued before it moot
        if let Some(i) = batch.iter().rposition(|j| matches!(j, Job::Stop)) {
            for j in batch.drain(..=i) {
                if let Job::Load {
                    gen,
                    reply: Some(r),
                    ..
                } = j
                {
                    let outcome = LoadOutcome::Failed {
                        kind: "stopped",
                        cmd: "load".into(),
                    };
                    let _ = events.send(Event::Loaded {
                        gen,
                        outcome: outcome.clone(),
                    });
                    let _ = r.send(outcome);
                }
            }
            w.stop();
        }
        // edit 5: only the newest compare runs; the older ones are dropped unanswered
        let newest = batch.iter().rposition(|j| matches!(j, Job::Compare { .. }));
        for (i, job) in batch.into_iter().enumerate() {
            match job {
                Job::Load { code, gen, reply } => {
                    let outcome = w.load(code, gen);
                    // the event first, so the paste window's reply finds it queued
                    let _ = events.send(Event::Loaded {
                        gen,
                        outcome: outcome.clone(),
                    });
                    if let Some(r) = reply {
                        let _ = r.send(outcome);
                    }
                }
                Job::Compare { raw, id, gen } if Some(i) == newest => {
                    let outcome = w.compare(&raw, gen);
                    let _ = events.send(Event::Compared { id, gen, outcome });
                }
                _ => {}
            }
        }
    }
    w.stop();
}

impl Worker {
    fn engine(&mut self) -> &mut Box<dyn Engine> {
        let f = self.factory.clone();
        self.engine.get_or_insert_with(|| f())
    }

    fn stop(&mut self) {
        if let Some(mut e) = self.engine.take() {
            e.shutdown();
        }
        self.current = None;
        self.reload = false;
    }

    /// `load` → `checkup_prepare` → `checkup_groups` (the harness's `compare`).
    fn load_calls(&mut self, code: &str) -> Result<(Value, Option<(i64, String)>), EngineError> {
        let e = self.engine();
        let load = e.call("load", json!({ "code": code }), LOAD_TIMEOUT)?;
        e.call("checkup_prepare", Value::Null, LOAD_TIMEOUT)?;
        let groups = e.call("checkup_groups", Value::Null, LOAD_TIMEOUT)?;
        Ok((load, appraiser_engine::buildcode::main_group(&groups)))
    }

    fn load(&mut self, code: String, gen: u64) -> LoadOutcome {
        match self.load_calls(&code) {
            Ok((load, main)) => {
                let text = |k: &str| {
                    load[k]
                        .as_str()
                        .filter(|s| !s.is_empty() && *s != "None")
                        .map(str::to_string)
                };
                let facts = BuildFacts {
                    class_name: text("className").unwrap_or_default(),
                    ascendancy: text("ascendancy"),
                    level: load["level"].as_i64(),
                    main: main.clone(),
                };
                self.current = Some(Current {
                    code,
                    gen,
                    group: main.map(|m| m.0),
                });
                self.reload = false;
                LoadOutcome::Loaded(facts)
            }
            Err(e) => {
                // the engine's build is no longer the stored one (edit 6)
                self.reload = self.current.is_some();
                match e {
                    EngineError::Failed(_) => LoadOutcome::Unreadable,
                    e => LoadOutcome::Failed {
                        kind: error_kind(&e),
                        cmd: "load".into(),
                    },
                }
            }
        }
    }

    fn compare(&mut self, raw: &str, gen: u64) -> CompareOutcome {
        let Some((code, group)) = self
            .current
            .as_ref()
            .filter(|c| c.gen == gen)
            .map(|c| (c.code.clone(), c.group))
        else {
            return CompareOutcome::NoBuild;
        };
        if self.reload {
            if let Err(e) = self.load_calls(&code) {
                return CompareOutcome::Failed {
                    kind: error_kind(&e),
                    cmd: "load".into(),
                };
            }
            self.reload = false;
        }
        let mut args = json!({ "raw": raw });
        if let Some(g) = group {
            args["group"] = json!(g);
        }
        match self.engine().call("compare_item", args, COMPARE_TIMEOUT) {
            Ok(v) => CompareOutcome::Result(v),
            Err(e) => CompareOutcome::Failed {
                kind: error_kind(&e),
                cmd: "compare_item".into(),
            },
        }
    }
}
// ENGINE CALLS END

// ---------------------------------------------------------------- the saved build

/// Where the saved build stands.
#[derive(Clone, Debug, PartialEq)]
pub enum BuildState {
    /// Loading at launch ("loading build…").
    Loading,
    Ready(BuildFacts),
    /// A saved build PoB cannot read: the file is kept (edit 3).
    Unreadable,
    /// `build.txt` is larger than the paste limit: not loaded (edit 2).
    TooLarge,
    /// The engine failed on the saved build; the next item tries again.
    Failed,
    /// This copy has no engine payload.
    Unavailable,
}

/// The saved build: its code (never shown or logged), generation and state.
#[derive(Clone, Debug)]
pub struct SavedBuild {
    pub code: String,
    pub gen: u64,
    pub state: BuildState,
    /// `build.txt`'s modification time.
    pub saved_ms: Option<u64>,
}

fn mtime_ms(p: &Path) -> Option<u64> {
    let t = std::fs::metadata(p).ok()?.modified().ok()?;
    Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64)
}

/// What `build.txt` holds at launch.
pub enum Stored {
    None,
    Code(String, Option<u64>),
    TooLarge(Option<u64>),
    /// Not text (not UTF-8) or not readable.
    Unreadable(Option<u64>),
}

/// Reads `build.txt` under the paste limit (edit 2).
pub fn read_build(dir: &Path, max: usize) -> Stored {
    let p = dir.join(BUILD_FILE);
    let Ok(meta) = std::fs::metadata(&p) else {
        return Stored::None;
    };
    let when = mtime_ms(&p);
    if meta.len() > max as u64 {
        return Stored::TooLarge(when);
    }
    match std::fs::read_to_string(&p) {
        Ok(t) if !t.trim().is_empty() => Stored::Code(t.trim().to_string(), when),
        Ok(_) => Stored::None,
        Err(_) => Stored::Unreadable(when),
    }
}

/// Writes `build.txt` (edit 10): a temporary file then a rename, as `settings::save`; mode 0600
/// on Unix; on Windows the file takes the settings folder's ACL. Its modification time.
pub fn write_build(dir: &Path, code: &str) -> std::io::Result<Option<u64>> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{BUILD_FILE}.tmp"));
    // a temporary file left by an earlier run keeps its own mode when reopened: it goes first
    match std::fs::remove_file(&tmp) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(&tmp)?;
    f.write_all(code.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, dir.join(BUILD_FILE))?;
    Ok(mtime_ms(&dir.join(BUILD_FILE)))
}

/// Deletes `build.txt` ("Remove build").
pub fn remove_build(dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(dir.join(BUILD_FILE)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// The build line (CP1, edit 3), in a language.
pub fn build_line(lang: &str, b: &SavedBuild) -> String {
    let m = match &b.state {
        BuildState::Loading => Msg::new("build.loading"),
        BuildState::Unreadable => Msg::new("build.unreadable_saved"),
        BuildState::TooLarge => {
            Msg::new("build.too_large_saved").p("kb", crate::bridge::MAX_PASTE / 1024)
        }
        BuildState::Failed => Msg::new("build.failed"),
        BuildState::Unavailable => Msg::new("build.unavailable"),
        BuildState::Ready(f) => {
            let date = b.saved_ms.map(crate::ymd).unwrap_or_default();
            let m = match &f.ascendancy {
                Some(a) => Msg::new("build.line").p("ascendancy", a),
                None => Msg::new("build.line_plain"),
            }
            .p("class", &f.class_name)
            .p("level", f.level.map(|l| l.to_string()).unwrap_or_default())
            .p("date", date);
            match &f.main {
                Some((_, s)) => m.p("skill", s),
                None => m.k("skill", "build.no_main_skill"),
            }
        }
    };
    i18n::text(lang, &m).0
}

/// The build's facts for the paste window and the settings window (edit 8: never the code).
pub fn build_json(lang: &str, b: &SavedBuild) -> Value {
    let facts = match &b.state {
        BuildState::Ready(f) => json!({
            "class": f.class_name,
            "ascendancy": f.ascendancy,
            "level": f.level,
            "main_skill": f.main.as_ref().map(|m| m.1.clone()),
            "saved": b.saved_ms.map(crate::ymd),
        }),
        _ => Value::Null,
    };
    json!({ "line": build_line(lang, b), "facts": facts })
}

// ---------------------------------------------------------------- the panel's section

/// The compare section's state for one opened item.
#[derive(Clone, Debug, PartialEq)]
pub enum CompareState {
    Calculating,
    Done(Value),
    Failed,
    /// A Traditional Chinese item (phase 4).
    ZhTw,
    /// The saved build cannot be used: its state says why.
    Build,
}

#[derive(Clone, Debug)]
pub struct Compare {
    pub id: u64,
    /// The item text it is for (the panel shows it only for that item).
    pub text: String,
    pub state: CompareState,
}

/// Slot names → keys (edit 9).
fn slot_key(s: &str) -> &'static str {
    match s {
        "Weapon 1" => "cmp.slot.weapon1",
        "Weapon 2" => "cmp.slot.weapon2",
        "Weapon 1 Swap" => "cmp.slot.weapon1_swap",
        "Weapon 2 Swap" => "cmp.slot.weapon2_swap",
        "Helmet" => "cmp.slot.helmet",
        "Body Armour" => "cmp.slot.body",
        "Gloves" => "cmp.slot.gloves",
        "Boots" => "cmp.slot.boots",
        "Amulet" => "cmp.slot.amulet",
        "Ring 1" => "cmp.slot.ring1",
        "Ring 2" => "cmp.slot.ring2",
        "Ring 3" => "cmp.slot.ring3",
        "Belt" => "cmp.slot.belt",
        "Flasks" => "cmp.slot.flasks",
        "Charms" => "cmp.slot.charms",
        "Jewel sockets" => "cmp.slot.jewels",
        _ => "cmp.slot.other",
    }
}

fn res_key(s: &str) -> &'static str {
    match s {
        "Fire" => "cmp.res.fire",
        "Cold" => "cmp.res.cold",
        "Lightning" => "cmp.res.lightning",
        "Chaos" => "cmp.res.chaos",
        _ => "cmp.res.other",
    }
}

fn attr_key(s: &str) -> &'static str {
    match s {
        "Str" => "cmp.attr.str",
        "Dex" => "cmp.attr.dex",
        "Int" => "cmp.attr.int",
        _ => "cmp.attr.other",
    }
}

/// The harness's noise band for a multiple (cli.py `NOISE`).
const NOISE: f64 = 0.001;

fn finite(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}

/// A multiple as the harness's `fx`: ×1.00 only when PoB sees no effect; `None` for n/a.
pub fn fmt_multiple(m: Option<f64>) -> Option<String> {
    let m = m.filter(|x| x.is_finite())?;
    if (m * 100.0).round() / 100.0 == 1.0 {
        if m > 1.0 + NOISE {
            return Some("<×1.01".into());
        }
        if m < 1.0 - NOISE {
            return Some(">×0.99".into());
        }
    }
    Some(format!("×{m:.2}"))
}

/// A change in percent of `before`, one decimal, signed; `None` when `before` is not above 0.
pub fn fmt_percent(before: Option<f64>, after: Option<f64>) -> Option<String> {
    let (b, a) = (before?, after?);
    if !(b > 0.0 && a.is_finite()) {
        return None;
    }
    let p = (a - b) / b * 100.0;
    let r = (p * 10.0).round() / 10.0;
    Some(if r == 0.0 {
        "0.0%".into()
    } else {
        format!("{r:+.1}%")
    })
}

/// A signed whole number; `0` under a half.
pub fn fmt_signed(v: f64) -> String {
    if !v.is_finite() || v.abs() < 0.5 {
        "0".into()
    } else {
        format!("{v:+.0}")
    }
}

fn int(v: f64) -> String {
    format!("{v:.0}")
}

/// A resistance whose value changes: its line, with "(below max)" when it drops below the
/// build's maximum; `None` when the value does not change.
pub fn resist_msg(r: &Value) -> Option<Msg> {
    let (b, a) = (finite(&r["before"])?, finite(&r["after"])?);
    if a == b {
        return None;
    }
    let m = if r["below_max"] == true {
        Msg::new("cmp.res_below").p("max", int(finite(&r["max_after"]).unwrap_or(0.0)))
    } else {
        Msg::new("cmp.res")
    };
    Some(
        m.k("type", res_key(r["type"].as_str().unwrap_or("")))
            .p("after", int(a)),
    )
}

fn na_or(m: Msg, name: &str, v: Option<String>) -> Msg {
    match v {
        Some(s) => m.p(name, s),
        None => m.k(name, "cmp.na"),
    }
}

/// The numbers a row shows, as the engine gave them (CP3 compares them with the reference).
fn row_values(x: &Value) -> Value {
    let d = |k: &str| x[k]["delta"].clone();
    json!({
        "mult": x["mult"],
        "full_dps_ratio": x["full_dps"]["ratio"],
        "ehp_before": x["ehp"]["before"],
        "ehp_after": x["ehp"]["after"],
        "life_delta": d("life"),
        "es_delta": d("es"),
        "str_delta": d("str"),
        "dex_delta": d("dex"),
        "int_delta": d("int"),
        "resists": x["resists"].as_array().map(|rs| rs.iter().map(|r| json!({
            "type": r["type"], "before": r["before"], "after": r["after"],
            "below_max": r["below_max"], "max_after": r["max_after"],
        })).collect::<Vec<_>>()).unwrap_or_default(),
    })
}

/// One slot's lines (CP3, edit 9).
pub fn row_msgs(x: &Value, main_skill: Option<&str>) -> (Msg, Vec<Msg>) {
    let slot = Msg::new("cmp.slot").k("slot", slot_key(x["slot"].as_str().unwrap_or("")));
    let slot = match x["equipped"].as_str() {
        Some(n) => slot.p("equipped", n),
        None => slot.k("equipped", "cmp.empty"),
    };
    let mut lines = Vec::new();
    if x.get("error").is_some_and(|e| !e.is_null()) {
        lines.push(Msg::new("cmp.slot_error"));
        return (slot, lines);
    }
    let mult = fmt_multiple(finite(&x["mult"]));
    // edit 3: no main skill found, the headline is n/a
    lines.push(match main_skill {
        Some(s) => na_or(Msg::new("cmp.headline").p("skill", s), "value", mult),
        None => Msg::new("cmp.headline_none").k("value", "cmp.na"),
    });
    lines.push(na_or(
        Msg::new("cmp.full_dps"),
        "value",
        fmt_multiple(finite(&x["full_dps"]["ratio"])),
    ));
    lines.push(na_or(
        Msg::new("cmp.ehp"),
        "value",
        fmt_percent(finite(&x["ehp"]["before"]), finite(&x["ehp"]["after"])),
    ));
    for (k, key) in [("life", "cmp.life"), ("es", "cmp.es")] {
        let v = finite(&x[k]["delta"]);
        lines.push(na_or(Msg::new(key), "value", v.map(fmt_signed)));
    }
    for r in x["resists"].as_array().into_iter().flatten() {
        lines.extend(resist_msg(r));
    }
    for (k, a) in [("str", "Str"), ("dex", "Dex"), ("int", "Int")] {
        if let Some(d) = finite(&x[k]["delta"]).filter(|d| d.abs() >= 0.5) {
            lines.push(
                Msg::new("cmp.attr")
                    .k("attr", attr_key(a))
                    .p("value", fmt_signed(d)),
            );
        }
    }
    let req = &x["requirements"];
    for r in req["own"].as_array().into_iter().flatten() {
        if r["met"] == false {
            let (q, h) = (
                int(finite(&r["req"]).unwrap_or(0.0)),
                int(finite(&r["have"]).unwrap_or(0.0)),
            );
            lines.push(match r["attr"].as_str() {
                Some("Level") => Msg::new("cmp.req_level").p("req", q).p("have", h),
                a => Msg::new("cmp.req_own")
                    .k("attr", attr_key(a.unwrap_or("")))
                    .p("req", q)
                    .p("have", h),
            });
        }
    }
    for r in req["unmet"].as_array().into_iter().flatten() {
        let (q, h) = (
            int(finite(&r["req"]).unwrap_or(0.0)),
            int(finite(&r["have"]).unwrap_or(0.0)),
        );
        let attr = attr_key(r["attr"].as_str().unwrap_or(""));
        let name = r["name"].as_str().unwrap_or("");
        lines.push(
            match r["kind"].as_str() {
                Some("gem") => Msg::new("cmp.req_gem").p("name", name),
                Some("item") => Msg::new("cmp.req_item")
                    .k("slot", slot_key(r["slot"].as_str().unwrap_or("")))
                    .p("name", name),
                _ => Msg::new("cmp.req_other").p("name", name),
            }
            .k("attr", attr)
            .p("req", q)
            .p("have", h),
        );
    }
    if let Some(o) = x.get("offhand").filter(|o| o.is_object()) {
        let slot = slot_key(o["slot"].as_str().unwrap_or(""));
        lines.push(
            match o["note"].as_str() {
                Some("not counted (two-handed)") => Msg::new("cmp.offhand"),
                _ => Msg::new("cmp.offhand_other"),
            }
            .k("slot", slot)
            .p("name", o["name"].as_str().unwrap_or("")),
        );
    }
    (slot, lines)
}

/// A slot not compared (edit 9).
pub fn skip_msg(s: &Value) -> Msg {
    let slot = slot_key(s["slot"].as_str().unwrap_or(""));
    match s["reason"].as_str() {
        Some("not compared yet") => Msg::new("cmp.skip_not_yet").k("slot", slot),
        Some("other weapon set") => Msg::new("cmp.skip_other_set").k("slot", slot),
        Some("no valid slot with the current main hand") => {
            Msg::new("cmp.skip_main_hand").k("slot", slot)
        }
        Some("no valid slot") => Msg::new("cmp.skip_no_slot"),
        _ => Msg::new("cmp.skip_other"),
    }
}

/// The section as the page sees it: every text rendered here, in `lang`.
pub fn view_json(lang: &str, c: &Compare, b: &SavedBuild) -> Value {
    let t = |m: &Msg| i18n::text(lang, m).0;
    let mut v = json!({
        "title": i18n::key(lang, "cmp.title"),
        "build": build_line(lang, b),
        "line": Value::Null,
        "rows": [],
        "skipped": [],
        "unparsed": Value::Null,
    });
    let line = |k: &str| json!(i18n::key(lang, k));
    match &c.state {
        CompareState::Calculating => {
            v["state"] = json!("calculating");
            v["line"] = line("cmp.calculating");
        }
        CompareState::Failed => {
            v["state"] = json!("failed");
            v["line"] = line("cmp.failed");
        }
        CompareState::ZhTw => {
            v["state"] = json!("zh");
            v["line"] = line("cmp.zh");
        }
        CompareState::Build => {
            // the build line says what is wrong; once (review item 8)
            v["state"] = json!("build");
            v["line"] = json!(build_line(lang, b));
            v["build"] = Value::Null;
        }
        CompareState::Done(r) if r["parsed"] != true => {
            v["state"] = json!("unparsed");
            v["line"] = line("cmp.unparsed");
        }
        CompareState::Done(r) => {
            v["state"] = json!("rows");
            let main = match &b.state {
                BuildState::Ready(f) => f.main.as_ref().map(|m| m.1.clone()),
                _ => None,
            };
            let rows: Vec<Value> = r["slots"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|x| {
                    let (slot, lines) = row_msgs(x, main.as_deref());
                    json!({
                        "slot": t(&slot),
                        "lines": lines.iter().map(t).collect::<Vec<_>>(),
                        "error": x.get("error").is_some_and(|e| !e.is_null()),
                        "values": row_values(x),
                    })
                })
                .collect();
            v["rows"] = json!(rows);
            v["skipped"] = json!(r["skipped"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| t(&skip_msg(s)))
                .collect::<Vec<_>>());
            let n = r["unparsed_lines"].as_array().map(Vec::len).unwrap_or(0);
            if n > 0 {
                v["unparsed"] = json!(t(&Msg::new("cmp.unparsed_lines").p("count", n)));
            }
            if rows.is_empty() && v["skipped"].as_array().is_some_and(Vec::is_empty) {
                v["line"] = line("cmp.skip_no_slot");
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiple_formats_as_the_harness() {
        assert_eq!(fmt_multiple(Some(1.0033)).unwrap(), "<×1.01");
        assert_eq!(fmt_multiple(Some(0.9985)).unwrap(), ">×0.99");
        assert_eq!(fmt_multiple(Some(1.0004)).unwrap(), "×1.00");
        assert_eq!(fmt_multiple(Some(0.27161272014333)).unwrap(), "×0.27");
        assert_eq!(fmt_multiple(Some(1.25)).unwrap(), "×1.25");
        assert_eq!(fmt_multiple(None), None);
        assert_eq!(fmt_multiple(Some(f64::INFINITY)), None);
    }

    #[test]
    fn percent_and_signed() {
        assert_eq!(
            fmt_percent(Some(10983.044823696), Some(9840.4172790134)).unwrap(),
            "-10.4%"
        );
        assert_eq!(fmt_percent(Some(100.0), Some(100.04)).unwrap(), "0.0%");
        assert_eq!(fmt_percent(Some(100.0), Some(112.5)).unwrap(), "+12.5%");
        assert_eq!(fmt_percent(Some(0.0), Some(5.0)), None);
        assert_eq!(fmt_signed(37.0), "+37");
        assert_eq!(fmt_signed(-25.0), "-25");
        assert_eq!(fmt_signed(0.4), "0");
    }

    #[test]
    fn payload_dir_release_ignores_the_variable() {
        let base = std::env::temp_dir().join(format!("cmp-payload-{}", std::process::id()));
        let env = base.join("env");
        let exe = base.join("exe");
        for p in [&env, &exe.join("engine")] {
            std::fs::create_dir_all(p.join("src")).unwrap();
            std::fs::write(p.join("manifest.xml"), "").unwrap();
        }
        let e = Some(env.as_os_str());
        assert_eq!(payload_dir(Some(&exe), e, false), Some(env.clone()));
        assert_eq!(payload_dir(Some(&exe), e, true), Some(exe.join("engine")));
        assert_eq!(payload_dir(None, e, true), None);
        assert_eq!(payload_dir(Some(&base.join("none")), None, false), None);
        let _ = std::fs::remove_dir_all(&base);
    }
}
