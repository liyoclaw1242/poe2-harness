//! The `appraiser` command line. `run` takes everything it touches as arguments so tests can
//! replace the HTTP layer, the clock and the environment.

use appraiser_core::item::{parse, Item};
use appraiser_core::link::{query_link, search_link};
use appraiser_core::pack::Pack;
use appraiser_core::price::summarize;
use appraiser_core::query::{
    build_query, parse_mod_selection, parse_realm, parse_status, BuiltQuery, ModSelection,
    QueryOptions,
};
use appraiser_core::Num;
use appraiser_data::{checkout_default_dir, load_pack, resolve_data_dir, DATAGEN_COMMAND};
use appraiser_net::{
    ApiError, Clock, HttpRequest, HttpResponse, RateLimiter, TradeClient, Transport,
    TransportError, Url, WaitInfo, INTL_BASE,
};
use clap::{Args, Parser, Subcommand};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// Exit codes (X1).
pub mod exit {
    pub const OK: i32 = 0;
    pub const USAGE: i32 = 2;
    pub const PARSE: i32 = 3;
    pub const NETWORK: i32 = 4;
    pub const CHALLENGE: i32 = 5;
}

/// Builds the HTTP transport; called only when a command really goes to the network.
pub type TransportFactory = Box<dyn Fn() -> Result<Box<dyn Transport>, String>>;

/// What `run` may touch besides its streams.
pub struct Env {
    pub vars: HashMap<String, String>,
    pub transport: TransportFactory,
    pub clock: Arc<dyn Clock>,
}

/// Name of the per-user cache folder.
const APP_DIR: &str = "poe2-harness-appraiser";
const STATE_FILE: &str = "limiter.json";
const LOCK_FILE: &str = "limiter.lock";
/// Times of recent invalid (4xx) requests, kept so the C6 stop holds across runs.
const INVALID_FILE: &str = "invalid.json";

#[derive(Parser)]
#[command(
    name = "appraiser",
    version,
    about = "Price checker for Path of Exile 2 items (phase 1: command line, international realm, English item text)",
    after_help = "Exit codes: 0 success, 2 usage, 3 parse error, 4 network or rate-limit error, 5 Cloudflare challenge or block."
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Parse copied item text and show its modifiers with their trade stat ids (no network)
    Parse(ParseArgs),
    /// Print the trade2 search request for an item (no network)
    Query(QueryArgs),
    /// Print a browser link to the trade site's search for an item (no network)
    Link(QueryArgs),
    /// Search the trade site and summarise the cheapest listings (anonymous, rate limited)
    Price(PriceArgs),
    /// List the trade site's Path of Exile 2 leagues
    Leagues(LeaguesArgs),
}

#[derive(Args)]
struct ParseArgs {
    /// Item text file, or - for standard input (the default)
    input: Option<String>,
    /// Print one JSON document
    #[arg(long)]
    json: bool,
    /// Parse every *.txt in this directory and print matched/unmatched counts per file
    #[arg(long, value_name = "DIR")]
    check_dir: Option<PathBuf>,
    /// Data-pack directory (default: APPRAISER_DATA_DIR, then data/generated of this checkout)
    #[arg(long, value_name = "DIR")]
    data_dir: Option<PathBuf>,
}

#[derive(Args)]
struct QueryArgs {
    /// Item text file, or - for standard input (the default)
    input: Option<String>,
    /// League id as the trade site lists it (see `appraiser leagues`)
    #[arg(long)]
    league: String,
    /// Listing status: securable (Instant Buyout), available, onlineleague, online, any
    #[arg(long, default_value = "securable")]
    status: String,
    /// Tolerance below each rolled value, in percent (0..100)
    #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u32).range(0..=100))]
    tolerance: u32,
    /// Modifiers to filter on: all, none, or 1-based indices such as 2,3,5
    #[arg(long)]
    mods: Option<String>,
    /// Also filter on the base type (rare and magic items)
    #[arg(long)]
    base: bool,
    /// Realm: intl (tw arrives in phase 2)
    #[arg(long, default_value = "intl")]
    realm: String,
    /// Print one JSON document
    #[arg(long)]
    json: bool,
    /// Data-pack directory (default: APPRAISER_DATA_DIR, then data/generated of this checkout)
    #[arg(long, value_name = "DIR")]
    data_dir: Option<PathBuf>,
}

