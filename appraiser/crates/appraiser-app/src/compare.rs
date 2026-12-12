//! Appraiser item compare, phase 2 (docs/research/2026-12-03-appraiser-compare-ui.md): the saved
//! build (`build.txt` in the settings folder), the engine worker that owns the engine, and the
//! panel's compare section as the page sees it.
//!
//! The engine worker is a thread of its own: the timer thread and every command only send it jobs
//! and poll its events, so no engine call ever runs on the timer thread or under the state lock
//! (CP4). The build code is never written to the log or put in a view: only its facts are.
//!
//! Phase 3a (docs/research/2026-12-04-appraiser-compare-phase3a.md): the chosen main skill
//! (`build-main.txt`), the weapon set it implies, the idle stop and refused (newer) builds.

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
/// Phase 3a: the chosen main skill beside it (index, skill name, weapon-set label).
pub const MAIN_FILE: &str = "build-main.txt";

/// Phase 3a, edit 1: the first line of `load`'s error for a build PoB refuses (harness/lua/rpc.lua
/// `REFUSED`), matched exactly, and whether it means a newer Path of Building made the build.
pub const REFUSALS: [(&str, bool); 3] = [
    ("build refused: tree_version", true),
    ("build refused: target_version", true),
    ("build refused: target_version_old", false),
];

/// `Some(newer)` when an engine error is one of `REFUSALS`.
pub fn refusal(message: &str) -> Option<bool> {
    let first = message.lines().next().unwrap_or("");
    REFUSALS
        .iter()
        .find(|(token, _)| *token == first)
        .map(|r| r.1)
}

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
    /// The engine's Path of Building version from its ready line (phase 3a, edit 1 (f)).
    fn version(&self) -> Option<String> {
        None
    }
}

impl Engine for EngineClient {
    fn call(&mut self, cmd: &str, args: Value, timeout: Duration) -> Result<Value, EngineError> {
        EngineClient::call(self, cmd, args, timeout)
    }
    fn shutdown(&mut self) {
        EngineClient::shutdown(self)
    }
    fn version(&self) -> Option<String> {
        self.ready().and_then(|r| r.version.clone())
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
    /// Compare an item on the build of generation `gen`; `id` is the state's `compare_id`;
    /// `group` the main group the state chose (phase 3a, edit 6: the worker keeps no choice).
    Compare {
        raw: String,
        id: u64,
        gen: u64,
        group: Option<i64>,
    },
    /// Phase 3a, edit 7: stop the engine process, keep the build; the next compare starts the
    /// engine again and loads the build first.
    Idle,
    /// Stop the engine and forget the build ("Remove build", quit).
    Stop,
}

/// A measurable socket group of `checkup_groups` (value above 0), phase 3a.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub index: i64,
    pub skill: String,
    pub level: Option<i64>,
    pub value: f64,
    /// PoB's label: "Set 1", "Set 2", "Both"; with PoB 1.0's third set also "Set 3", "All" and
    /// "Sets 1, 3"-style lists (`SkillsTab.lua:1447-1465`).
    pub weapon_set: String,
}

/// A build's facts (edit 3): never its code.
#[derive(Clone, Debug, PartialEq)]
pub struct BuildFacts {
    pub class_name: String,
    pub ascendancy: Option<String>,
    pub level: Option<i64>,
    /// The check-up's main group: (index, skill name); `None` for no group with a value above 0.
    pub main: Option<(i64, String)>,
    /// Phase 3a: the measurable groups, in `checkup_groups` order.
    pub groups: Vec<Group>,
    /// The item set's active weapon set (1, 2 or 3): the set a group on it uses. From the RPC's
    /// `weaponSet` (PoB 1.0), else 0.5's `useSecondWeaponSet`.
    pub weapon_set: u8,
    /// Phase 3a, edit 1 (f): the engine's PoB version (its ready line).
    pub pob_version: Option<String>,
}

impl BuildFacts {
    pub fn group(&self, index: i64) -> Option<&Group> {
        self.groups.iter().find(|g| g.index == index)
    }
}

