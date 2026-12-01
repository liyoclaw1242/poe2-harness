//! Network sessions of one command: a trade client and a poe.ninja client sharing one rate
//! limiter, with the state saved before every sleep and after every response.

use crate::{cache_dir, exit, say, Env, Io};
use appraiser_net::limiter::{Acquire, Gate, RateLimiter, Verdict};
use appraiser_net::{
    ApiError, HttpRequest, HttpResponse, TradeClient, Transport, TransportError, Url, WaitInfo,
};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::File;
use std::path::PathBuf;
use std::rc::Rc;

const STATE_FILE: &str = "limiter.json";
const LOCK_FILE: &str = "limiter.lock";
/// Times of recent invalid (4xx) requests per host, so the C6 stop holds across runs (RL4).
const INVALID_FILE: &str = "invalid.json";
/// QC2: key suffix of the "too complex" marks in the invalid-request file.
const TOO_COMPLEX_SUFFIX: &str = "#too_complex";

/// One limiter shared by the clients of a session.
#[derive(Clone)]
pub(crate) struct SharedGate(Rc<RefCell<RateLimiter>>);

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

type InvalidMap = Rc<RefCell<BTreeMap<String, Vec<u64>>>>;

fn save_all(
    state: &Option<PathBuf>,
    invalid_path: &Option<PathBuf>,
    limiter: &RateLimiter,
    invalid: &InvalidMap,
) {
    if let Some(p) = state {
        if let Err(e) = limiter.save(p) {
            eprintln!(
                "warning: cannot save rate-limit state to {}: {e}",
                p.display()
            );
        }
    }
    if let Some(p) = invalid_path {
        let text = serde_json::to_string(&*invalid.borrow()).unwrap_or_else(|_| "{}".into());
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, text)
            .and_then(|_| std::fs::rename(&tmp, p))
            .is_err()
        {
            eprintln!("warning: cannot save {}", p.display());
        }
    }
}