#[derive(Args)]
struct PriceArgs {
    #[command(flatten)]
    q: QueryArgs,
    /// Number of listings to fetch (1..20)
    #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u32).range(1..=20))]
    listings: u32,
    /// Print the request and the link without contacting the trade site
    #[arg(long)]
    dry_run: bool,
    #[arg(long, hide = true)]
    base_url: Option<String>,
}

#[derive(Args)]
struct LeaguesArgs {
    /// Print one JSON document
    #[arg(long)]
    json: bool,
    /// Realm: intl (tw arrives in phase 2)
    #[arg(long, default_value = "intl")]
    realm: String,
    #[arg(long, hide = true)]
    base_url: Option<String>,
}

struct Io<'a> {
    stdin: &'a mut dyn Read,
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
}

macro_rules! say {
    ($w:expr, $($t:tt)*) => {{ let _ = writeln!($w, $($t)*); }};
}

/// Runs one command line (`args[0]` is the program name). Returns the exit code.
pub fn run(
    args: &[String],
    stdin: &mut dyn Read,
    out: &mut dyn Write,
    err: &mut dyn Write,
    env: &Env,
) -> i32 {
    let cli = match Cli::try_parse_from(args) {
        Ok(c) => c,
        Err(e) => {
            use clap::error::ErrorKind;
            let text = e.render().to_string();
            return match e.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
                    let _ = write!(out, "{text}");
                    exit::OK
                }
                _ => {
                    let _ = write!(err, "{text}");
                    exit::USAGE
                }
            };
        }
    };
    let mut io = Io { stdin, out, err };
    let code = match cli.cmd {
        Cmd::Parse(a) => cmd_parse(a, &mut io, env),
        Cmd::Query(a) => cmd_query(a, false, &mut io, env),
        Cmd::Link(a) => cmd_query(a, true, &mut io, env),
        Cmd::Price(a) => cmd_price(a, &mut io, env),
        Cmd::Leagues(a) => cmd_leagues(a, &mut io, env),
    };
    let _ = io.out.flush();
    code
}

fn load(dir: &Option<PathBuf>, io: &mut Io, env: &Env) -> Result<Pack, i32> {
    let checkout = checkout_default_dir();
    let envdir = env.vars.get("APPRAISER_DATA_DIR").map(OsStr::new);
    let Some(d) = resolve_data_dir(dir.as_deref(), envdir, checkout.as_deref()) else {
        say!(
            io.err,
            "error: no data pack; generate one from appraiser/ with: {DATAGEN_COMMAND}"
        );
        return Err(exit::USAGE);
    };
    match load_pack(&d) {
        Ok((p, _)) => Ok(p),
        Err(e) => {
            say!(io.err, "error: {e}");
            Err(exit::USAGE)
        }
    }
}

fn read_input(input: &Option<String>, io: &mut Io) -> Result<String, i32> {
    match input.as_deref() {
        None | Some("-") => {
            let mut s = String::new();
            match io.stdin.read_to_string(&mut s) {
                Ok(_) => Ok(s),
                Err(e) => {
                    say!(io.err, "error: cannot read standard input: {e}");
                    Err(exit::USAGE)
                }
            }
        }
        Some(path) => std::fs::read_to_string(path).map_err(|e| {
            say!(io.err, "error: cannot read {path}: {e}");
            exit::USAGE
        }),
    }
}

fn parse_item(text: &str, pack: &Pack, io: &mut Io) -> Result<Item, i32> {
    parse(text, pack).map_err(|e| {
        say!(io.err, "error: {e}");
        exit::PARSE
    })
}

fn fmt_num(v: f64) -> String {
    serde_json::to_string(&Num(v)).unwrap_or_default()
}

