//! Rate limiter: a pure state machine with an injected clock (gates R1–R10).
//!
//! The idea follows Path of Building's `TradeQueryRateLimiter` (MIT): parse the policy, rule
//! and state headers, keep a request history per policy, leave a margin for the user's browser.
//! This is a re-implementation with persistence for a short-lived CLI.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Margin left per window for the user's own browser.
pub const DEFAULT_MARGIN: u32 = 1;
/// Pace before the first rate-limit headers of a policy are known.
pub const FIRST_CONTACT_GAP_MS: u64 = 5_000;
/// How long releases made before a policy is known are kept.
const PENDING_KEEP_MS: u64 = 6 * 60 * 60 * 1000;
/// Wait after a 429 without `Retry-After`.
pub const DEFAULT_RETRY_AFTER_S: u64 = 60;

/// Answer to "may I send now?".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acquire {
    /// Send now; the request has been recorded.
    Release,
    /// Ask again at this time (ms since epoch).
    Wait { until_ms: u64 },
    /// A first request of an unknown policy is in flight; wait for its response.
    AwaitResponse,
}

/// What to do after a response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Done,
    /// 429: retry once at this time.
    RetryAt(u64),
    /// Second 429: give up.
    RateLimited {
        retry_after_s: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderError {
    Malformed(String),
}

impl std::fmt::Display for HeaderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HeaderError::Malformed(m) => write!(f, "malformed rate-limit header: {m}"),
        }
    }
}

/// One window of a rule, for inspection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowView {
    pub rule: String,
    pub max_hits: u32,
    pub period_s: u64,
    pub penalty_s: u64,
}

/// Remaining requests in one window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WindowStatus {
    pub rule: String,
    pub period_s: u64,
    /// Limit after the margin.
    pub limit: u32,
    pub used: u32,
    pub remaining: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Window {
    pub max_hits: u32,
    pub period_s: u64,
    pub penalty_s: u64,
    /// Times of hits counted in this window (ours and the server's extra ones).
    pub hits: Vec<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Rule {
    pub name: String,
    pub windows: Vec<Window>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct PolicyState {
    pub server_name: Option<String>,
    pub rules: Vec<Rule>,
    /// Releases made before the policy was known.
    pub pending: Vec<u64>,
    pub blocked_until: Option<u64>,
    pub last_release: Option<u64>,
    #[serde(skip)]
    pub in_flight: u32,
}

/// The limiter: one state per key (`host|policy`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RateLimiter {
    pub(crate) margin: u32,
    pub(crate) policies: BTreeMap<String, PolicyState>,
}

impl Default for RateLimiter {
    fn default() -> Self {
        RateLimiter::new(DEFAULT_MARGIN)
    }
}

/// The key of a host and a policy label.
pub fn key(host: &str, policy: &str) -> String {
    format!("{host}|{policy}")
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim())
}

/// `8:10:60,15:60:120` → triples.
fn triples(v: &str) -> Result<Vec<(u32, u64, u64)>, HeaderError> {
    v.split(',')
        .map(|t| {
            let parts: Vec<&str> = t.trim().split(':').collect();
            if parts.len() != 3 {
                return Err(HeaderError::Malformed(t.to_string()));
            }
            let bad = || HeaderError::Malformed(t.to_string());
            Ok((
                parts[0].parse().map_err(|_| bad())?,
                parts[1].parse().map_err(|_| bad())?,
                parts[2].parse().map_err(|_| bad())?,
            ))
        })
        .collect()
}

/// Parsed policy: per rule, (limits, states) triples.
type Parsed = Vec<(String, Vec<(u32, u64, u64)>, Vec<(u32, u64, u64)>)>;

fn parse_policy(
    headers: &[(String, String)],
) -> Result<Option<(Option<String>, Parsed)>, HeaderError> {
    let Some(rules) = header(headers, "X-Rate-Limit-Rules") else {
        return Ok(None);
    };
    let name = header(headers, "X-Rate-Limit-Policy").map(str::to_string);
    let mut out = Vec::new();
    for rule in rules.split(',').map(str::trim).filter(|r| !r.is_empty()) {
        let limits = header(headers, &format!("X-Rate-Limit-{rule}"))
            .ok_or_else(|| HeaderError::Malformed(format!("no limits for rule {rule}")))?;
        let limits = triples(limits)?;
        let states = match header(headers, &format!("X-Rate-Limit-{rule}-State")) {
            Some(s) => triples(s)?,
            None => Vec::new(),
        };
        out.push((rule.to_string(), limits, states));
    }
    Ok(Some((name, out)))
}

impl Window {
    fn in_window(&self, now: u64) -> Vec<u64> {
        let p = self.period_s * 1000;
        let mut v: Vec<u64> = self.hits.iter().copied().filter(|h| h + p > now).collect();
        v.sort_unstable();
        v
    }

    fn limit(&self, margin: u32) -> u32 {
        self.max_hits.saturating_sub(margin).max(1)
    }