/// Key names to the given depth, no values (X2-4). An object with more than 8 keys, or whose
/// keys are all 16 or more hexadecimal characters, prints as `{<N keys>: <its first value>}`
/// (CF1), so listing hashes never reach the log.
pub fn skeleton(v: &Value, depth: usize) -> String {
    if depth == 0 {
        return String::new();
    }
    match v {
        Value::Object(m) => {
            let hashed = !m.is_empty()
                && m.keys()
                    .all(|k| k.len() >= 16 && k.chars().all(|c| c.is_ascii_hexdigit()));
            if hashed || m.len() > 8 {
                let inner = m
                    .values()
                    .next()
                    .map(|x| skeleton(x, depth - 1))
                    .unwrap_or_default();
                return if inner.is_empty() {
                    format!("{{<{} keys>}}", m.len())
                } else {
                    format!("{{<{} keys>: {inner}}}", m.len())
                };
            }
            let parts: Vec<String> = m
                .iter()
                .map(|(k, x)| {
                    let inner = skeleton(x, depth - 1);
                    if inner.is_empty() {
                        k.clone()
                    } else {
                        format!("{k}: {inner}")
                    }
                })
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
        Value::Array(a) => match a.iter().find(|x| x.is_object() || x.is_array()) {
            Some(first) => format!("[{}]", skeleton(first, depth)),
            None => String::new(),
        },
        _ => String::new(),
    }
}

/// `APPRAISER_HTTP_LOG=1`: one line per request on standard error (method, host, path, status
/// and the rate-limit, Retry-After and Cloudflare headers); `=2` adds the response's JSON key
/// skeleton. Never logs values, bodies or other headers.
struct LoggingTransport {
    inner: Box<dyn Transport>,
    level: u8,
    depth: usize,
}

impl Transport for LoggingTransport {
    fn send(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let (host, path) = Url::parse(&req.url)
            .map(|u| {
                let host = match u.port() {
                    Some(p) => format!("{}:{p}", u.host_str().unwrap_or("")),
                    None => u.host_str().unwrap_or("").to_string(),
                };
                (host, u.path().to_string())
            })
            .unwrap_or_default();
        let r = self.inner.send(req);
        match &r {
            Ok(resp) => {
                let picked: Vec<String> = resp
                    .headers
                    .iter()
                    .filter(|(k, _)| {
                        let k = k.to_ascii_lowercase();
                        k.starts_with("x-rate-limit") || k == "retry-after" || k == "cf-mitigated"
                    })
                    .map(|(k, v)| format!("{k}: {v}"))
                    .collect();
                eprintln!(
                    "http: {:?} {host}{path} -> {} [{}]",
                    req.method,
                    resp.status,
                    picked.join("; ")
                );
                if self.level >= 2 {
                    let keys = serde_json::from_str::<Value>(&resp.body)
                        .map(|v| skeleton(&v, self.depth))
                        .unwrap_or_else(|_| "(not JSON)".into());
                    eprintln!("http: keys: {keys}");
                }
            }
            Err(e) => eprintln!("http: {:?} {host}{path} -> error: {e}", req.method),
        }
        r
    }
}

pub(crate) enum NinjaFetch {
    Exchange,
    Items,
}

pub(crate) struct Sessions {
    trade: TradeClient<SharedGate>,
    ninja: TradeClient<SharedGate>,
    limiter: SharedGate,
    state: Option<PathBuf>,
    invalid_path: Option<PathBuf>,
    invalid: InvalidMap,
    waits: Rc<RefCell<Vec<WaitInfo>>>,
    _lock: Option<File>,
}

impl Sessions {
    pub(crate) fn open(
        trade_base: String,
        ninja_base: String,
        io: &mut Io,
        env: &Env,
    ) -> Result<Sessions, i32> {
        let mut lock = None;
        let mut state = None;
        let mut invalid_path = None;
        let mut limiter = RateLimiter::default();
        let mut invalid: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        match cache_dir(env) {
            Some(d) => {
                if let Err(e) = std::fs::create_dir_all(&d) {
                    say!(
                        io.err,
                        "warning: cannot create cache folder {}: {e}",
                        d.display()
                    );
                } else {
                    if let Ok(f) = File::create(d.join(LOCK_FILE)) {
                        if f.lock().is_ok() {
                            lock = Some(f);
                        }
                    }
                    let path = d.join(STATE_FILE);
                    let (l, warn) = RateLimiter::load(&path);
                    if let Some(w) = warn {
                        say!(io.err, "warning: {w}");
                    }
                    limiter = l;
                    state = Some(path);
                    let ip = d.join(INVALID_FILE);
                    if let Ok(t) = std::fs::read_to_string(&ip) {
                        match serde_json::from_str(&t) {
                            Ok(v) => invalid = v,
                            Err(e) => say!(
                                io.err,
                                "warning: {} is unreadable ({e}); ignored",
                                ip.display()
                            ),
                        }
                    }
                    invalid_path = Some(ip);
                }
            }
            None => say!(
                io.err,
                "warning: no cache folder; rate-limit state is kept for this run only"
            ),
        }
        let level: u8 = match env.vars.get("APPRAISER_HTTP_LOG").map(String::as_str) {
            Some("1") => 1,
            Some("2") => 2,
            _ => 0,
        };
        // APPRAISER_HTTP_LOG_DEPTH (1-8) changes the skeleton depth (CF1)
        let depth: usize = env
            .vars
            .get("APPRAISER_HTTP_LOG_DEPTH")
            .and_then(|d| d.parse().ok())
            .filter(|d| (1..=8).contains(d))
            .unwrap_or(3);
        let make = || -> Result<Box<dyn Transport>, i32> {
            let t = (env.transport)().map_err(|e| {
                eprintln!("error: {e}");
                exit::NETWORK
            })?;
            Ok(if level > 0 {
                Box::new(LoggingTransport {
                    inner: t,
                    level,
                    depth,
                })
            } else {
                t
            })
        };
        let gate = SharedGate(Rc::new(RefCell::new(limiter)));
        let invalid: InvalidMap = Rc::new(RefCell::new(invalid));
        let waits: Rc<RefCell<Vec<WaitInfo>>> = Rc::new(RefCell::new(Vec::new()));
        let usage = |e: ApiError, io: &mut Io| {
            say!(io.err, "error: {e}");
            exit::USAGE
        };
        let mut trade = TradeClient::new(&trade_base, make()?, env.clock.clone(), gate.clone())
            .map_err(|e| usage(e, io))?;
        let mut ninja =
            TradeClient::new_ninja(&ninja_base, make()?, env.clock.clone(), gate.clone())
                .map_err(|e| usage(e, io))?;
        for (client, base) in [(&mut trade, &trade_base), (&mut ninja, &ninja_base)] {
            let host = Url::parse(base)
                .map(|u| match u.port() {
                    Some(p) => format!("{}:{p}", u.host_str().unwrap_or("")),
                    None => u.host_str().unwrap_or("").to_string(),
                })
                .unwrap_or_default();
            client.set_invalid(invalid.borrow().get(&host).cloned().unwrap_or_default());
            // QC2: "too complex" marks ride in the same file under "<host>#too_complex", as
            // flattened (time, fingerprint) pairs, so older files stay readable.
            let tc_key = format!("{host}{TOO_COMPLEX_SUFFIX}");
            client.set_too_complex(
                invalid
                    .borrow()
                    .get(&tc_key)
                    .map(|v| v.chunks_exact(2).map(|c| (c[0], c[1])).collect())
                    .unwrap_or_default(),
            );
            let (sp, ip, inv) = (state.clone(), invalid_path.clone(), invalid.clone());
            client.on_persist(move |g: &SharedGate, times: &[u64], marks: &[(u64, u64)]| {
                inv.borrow_mut().insert(host.clone(), times.to_vec());
                let flat: Vec<u64> = marks.iter().flat_map(|(t, f)| [*t, *f]).collect();
                if flat.is_empty() {
                    inv.borrow_mut().remove(&tc_key);
                } else {
                    inv.borrow_mut().insert(tc_key.clone(), flat);
                }
                save_all(&sp, &ip, &g.0.borrow(), &inv);
            });
            let w = waits.clone();
            client.on_wait(move |info| {
                eprintln!(
                    "rate limit: waiting {:.1} s before the next {} request ({})",
                    info.wait_ms as f64 / 1000.0,
                    info.policy,
                    info.reason
                );
                w.borrow_mut().push(info.clone());
            });
        }
        Ok(Sessions {
            trade,
            ninja,
            limiter: gate,
            state,
            invalid_path,
            invalid,
            waits,
            _lock: lock,
        })
    }

    pub(crate) fn trade(&mut self) -> &mut TradeClient<SharedGate> {
        &mut self.trade
    }

    pub(crate) fn ninja_fetch(
        &mut self,
        kind: NinjaFetch,
        league: &str,
        t: &str,
    ) -> Result<String, ApiError> {
        match kind {
            NinjaFetch::Exchange => self.ninja.ninja_exchange(league, t),
            NinjaFetch::Items => self.ninja.ninja_items(league, t),
        }
    }

    pub(crate) fn waits(&self) -> Vec<WaitInfo> {
        self.waits.borrow().clone()
    }

    /// Saves the limiter and the invalid-request times.
    pub(crate) fn close(&mut self, _io: &mut Io) {
        save_all(
            &self.state,
            &self.invalid_path,
            &self.limiter.0.borrow(),
            &self.invalid,
        );
    }
}