fn header_line(item: &Item) -> String {
    let mut s = item.rarity.clone().unwrap_or_else(|| "Item".into());
    match (&item.name, &item.base_type) {
        (Some(n), Some(b)) => s.push_str(&format!(" {n}, {b}")),
        (None, Some(b)) => s.push_str(&format!(" {b}")),
        (Some(n), None) => s.push_str(&format!(" {n}, unknown base")),
        (None, None) => s.push_str(" (unknown base)"),
    }
    if let Some(c) = &item.item_class {
        s.push_str(&format!(" ({c})"));
    }
    s
}

fn item_summary_json(item: &Item) -> Value {
    json!({
        "item_class": item.item_class,
        "rarity": item.rarity,
        "name": item.name,
        "base_type": item.base_type,
    })
}

fn print_modifiers(item: &Item, io: &mut Io) {
    say!(io.out, "{}", header_line(item));
    say!(io.out, "Modifiers:");
    if item.modifiers.is_empty() {
        say!(io.out, "  (none)");
    }
    for (i, m) in item.modifiers.iter().enumerate() {
        let stat = match (&m.stat, m.candidates.is_empty()) {
            (Some(s), _) => {
                let mut t = s.id.clone();
                if s.fallback {
                    t.push_str(" (fallback)");
                }
                if s.negated {
                    t.push_str(" (negated)");
                }
                t
            }
            (None, false) => format!("ambiguous: {}", m.candidates.join(" | ")),
            (None, true) => "-".into(),
        };
        say!(
            io.out,
            "  [{}] {:<10} {}  {}",
            i + 1,
            format!("{:?}", m.kind).to_lowercase(),
            m.lines.join(" / "),
            stat
        );
    }
    print_unmatched(item, io);
}

fn print_unmatched(item: &Item, io: &mut Io) {
    say!(io.out, "Unmatched lines (never used as filters):");
    if item.unmatched.is_empty() {
        say!(io.out, "  (none)");
    }
    for u in &item.unmatched {
        say!(io.out, "  section {}: {}", u.section, u.text);
    }
}

fn cmd_parse(a: ParseArgs, io: &mut Io, env: &Env) -> i32 {
    let pack = match load(&a.data_dir, io, env) {
        Ok(p) => p,
        Err(c) => return c,
    };
    if let Some(dir) = &a.check_dir {
        return check_dir(dir, &pack, io);
    }
    let text = match read_input(&a.input, io) {
        Ok(t) => t,
        Err(c) => return c,
    };
    let item = match parse_item(&text, &pack, io) {
        Ok(i) => i,
        Err(c) => return c,
    };
    if a.json {
        say!(io.out, "{}", item.to_json());
    } else {
        print_modifiers(&item, io);
    }
    exit::OK
}

fn check_dir(dir: &Path, pack: &Pack, io: &mut Io) -> i32 {
    let mut files: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "txt"))
            .collect(),
        Err(e) => {
            say!(io.err, "error: cannot read {}: {e}", dir.display());
            return exit::USAGE;
        }
    };
    files.sort();
    for f in files {
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match std::fs::read_to_string(&f).map(|t| parse(&t, pack)) {
            Ok(Ok(item)) => {
                let matched: usize = item.modifiers.iter().map(|m| m.lines.len()).sum();
                say!(
                    io.out,
                    "{name}: matched {matched}, unmatched {}",
                    item.unmatched.len()
                );
            }
            Ok(Err(e)) => say!(io.out, "{name}: parse error: {e}"),
            Err(e) => say!(io.out, "{name}: unreadable: {e}"),
        }
    }
    exit::OK
}

struct Prepared {
    item: Item,
    built: BuiltQuery,
    compact: String,
    link: String,
}