    /// Earliest time this window allows one more request.
    fn next_time(&self, now: u64, margin: u32) -> u64 {
        let inw = self.in_window(now);
        let limit = self.limit(margin) as usize;
        if inw.len() < limit {
            now
        } else {
            inw[inw.len() - limit] + self.period_s * 1000 + 1000
        }
    }
}

impl PolicyState {
    fn known(&self) -> bool {
        !self.rules.is_empty()
    }

    fn windows(&self) -> impl Iterator<Item = &Window> {
        self.rules.iter().flat_map(|r| r.windows.iter())
    }

    fn next_time(&self, now: u64, margin: u32) -> Option<u64> {
        let mut t = now;
        if let Some(b) = self.blocked_until {
            t = t.max(b);
        }
        if !self.known() {
            if self.in_flight > 0 {
                return None;
            }
            if let Some(l) = self.last_release {
                t = t.max(l + FIRST_CONTACT_GAP_MS);
            }
            return Some(t);
        }
        for w in self.windows() {
            t = t.max(w.next_time(now, margin));
        }
        Some(t)
    }

    fn prune(&mut self, now: u64) {
        for r in &mut self.rules {
            for w in &mut r.windows {
                let p = w.period_s * 1000;
                w.hits.retain(|h| h + p > now);
            }
        }
        // releases made before any headers only matter for seeding the first windows
        self.pending.retain(|t| t + PENDING_KEEP_MS > now);
        if self.blocked_until.is_some_and(|b| b <= now) {
            self.blocked_until = None;
        }
    }
}

impl RateLimiter {
    pub fn new(margin: u32) -> RateLimiter {
        RateLimiter {
            margin,
            policies: BTreeMap::new(),
        }
    }

    /// Asks to send one request now. On `Release` the request is recorded.
    pub fn acquire(&mut self, key: &str, now_ms: u64) -> Acquire {
        let margin = self.margin;
        let st = self.policies.entry(key.to_string()).or_default();
        st.prune(now_ms);
        match st.next_time(now_ms, margin) {
            None => Acquire::AwaitResponse,
            Some(t) if t > now_ms => Acquire::Wait { until_ms: t },
            Some(_) => {
                if st.known() {
                    for r in &mut st.rules {
                        for w in &mut r.windows {
                            w.hits.push(now_ms);
                        }
                    }
                } else {
                    st.pending.push(now_ms);
                }
                st.in_flight += 1;
                st.last_release = Some(now_ms);
                Acquire::Release
            }
        }
    }

    /// Next time a request could be released; `None` while awaiting a first response.
    pub fn next_release(&self, key: &str, now_ms: u64) -> Option<u64> {
        match self.policies.get(key) {
            Some(st) => st.next_time(now_ms, self.margin),
            None => Some(now_ms),
        }
    }

    /// Remaining requests per window.
    pub fn remaining(&self, key: &str, now_ms: u64) -> Vec<WindowStatus> {
        let Some(st) = self.policies.get(key) else {
            return Vec::new();
        };
        st.rules
            .iter()
            .flat_map(|r| {
                r.windows.iter().map(move |w| {
                    let limit = w.limit(self.margin);
                    let used = w.in_window(now_ms).len() as u32;
                    WindowStatus {
                        rule: r.name.clone(),
                        period_s: w.period_s,
                        limit,
                        used,
                        remaining: limit.saturating_sub(used),
                    }
                })
            })
            .collect()
    }

    /// The rules and windows currently in force.
    pub fn windows(&self, key: &str) -> Vec<WindowView> {
        let Some(st) = self.policies.get(key) else {
            return Vec::new();
        };
        st.rules
            .iter()
            .flat_map(|r| {
                r.windows.iter().map(move |w| WindowView {
                    rule: r.name.clone(),
                    max_hits: w.max_hits,
                    period_s: w.period_s,
                    penalty_s: w.penalty_s,
                })
            })
            .collect()
    }