/// The groups of a `checkup_groups` result.
pub fn groups_of(v: &Value) -> Vec<Group> {
    v["groups"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| {
            Some(Group {
                index: g["index"].as_i64()?,
                skill: g["skill"].as_str()?.to_string(),
                level: g["level"].as_i64(),
                value: g["value"].as_f64().filter(|v| *v > 0.0)?,
                weapon_set: g["weaponSet"].as_str().unwrap_or("Both").to_string(),
            })
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub enum LoadOutcome {
    Loaded(BuildFacts),
    /// PoB could not read the code (`load` answered `ok:false`).
    Unreadable,
    /// Phase 3a, edit 1: PoB refused the build (`REFUSALS`); `newer` when a newer Path of
    /// Building made it, `pob` the engine's version.
    Refused {
        newer: bool,
        pob: Option<String>,
    },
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
                Job::Compare {
                    raw,
                    id,
                    gen,
                    group,
                } if Some(i) == newest => {
                    let (reloaded, outcome) = w.compare(&raw, gen, group);
                    // phase 3a, edit 4: a reload of the stored build (idle restart, after a failed
                    // load) is reported like any load, so the choice is checked against it
                    if let Some(outcome) = reloaded {
                        let _ = events.send(Event::Loaded { gen, outcome });
                    }
                    let _ = events.send(Event::Compared { id, gen, outcome });
                }
                Job::Idle => w.idle(),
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
        self.shut_engine();
        self.current = None;
        self.reload = false;
    }

    /// The engine process ends; the next call starts a fresh one.
    fn shut_engine(&mut self) {
        if let Some(mut e) = self.engine.take() {
            e.shutdown();
        }
    }

    /// Phase 3a, edit 7: the engine stops, the build is kept and loaded again before the next
    /// compare. Queued jobs are untouched (they run after this, in order).
    fn idle(&mut self) {
        self.shut_engine();
        self.reload = self.current.is_some();
    }

    /// `load` → `checkup_prepare` → `checkup_groups` (the harness's `compare`).
    fn load_calls(&mut self, code: &str) -> Result<(Value, Value), EngineError> {
        let e = self.engine();
        let load = e.call("load", json!({ "code": code }), LOAD_TIMEOUT)?;
        e.call("checkup_prepare", Value::Null, LOAD_TIMEOUT)?;
        let groups = e.call("checkup_groups", Value::Null, LOAD_TIMEOUT)?;
        Ok((load, groups))
    }

    fn load(&mut self, code: String, gen: u64) -> LoadOutcome {
        match self.load_calls(&code) {
            Ok((load, groups)) => {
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
                    main: appraiser_engine::buildcode::main_group(&groups),
                    groups: groups_of(&groups),
                    weapon_set: active_weapon_set(&groups),
                    pob_version: self.engine.as_ref().and_then(|e| e.version()),
                };
                self.current = Some(Current { code, gen });
                self.reload = false;
                LoadOutcome::Loaded(facts)
            }
            Err(e) => {
                let pob = self.engine.as_ref().and_then(|e| e.version());
                // phase 3a, edit 1: after any load that did not succeed the engine process ends
                // (PoB may hold popups or another build's state), so the next load starts a fresh
                // one; the stored build is loaded again before its next compare (edit 6)
                self.shut_engine();
                self.reload = self.current.is_some();
                match e {
                    EngineError::Failed(m) => match refusal(&m) {
                        Some(newer) => LoadOutcome::Refused { newer, pob },
                        None => LoadOutcome::Unreadable,
                    },
                    e => LoadOutcome::Failed {
                        kind: error_kind(&e),
                        cmd: "load".into(),
                    },
                }
            }
        }
    }

    /// The compare, after loading the stored build again when needed (that load's outcome is
    /// returned for the state).
    fn compare(
        &mut self,
        raw: &str,
        gen: u64,
        group: Option<i64>,
    ) -> (Option<LoadOutcome>, CompareOutcome) {
        let Some(code) = self
            .current
            .as_ref()
            .filter(|c| c.gen == gen)
            .map(|c| c.code.clone())
        else {
            return (None, CompareOutcome::NoBuild);
        };
        let mut reloaded = None;
        if self.reload {
            let outcome = self.load(code, gen);
            let kind = match &outcome {
                LoadOutcome::Loaded(_) => None,
                LoadOutcome::Failed { kind, .. } => Some(*kind),
                _ => Some("failed"),
            };
            reloaded = Some(outcome);
            if let Some(kind) = kind {
                let failed = CompareOutcome::Failed {
                    kind,
                    cmd: "load".into(),
                };
                return (reloaded, failed);
            }
        }
        let mut args = json!({ "raw": raw });
        if let Some(g) = group {
            args["group"] = json!(g);
        }
        let outcome = match self.engine().call("compare_item", args, COMPARE_TIMEOUT) {
            Ok(v) => CompareOutcome::Result(v),
            Err(e) => CompareOutcome::Failed {
                kind: error_kind(&e),
                cmd: "compare_item".into(),
            },
        };
        (reloaded, outcome)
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
    /// Phase 3a, edit 1: a saved build made with a newer Path of Building than the engine's
    /// (its version); the file is kept.
    Newer(Option<String>),
}

/// The chosen main skill (phase 3a, edit 4): what `build-main.txt` holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub index: i64,
    pub skill: String,
    pub weapon_set: String,
}

impl Choice {
    pub fn of(g: &Group) -> Choice {
        Choice {
            index: g.index,
            skill: g.skill.clone(),
            weapon_set: g.weapon_set.clone(),
        }
    }

    /// Whether the build's groups still hold this choice: the same index with the same skill
    /// and weapon-set label.
    pub fn matches(&self, f: &BuildFacts) -> bool {
        f.group(self.index)
            .is_some_and(|g| g.skill == self.skill && g.weapon_set == self.weapon_set)
    }
}

/// The saved build: its code (never shown or logged), generation and state.
#[derive(Clone, Debug)]
pub struct SavedBuild {
    pub code: String,
    pub gen: u64,
    pub state: BuildState,
    /// `build.txt`'s modification time.
    pub saved_ms: Option<u64>,
    /// Phase 3a: the chosen main skill (`None`: automatic).
    pub choice: Option<Choice>,
    /// Phase 3a, edit 4: a stored choice no longer matched the build (said on the build line
    /// until the next choice, paste or Remove).
    pub choice_note: bool,
}

impl SavedBuild {
    /// The main group compares use: the chosen one, else the automatic one; with whether it was
    /// chosen.
    pub fn main_group(&self) -> Option<(i64, String, bool)> {
        let BuildState::Ready(f) = &self.state else {
            return None;
        };
        match &self.choice {
            Some(c) if c.matches(f) => Some((c.index, c.skill.clone(), true)),
            _ => f.main.as_ref().map(|(i, s)| (*i, s.clone(), false)),
        }
    }

    /// The weapon set the main group is measured with (1 or 2), as PoB resolves it.
    pub fn weapon_set(&self) -> Option<u8> {
        let BuildState::Ready(f) = &self.state else {
            return None;
        };
        let (i, _, _) = self.main_group()?;
        Some(weapon_set_number(&f.group(i)?.weapon_set, f.weapon_set))
    }
}

/// The active weapon set of a `checkup_groups` result: `weaponSet` (1-3), else
/// `useSecondWeaponSet` (a 0.5 engine), else 1.
pub fn active_weapon_set(groups: &Value) -> u8 {
    match groups["weaponSet"].as_u64() {
        Some(n @ 1..=3) => n as u8,
        _ if groups["useSecondWeaponSet"] == true => 2,
        _ => 1,
    }
}

/// The sets a group's label names: "Set 3" → [3], "Sets 1, 3" → [1, 3]; "Both" / "All" → none.
fn label_sets(label: &str) -> Vec<u8> {
    label
        .strip_prefix("Sets ")
        .or_else(|| label.strip_prefix("Set "))
        .map(|l| l.split(',').filter_map(|n| n.trim().parse().ok()).collect())
        .unwrap_or_default()
}

/// The weapon set PoB measures a group with (`SkillsTab.lua:1425-1436`): the active set when the
/// group is on it ("Both", "All", or a list that names it), else the group's lowest set.
pub fn weapon_set_number(label: &str, active: u8) -> u8 {
    let sets = label_sets(label);
    if sets.is_empty() || sets.contains(&active) {
        active
    } else {
        sets.iter().copied().min().unwrap_or(active)
    }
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
    write_private(dir, BUILD_FILE, code)
}

fn write_private(dir: &Path, name: &str, text: &str) -> std::io::Result<Option<u64>> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{name}.tmp"));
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
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, dir.join(name))?;
    Ok(mtime_ms(&dir.join(name)))
}

