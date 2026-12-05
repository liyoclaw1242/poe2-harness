//! The pricing worker: a thread that owns the network clients (PM5). The interface thread only
//! sends jobs and polls events; it never waits on the network.

use crate::TransportFactory;
use appraiser_core::price::Listing;
use appraiser_net::client::NINJA_BASE;
use appraiser_net::limiter::{Acquire, Gate, Verdict};
use appraiser_net::{
    ApiError, Clock, HttpRequest, HttpResponse, RateLimiter, TradeClient, Transport, TransportError,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};

/// Search results are reused this long (PM2).
pub const SEARCH_CACHE_MS: u64 = 5 * 60 * 1000;
/// poe.ninja data is reused this long (N4).
pub const NINJA_CACHE_MS: u64 = 30 * 60 * 1000;
/// The command line's state file and lock, shared so that neither can spend a window the other
/// has used or ignore a block the other has seen (gate edit 2026-12-01).
const STATE_FILE: &str = "limiter.json";
const LOCK_FILE: &str = "limiter.lock";

/// A job for the worker.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Search {
        session: u64,
        base: String,
        league: String,
        body: String,
        fetch: usize,
        /// JS1: the listing status this search sends, so its result is labelled by it.
        status: String,
    },
    Exchange {
        session: u64,
        base: String,
        league: String,
        body: String,
    },
    Ninja {
        session: u64,
        league: String,
        kind: String,
        exchange: bool,
    },
    Leagues {
        base: String,
    },
    /// Round (s) UP1: the release list, with the ETag of the copy kept.
    Releases {
        base: String,
        etag: Option<String>,
        manual: bool,
    },
    /// B2-3: the three data lists of a realm (DR1), saved into the cache.
    RefreshData {
        base: String,
        realm: String,
        /// UL5: the pack's stat count, the measure when no list was refreshed before.
        pack_stats: usize,
    },
}

impl Job {
    pub fn session(&self) -> u64 {
        match self {
            Job::Search { session, .. }
            | Job::Exchange { session, .. }
            | Job::Ninja { session, .. } => *session,
            Job::Leagues { .. } | Job::RefreshData { .. } | Job::Releases { .. } => 0,
        }
    }
}