    /// Feeds the rate-limit headers of a response. A malformed header leaves the state as it was.
    pub fn update_from_headers(
        &mut self,
        key: &str,
        now_ms: u64,
        headers: &[(String, String)],
    ) -> Result<(), HeaderError> {
        let Some((name, parsed)) = parse_policy(headers)? else {
            return Ok(());
        };
        let st = self.policies.entry(key.to_string()).or_default();
        if name.is_some() {
            st.server_name = name;
        }
        let was_known = st.known();
        let pending = std::mem::take(&mut st.pending);
        let mut rules = Vec::new();
        for (rname, limits, states) in parsed {
            let old = st
                .rules
                .iter()
                .find(|r| r.name.eq_ignore_ascii_case(&rname));
            let mut windows = Vec::new();
            for (max_hits, period_s, penalty_s) in &limits {
                let hits =
                    match old.and_then(|o| o.windows.iter().find(|w| w.period_s == *period_s)) {
                        Some(w) => w.hits.clone(),
                        None if was_known => st
                            .rules
                            .first()
                            .and_then(|r| r.windows.first())
                            .map(|w| w.hits.clone())
                            .unwrap_or_default(),
                        None => pending.clone(),
                    };
                let mut w = Window {
                    max_hits: *max_hits,
                    period_s: *period_s,
                    penalty_s: *penalty_s,
                    hits,
                };
                if let Some((server, _, penalty)) = states.iter().find(|s| s.1 == *period_s) {
                    let local = w.in_window(now_ms);
                    let server = *server as usize;
                    if server > local.len() {
                        w.hits
                            .extend(std::iter::repeat_n(now_ms, server - local.len()));
                    } else if server < local.len() && st.in_flight == 0 {
                        let drop: Vec<u64> = local[..local.len() - server].to_vec();
                        for d in drop {
                            if let Some(pos) = w.hits.iter().position(|h| *h == d) {
                                w.hits.remove(pos);
                            }
                        }
                    }
                    if *penalty > 0 {
                        let until = now_ms + penalty * 1000;
                        st.blocked_until = Some(st.blocked_until.map_or(until, |b| b.max(until)));
                    }
                }
                windows.push(w);
            }
            rules.push(Rule {
                name: rname,
                windows,
            });
        }
        st.rules = rules;
        Ok(())
    }

    /// Records a response: in-flight count, headers, and 429 handling. `attempt` is 0 for the
    /// first try of a request and 1 for its retry.
    pub fn record(
        &mut self,
        key: &str,
        now_ms: u64,
        status: u16,
        headers: &[(String, String)],
        attempt: u32,
    ) -> Verdict {
        {
            let st = self.policies.entry(key.to_string()).or_default();
            st.in_flight = st.in_flight.saturating_sub(1);
        }
        // a malformed header leaves the previous policy in force
        let _ = self.update_from_headers(key, now_ms, headers);
        if status != 429 {
            return Verdict::Done;
        }
        let retry_after_s = header(headers, "Retry-After")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(DEFAULT_RETRY_AFTER_S);
        let until = now_ms + retry_after_s * 1000;
        let st = self.policies.entry(key.to_string()).or_default();
        st.blocked_until = Some(st.blocked_until.map_or(until, |b| b.max(until)));
        if attempt == 0 {
            Verdict::RetryAt(until)
        } else {
            Verdict::RateLimited { retry_after_s }
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(s: &str) -> Result<RateLimiter, String> {
        serde_json::from_str(s).map_err(|e| e.to_string())
    }

    /// Loads a state file. A missing file gives a fresh limiter; a corrupt or unreadable one
    /// gives a fresh limiter (no policy known, so first-contact pacing applies) and a warning.
    pub fn load(path: &Path) -> (RateLimiter, Option<String>) {
        match std::fs::read_to_string(path) {
            Ok(text) => match RateLimiter::from_json(&text) {
                Ok(l) => (l, None),
                Err(e) => (
                    RateLimiter::default(),
                    Some(format!(
                        "rate-limit state {} is unreadable ({e}); starting with first-contact pacing",
                        path.display()
                    )),
                ),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (RateLimiter::default(), None),
            Err(e) => (
                RateLimiter::default(),
                Some(format!(
                    "rate-limit state {} could not be read ({e}); starting with first-contact pacing",
                    path.display()
                )),
            ),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, self.to_json())?;
        std::fs::rename(tmp, path)
    }
}

/// What the client needs from a limiter.
pub trait Gate {
    /// The time a block on this key ends, if one is active (used where the request pacing is
    /// handled elsewhere, as for poe.ninja).
    fn blocked_until(&self, _key: &str, _now_ms: u64) -> Option<u64> {
        None
    }
    /// Blocks a key until the given time.
    fn block(&mut self, _key: &str, _until_ms: u64) {}
    fn acquire(&mut self, key: &str, now_ms: u64) -> Acquire;
    fn record(
        &mut self,
        key: &str,
        now_ms: u64,
        status: u16,
        headers: &[(String, String)],
        attempt: u32,
    ) -> Verdict;
}

impl Gate for RateLimiter {
    fn blocked_until(&self, key: &str, now_ms: u64) -> Option<u64> {
        self.policies
            .get(key)
            .and_then(|p| p.blocked_until)
            .filter(|b| *b > now_ms)
    }

    fn block(&mut self, key: &str, until_ms: u64) {
        let st = self.policies.entry(key.to_string()).or_default();
        st.blocked_until = Some(st.blocked_until.map_or(until_ms, |b| b.max(until_ms)));
    }

    fn acquire(&mut self, key: &str, now_ms: u64) -> Acquire {
        RateLimiter::acquire(self, key, now_ms)
    }

    fn record(
        &mut self,
        key: &str,
        now_ms: u64,
        status: u16,
        headers: &[(String, String)],
        attempt: u32,
    ) -> Verdict {
        RateLimiter::record(self, key, now_ms, status, headers, attempt)
    }
}