/// Deletes `build.txt` ("Remove build").
pub fn remove_build(dir: &Path) -> std::io::Result<()> {
    remove_file(dir, BUILD_FILE)
}

fn remove_file(dir: &Path, name: &str) -> std::io::Result<()> {
    match std::fs::remove_file(dir.join(name)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Phase 3a: writes `build-main.txt` as `build.txt` is written (temp + rename, 0600): one JSON
/// object with the index, the skill name and the weapon-set label, nothing else (P8).
pub fn write_choice(dir: &Path, c: &Choice) -> std::io::Result<()> {
    let text = json!({ "index": c.index, "skill": c.skill, "weaponSet": c.weapon_set }).to_string();
    write_private(dir, MAIN_FILE, &text).map(|_| ())
}

/// Phase 3a: `build-main.txt`, when it holds a choice (anything else is no choice).
pub fn read_choice(dir: &Path) -> Option<Choice> {
    let p = dir.join(MAIN_FILE);
    if std::fs::metadata(&p).ok()?.len() > 4096 {
        return None;
    }
    let v: Value = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
    Some(Choice {
        index: v["index"].as_i64().filter(|i| *i > 0)?,
        skill: v["skill"].as_str()?.to_string(),
        weapon_set: v["weaponSet"].as_str()?.to_string(),
    })
}

/// Whether `build-main.txt` exists (a file that holds no choice is stale too).
pub fn choice_file_exists(dir: &Path) -> bool {
    dir.join(MAIN_FILE).exists()
}

/// Phase 3a: deletes `build-main.txt` (automatic, a new paste, Remove, a stale choice).
pub fn remove_choice(dir: &Path) -> std::io::Result<()> {
    remove_file(dir, MAIN_FILE)
}

/// Phase 3a, edit 1: the sentence for a build made with a newer Path of Building.
pub fn newer_msg(pob: Option<&str>) -> Msg {
    Msg::new("build.newer").p("version", pob.unwrap_or("?"))
}

/// "(automatic)" or "(chosen)" (phase 3a).
fn mark_key(chosen: bool) -> &'static str {
    if chosen {
        "build.main_chosen"
    } else {
        "build.main_auto"
    }
}

/// A main skill with its "(automatic)" or "(chosen)" mark, one text (code review item 4: no
/// stray space when there is no main skill).
fn skill_mark(lang: &str, skill: &str, chosen: bool) -> String {
    let m = Msg::new("build.skill_mark")
        .p("skill", skill)
        .k("mark", mark_key(chosen));
    i18n::text(lang, &m).0
}

/// The build line (CP1, edit 3), in a language; phase 3a: the main skill used, "(automatic)" or
/// "(chosen)", the engine's PoB version, and a stale choice's note.
pub fn build_line(lang: &str, b: &SavedBuild) -> String {
    let m = match &b.state {
        BuildState::Loading => Msg::new("build.loading"),
        BuildState::Unreadable => Msg::new("build.unreadable_saved"),
        BuildState::TooLarge => {
            Msg::new("build.too_large_saved").p("kb", crate::bridge::MAX_PASTE / 1024)
        }
        BuildState::Failed => Msg::new("build.failed"),
        BuildState::Unavailable => Msg::new("build.unavailable"),
        BuildState::Newer(pob) => newer_msg(pob.as_deref()),
        BuildState::Ready(f) => {
            let date = b.saved_ms.map(crate::ymd).unwrap_or_default();
            let m = match &f.ascendancy {
                Some(a) => Msg::new("build.line").p("ascendancy", a),
                None => Msg::new("build.line_plain"),
            }
            .p("class", &f.class_name)
            .p("level", f.level.map(|l| l.to_string()).unwrap_or_default())
            .p("date", date)
            .p("pob", f.pob_version.as_deref().unwrap_or("?"));
            match b.main_group() {
                Some((_, s, chosen)) => m.p("skill", skill_mark(lang, &s, chosen)),
                None => m.k("skill", "build.no_main_skill"),
            }
        }
    };
    let line = i18n::text(lang, &m).0;
    if b.choice_note && matches!(b.state, BuildState::Ready(_)) {
        format!("{line} {}", i18n::key(lang, "build.main_stale"))
    } else {
        line
    }
}

/// A weapon-set label as the picker shows it: "Set 1", "Set 2", "Set 3", "Both (uses set N)",
/// "All (uses set N)", "Sets 1, 3 (uses set N)".
pub fn weapon_set_msg(label: &str, active: u8) -> Msg {
    let n = weapon_set_number(label, active);
    match label {
        "Set 1" => Msg::new("ws.set1"),
        "Set 2" => Msg::new("ws.set2"),
        "Set 3" => Msg::new("ws.set3"),
        "All" => Msg::new("ws.all").p("n", n),
        _ => match label.strip_prefix("Sets ") {
            Some(list) => Msg::new("ws.sets").p("sets", list).p("n", n),
            None => Msg::new("ws.both").p("n", n),
        },
    }
}

/// The picker's options (phase 3a, edit 3): automatic first (index 0), then each measurable
/// group with its skill, weapon-set label and level, the automatic one marked.
pub fn picker(lang: &str, f: &BuildFacts) -> Vec<Value> {
    let t = |m: &Msg| i18n::text(lang, m).0;
    let mut out = vec![json!({
        "index": 0,
        "label": t(&match &f.main {
            Some((_, s)) => Msg::new("build.pick_auto").p("skill", s),
            None => Msg::new("build.pick_auto").k("skill", "build.no_main_skill"),
        }),
    })];
    for g in &f.groups {
        let auto = f.main.as_ref().is_some_and(|m| m.0 == g.index);
        let m = Msg::new(if auto {
            "build.pick_row_auto"
        } else {
            "build.pick_row"
        })
        .p("skill", &g.skill)
        .p("set", t(&weapon_set_msg(&g.weapon_set, f.weapon_set)))
        .p("level", g.level.map(|l| l.to_string()).unwrap_or_default());
        out.push(json!({ "index": g.index, "label": t(&m) }));
    }
    out
}

/// The build's facts for the paste window and the settings window (edit 8: never the code).
/// Phase 3a: the main skill used and whether it was chosen, the engine's PoB version, and the
/// picker (its options and the current choice, 0 for automatic) when `picker` is set (the app's
/// settings window only; the localhost page shows the line without it, edit 10).
pub fn build_json(lang: &str, b: &SavedBuild, with_picker: bool) -> Value {
    let main = b.main_group();
    let facts = match &b.state {
        BuildState::Ready(f) => json!({
            "class": f.class_name,
            "ascendancy": f.ascendancy,
            "level": f.level,
            "main_skill": main.as_ref().map(|m| m.1.clone()),
            "main_chosen": main.as_ref().is_some_and(|m| m.2),
            "weapon_set": b.weapon_set(),
            "pob": f.pob_version,
            "saved": b.saved_ms.map(crate::ymd),
        }),
        _ => Value::Null,
    };
    let mut v = json!({ "line": build_line(lang, b), "facts": facts });
    if let (true, BuildState::Ready(f)) = (with_picker, &b.state) {
        v["picker"] = json!({
            "label": i18n::key(lang, "build.pick_label"),
            "options": picker(lang, f),
            "choice": main.filter(|m| m.2).map(|m| m.0).unwrap_or(0),
        });
    }
    v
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
    /// Phase 3a, edit 7: the engine was stopped for idleness and starts again for this compare
    /// ("starting PoB…" while calculating).
    pub starting: bool,
    /// Phase 3a: handed to the engine worker (a compare waits while the build loads, so it is
    /// sent with the main group the loaded build has).
    pub submitted: bool,
}

/// Slot names → keys (edit 9).
fn slot_key(s: &str) -> &'static str {
    match s {
        "Weapon 1" => "cmp.slot.weapon1",
        "Weapon 2" => "cmp.slot.weapon2",
        "Weapon 1 Swap" => "cmp.slot.weapon1_swap",
        "Weapon 2 Swap" => "cmp.slot.weapon2_swap",
        // PoB 1.0's third weapon set (`Common.lua` weaponSetSlotName)
        "Weapon 1 Set 3" => "cmp.slot.weapon1_set3",
        "Weapon 2 Set 3" => "cmp.slot.weapon2_set3",
        "Helmet" => "cmp.slot.helmet",
        "Body Armour" => "cmp.slot.body",
        "Gloves" => "cmp.slot.gloves",
        "Boots" => "cmp.slot.boots",
        "Amulet" => "cmp.slot.amulet",
        "Ring 1" => "cmp.slot.ring1",
        "Ring 2" => "cmp.slot.ring2",
        "Ring 3" => "cmp.slot.ring3",
        "Belt" => "cmp.slot.belt",
        // phase 3b (edit 11): the flask and charm slots a toggle row names
        "Flask 1" => "cmp.slot.flask1",
        "Flask 2" => "cmp.slot.flask2",
        "Charm" => "cmp.slot.charm",
        "Charm 1" => "cmp.slot.charm1",
        "Charm 2" => "cmp.slot.charm2",
        "Charm 3" => "cmp.slot.charm3",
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

pub(crate) fn finite(v: &Value) -> Option<f64> {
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

/// A row's first line (phase 3b): a toggled flask or charm ("Activating this flask"), a jewel
/// socket from the row's `socket` only (tree sockets numbered as PoB numbers them, item sockets
/// as "<parent slot> socket N"), or the slot and its equipped item. Unknown values take the
/// generic line (phase 2 edit 9).
pub(crate) fn row_head(x: &Value) -> Msg {
    let with_equipped = |m: Msg| match x["equipped"].as_str() {
        Some(n) => m.p("equipped", n),
        None => m.k("equipped", "cmp.empty"),
    };
    let slot = x["slot"].as_str().unwrap_or("");
    if x["kind"] == "toggle" {
        return match slot {
            "Flask 1" | "Flask 2" => Msg::new("cmp.toggle_flask").k("slot", slot_key(slot)),
            "Charm" => Msg::new("cmp.toggle_charm"),
            _ => Msg::new("cmp.toggle_other"),
        };
    }
    let socket = &x["socket"];
    if socket.is_null() {
        return with_equipped(Msg::new("cmp.slot").k("slot", slot_key(slot)));
    }
    match (socket["kind"].as_str(), socket["index"].as_u64()) {
        (Some("tree"), Some(n)) => with_equipped(Msg::new("cmp.socket_tree").p("n", n)),
        (Some("item"), Some(n)) => with_equipped(
            Msg::new("cmp.socket_item")
                .k("slot", slot_key(socket["parent"].as_str().unwrap_or("")))
                .p("n", n),
        ),
        _ => with_equipped(Msg::new("cmp.slot").k("slot", "cmp.slot.other")),
    }
}

/// Phase 3b: every number the row carries is the same before and after ("no change in the
/// values shown"; harness cli.py `_no_change`).
pub fn no_change(x: &Value) -> bool {
    let same = |a: &Value, b: &Value| a == b;
    let pair = |k: &str| same(&x[k]["before"], &x[k]["after"]);
    same(&x["value_before"], &x["value_after"])
        && [
            "full_dps",
            "spirit_unreserved",
            "ehp",
            "life",
            "es",
            "mana",
            "str",
            "dex",
            "int",
            "spirit",
            "movement",
        ]
        .iter()
        .all(|k| pair(k))
        && x["resists"].as_array().into_iter().flatten().all(|r| {
            same(&r["before"], &r["after"])
                && same(&r["overcap_before"], &r["overcap_after"])
                && same(&r["missing_before"], &r["missing_after"])
        })
        && x["max_hit"].as_array().into_iter().flatten().all(|m| {
            same(&m["before"], &m["after"]) && same(&m["immune_before"], &m["immune_after"])
        })
}

/// Phase 3b: a toggle row's notes: the equipped flasks or charms (for reference, not replaced),
/// an active item with the same name, and a charm limit already reached (edits 1, 3).
fn toggle_notes(x: &Value) -> Vec<Msg> {
    let mut out = Vec::new();
    let items = x["equipped_items"].as_array().cloned().unwrap_or_default();
    for e in &items {
        let key = if e["active"] == true {
            "cmp.equipped_active"
        } else {
            "cmp.equipped_inactive"
        };
        out.push(
            Msg::new(key)
                .k("slot", slot_key(e["slot"].as_str().unwrap_or("")))
                .p("name", e["name"].as_str().unwrap_or("")),
        );
    }
    if let Some(s) = x["already_active"].as_str() {
        out.push(Msg::new("cmp.already_active").k("slot", slot_key(s)));
    }
    // edit 3: PoB counts this charm first, so active charms filling the limit push an equipped one
    // out; a limit of 0 (no charm counted at all) gets no sentence (code review item 1)
    if x["charms_empty"]["before"].as_f64() == Some(0.0)
        && items.iter().any(|e| e["active"] == true)
    {
        out.push(Msg::new("cmp.charms_full"));
    }
    out
}

/// One slot's lines (CP3, edit 9; phase 3b: toggle and jewel rows).
pub fn row_msgs(x: &Value, main_skill: Option<&str>) -> (Msg, Vec<Msg>) {
    let slot = row_head(x);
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
                // phase 3b code review: a jewel in a Weapon 1 item socket
                Some("not counted (PoB treats a jewel in this socket like a two-handed item)") => {
                    Msg::new("cmp.offhand_jewel")
                }
                _ => Msg::new("cmp.offhand_other"),
            }
            .k("slot", slot)
            .p("name", o["name"].as_str().unwrap_or("")),
        );
    }
    let toggle = x["kind"] == "toggle";
    if (toggle || x["socket"].is_object()) && no_change(x) {
        lines.push(Msg::new("cmp.no_change"));
    }
    if toggle {
        lines.extend(toggle_notes(x));
    }
    (slot, lines)
}