/// What the worker reports back.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Waiting {
        session: u64,
        until_ms: u64,
        sent: usize,
    },
    Searched {
        session: u64,
        id: String,
        total: u64,
        listings: Vec<Listing>,
        /// JS1: the status the job sent.
        status: String,
        /// TD3: entries that could not be read.
        skipped: usize,
        /// IX: the site marked the result inexact.
        inexact: bool,
    },
    ExchangeBody {
        session: u64,
        body: String,
    },
    NinjaBody {
        session: u64,
        kind: String,
        body: String,
        exchange: bool,
    },
    Leagues(Vec<String>),
    /// LG1: the league list could not be fetched: a reason key and the detail for the log.
    LeaguesFailed {
        reason: &'static str,
        detail: String,
    },
    /// B2-3: the lists of a realm were fetched and saved, or the error; UL5: the kinds kept
    /// aside as broken, with the reason.
    DataRefreshed {
        realm: String,
        error: Option<String>,
        rejected: Vec<(String, String)>,
    },
    Failed {
        session: u64,
        error: String,
        kind: FailKind,
        retry_after_s: Option<u64>,
        ninja: bool,
        /// The poe.ninja type the failed request was for (the reward list maps a failure to its
        /// rows by type).
        ninja_kind: Option<String>,
        /// SC1: (what was read, key skeleton) of an answer this version does not understand.
        site: Option<(String, String)>,
    },
    /// Round (s) UP1: the answer of an update check.
    Releases {
        manual: bool,
        result: Result<appraiser_net::update::Fetched, ApiError>,
    },
    /// One request went out (for the log).
    Request {
        line: String,
        headers: String,
    },
    /// One job finished (or was dropped).
    Done {
        session: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailKind {
    Challenge,
    RateLimited,
    InvalidLimit,
    Network,
    /// QC1/QC2: refused as too complex; `true` when the unchanged body was not sent again.
    TooComplex(bool),
    /// SC1.
    SiteChanged,
    /// LG4.
    UnknownLeague,
    Other,
}

fn fail_kind(e: &ApiError) -> (FailKind, Option<u64>) {
    match e {
        ApiError::Challenge { .. } | ApiError::Blocked { .. } => (FailKind::Challenge, None),
        ApiError::RateLimited { retry_after_s } => (FailKind::RateLimited, Some(*retry_after_s)),
        ApiError::Refused(m)
            if m.contains("invalid requests") || m.contains("refused as too complex within") =>
        {
            (FailKind::InvalidLimit, None)
        }
        ApiError::TooComplex { repeat, .. } => (FailKind::TooComplex(*repeat), None),
        ApiError::SiteChanged { .. } => (FailKind::SiteChanged, None),
        ApiError::UnknownLeague(_) => (FailKind::UnknownLeague, None),
        ApiError::Timeout | ApiError::Network(_) => (FailKind::Network, None),
        _ => (FailKind::Other, None),
    }
}

/// Counts what reaches the transport.
struct Counting {
    inner: Box<dyn Transport>,
    sent: Arc<AtomicUsize>,
    events: Sender<Event>,
}

impl Transport for Counting {
    fn send(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
        self.sent.fetch_add(1, Ordering::SeqCst);
        let r = self.inner.send(req);
        self.logged(req, r)
    }
    fn send_limited(
        &self,
        req: &HttpRequest,
        limits: appraiser_net::Limits,
    ) -> Result<HttpResponse, TransportError> {
        self.sent.fetch_add(1, Ordering::SeqCst);
        let r = self.inner.send_limited(req, limits);
        self.logged(req, r)
    }
}

impl Counting {
    fn logged(
        &self,
        req: &HttpRequest,
        r: Result<HttpResponse, TransportError>,
    ) -> Result<HttpResponse, TransportError> {
        // LG2: method, host, path and status; the rate-limit headers for the verbose level.
        // Never the query string, the body or any other header.
        let rest = req.url.split_once("://").map(|x| x.1).unwrap_or("");
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let path = path.split('?').next().unwrap_or("");
        // KL2: the same redaction as the CLI: a fetch logs a count, never listing ids
        let path = appraiser_net::decode::redact_fetch_ids(path);
        let method = format!("{:?}", req.method).to_uppercase();
        let (status, headers) = match &r {
            Ok(resp) => (
                resp.status.to_string(),
                resp.headers
                    .iter()
                    .filter(|(k, _)| {
                        let k = k.to_ascii_lowercase();
                        k.starts_with("x-rate-limit")
                            || k.starts_with("x-ratelimit")
                            || k == "retry-after"
                    })
                    .map(|(k, v)| format!("{k}: {v}"))
                    .collect::<Vec<_>>()
                    .join("; "),
            ),
            Err(_) => ("failed".to_string(), String::new()),
        };
        let _ = self.events.send(Event::Request {
            line: format!("{method} {host}/{path} -> {status}"),
            headers: format!("[{headers}]"),
        });
        r
    }
}

pub struct WorkerHandle {
    tx: Sender<Job>,
    rx: Receiver<Event>,
    cancelled: Arc<Mutex<HashSet<u64>>>,
    pub sent: Arc<AtomicUsize>,
}

impl WorkerHandle {
    pub fn submit(&self, job: Job) {
        let _ = self.tx.send(job);
    }

    /// Drops the queued jobs of a session (OV4); a job already on the wire finishes.
    pub fn cancel(&self, session: u64) {
        self.cancelled
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(session);
    }

    pub fn poll(&self) -> Option<Event> {
        match self.rx.try_recv() {
            Ok(e) => Some(e),
            Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => None,
        }
    }
}

/// One limiter for every client of the worker.
#[derive(Clone, Default)]
struct SharedGate(Rc<RefCell<RateLimiter>>);

impl Gate for SharedGate {
    fn blocked_until(&self, key: &str, now_ms: u64) -> Option<u64> {
        self.0.borrow().blocked_until(key, now_ms)
    }
    fn block(&mut self, key: &str, until_ms: u64) {
        self.0.borrow_mut().block(key, until_ms)
    }
    fn acquire(&mut self, key: &str, now_ms: u64) -> Acquire {
        self.0.borrow_mut().acquire(key, now_ms)
    }
    fn record(
        &mut self,
        key: &str,
        now_ms: u64,
        status: u16,
        headers: &[(String, String)],
        attempt: u32,
    ) -> Verdict {
        self.0
            .borrow_mut()
            .record(key, now_ms, status, headers, attempt)
    }
}

type Clients = HashMap<String, TradeClient<SharedGate>>;
/// (site, league, body) to (time, search id, total, listings).
type SearchCache = HashMap<(String, String, String), (u64, String, u64, Vec<Listing>, usize, bool)>;

struct State {
    transport: TransportFactory,
    clock: Arc<dyn Clock>,
    ninja_base: String,
    cache_dir: Option<PathBuf>,
    clients: Clients,
    gate: SharedGate,
    session: Arc<AtomicU64>,
    sent: Arc<AtomicUsize>,
    events: Sender<Event>,
    search_cache: SearchCache,
    ninja_cache: HashMap<(String, String, bool), (u64, String)>,
}

impl State {
    fn client(
        &mut self,
        base: &str,
        ninja: bool,
    ) -> Result<&mut TradeClient<SharedGate>, ApiError> {
        if !self.clients.contains_key(base) {
            let inner = (self.transport)().map_err(ApiError::Network)?;
            let t = Box::new(Counting {
                events: self.events.clone(),
                inner,
                sent: self.sent.clone(),
            });
            let path = self.cache_dir.as_ref().map(|d| d.join(STATE_FILE));
            let gate = self.gate.clone();
            let mut c = if ninja {
                TradeClient::new_ninja(base, t, self.clock.clone(), gate)?
            } else {
                TradeClient::new(base, t, self.clock.clone(), gate)?
            };
            if let Some(p) = path {
                c.on_persist(move |g: &SharedGate, _, _| {
                    let _ = g.0.borrow().save(&p);
                });
            }
            let (tx, session, sent, clock) = (
                self.events.clone(),
                self.session.clone(),
                self.sent.clone(),
                self.clock.clone(),
            );
            c.on_wait(move |w| {
                let _ = tx.send(Event::Waiting {
                    session: session.load(Ordering::SeqCst),
                    until_ms: clock.now_ms() + w.wait_ms,
                    sent: sent.load(Ordering::SeqCst),
                });
            });
            self.clients.insert(base.to_string(), c);
        }
        Ok(self.clients.get_mut(base).expect("inserted"))
    }

    /// Takes the shared lock and reloads the shared state, so a block or a spent window from the
    /// command line counts here. The lock is held until the job ends, as the command line does.
    fn lock_and_reload(&mut self) -> Option<File> {
        let dir = self.cache_dir.as_ref()?;
        std::fs::create_dir_all(dir).ok()?;
        let lock = File::create(dir.join(LOCK_FILE))
            .ok()
            .filter(|f| f.lock().is_ok());
        let (l, _) = RateLimiter::load(&dir.join(STATE_FILE));
        *self.gate.0.borrow_mut() = l;
        lock
    }

    fn save_state(&self) {
        if let Some(dir) = &self.cache_dir {
            let _ = self.gate.0.borrow().save(&dir.join(STATE_FILE));
        }
    }

    fn run(&mut self, job: Job) {
        let lock = self.lock_and_reload();
        self.run_job(job);
        self.save_state();
        drop(lock);
    }

    fn run_job(&mut self, job: Job) {
        let now = self.clock.now_ms();
        let session = job.session();
        self.session.store(session, Ordering::SeqCst);
        let fail = |e: &ApiError, ninja_kind: Option<String>| {
            let (kind, retry_after_s) = fail_kind(e);
            let site = match e {
                ApiError::SiteChanged { what, skeleton, .. } => {
                    Some((what.clone(), skeleton.clone()))
                }
                _ => None,
            };
            Event::Failed {
                session,
                error: e.to_string(),
                kind,
                retry_after_s,
                ninja: ninja_kind.is_some(),
                ninja_kind,
                site,
            }
        };
        match job {
            Job::Search {
                base,
                league,
                body,
                fetch,
                status,
                ..
            } => {
                let key = (base.clone(), league.clone(), body.clone());
                if let Some((t, id, total, listings, skipped, inexact)) =
                    self.search_cache.get(&key)
                {
                    if now < t + SEARCH_CACHE_MS {
                        let _ = self.events.send(Event::Searched {
                            session,
                            id: id.clone(),
                            total: *total,
                            listings: listings.clone(),
                            status,
                            skipped: *skipped,
                            // IX: kept with the cached result
                            inexact: *inexact,
                        });
                        return;
                    }
                }
                let r = self
                    .client(&base, false)
                    .and_then(|c| c.price(&league, &body, fetch));
                match r {
                    Ok((s, listings)) => {
                        self.search_cache.insert(
                            key,
                            (
                                now,
                                s.id.clone(),
                                s.total,
                                listings.clone(),
                                s.skipped,
                                s.inexact,
                            ),
                        );
                        let _ = self.events.send(Event::Searched {
                            session,
                            id: s.id,
                            total: s.total,
                            listings,
                            status,
                            skipped: s.skipped,
                            inexact: s.inexact,
                        });
                    }
                    Err(e) => {
                        let _ = self.events.send(fail(&e, None));
                    }
                }
            }
            Job::Exchange {
                base, league, body, ..
            } => {
                match self
                    .client(&base, false)
                    .and_then(|c| c.exchange(&league, &body))
                {
                    Ok(b) => {
                        let _ = self.events.send(Event::ExchangeBody { session, body: b });
                    }
                    Err(e) => {
                        let _ = self.events.send(fail(&e, None));
                    }
                }
            }
            Job::Ninja {
                league,
                kind,
                exchange,
                ..
            } => {
                let key = (league.clone(), kind.clone(), exchange);
                if let Some((t, body)) = self.ninja_cache.get(&key) {
                    if now < t + NINJA_CACHE_MS {
                        let _ = self.events.send(Event::NinjaBody {
                            session,
                            kind,
                            body: body.clone(),
                            exchange,
                        });
                        return;
                    }
                }
                let base = self.ninja_base.clone();
                let r = self.client(&base, true).and_then(|c| {
                    if exchange {
                        c.ninja_exchange(&league, &kind)
                    } else {
                        c.ninja_items(&league, &kind)
                    }
                });
                match r {
                    Ok(b) => {
                        self.ninja_cache.insert(key, (now, b.clone()));
                        // the same cache file the command line writes (FM2 reads it)
                        if let (Some(dir), Ok(v)) = (
                            &self.cache_dir,
                            serde_json::from_str::<serde_json::Value>(&b),
                        ) {
                            let p = dir
                                .join("ninja")
                                .join("poe2")
                                .join(appraiser_core::link::percent_encode(&league))
                                .join(format!("{kind}.json"));
                            if let Some(parent) = p.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            let tmp = p.with_extension("json.tmp");
                            let text = serde_json::json!({"fetched_at": now, "response": v});
                            if std::fs::write(&tmp, text.to_string()).is_ok() {
                                let _ = std::fs::rename(&tmp, &p);
                            }
                        }
                        let _ = self.events.send(Event::NinjaBody {
                            session,
                            kind,
                            body: b,
                            exchange,
                        });
                    }
                    Err(e) => {
                        let _ = self.events.send(fail(&e, Some(kind)));
                    }
                }
            }
            Job::RefreshData {
                base,
                realm,
                pack_stats,
            } => {
                let mut error = None;
                let mut rejected = Vec::new();
                for kind in appraiser_data::refresh::KINDS {
                    let r = self.client(&base, false).and_then(|c| c.data(kind));
                    match r {
                        Ok(body) => {
                            // UL5: a list under half the size of the one in use is kept aside
                            let pack = if kind == "stats" { pack_stats } else { 0 };
                            let saved = self.cache_dir.as_ref().map(|c| {
                                appraiser_data::refresh::save_guarded(
                                    c, &realm, kind, &body, now, pack,
                                )
                            });
                            match saved {
                                Some(Err(e)) => {
                                    error = Some(format!("{kind} not saved: {e}"));
                                    break;
                                }
                                Some(Ok(appraiser_data::refresh::SaveOutcome::Rejected {
                                    reason,
                                    ..
                                })) => rejected.push((kind.to_string(), reason)),
                                _ => {}
                            }
                        }
                        Err(e) => {
                            error = Some(e.to_string());
                            break;
                        }
                    }
                }
                let _ = self.events.send(Event::DataRefreshed {
                    realm,
                    error,
                    rejected,
                });
            }
            Job::Releases { base, etag, manual } => {
                // UP1: the same transport factory, counted and logged like every request, and
                // the shared limiter (its own key); never through a trade client
                let result = (self.transport)()
                    .map_err(ApiError::Network)
                    .and_then(|inner| {
                        let t = Counting {
                            inner,
                            sent: self.sent.clone(),
                            events: self.events.clone(),
                        };
                        let mut gate = self.gate.clone();
                        appraiser_net::update::fetch_releases(
                            &t,
                            &*self.clock,
                            &mut gate,
                            &base,
                            etag.as_deref(),
                        )
                    });
                let _ = self.events.send(Event::Releases { manual, result });
            }
            Job::Leagues { base } => match self.client(&base, false).and_then(|c| c.leagues()) {
                Ok(l) => {
                    let _ = self
                        .events
                        .send(Event::Leagues(l.into_iter().map(|x| x.id).collect()));
                }
                Err(e) => {
                    // LG1: the list stays as it is; the settings window says why
                    let reason = match &e {
                        ApiError::Server { .. } => "lg.reason.server",
                        ApiError::SiteChanged { .. } => "lg.reason.site_changed",
                        ApiError::Challenge { .. } | ApiError::Blocked { .. } => {
                            "lg.reason.challenge"
                        }
                        ApiError::Timeout | ApiError::Network(_) => "lg.reason.network",
                        _ => "lg.reason.other",
                    };
                    let _ = self.events.send(Event::LeaguesFailed {
                        reason,
                        detail: e.to_string(),
                    });
                }
            },
        }
    }
}

/// Starts the worker thread. The transport is built only when the first job needs it.
pub fn spawn(
    transport: TransportFactory,
    clock: Arc<dyn Clock>,
    ninja_base: Option<String>,
    cache_dir: Option<PathBuf>,
) -> WorkerHandle {
    let (tx, jobs) = channel::<Job>();
    let (events_tx, rx) = channel::<Event>();
    let cancelled: Arc<Mutex<HashSet<u64>>> = Arc::new(Mutex::new(HashSet::new()));
    let sent = Arc::new(AtomicUsize::new(0));
    let (c2, s2) = (cancelled.clone(), sent.clone());
    std::thread::spawn(move || {
        let mut st = State {
            transport,
            clock,
            ninja_base: ninja_base.unwrap_or_else(|| NINJA_BASE.to_string()),
            cache_dir,
            clients: HashMap::new(),
            gate: SharedGate::default(),
            session: Arc::new(AtomicU64::new(0)),
            sent: s2,
            events: events_tx.clone(),
            search_cache: HashMap::new(),
            ninja_cache: HashMap::new(),
        };
        while let Ok(job) = jobs.recv() {
            let session = job.session();
            let dropped = session != 0
                && c2
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .contains(&session);
            if !dropped {
                st.run(job);
            }
            let _ = events_tx.send(Event::Done { session });
        }
    });
    WorkerHandle {
        tx,
        rx,
        cancelled,
        sent,
    }
}