fn prepare(q: &QueryArgs, io: &mut Io, env: &Env) -> Result<Prepared, i32> {
    if let Err(e) = parse_realm(&q.realm) {
        say!(io.err, "error: {e}");
        return Err(exit::USAGE);
    }
    let status = parse_status(&q.status).map_err(|e| {
        say!(io.err, "error: {e}");
        exit::USAGE
    })?;
    let mods = match &q.mods {
        Some(m) => parse_mod_selection(m).map_err(|e| {
            say!(io.err, "error: {e}");
            exit::USAGE
        })?,
        None => ModSelection::Default,
    };
    let pack = load(&q.data_dir, io, env)?;
    let text = read_input(&q.input, io)?;
    let item = parse_item(&text, &pack, io)?;
    let opts = QueryOptions {
        status,
        tolerance_pct: q.tolerance,
        mods,
        include_base: q.base,
    };
    let built = build_query(&item, &opts).map_err(|e| {
        say!(io.err, "error: {e}");
        exit::USAGE
    })?;
    for n in &built.notes {
        say!(io.err, "note: {n}");
    }
    let compact = built.to_compact();
    let link = query_link(&q.league, &compact);
    Ok(Prepared {
        item,
        built,
        compact,
        link,
    })
}

const BASIC_NOTE: &str =
    "note: basic query (base type only; no stat filters for this kind of item)";

fn cmd_query(a: QueryArgs, link_only: bool, io: &mut Io, env: &Env) -> i32 {
    let p = match prepare(&a, io, env) {
        Ok(p) => p,
        Err(c) => return c,
    };
    if link_only {
        if a.json {
            say!(io.out, "{}", json!({ "link": p.link }));
        } else {
            say!(io.out, "{}", p.link);
        }
        if p.built.basic {
            say!(io.err, "{BASIC_NOTE}");
        }
        return exit::OK;
    }
    if a.json {
        say!(
            io.out,
            "{}",
            json!({ "body": p.built.body, "basic": p.built.basic, "filters": p.built.filters })
        );
        if p.built.basic {
            say!(io.err, "{BASIC_NOTE}");
        }
    } else {
        say!(io.out, "{}", p.compact);
        if p.built.basic {
            say!(io.out, "{BASIC_NOTE}");
        }
    }
    exit::OK
}

fn print_filters(p: &Prepared, io: &mut Io) {
    say!(io.out, "{}", header_line(&p.item));
    if p.built.basic {
        say!(io.out, "{BASIC_NOTE}");
    }
    say!(io.out, "Filters:");
    if p.built.filters.is_empty() {
        say!(io.out, "  (none)");
    }
    for f in &p.built.filters {
        let mut range = String::new();
        if let Some(m) = f.min {
            range.push_str(&format!("min {}", fmt_num(m.0)));
        }
        if let Some(m) = f.max {
            range.push_str(&format!("max {}", fmt_num(m.0)));
        }
        if range.is_empty() {
            range.push_str("present");
        }
        say!(io.out, "  [{}] {}  {}  {}", f.index, f.text, f.id, range);
    }
    print_unmatched(&p.item, io);
}

/// `dirs`-style per-user cache folder, overridable with `APPRAISER_CACHE_DIR`.
fn cache_dir(env: &Env) -> Option<PathBuf> {
    let v = |k: &str| env.vars.get(k).filter(|s| !s.is_empty()).map(PathBuf::from);
    if let Some(d) = v("APPRAISER_CACHE_DIR") {
        return Some(d);
    }
    let base = if cfg!(windows) {
        v("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        v("HOME").map(|h| h.join("Library").join("Caches"))
    } else {
        v("XDG_CACHE_HOME").or_else(|| v("HOME").map(|h| h.join(".cache")))
    };
    base.map(|b| b.join(APP_DIR))
}

fn base_url(arg: &Option<String>, io: &mut Io) -> Result<String, i32> {
    let Some(u) = arg else {
        return Ok(INTL_BASE.to_string());
    };
    let ok = Url::parse(u).ok().is_some_and(|p| {
        matches!(p.scheme(), "http" | "https")
            && matches!(p.host_str(), Some("127.0.0.1") | Some("[::1]"))
    });
    if ok {
        Ok(u.clone())
    } else {
        say!(
            io.err,
            "error: --base-url must be a loopback address (127.0.0.1 or [::1]); got '{u}'"
        );
        Err(exit::USAGE)
    }
}

/// `APPRAISER_HTTP_LOG=1`: one line per request on standard error (method, path, status and the
/// rate-limit, Retry-After and Cloudflare headers). Never logs bodies or other headers.
struct LoggingTransport {
    inner: Box<dyn Transport>,
}

impl Transport for LoggingTransport {
    fn send(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let path = Url::parse(&req.url)
            .map(|u| u.path().to_string())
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
                    "http: {:?} {path} -> {} [{}]",
                    req.method,
                    resp.status,
                    picked.join("; ")
                );
            }
            Err(e) => eprintln!("http: {:?} {path} -> error: {e}", req.method),
        }
        r
    }
}