/// A slot not compared (edit 9).
pub fn skip_msg(s: &Value) -> Msg {
    let name = s["slot"].as_str().unwrap_or("");
    let slot = slot_key(name);
    // phase 3b (edit 7): an item jewel socket of the other weapon set, "<parent> Jewel Socket i"
    let socket = name.rsplit_once(" Jewel Socket ").and_then(|(parent, i)| {
        let key = slot_key(parent);
        (key != "cmp.slot.other")
            .then_some(())
            .and(i.parse::<u8>().ok())
            .map(|n| (key, n))
    });
    match s["reason"].as_str() {
        Some("other weapon set") => match socket {
            Some((key, n)) => Msg::new("cmp.skip_other_set_socket")
                .k("slot", key)
                .p("n", n),
            None => Msg::new("cmp.skip_other_set").k("slot", slot),
        },
        Some("no valid slot with the current main hand") => {
            Msg::new("cmp.skip_main_hand").k("slot", slot)
        }
        Some("no valid slot") => Msg::new("cmp.skip_no_slot"),
        // phase 3b (edit 12): a jewel no allocated socket takes
        Some("no allocated socket") => Msg::new("cmp.skip_no_socket"),
        _ => Msg::new("cmp.skip_other"),
    }
}

/// Phase 3a: the compare section's header: the main skill measured, "(automatic)" or
/// "(chosen)", and the weapon set compared against; `None` until the build is ready or without
/// a main skill.
pub fn header(lang: &str, b: &SavedBuild) -> Option<String> {
    let (_, skill, chosen) = b.main_group()?;
    let m = Msg::new("cmp.header")
        .p("skill", skill_mark(lang, &skill, chosen))
        .p("n", b.weapon_set()?);
    Some(i18n::text(lang, &m).0)
}

/// The section as the page sees it: every text rendered here, in `lang`.
pub fn view_json(lang: &str, c: &Compare, b: &SavedBuild) -> Value {
    let t = |m: &Msg| i18n::text(lang, m).0;
    let mut v = json!({
        "title": i18n::key(lang, "cmp.title"),
        "build": build_line(lang, b),
        "header": header(lang, b),
        "line": Value::Null,
        "rows": [],
        "skipped": [],
        "unparsed": Value::Null,
    });
    let line = |k: &str| json!(i18n::key(lang, k));
    match &c.state {
        CompareState::Calculating => {
            v["state"] = json!("calculating");
            v["line"] = line(if c.starting {
                "cmp.starting"
            } else {
                "cmp.calculating"
            });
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
            v["header"] = Value::Null;
        }
        CompareState::Done(r) if r["parsed"] != true => {
            v["state"] = json!("unparsed");
            v["line"] = line("cmp.unparsed");
        }
        CompareState::Done(r) => {
            v["state"] = json!("rows");
            let main = b.main_group().map(|m| m.1);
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