struct Session {
    client: TradeClient<RateLimiter>,
    state: Option<PathBuf>,
    invalid_path: Option<PathBuf>,
    _lock: Option<File>,
    waits: Rc<RefCell<Vec<WaitInfo>>>,
}

fn open_session(base: &str, io: &mut Io, env: &Env) -> Result<Session, i32> {
    let dir = cache_dir(env);
    let mut lock = None;
    let mut state = None;
    let mut invalid_path = None;
    let mut invalid: Vec<u64> = Vec::new();
    let mut limiter = RateLimiter::default();
    match &dir {
        Some(d) => {
            if let Err(e) = std::fs::create_dir_all(d) {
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
                        Err(e) => say!(io.err, "warning: {} is unreadable ({e})", ip.display()),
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
    let mut transport = (env.transport)().map_err(|e| {
        say!(io.err, "error: {e}");
        exit::NETWORK
    })?;
    if env.vars.get("APPRAISER_HTTP_LOG").is_some_and(|v| v == "1") {
        transport = Box::new(LoggingTransport { inner: transport });
    }
    let mut client =
        TradeClient::new(base, transport, env.clock.clone(), limiter).map_err(|e| {
            say!(io.err, "error: {e}");
            exit::USAGE
        })?;
    client.set_invalid(invalid);
    // persist after every recorded response and before every sleep, so an interrupted wait
    // never loses a block or spent requests
    let (sp, ip) = (state.clone(), invalid_path.clone());
    client.on_persist(move |limiter, invalid| save_state(&sp, &ip, limiter, invalid));
    let waits = Rc::new(RefCell::new(Vec::new()));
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
    Ok(Session {
        client,
        state,
        invalid_path,
        _lock: lock,
        waits,
    })
}

fn save_state(
    state: &Option<PathBuf>,
    invalid_path: &Option<PathBuf>,
    limiter: &RateLimiter,
    invalid: &[u64],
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
        let text = serde_json::to_string(invalid).unwrap_or_else(|_| "[]".into());
        if let Err(e) = std::fs::write(p, text) {
            eprintln!("warning: cannot save {}: {e}", p.display());
        }
    }
}

fn close_session(s: Session, io: &mut Io) -> Vec<WaitInfo> {
    let waits = s.waits.borrow().clone();
    if let Some(p) = &s.invalid_path {
        let text = serde_json::to_string(s.client.invalid_times()).unwrap_or_else(|_| "[]".into());
        if let Err(e) = std::fs::write(p, text) {
            say!(io.err, "warning: cannot save {}: {e}", p.display());
        }
    }
    let limiter = s.client.into_gate();
    if let Some(p) = &s.state {
        if let Err(e) = limiter.save(p) {
            say!(
                io.err,
                "warning: cannot save rate-limit state to {}: {e}",
                p.display()
            );
        }
    }
    waits
}

fn api_error(e: &ApiError, browser_link: &str, io: &mut Io) -> i32 {
    say!(io.err, "error: {e}");
    match e {
        ApiError::Challenge { .. } | ApiError::Blocked { .. } => {
            say!(
                io.err,
                "No retry and no workaround: open the trade site in your browser: {browser_link}"
            );
            exit::CHALLENGE
        }
        _ => exit::NETWORK,
    }
}

fn cmd_price(a: PriceArgs, io: &mut Io, env: &Env) -> i32 {
    let base = match base_url(&a.base_url, io) {
        Ok(b) => b,
        Err(c) => return c,
    };
    let p = match prepare(&a.q, io, env) {
        Ok(p) => p,
        Err(c) => return c,
    };
    let unmatched: Vec<Value> = p
        .item
        .unmatched
        .iter()
        .map(|u| json!({ "section": u.section, "text": u.text }))
        .collect();
    if a.dry_run {
        if a.q.json {
            say!(
                io.out,
                "{}",
                json!({
                    "item": item_summary_json(&p.item),
                    "basic": p.built.basic,
                    "filters": p.built.filters,
                    "unmatched": unmatched,
                    "request": p.built.body,
                    "link": p.link,
                })
            );
        } else {
            print_filters(&p, io);
            say!(io.out, "Request (dry run, nothing sent):");
            say!(io.out, "{}", p.compact);
            say!(io.out, "Link: {}", p.link);
        }
        return exit::OK;
    }
    if !a.q.json {
        print_filters(&p, io);
    }
    let _ = io.out.flush();
    let mut session = match open_session(&base, io, env) {
        Ok(s) => s,
        Err(c) => return c,
    };
    let result = session
        .client
        .price(&a.q.league, &p.compact, a.listings as usize);
    let waits = close_session(session, io);
    let (search, listings) = match result {
        Ok(r) => r,
        Err(e) => return api_error(&e, &p.link, io),
    };
    let summary = summarize(&listings, (env.clock.now_ms() / 1000) as i64);
    let link = search_link(&a.q.league, &search.id);
    if a.q.json {
        let waits: Vec<Value> = waits
            .iter()
            .map(|w| json!({ "policy": w.policy, "wait_ms": w.wait_ms }))
            .collect();
        say!(
            io.out,
            "{}",
            json!({
                "item": item_summary_json(&p.item),
                "basic": p.built.basic,
                "filters": p.built.filters,
                "unmatched": unmatched,
                "waits": waits,
                "search_id": search.id,
                "total": search.total,
                "summary": summary,
                "link": link,
            })
        );
        return exit::OK;
    }
    say!(
        io.out,
        "Summary ({}): {} listings fetched of {} found",
        summary.note,
        listings.len(),
        search.total
    );
    if summary.currencies.is_empty() {
        say!(io.out, "  no priced listings");
    }
    for c in &summary.currencies {
        let noun = if c.count == 1 { "listing" } else { "listings" };
        let tail = match (&c.median, &c.label) {
            (Some(m), _) => format!("median {}", fmt_num(m.0)),
            (None, Some(l)) => l.clone(),
            (None, None) => String::new(),
        };
        say!(
            io.out,
            "  {}: {} {noun}, lowest {}, {tail}",
            c.currency,
            c.count,
            fmt_num(c.lowest.0)
        );
    }
    if summary.unpriced > 0 {
        say!(io.out, "  without price: {}", summary.unpriced);
    }
    say!(io.out, "Link: {link}");
    exit::OK
}

fn cmd_leagues(a: LeaguesArgs, io: &mut Io, env: &Env) -> i32 {
    if let Err(e) = parse_realm(&a.realm) {
        say!(io.err, "error: {e}");
        return exit::USAGE;
    }
    let base = match base_url(&a.base_url, io) {
        Ok(b) => b,
        Err(c) => return c,
    };
    let mut session = match open_session(&base, io, env) {
        Ok(s) => s,
        Err(c) => return c,
    };
    let result = session.client.leagues();
    close_session(session, io);
    match result {
        Ok(leagues) => {
            if a.json {
                let l: Vec<Value> = leagues
                    .iter()
                    .map(|l| json!({ "id": l.id, "text": l.text }))
                    .collect();
                say!(io.out, "{}", json!({ "leagues": l }));
            } else {
                for l in leagues {
                    say!(io.out, "{}", l.id);
                }
            }
            exit::OK
        }
        Err(e) => api_error(&e, "https://www.pathofexile.com/trade2", io),
    }
}
