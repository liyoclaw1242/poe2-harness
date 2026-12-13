//! The `appraiser` command line. `run` takes everything it touches as arguments so tests can
//! replace the HTTP layer, the clock and the environment.

mod session;

/// The JSON key skeleton printed by `APPRAISER_HTTP_LOG=2` (X2-4, CF1).
pub fn key_skeleton(v: &serde_json::Value, depth: usize) -> String {
    session::skeleton(v, depth)
}

use appraiser_core::exchange::{self, StaticEntry};
use appraiser_core::item::{parse, Item};
use appraiser_core::lang::{self, Language};
use appraiser_core::link::{exchange_link, percent_encode, query_link_realm, search_link_realm};
use appraiser_core::ninja::{self, ExchangeOverview, NinjaItem};
use appraiser_core::pack::Pack;
use appraiser_core::price::{summarize, Listing};
use appraiser_core::query::{
    build_query, parse_mechanism, parse_mod_selection, parse_price_currency, parse_props,
    parse_rarity, parse_realm, parse_status, BuiltQuery, ModSelection, QueryOptions, Realm,
    DEFAULT_STATUS,
};
use appraiser_core::related;
use appraiser_core::tiers::{infer_tiers, TierInference, TIER_ONE_IS_LOWEST};
use appraiser_core::uniques::{candidates, Candidate, TradeItemEntry};
use appraiser_core::Num;
use appraiser_data::{
    checkout_default_dir, exe_data_dir, load_pack, refresh, release_folder, resolve_data_dir,
    DATAGEN_COMMAND,
};
use appraiser_net::{ApiError, Clock, Transport, Url, INTL_BASE};
use clap::{Args, Parser, Subcommand, ValueEnum};
use serde_json::{json, Value};
use session::{NinjaFetch, Sessions};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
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
/// poe.ninja data is reused for this long (N4); `--ninja-max-age` may only raise it.
const NINJA_MAX_AGE_MIN: u32 = 30;
/// A cached poe.ninja copy is used, labelled stale, up to this age when a refresh fails.
const NINJA_STALE_MAX_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Parser)]
#[command(
    name = "appraiser",
    version,
    about = "Price checker for Path of Exile 2 items (command line; international and TW realms; English and Traditional Chinese item text)",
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
    /// Price an item: poe.ninja, trade listings or the bulk exchange (anonymous, rate limited)
    Price(PriceArgs),
    /// List the trade site's Path of Exile 2 leagues
    Leagues(LeaguesArgs),
    /// List the uniques an unidentified unique can be, with poe.ninja prices on intl
    Candidates(CandidatesArgs),
    /// Reference data from the official trade endpoints
    Data(DataArgs),
    /// Development tools (no network; feature `dev-tools`)
    #[cfg(feature = "dev-tools")]
    #[command(hide = true)]
    Dev(DevArgs),
}

#[cfg(feature = "dev-tools")]
#[derive(Args)]
struct DevArgs {
    #[command(subcommand)]
    cmd: DevCmd,
}

#[cfg(feature = "dev-tools")]
#[derive(Subcommand)]
enum DevCmd {
    /// Holdings round 2: the quantity pass's tiles for a saved screenshot and its word boxes
    /// (no screen, no network; writes only the two output paths)
    Tiles(TilesArgs),
}

#[cfg(feature = "dev-tools")]
#[derive(Args)]
struct TilesArgs {
    /// The screenshot (PNG), in the pixels the word boxes are given in
    png: PathBuf,
    /// The word boxes: a JSON array of {text, left, top, width, height[, line]}
    words: PathBuf,
    /// Where to write the mosaic (PNG)
    out_mosaic: PathBuf,
    /// Where to write the tiles' rectangles (JSON)
    out_rects: PathBuf,
    /// Realm whose cached static list matches the names: tw or intl
    #[arg(long, default_value = "tw")]
    realm: String,
    /// The engine's largest side
    #[arg(long, default_value_t = 2600)]
    max_dim: u32,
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

#[derive(Clone, Copy, ValueEnum)]
enum YesNo {
    Yes,
    No,
}

#[derive(Args)]
struct QueryArgs {
    /// Item text file, or - for standard input (the default)
    input: Option<String>,
    /// League id as the trade site lists it (see `appraiser leagues`)
    #[arg(long)]
    league: String,
    /// Listing status: securable (Instant Buyout, default), available, onlineleague, online, any; for the bulk exchange: any (default), online, onlineleague
    #[arg(long)]
    status: Option<String>,
    /// Tolerance below each rolled value, in percent (0..100)
    #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u32).range(0..=100))]
    tolerance: u32,
    /// Modifiers to filter on: all, none, or 1-based indices such as 2,3,5
    #[arg(long)]
    mods: Option<String>,
    /// Also filter on the base type (rare and magic items)
    #[arg(long)]
    base: bool,
    /// Realm: intl or tw
    #[arg(long, default_value = "intl")]
    realm: String,
    /// Do not send pseudo totals (phase-1 requests)
    #[arg(long)]
    no_pseudo: bool,
    /// Property filters: dps, pdps, edps, aps, crit, ar, ev, es, block, spirit (comma list)
    #[arg(long)]
    props: Option<String>,
    /// Minimum item level: a number, or `auto` (the item's level capped at its base's highest
    /// modifier level, IL5)
    #[arg(long, value_name = "N|auto")]
    ilvl_min: Option<String>,
    /// Minimum quality (0..100)
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(0..=100))]
    quality_min: Option<u32>,
    /// Minimum total sockets, filled or not (0..10)
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(0..=10))]
    sockets_min: Option<u32>,
    /// Filter on corruption
    #[arg(long, value_enum)]
    corrupted: Option<YesNo>,
    /// B12b U4: a zh unique offered with several candidates: search this one (a candidate's
    /// English name only)
    #[arg(long, value_name = "NAME")]
    unique: Option<String>,
    /// UD5: add the unrevealed desecrated prefix and suffix counts as filters
    #[arg(long)]
    unrevealed: bool,
    /// WT4: do not send a tablet's remaining uses (sent by default when the item states them)
    #[arg(long)]
    no_uses: bool,
    /// WP2: waystone property filters to tick, a comma list of map_packsize, map_magic_monsters, map_iir, map_rare_monsters, map_revives, map_bonus, map_gold, map_experience (each needs a copied line bound to it)
    #[arg(long, value_name = "LIST")]
    map_filters: Option<String>,
    /// Rarity to search: as-copied (Magic → magic, Normal → normal, Rare → nonunique), normal, magic, rare or nonunique
    #[arg(long, value_name = "R", default_value = "as-copied")]
    rarity: String,
    /// Buyout currency: any (no filter), exalted_divine, exalted, divine or chaos (item searches only)
    #[arg(long, value_name = "C", default_value = "any")]
    price_currency: String,
    /// Mechanism per modifier: <m> or <index>=<m>, m one of copied, explicit, fractured, desecrated, crafted, rune, any (repeatable)
    #[arg(long, value_name = "M")]
    mechanism: Vec<String>,
    /// Print one JSON document
    #[arg(long)]
    json: bool,
    /// Data-pack directory (default: APPRAISER_DATA_DIR, then data/generated of this checkout)
    #[arg(long, value_name = "DIR")]
    data_dir: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Source {
    /// poe.ninja for currency, poe.ninja and trade for uniques, trade otherwise (intl); exchange for currency and trade otherwise (tw)
    Auto,
    Ninja,
    Trade,
    Both,
}

#[derive(Args)]
struct PriceArgs {
    #[command(flatten)]
    q: QueryArgs,
    /// Number of listings to fetch (1..20)
    #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u32).range(1..=20))]
    listings: u32,
    /// Print the request and the link without contacting any site
    #[arg(long)]
    dry_run: bool,
    /// Send the search only (no fetch); prints the total and the link
    #[arg(long)]
    search_only: bool,
    /// XR7: print the detail block of the N-th fetched listing (1-based)
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=20))]
    detail: Option<u32>,
    /// Price source
    #[arg(long, value_enum, default_value = "auto")]
    source: Source,
    /// Bulk exchange: the currency id to pay with (default exalted, divine for the exalted orb)
    #[arg(long, value_name = "ID")]
    have: Option<String>,
    /// Unidentified unique: search for this candidate by name
    #[arg(long)]
    name: Option<String>,
    /// Reuse poe.ninja data up to this many minutes (at least 30)
    #[arg(long, value_name = "MINUTES")]
    ninja_max_age: Option<u32>,
    #[arg(long, hide = true)]
    base_url: Option<String>,
    #[arg(long, hide = true)]
    ninja_url: Option<String>,
}

#[derive(Args)]
struct LeaguesArgs {
    /// Print one JSON document
    #[arg(long)]
    json: bool,
    /// Realm: intl or tw
    #[arg(long, default_value = "intl")]
    realm: String,
    #[arg(long, hide = true)]
    base_url: Option<String>,
}

#[derive(Args)]
struct CandidatesArgs {
    /// Item text file, or - for standard input (the default)
    input: Option<String>,
    /// League id (for poe.ninja prices)
    #[arg(long)]
    league: String,
    /// Realm: intl or tw
    #[arg(long, default_value = "intl")]
    realm: String,
    /// Print one JSON document
    #[arg(long)]
    json: bool,
    /// Reuse poe.ninja data up to this many minutes (at least 30)
    #[arg(long, value_name = "MINUTES")]
    ninja_max_age: Option<u32>,
    /// Data-pack directory
    #[arg(long, value_name = "DIR")]
    data_dir: Option<PathBuf>,
    #[arg(long, hide = true)]
    ninja_url: Option<String>,
}

#[derive(Args)]
struct DataArgs {
    #[command(subcommand)]
    cmd: DataCmd,
}

#[derive(Subcommand)]
enum DataCmd {
    /// Fetch the realm's stat, item and static lists (three requests) into the cache folder
    Refresh(RefreshArgs),
}

#[derive(Args)]
struct RefreshArgs {
    /// Realm: intl or tw
    #[arg(long, default_value = "intl")]
    realm: String,
    /// Data-pack directory, whose stat count measures a first refresh (UL5)
    #[arg(long, value_name = "DIR")]
    data_dir: Option<PathBuf>,
    #[arg(long, hide = true)]
    base_url: Option<String>,
}

pub(crate) struct Io<'a> {
    stdin: &'a mut dyn Read,
    pub(crate) out: &'a mut dyn Write,
    pub(crate) err: &'a mut dyn Write,
}

macro_rules! say {
    ($w:expr, $($t:tt)*) => {{ let _ = writeln!($w, $($t)*); }};
}
pub(crate) use say;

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
        Cmd::Candidates(a) => cmd_candidates(a, &mut io, env),
        Cmd::Data(a) => match a.cmd {
            DataCmd::Refresh(r) => cmd_refresh(r, &mut io, env),
        },
        #[cfg(feature = "dev-tools")]
        Cmd::Dev(a) => match a.cmd {
            DevCmd::Tiles(t) => cmd_dev_tiles(t, &mut io, env),
        },
    };
    let _ = io.out.flush();
    code
}

// ---------------------------------------------------------------- inputs and data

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

fn realm_of(s: &str, io: &mut Io) -> Result<Realm, i32> {
    parse_realm(s).map_err(|e| {
        say!(io.err, "error: {e}");
        exit::USAGE
    })
}

/// `dirs`-style per-user cache folder, overridable with `APPRAISER_CACHE_DIR`.
pub(crate) fn cache_dir(env: &Env) -> Option<PathBuf> {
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

/// Round (s): the checkout's pack, else (a release folder) `data` beside the executable.
fn fallback_data_dir() -> Option<PathBuf> {
    checkout_default_dir().or_else(exe_data_dir)
}

/// Round (s) PD3: in a release folder the fix is the zip, not `cargo`.
fn in_release_folder() -> bool {
    let exe = std::env::current_exe().ok();
    release_folder(exe.as_deref().and_then(std::path::Path::parent))
}

fn load_base_pack(dir: &Option<PathBuf>, io: &mut Io, env: &Env) -> Result<(Pack, PathBuf), i32> {
    let checkout = fallback_data_dir();
    let envdir = env.vars.get("APPRAISER_DATA_DIR").map(OsStr::new);
    let release = in_release_folder();
    let Some(d) = resolve_data_dir(dir.as_deref(), envdir, checkout.as_deref()) else {
        if release {
            say!(
                io.err,
                "error: no data pack beside the program; download the zip again and extract the whole folder"
            );
        } else {
            say!(
                io.err,
                "error: no data pack; generate one from appraiser/ with: {DATAGEN_COMMAND}"
            );
        }
        return Err(exit::USAGE);
    };
    match load_pack(&d) {
        Ok((p, _)) => Ok((p, d)),
        Err(e) => {
            if release {
                say!(io.err, "error: {}", e.release_text());
            } else {
                say!(io.err, "error: {e}");
            }
            Err(exit::USAGE)
        }
    }
}

/// Everything a command needs to match and search for one realm (DR2).
struct Catalog {
    pack: Pack,
    realm: Realm,
    realm_ids: Option<Arc<HashSet<String>>>,
    static_entries: Option<Vec<StaticEntry>>,
    trade_items: Option<Vec<TradeItemEntry>>,
    /// 0.4.1 R11: the zh → English unique name table from the data folder, when there is one.
    zh_names: Option<appraiser_core::zh_intl::ZhUniqueNames>,
}

/// Loads the pack and the refreshed lists. `lang` is the copied text's language; `strict`
/// makes a missing TW list an error (DR2) instead of a warning (for `parse`).
fn load_catalog(
    data_dir: &Option<PathBuf>,
    realm: Realm,
    lang: Language,
    strict: bool,
    io: &mut Io,
    env: &Env,
) -> Result<Catalog, i32> {
    let (pob, pack_dir) = load_base_pack(data_dir, io, env)?;
    let now = env.clock.now_ms();
    let cache = cache_dir(env);
    let mut load_stats = |r: &str| -> Option<Vec<appraiser_core::pack::StatEntry>> {
        let c = cache.as_deref()?;
        let (loaded, warnings) = refresh::load_stats(c, r, now);
        for w in warnings {
            say!(io.err, "warning: {w}");
        }
        let l = loaded?;
        if let Some(n) = refresh::age_note("stats", r, l.age_ms) {
            say!(io.err, "{n}");
        }
        Some(l.value)
    };
    let need_tw = realm == Realm::Tw || lang == Language::ZhTw;
    let tw = if need_tw { load_stats("tw") } else { None };
    let intl = if realm == Realm::Intl {
        load_stats("intl")
    } else {
        None
    };
    if need_tw && tw.is_none() {
        // B2-4: the same wording and exit code for zh-TW text on either realm
        let msg = if lang == Language::ZhTw {
            "Traditional Chinese item text needs the TW stat list; fetch it once with: appraiser data refresh --realm tw"
        } else {
            "the TW stat list is missing; fetch it with: appraiser data refresh --realm tw"
        };
        if strict {
            say!(io.err, "error: {msg}");
            return Err(exit::USAGE);
        }
        say!(io.err, "warning: {msg}");
    }
    let uniques = pob.uniques().to_vec();
    let mut pack = match &intl {
        Some(list) => {
            Pack::new(list.clone(), pob.mods().to_vec(), pob.bases().to_vec()).with_uniques(uniques)
        }
        None => pob,
    };
    let realm_list: HashSet<String> = match realm {
        Realm::Intl => pack.stat_ids(),
        Realm::Tw => tw.iter().flatten().map(|s| s.id.clone()).collect(),
    };
    if let Some(tw) = tw {
        pack = pack.with_zh_stats(tw);
    }
    let rname = realm.name();
    let (static_entries, items) = match cache.as_deref() {
        Some(c) => (
            refresh::load_static(c, rname, now).0.map(|l| l.value),
            refresh::load_items(c, rname, now).0.map(|l| l.value),
        ),
        None => (None, None),
    };
    // only zh text on the international realm uses the table (Z8)
    let zh_names = if realm == Realm::Intl && lang == Language::ZhTw {
        match appraiser_data::load_zh_unique_names(&pack_dir) {
            Ok(t) => t.map(|(t, _)| t),
            Err(e) => {
                say!(
                    io.err,
                    "warning: the zh unique name table is not used ({e}); uniques are identified by their modifiers"
                );
                None
            }
        }
    } else {
        None
    };
    Ok(Catalog {
        pack,
        realm,
        realm_ids: Some(Arc::new(realm_list)),
        static_entries,
        trade_items: items,
        zh_names,
    })
}

fn parse_item(text: &str, pack: &Pack, io: &mut Io) -> Result<Item, i32> {
    parse(text, pack).map_err(|e| {
        say!(io.err, "error: {e}");
        exit::PARSE
    })
}

pub(crate) fn fmt_num(v: f64) -> String {
    let r = (v * 1e6).round() / 1e6;
    serde_json::to_string(&Num(r)).unwrap_or_default()
}

fn header_line(item: &Item) -> String {
    let mut s = item.rarity.clone().unwrap_or_else(|| "Item".into());
    match (&item.name, &item.base_type) {
        (Some(n), Some(b)) => s.push_str(&format!(" {n}, {b}")),
        (None, Some(b)) => s.push_str(&format!(" {b}")),
        (Some(n), None) => s.push_str(&format!(" {n}, unknown base")),
        (None, None) => s.push_str(" (unknown base)"),
    }
    match (&item.item_class, &item.item_class_text) {
        (Some(c), _) => s.push_str(&format!(" ({c})")),
        (None, Some(t)) => s.push_str(&format!(" ({t}, unknown class)")),
        _ => {}
    }
    s
}

fn item_summary_json(item: &Item) -> Value {
    let mut v = json!({
        "item_class": item.item_class,
        "rarity": item.rarity,
        "name": item.name,
        "base_type": item.base_type,
    });
    if let Some(l) = item.language {
        v["language"] = json!(l);
    }
    v
}

fn kind_name(m: &appraiser_core::item::Modifier) -> String {
    format!("{:?}", m.kind).to_lowercase()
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
            kind_name(m),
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

// ---------------------------------------------------------------- parse

fn cmd_parse(a: ParseArgs, io: &mut Io, env: &Env) -> i32 {
    if let Some(dir) = &a.check_dir {
        let catalog = match load_catalog(&a.data_dir, Realm::Intl, Language::ZhTw, false, io, env) {
            Ok(c) => c,
            Err(c) => return c,
        };
        return check_dir(dir, &catalog.pack, io);
    }
    let text = match read_input(&a.input, io) {
        Ok(t) => t,
        Err(c) => return c,
    };
    let lang = lang::detect(&text).unwrap_or(Language::En);
    let catalog = match load_catalog(&a.data_dir, Realm::Intl, lang, false, io, env) {
        Ok(c) => c,
        Err(c) => return c,
    };
    let item = match parse_item(&text, &catalog.pack, io) {
        Ok(i) => i,
        Err(c) => return c,
    };
    if a.json {
        say!(io.out, "{}", item.to_json());
    } else {
        print_modifiers(&item, io);
        // R3: the tier section, tier 1 = best
        // UC4/UC5: an unknown class says so instead of an empty tier section
        match build_query(&item, &QueryOptions::default())
            .ok()
            .and_then(|b| b.unknown_class)
        {
            Some(c) => {
                // inferred candidates are kept where inference found some
                say!(
                    io.out,
                    "Tiers: unknown for item class '{c}' where none were inferred"
                );
                print_tiers(&infer_tiers(&item, &catalog.pack), &item, io)
            }
            None => print_tiers(&infer_tiers(&item, &catalog.pack), &item, io),
        }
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
    // TI4: stated tiers against both rank conventions, over advanced copies
    let (mut stated, mut eq_low, mut eq_high) = (0usize, 0usize, 0usize);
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
                // WP4: each property line of a waystone or tablet, and what it was bound to
                for b in appraiser_core::endgame::bind(&item) {
                    match b.target {
                        Some(t) => say!(io.out, "  property: {}  bound to {t}", b.text),
                        None => say!(io.out, "  property: {}  not bound", b.text),
                    }
                }
                if appraiser_core::endgame::is_tablet(&item) {
                    match item.uses_remaining {
                        Some(u) => say!(io.out, "  uses remaining: {u}"),
                        None => say!(io.out, "  uses remaining: not found"),
                    }
                }
                for t in infer_tiers(&item, pack) {
                    if let Some(s) = t.stated {
                        stated += 1;
                        if t.candidates
                            .iter()
                            .any(|c| c.rank_from_lowest == s as usize)
                        {
                            eq_low += 1;
                        }
                        if t.candidates
                            .iter()
                            .any(|c| c.rank_from_highest == s as usize)
                        {
                            eq_high += 1;
                        }
                    }
                }
            }
            Ok(Err(e)) => say!(io.out, "{name}: parse error: {e}"),
            Err(e) => say!(io.out, "{name}: unreadable: {e}"),
        }
    }
    if stated > 0 {
        say!(
            io.out,
            "tiers: {stated} stated; equal to the rank from the lowest: {eq_low}; from the highest: {eq_high} (TIER_ONE_IS_LOWEST = {TIER_ONE_IS_LOWEST})"
        );
    }
    exit::OK
}

// ---------------------------------------------------------------- query and link

struct Prepared {
    /// B12: what zh text on the international realm was resolved to.
    zh: appraiser_core::zh_intl::ZhResolution,
    item: Item,
    /// 0.4.1 R2: searched by its name only (no base): poe.ninja is asked by the name alone too.
    name_only: bool,
    built: BuiltQuery,
    compact: String,
    link: String,
    catalog: Catalog,
}

fn query_options(q: &QueryArgs, catalog: &Catalog, io: &mut Io) -> Result<QueryOptions, i32> {
    let usage = |io: &mut Io, e: &dyn std::fmt::Display| {
        say!(io.err, "error: {e}");
        exit::USAGE
    };
    let status = match &q.status {
        Some(s) => parse_status(s).map_err(|e| usage(io, &e))?,
        None => DEFAULT_STATUS.to_string(),
    };
    let mods = match &q.mods {
        Some(m) => parse_mod_selection(m).map_err(|e| usage(io, &e))?,
        None => ModSelection::Default,
    };
    let mut mechanisms = Vec::new();
    for m in &q.mechanism {
        mechanisms.push(parse_mechanism(m).map_err(|e| usage(io, &e))?);
    }
    let props = match &q.props {
        Some(p) => parse_props(p).map_err(|e| usage(io, &e))?,
        None => Vec::new(),
    };
    let rarity = parse_rarity(&q.rarity).map_err(|e| usage(io, &e))?;
    let price_currency = parse_price_currency(&q.price_currency).map_err(|e| usage(io, &e))?;
    Ok(QueryOptions {
        status,
        tolerance_pct: q.tolerance,
        mods,
        include_base: q.base,
        pseudo: !q.no_pseudo,
        realm: catalog.realm,
        realm_ids: catalog.realm_ids.clone(),
        mechanisms,
        props,
        fixed_values: Vec::new(),
        // `auto` is resolved in `prepare`, where the item and the pack are known
        ilvl_min: match q.ilvl_min.as_deref() {
            None | Some("auto") => None,
            Some(n) => Some(
                n.parse::<u32>()
                    .ok()
                    .filter(|l| (1..=100).contains(l))
                    .ok_or_else(|| {
                        usage(io, &format!("invalid --ilvl-min '{n}'; use 1..100 or auto"))
                    })?,
            ),
        },
        corrupted: q.corrupted.map(|c| matches!(c, YesNo::Yes)),
        rarity,
        normal_ilvl: true,
        price_currency,
        quality_min: q.quality_min,
        sockets_min: q.sockets_min,
        prop_mins: Vec::new(),
        ilvl_cap: None,
        zh_resolved: false,
        english_type: None,
        unique_by_mods: false,
        uses_remaining: !q.no_uses,
        ..QueryOptions::default()
    })
}

/// B1-5: an empty or blank league is a usage error; nothing is sent.
fn need_league(league: &str, io: &mut Io) -> Result<(), i32> {
    if league.trim().is_empty() {
        say!(
            io.err,
            "error: a league is needed: --league <id> (see `appraiser leagues`)"
        );
        return Err(exit::USAGE);
    }
    Ok(())
}

fn prepare(q: &QueryArgs, exchange_status: bool, io: &mut Io, env: &Env) -> Result<Prepared, i32> {
    need_league(&q.league, io)?;
    let realm = realm_of(&q.realm, io)?;
    if let Some(s) = &q.status {
        // validated per use: search statuses here, exchange statuses at the exchange
        if !exchange_status {
            parse_status(s).map_err(|e| {
                say!(io.err, "error: {e}");
                exit::USAGE
            })?;
        }
    }
    let text = read_input(&q.input, io)?;
    let lang = lang::detect(&text).unwrap_or(Language::En);
    if realm == Realm::Tw && lang == Language::En {
        say!(
            io.err,
            "error: {}",
            appraiser_core::query::QueryError::EnglishOnTw
        );
        return Err(exit::USAGE);
    }
    let catalog = load_catalog(&q.data_dir, realm, lang, true, io, env)?;
    let item = parse_item(&text, &catalog.pack, io)?;
    let mut qa = QueryArgs {
        status: None,
        ..clone_query_args(q)
    };
    if !exchange_status || q.status.as_deref().is_some_and(|s| parse_status(s).is_ok()) {
        qa.status = q.status.clone();
    }
    let mut opts = query_options(&qa, &catalog, io)?;
    // B11-3: fixed-value tiers get no allowance
    opts.fixed_values =
        appraiser_core::tiers::fixed_value_indices(&infer_tiers(&item, &catalog.pack));
    // IL2/IL5: the base's cap, for RR2's Normal minimum and for `--ilvl-min auto`
    opts.ilvl_cap = appraiser_core::tiers::ilvl_cap(&item, &catalog.pack);
    if qa.ilvl_min.as_deref() == Some("auto") {
        if let Some(level) = item.item_level {
            let min = opts.ilvl_cap.map_or(level, |c| level.min(c));
            opts.ilvl_min = Some(min);
            say!(
                io.err,
                "note: {}",
                ilvl_explanation(min, level, opts.ilvl_cap)
            );
        } else {
            say!(
                io.err,
                "note: --ilvl-min auto: the item has no item level, so no item-level filter is sent"
            );
        }
    }
    // B12: zh text on the international realm, resolved from the official lists and the pack
    use appraiser_core::identify::UniqueMatch;
    use appraiser_core::zh_intl::{self, ZhResolution};
    let tw_static = cache_dir(env)
        .and_then(|c| refresh::load_static(&c, "tw", env.clock.now_ms()).0)
        .map(|l| l.value);
    let zh = zh_intl::resolve(
        &item,
        &catalog.pack,
        realm == Realm::Intl,
        tw_static.as_deref(),
        catalog.static_entries.as_deref(),
        catalog.zh_names.as_ref(),
    );
    let named_candidates = matches!(zh, ZhResolution::NamedUnique { .. })
        .then(|| zh_intl::unique_candidates(&item, &catalog.pack, &zh))
        .unwrap_or_default();
    let (mut item, mut opts) = zh_intl::apply(&item, &opts, &zh);
    match &zh {
        ZhResolution::NamedUnique { c, by_mods } => {
            // U4: --unique still picks another candidate; the notes then say what is searched
            if let Some(other) = q.unique.as_deref().filter(|n| *n != c.name) {
                match named_candidates.iter().find(|x| x.name == other) {
                    Some(x) => {
                        zh_intl::english_unique(&mut item, &mut opts, x);
                        say!(
                            io.err,
                            "note: its name names {}; searched as {} ({}) as chosen with --unique",
                            c.name,
                            x.name,
                            x.base_type
                        );
                    }
                    None => {
                        say!(
                            io.err,
                            "error: --unique {other} is not a candidate of this item"
                        );
                        return Err(exit::USAGE);
                    }
                }
            } else {
                // Z4: the same line as the panel; R5: without "N of M" when no modifier agrees
                if c.of > 0 && c.agree > 0 {
                    say!(
                        io.err,
                        "note: named by its name: {} (identified from {} of its {} modifiers)",
                        c.name,
                        c.agree,
                        c.own
                    );
                } else {
                    say!(io.err, "note: named by its name: {}", c.name);
                }
                // Z5: the modifiers point at another unique with confidence: the name wins,
                // and the other is listed
                if let UniqueMatch::Identified(w) = by_mods {
                    if w.name != c.name {
                        say!(
                            io.err,
                            "note: its modifiers point at {} ({} of {} modifiers); the name wins. Search that one with --unique \"{}\"",
                            w.name,
                            w.agree,
                            w.of,
                            w.name
                        );
                    }
                }
            }
        }
        ZhResolution::Unique(UniqueMatch::Identified(c)) => say!(
            io.err,
            "note: identified as {} by {} of {} modifiers (identified from {} of its {} modifiers)",
            c.name,
            c.agree,
            c.of,
            c.agree,
            c.own
        ),
        ZhResolution::Unique(UniqueMatch::Offered(cs)) => {
            // U4: nothing is searched until one is chosen, and only a candidate can be
            match q
                .unique
                .as_deref()
                .and_then(|n| cs.iter().find(|c| c.name == n))
            {
                Some(c) => zh_intl::english_unique(&mut item, &mut opts, c),
                None => {
                    say!(
                        io.err,
                        "this unique was not identified with confidence; choose one with --unique:"
                    );
                    for c in cs {
                        say!(
                            io.err,
                            "  {} ({}): {} of {} modifiers",
                            c.name,
                            c.base_type,
                            c.agree,
                            c.of
                        );
                    }
                    return Err(exit::USAGE);
                }
            }
        }
        ZhResolution::Unique(UniqueMatch::None) => say!(
            io.err,
            "note: this unique was not recognised; searching by its modifiers"
        ),
        ZhResolution::Stackable(s) => {
            say!(io.err, "note: matched in the trade site's list");
            if s.on_intl.is_none() {
                say!(io.err, "note: the international static list has not been refreshed, so the id was not confirmed");
            }
        }
        ZhResolution::Untouched => {}
    }
    // UD5: the unrevealed counts, as the panel's ticked rows would send them
    if q.unrevealed {
        for (kind, n) in [
            ("prefix", item.unrevealed_prefixes),
            ("suffix", item.unrevealed_suffixes),
        ] {
            if n > 0 {
                opts.unrevealed.push((kind.to_string(), f64::from(n)));
            }
        }
    }
    // WP2: named map filters, each from a copied line the table binds to it
    if let Some(list) = &q.map_filters {
        let bound = appraiser_core::endgame::bind(&item);
        for name in list.split(',').map(str::trim) {
            if !appraiser_core::endgame::MAP_FILTERS.contains(&name) {
                say!(
                    io.err,
                    "error: invalid --map-filters name '{name}'; use one of: {}",
                    appraiser_core::endgame::MAP_FILTERS.join(", ")
                );
                return Err(exit::USAGE);
            }
            match bound
                .iter()
                .find(|b| b.target == Some(name))
                .and_then(|b| b.value)
            {
                Some(v) => {
                    let min = appraiser_core::query::filter_bounds(v, opts.tolerance_pct)
                        .min
                        .map_or(v, |m| m.0);
                    opts.map_filters.push((name.to_string(), min));
                }
                None => say!(
                    io.err,
                    "note: no copied property line is bound to {name}; it is not sent"
                ),
            }
        }
    }
    let built = build_query(&item, &opts).map_err(|e| {
        say!(io.err, "error: {e}");
        exit::USAGE
    })?;
    for n in &built.notes {
        say!(io.err, "note: {n}");
    }
    let compact = built.to_compact();
    let link = query_link_realm(realm, &q.league, &compact);
    Ok(Prepared {
        zh,
        item,
        name_only: opts.unique_name_only,
        built,
        compact,
        link,
        catalog,
    })
}

fn clone_query_args(q: &QueryArgs) -> QueryArgs {
    QueryArgs {
        input: q.input.clone(),
        league: q.league.clone(),
        status: q.status.clone(),
        tolerance: q.tolerance,
        mods: q.mods.clone(),
        base: q.base,
        realm: q.realm.clone(),
        no_pseudo: q.no_pseudo,
        props: q.props.clone(),
        ilvl_min: q.ilvl_min.clone(),
        quality_min: q.quality_min,
        sockets_min: q.sockets_min,
        corrupted: q.corrupted,
        rarity: q.rarity.clone(),
        price_currency: q.price_currency.clone(),
        unique: q.unique.clone(),
        unrevealed: q.unrevealed,
        no_uses: q.no_uses,
        map_filters: q.map_filters.clone(),
        mechanism: q.mechanism.clone(),
        json: q.json,
        data_dir: q.data_dir.clone(),
    }
}

const BASIC_NOTE: &str =
    "note: basic query (base type only; no stat filters for this kind of item)";

/// B12a: an item search that would name no item is refused, with the reason, on every path.
fn refuse_nameless(p: &Prepared, io: &mut Io) -> Result<(), i32> {
    if p.built.needs_english_name {
        say!(
            io.err,
            "error: no item search: the English name of this item is unknown (the international static list is not cached); run `appraiser data refresh --realm intl`, or use `price` for the bulk exchange"
        );
        return Err(exit::USAGE);
    }
    Ok(())
}

fn cmd_query(a: QueryArgs, link_only: bool, io: &mut Io, env: &Env) -> i32 {
    let p = match prepare(&a, false, io, env) {
        Ok(p) => p,
        Err(c) => return c,
    };
    if let Err(c) = refuse_nameless(&p, io) {
        return c;
    }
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
        let mut v =
            json!({ "body": p.built.body, "basic": p.built.basic, "filters": p.built.filters });
        add_query_fields(&mut v, &p);
        say!(io.out, "{v}");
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

/// X2-1: the new JSON fields, only when they have content.
fn add_query_fields(v: &mut Value, p: &Prepared) {
    if let Some(l) = p.item.language {
        v["language"] = json!(l);
    }
    if p.catalog.realm != Realm::Intl {
        v["realm"] = json!(p.catalog.realm.name());
    }
    if !p.built.pseudo.is_empty() {
        v["pseudo"] = json!(p.built.pseudo);
    }
    if !p.built.absorbed.is_empty() {
        let a: Vec<Value> = p
            .built
            .absorbed
            .iter()
            .map(|(i, id)| json!({ "index": i, "pseudo": id }))
            .collect();
        v["absorbed"] = json!(a);
    }
}

/// XR7: site text without control characters, so nothing it holds can drive the terminal.
fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

/// XR7: the detail block of the n-th (1-based) fetched listing, as text.
fn print_detail(n: usize, listings: &[appraiser_core::price::Listing], io: &mut Io) {
    say!(io.out, "Detail of listing {n}:");
    let Some(d) = listings.get(n - 1).and_then(|l| l.detail.as_deref()) else {
        say!(io.out, "  no detail for this listing");
        return;
    };
    match (&d.name, &d.base_type) {
        (Some(a), Some(b)) => say!(io.out, "  {}, {}", clean(a), clean(b)),
        (Some(a), None) | (None, Some(a)) => say!(io.out, "  {}", clean(a)),
        _ => {}
    }
    if let Some(r) = &d.rarity {
        say!(io.out, "  {}", clean(r));
    }
    if let Some(l) = d.item_level {
        say!(io.out, "  item level {l}");
    }
    for (on, word) in [
        (d.corrupted, "corrupted"),
        (!d.identified, "unidentified"),
        (d.mirrored, "mirrored"),
    ] {
        if on {
            say!(io.out, "  {word}");
        }
    }
    if let Some(s) = d.sockets {
        say!(io.out, "  sockets {s}");
    }
    for p in &d.properties {
        // a property without a value (the item's kind line) is its name alone
        if p.value.is_empty() {
            say!(io.out, "  {}", clean(&p.name));
        } else {
            say!(io.out, "  {}: {}", clean(&p.name), clean(&p.value));
        }
    }
    for (kind, _) in appraiser_core::detail::MOD_KINDS {
        let lines: Vec<_> = d.mods.iter().filter(|m| m.kind == kind).collect();
        if lines.is_empty() {
            continue;
        }
        say!(io.out, "  {kind}:");
        for m in lines {
            let mut s = format!("    {}", clean(&m.text));
            if let Some(t) = &m.tier {
                s.push_str(&format!(" [{}]", clean(t)));
            }
            if let Some(l) = m.level {
                s.push_str(&format!(" needs level {l}"));
            }
            say!(io.out, "{s}");
        }
    }
    if d.cut {
        say!(io.out, "  (cut: more lines or longer lines than shown)");
    }
}

/// IL3: what the item-level minimum did.
fn ilvl_explanation(min: u32, level: u32, cap: Option<u32>) -> String {
    match cap {
        Some(c) if c < level => format!(
            "item level >= {min} (the item is {level}; no modifier on this base needs more than {c})"
        ),
        _ => format!("item level >= {min} (the item's own level)"),
    }
}

/// V1/V2 in the CLI: everything the request sends besides the stat lines, read from the body.
fn print_search_options(body: &Value, io: &mut Io) {
    let q = &body["query"];
    let f = &q["filters"];
    let tf = &f["type_filters"]["filters"];
    let mf = &f["misc_filters"]["filters"];
    let s = |v: &Value| v.as_str().map(str::to_string);
    let n = |v: &Value| v.as_f64().map(fmt_num);
    say!(io.out, "Search options:");
    if let Some(st) = s(&q["status"]["option"]) {
        say!(io.out, "  listing status: {st}");
    }
    if let Some(r) = s(&tf["rarity"]["option"]) {
        say!(io.out, "  rarity: {r}");
    }
    if let Some(c) = s(&tf["category"]["option"]) {
        say!(io.out, "  category: {c}");
    }
    if let Some(x) = s(&q["name"]) {
        say!(io.out, "  name: {x}");
    }
    if let Some(x) = s(&q["type"]) {
        say!(io.out, "  base type: {x}");
    }
    if let Some(l) = n(&tf["ilvl"]["min"]) {
        say!(io.out, "  item level: min {l}");
    }
    if let Some(l) = n(&mf["gem_level"]["min"]) {
        say!(io.out, "  gem level: min {l}");
    }
    if let Some(m) = f["map_filters"]["filters"]["map_tier"].as_object() {
        let mut r = String::new();
        if let Some(a) = m.get("min").and_then(n) {
            r.push_str(&format!(" min {a}"));
        }
        if let Some(b) = m.get("max").and_then(n) {
            r.push_str(&format!(" max {b}"));
        }
        say!(io.out, "  waystone tier:{r}");
    }
    if let Some(c) = s(&mf["corrupted"]["option"]) {
        say!(io.out, "  corrupted: {c}");
    }
    // CQ6: quality, and all sockets filled or not
    if let Some(q) = n(&tf["quality"]["min"]) {
        say!(io.out, "  quality: min {q}");
    }
    if let Some(k) = n(&f["equipment_filters"]["filters"]["total_augment_sockets"]["min"]) {
        say!(io.out, "  sockets (total): min {k}");
    }
    match s(&f["trade_filters"]["filters"]["price"]["option"]) {
        Some(c) => say!(io.out, "  buyout currency: {c}"),
        None => say!(io.out, "  buyout currency: any (no filter)"),
    }
}

/// The want, have and listing status of a bulk-exchange request.
type ExchangeParts = (String, String, String);

fn print_filters(p: &Prepared, exchange: Option<&ExchangeParts>, io: &mut Io) {
    say!(io.out, "{}", header_line(&p.item));
    if p.built.basic {
        say!(io.out, "{BASIC_NOTE}");
    }
    match exchange {
        // fix 2: the exchange request is what is sent, so its options are printed, not the
        // item search's
        Some((want, have, status)) => {
            say!(io.out, "Exchange options:");
            say!(io.out, "  listing status: {status}");
            say!(io.out, "  want: {want}");
            say!(io.out, "  have: {have}");
        }
        None => print_search_options(&p.built.body, io),
    }
    say!(io.out, "Filters:");
    // UD5, WT4: the unrevealed and uses-remaining pseudo stats; WP2: map filters (the tier is
    // printed with the search options)
    let extra: Vec<(String, f64)> = p.built.body["query"]["stats"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| g["filters"].as_array().cloned().unwrap_or_default())
        .filter_map(|f| {
            let id = f["id"].as_str()?;
            (id.starts_with("pseudo.pseudo_number_of_"))
                .then(|| (id.to_string(), f["value"]["min"].as_f64().unwrap_or(0.0)))
        })
        .chain(
            p.built.body["query"]["filters"]["map_filters"]["filters"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(k, _)| k.as_str() != "map_tier")
                .map(|(k, v)| (k.clone(), v["min"].as_f64().unwrap_or(0.0))),
        )
        .collect();
    if p.built.filters.is_empty()
        && p.built.pseudo.is_empty()
        && p.built.count_groups.is_empty()
        && extra.is_empty()
    {
        say!(io.out, "  (none)");
    }
    for (id, min) in &extra {
        say!(io.out, "  [filter] {id}  min {}", fmt_num(*min));
    }
    let range = |min: Option<Num>, max: Option<Num>| {
        let mut r = String::new();
        if let Some(m) = min {
            r.push_str(&format!("min {}", fmt_num(m.0)));
        }
        if let Some(m) = max {
            r.push_str(&format!("max {}", fmt_num(m.0)));
        }
        if r.is_empty() {
            r.push_str("present");
        }
        r
    };
    for ps in &p.built.pseudo {
        say!(
            io.out,
            "  [pseudo] {}  sum {}  {}",
            ps.id,
            fmt_num(ps.sum.0),
            range(ps.min, ps.max)
        );
    }
    for f in &p.built.filters {
        say!(
            io.out,
            "  [{}] {}  {}  {}",
            f.index,
            f.text,
            f.id,
            range(f.min, f.max)
        );
    }
    for g in &p.built.count_groups {
        say!(
            io.out,
            "  [{}] any of {}  {}",
            g.index,
            g.ids.join(", "),
            range(g.min, g.max)
        );
    }
    for pr in &p.built.props {
        say!(
            io.out,
            "  [property] {} {}  {}",
            pr.name,
            fmt_num(pr.value.0),
            range(pr.min, None)
        );
    }
    if !p.built.absorbed.is_empty() {
        say!(io.out, "Absorbed into totals:");
        for (i, pid) in &p.built.absorbed {
            if let Some(m) = p.item.modifiers.get(i - 1) {
                let id = m.stat.as_ref().map(|s| s.id.as_str()).unwrap_or("-");
                say!(io.out, "  [{i}] {}  {id} -> {pid}", m.lines.join(" "));
            }
        }
    }
    // WP3: property lines the table does not know: shown, never searched
    let unbound: Vec<String> = appraiser_core::endgame::bind(&p.item)
        .into_iter()
        .filter(|b| b.target.is_none())
        .map(|b| b.text)
        .collect();
    if !unbound.is_empty() {
        say!(io.out, "Not used in the search:");
        for l in unbound {
            say!(io.out, "  {l}");
        }
    }
    print_unmatched(&p.item, io);
}

fn print_tiers(tiers: &[TierInference], item: &Item, io: &mut Io) {
    let shown: Vec<&TierInference> = tiers.iter().collect();
    if shown.is_empty() {
        return;
    }
    let convention = if TIER_ONE_IS_LOWEST {
        "tier 1 = lowest"
    } else {
        "tier 1 = best"
    };
    say!(io.out, "Tiers (inferred from PoB data; {convention}):");
    for t in shown {
        let line = item
            .modifiers
            .get(t.index - 1)
            .map(|m| m.lines.join(" "))
            .unwrap_or_default();
        let base_note = if t.base_unknown {
            " (base unknown: common to the class)"
        } else {
            ""
        };
        if t.candidates.is_empty() {
            say!(io.out, "  [{}] {line}: unknown{base_note}", t.index);
        }
        for c in &t.candidates {
            let range: Vec<String> = c
                .range
                .iter()
                .map(|r| format!("{}-{}", fmt_num(r[0]), fmt_num(r[1])))
                .collect();
            say!(
                io.out,
                "  [{}] {line}: {} {} \"{}\" needs item level {}, tier {} of {}, range {}{base_note}",
                t.index,
                c.key,
                c.affix_type,
                c.affix_name,
                c.level,
                c.tier,
                c.tier_count,
                range.join(", ")
            );
        }
        if let Some(s) = t.stated {
            say!(io.out, "      stated tier {s}");
        }
        if let Some(n) = &t.note {
            say!(io.out, "      note: {n}");
        }
    }
}

// ---------------------------------------------------------------- network helpers

pub(crate) fn loopback_url(
    arg: &Option<String>,
    flag: &str,
    io: &mut Io,
) -> Result<Option<String>, i32> {
    let Some(u) = arg else { return Ok(None) };
    let ok = Url::parse(u).ok().is_some_and(|p| {
        matches!(p.scheme(), "http" | "https")
            && matches!(p.host_str(), Some("127.0.0.1") | Some("[::1]"))
    });
    if ok {
        Ok(Some(u.clone()))
    } else {
        say!(
            io.err,
            "error: {flag} must be a loopback address (127.0.0.1 or [::1]); got '{u}'"
        );
        Err(exit::USAGE)
    }
}

fn trade_base(realm: Realm, override_url: Option<String>) -> String {
    override_url.unwrap_or_else(|| match realm {
        Realm::Intl => INTL_BASE.to_string(),
        Realm::Tw => appraiser_net::client::TW_BASE.to_string(),
    })
}

/// SC6: `--json` carries `site_changed` with the key skeleton (names only).
fn site_changed_json(e: &ApiError, json_mode: bool, io: &mut Io) {
    if let (
        true,
        ApiError::SiteChanged {
            what,
            field,
            skeleton,
        },
    ) = (json_mode, e)
    {
        say!(
            io.out,
            "{}",
            json!({ "site_changed": { "what": what, "field": field, "skeleton": skeleton } })
        );
    }
}

fn api_error(e: &ApiError, browser_link: &str, io: &mut Io) -> i32 {
    say!(io.err, "error: {e}");
    match e {
        ApiError::TooComplex { .. } => {
            // QC4/QC5: exit 4, and the same selection on the trade site, which may accept it
            say!(
                io.err,
                "The trade site's own page may accept this search: {browser_link}"
            );
            exit::NETWORK
        }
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

fn ninja_error(e: &ApiError, io: &mut Io) -> i32 {
    say!(io.err, "error: poe.ninja: {e}");
    match e {
        ApiError::Challenge { .. } | ApiError::Blocked { .. } => {
            say!(io.err, "No retry and no workaround: open poe.ninja in your browser: https://poe.ninja/poe2/economy");
            exit::CHALLENGE
        }
        _ => exit::NETWORK,
    }
}

fn ninja_max_age(arg: Option<u32>, io: &mut Io) -> Result<u64, i32> {
    match arg {
        Some(m) if m < NINJA_MAX_AGE_MIN => {
            say!(
                io.err,
                "error: --ninja-max-age may only raise the {NINJA_MAX_AGE_MIN} minutes"
            );
            Err(exit::USAGE)
        }
        Some(m) => Ok(m as u64 * 60_000),
        None => Ok(NINJA_MAX_AGE_MIN as u64 * 60_000),
    }
}

/// Outcome of asking poe.ninja for one type through the cache (N4).
enum NinjaData {
    Fresh(String),
    Stale(String, u64),
    Unavailable(String),
    Failed(ApiError),
}

fn ninja_get(
    sessions: &mut Sessions,
    exchange: bool,
    league: &str,
    kind: &str,
    max_age_ms: u64,
    env: &Env,
) -> NinjaData {
    let now = env.clock.now_ms();
    let cache = cache_dir(env).map(|c| {
        c.join("ninja")
            .join("poe2")
            .join(percent_encode(league))
            .join(format!("{kind}.json"))
    });
    let cached: Option<(String, u64)> = cache.as_ref().and_then(|p| {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
        Some((
            v["response"].to_string(),
            now.saturating_sub(v["fetched_at"].as_u64()?),
        ))
    });
    if let Some((body, age)) = &cached {
        if *age <= max_age_ms {
            return NinjaData::Fresh(body.clone());
        }
    }
    let fetched = sessions.ninja_fetch(
        if exchange {
            NinjaFetch::Exchange
        } else {
            NinjaFetch::Items
        },
        league,
        kind,
    );
    match fetched {
        Ok(body) => {
            if let (Some(p), Ok(v)) = (&cache, serde_json::from_str::<Value>(&body)) {
                if let Some(dir) = p.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let tmp = p.with_extension("json.tmp");
                if std::fs::write(
                    &tmp,
                    json!({ "fetched_at": now, "response": v }).to_string(),
                )
                .is_ok()
                {
                    let _ = std::fs::rename(&tmp, p);
                }
            }
            NinjaData::Fresh(body)
        }
        Err(
            e @ (ApiError::Challenge { .. }
            | ApiError::Blocked { .. }
            | ApiError::RateLimited { .. }),
        ) => match cached {
            Some((body, age)) if age <= NINJA_STALE_MAX_MS => NinjaData::Stale(body, age),
            _ => NinjaData::Failed(e),
        },
        Err(ApiError::BadRequest { status: 404, .. }) => {
            NinjaData::Unavailable("no poe.ninja data for this league".into())
        }
        Err(e) => match cached {
            Some((body, age)) if age <= NINJA_STALE_MAX_MS => NinjaData::Stale(body, age),
            _ => NinjaData::Unavailable(format!("poe.ninja price unavailable ({e})")),
        },
    }
}

fn age_text(ms: u64) -> String {
    let min = ms / 60_000;
    if min >= 120 {
        format!("{} h", min / 60)
    } else {
        format!("{min} min")
    }
}

fn find_ninja_item<'a>(
    items: &'a [NinjaItem],
    name: &str,
    base: Option<&str>,
) -> Option<&'a NinjaItem> {
    items
        .iter()
        .find(|i| i.name == name && (base.is_none() || i.base_type.as_deref() == base))
        .or_else(|| items.iter().find(|i| i.name == name))
}

fn ninja_item_text(i: &NinjaItem, primary: &str) -> String {
    let mut s = format!("{} {primary}", fmt_num(i.price));
    if let Some(c) = i.count {
        s.push_str(&format!(" ({c} listings)"));
    }
    if i.low_confidence {
        s.push_str(", low confidence");
    }
    if let Some(ch) = i.change {
        s.push_str(&format!(", 7-day {}%", fmt_num(ch)));
    }
    s
}

// ---------------------------------------------------------------- price

#[derive(PartialEq)]
enum Plan {
    Ninja,
    Trade,
    Exchange,
    NinjaTrade,
    NinjaExchange,
}

fn cmd_price(a: PriceArgs, io: &mut Io, env: &Env) -> i32 {
    match price_inner(a, io, env) {
        Ok(c) | Err(c) => c,
    }
}

fn price_inner(a: PriceArgs, io: &mut Io, env: &Env) -> Result<i32, i32> {
    let base_override = loopback_url(&a.base_url, "--base-url", io)?;
    let ninja_override = loopback_url(&a.ninja_url, "--ninja-url", io)?;
    let max_age = ninja_max_age(a.ninja_max_age, io)?;
    let mut p = prepare(&a.q, true, io, env)?;
    let realm = p.catalog.realm;
    let rarity = p.item.rarity.clone().unwrap_or_default();
    let stackable = rarity == "Currency" || p.item.stack_size.is_some();
    let unique = rarity == "Unique";
    let identified_unique = unique && !p.item.unidentified;
    // poe.ninja on intl only (N7); against a mock trade site only with a mock ninja too
    let ninja_ok = realm == Realm::Intl && (a.base_url.is_none() || ninja_override.is_some());
    let plan = match (a.source, realm) {
        (Source::Ninja, Realm::Tw) => {
            say!(
                io.err,
                "error: poe.ninja has no TW prices; use --source trade on the TW realm"
            );
            return Err(exit::USAGE);
        }
        (Source::Auto, Realm::Tw) | (Source::Both, Realm::Tw) | (Source::Trade, _) => {
            if stackable {
                Plan::Exchange
            } else {
                Plan::Trade
            }
        }
        (Source::Ninja, _) => Plan::Ninja,
        (Source::Auto, _) => {
            if stackable {
                Plan::Ninja
            } else if identified_unique {
                Plan::NinjaTrade
            } else {
                Plan::Trade
            }
        }
        (Source::Both, _) => {
            if stackable {
                Plan::NinjaExchange
            } else {
                Plan::NinjaTrade
            }
        }
    };
    let ninja_only = plan == Plan::Ninja;
    // UU3: candidates of an unidentified unique, and --name
    let cands: Vec<Candidate> = if unique && p.item.unidentified {
        candidates(
            &p.item,
            &p.catalog.pack,
            p.catalog.trade_items.as_deref(),
            realm == Realm::Tw,
        )
    } else {
        Vec::new()
    };
    if let Some(name) = &a.name {
        if !cands.iter().any(|c| &c.name == name) {
            say!(
                io.err,
                "error: '{name}' is not a candidate for this unidentified unique"
            );
            return Err(exit::USAGE);
        }
        p.item.unidentified = false;
        p.item.name = Some(name.clone());
        let mut opts = query_options(&a.q, &p.catalog, io)?;
        opts.status =
            a.q.status
                .clone()
                .unwrap_or_else(|| DEFAULT_STATUS.to_string());
        p.built = build_query(&p.item, &opts).map_err(|e| {
            say!(io.err, "error: {e}");
            exit::USAGE
        })?;
        p.compact = p.built.to_compact();
        p.link = query_link_realm(realm, &a.q.league, &p.compact);
    }
    let tiers = infer_tiers(&p.item, &p.catalog.pack);
    let json_mode = a.q.json;
    let mut doc = json!({
        "item": item_summary_json(&p.item),
        "basic": p.built.basic,
        "filters": p.built.filters,
        "unmatched": p.item.unmatched.iter().map(|u| json!({ "section": u.section, "text": u.text })).collect::<Vec<_>>(),
    });
    add_query_fields(&mut doc, &p);
    if tiers.iter().any(|t| !t.candidates.is_empty()) {
        doc["tiers"] = json!(tiers);
    }
    if !cands.is_empty() {
        doc["candidates"] = json!(cands);
    }

    // exchange request parts (BX)
    let exchange_parts = if matches!(plan, Plan::Exchange | Plan::NinjaExchange) {
        let status = match &a.q.status {
            Some(s) => exchange::parse_exchange_status(s).map_err(|e| {
                say!(io.err, "error: {e}");
                exit::USAGE
            })?,
            None => exchange::DEFAULT_EXCHANGE_STATUS.to_string(),
        };
        let name = p.item.base_type.clone().unwrap_or_default();
        // B12a A2: a zh name matched by id goes to the exchange as that id, unless the
        // international list is cached and lacks it
        let resolved = match &p.zh {
            appraiser_core::zh_intl::ZhResolution::Stackable(s) => {
                if s.on_intl == Some(false) {
                    say!(io.err, "error: '{name}' is not tradable on this realm's exchange (its id is not in the international static list)");
                    return Err(exit::USAGE);
                }
                Some(StaticEntry {
                    id: s.id.clone(),
                    text: name.clone(),
                    group: s.group.clone(),
                })
            }
            _ => None,
        };
        let Some(entry) = resolved.as_ref().or_else(|| {
            p.catalog
                .static_entries
                .as_deref()
                .and_then(|s| exchange::static_id(s, &name))
        }) else {
            say!(
                io.err,
                "error: '{name}' is not in the {} static list; fetch it with: appraiser data refresh --realm {}",
                realm.name(),
                realm.name()
            );
            return Err(exit::USAGE);
        };
        let want = entry.id.clone();
        let have = a
            .have
            .clone()
            .unwrap_or_else(|| exchange::default_have(&want).to_string());
        // the item-search options do not apply to the exchange: say so, send nothing of them
        if a.q.price_currency != "any" {
            say!(
                io.err,
                "warning: --price-currency does not apply to the bulk exchange; it is not sent"
            );
        }
        if a.q.rarity != "as-copied" {
            say!(
                io.err,
                "warning: --rarity does not apply to the bulk exchange; it is not sent"
            );
        }
        Some((want, have, status))
    } else {
        None
    };

    if a.dry_run {
        if let Some((want, have, status)) = &exchange_parts {
            let body = exchange::build_exchange(want, have, status);
            let link = exchange_link(
                realm,
                &a.q.league,
                &exchange::exchange_link_query(want, have, status),
            );
            if json_mode {
                doc["request"] = body;
                doc["link"] = json!(link);
                say!(io.out, "{doc}");
            } else {
                print_filters(&p, exchange_parts.as_ref(), io);
                say!(
                    io.out,
                    "Exchange request (dry run, nothing sent):\n{body}\nLink: {link}"
                );
            }
            return Ok(exit::OK);
        }
        if json_mode {
            doc["request"] = p.built.body.clone();
            doc["link"] = json!(p.link);
            say!(io.out, "{doc}");
        } else {
            print_filters(&p, exchange_parts.as_ref(), io);
            say!(io.out, "Request (dry run, nothing sent):");
            say!(io.out, "{}", p.compact);
            say!(io.out, "Link: {}", p.link);
        }
        return Ok(exit::OK);
    }

    if !json_mode {
        print_filters(&p, exchange_parts.as_ref(), io);
        match &p.built.unknown_class {
            // UC4/UC5: never silently: tiers are unknown for an unknown class
            Some(c) => {
                say!(
                    io.out,
                    "Tiers: unknown for item class '{c}' where none were inferred"
                );
                print_tiers(&tiers, &p.item, io)
            }
            None => print_tiers(&tiers, &p.item, io),
        }
        if !cands.is_empty() {
            say!(io.out, "Candidates ({}):", cands.len());
            for c in &cands {
                let mark = if c.from_trade_site {
                    " (trade site)"
                } else {
                    ""
                };
                say!(io.out, "  {} ({}){mark}", c.name, c.base_type);
            }
        }
        if realm == Realm::Tw {
            say!(
                io.out,
                "Prices come from the TW trade site only (poe.ninja has no TW prices)."
            );
        }
    }
    let _ = io.out.flush();

    let mut sessions = Sessions::open(
        trade_base(realm, base_override),
        ninja_override.unwrap_or_else(|| appraiser_net::client::NINJA_BASE.to_string()),
        io,
        env,
    )?;
    let league = a.q.league.clone();
    let code = exit::OK;
    let mut currency_ov: Option<ExchangeOverview> = None;

    // poe.ninja price (N6)
    let want_ninja = matches!(plan, Plan::Ninja | Plan::NinjaTrade | Plan::NinjaExchange);
    if want_ninja && !ninja_ok && realm == Realm::Intl {
        say!(
            io.err,
            "note: poe.ninja is not used against a test trade site without --ninja-url"
        );
    }
    if want_ninja && ninja_ok {
        let base = p.item.base_type.clone().unwrap_or_default();
        let (exchange_kind, kind) = if stackable {
            let group = p
                .catalog
                .static_entries
                .as_deref()
                .and_then(|s| exchange::static_id(s, &base))
                .map(|e| e.group.clone());
            (
                true,
                Some(ninja::exchange_type_for(group.as_deref()).to_string()),
            )
        } else {
            (
                false,
                p.item
                    .item_class
                    .as_deref()
                    .and_then(ninja::item_type_for_class)
                    .map(str::to_string),
            )
        };
        match kind {
            None => say!(io.out, "poe.ninja: no price type for this item class"),
            Some(kind) => {
                match ninja_get(&mut sessions, exchange_kind, &league, &kind, max_age, env) {
                    NinjaData::Failed(e) => {
                        if ninja_only {
                            sessions.close(io);
                            return Err(ninja_error(&e, io));
                        }
                        say!(
                            io.err,
                            "note: poe.ninja: {e}; prices below come from the trade site only"
                        );
                    }
                    NinjaData::Unavailable(msg) => {
                        say!(io.out, "poe.ninja: {msg}");
                    }
                    data => {
                        let (body, stale) = match data {
                            NinjaData::Fresh(b) => (b, None),
                            NinjaData::Stale(b, age) => (b, Some(age)),
                            _ => unreachable_body(),
                        };
                        let stale_note = stale
                            .map(|age| format!(" (stale, {} old)", age_text(age)))
                            .unwrap_or_default();
                        if exchange_kind {
                            match appraiser_net::decode::decode_ninja_exchange(&body) {
                                Ok(ov) => {
                                    let static_id = p
                                        .catalog
                                        .static_entries
                                        .as_deref()
                                        .and_then(|s| exchange::static_id(s, &base))
                                        .map(|e| e.id.clone());
                                    // B12a A4: by id, then the English name
                                    let by_id = match &p.zh {
                                        appraiser_core::zh_intl::ZhResolution::Stackable(s) => {
                                            ninja::currency_quote_by(
                                                &ov,
                                                &s.id,
                                                s.english.as_deref(),
                                                p.item.stack_size,
                                            )
                                        }
                                        _ => None,
                                    };
                                    let quote = by_id
                                        .or_else(|| {
                                            ninja::currency_quote(&ov, &base, p.item.stack_size)
                                        })
                                        .or_else(|| {
                                            static_id.and_then(|id| {
                                                ninja::currency_quote(&ov, &id, p.item.stack_size)
                                            })
                                        });
                                    match quote {
                                        Some(q) => {
                                            print_quote(&q, &base, &stale_note, json_mode, io);
                                            doc["ninja"] = json!(q);
                                        }
                                        None => say!(
                                            io.out,
                                            "poe.ninja: no price for {base}{stale_note}"
                                        ),
                                    }
                                    if kind == "Currency" {
                                        currency_ov = Some(ov);
                                    }
                                }
                                Err(e) => say!(io.out, "poe.ninja: unreadable response ({e})"),
                            }
                        } else {
                            let primary =
                                ninja::overview_primary(&body).unwrap_or_else(|| "divine".into());
                            match appraiser_net::decode::decode_ninja_items(&body) {
                                Ok(items) => match find_ninja_item(
                                    &items,
                                    p.item.name.as_deref().unwrap_or(""),
                                    p.item.base_type.as_deref().filter(|_| !p.name_only),
                                ) {
                                    Some(i) => {
                                        if !json_mode {
                                            say!(
                                                io.out,
                                                "poe.ninja: {}{stale_note}",
                                                ninja_item_text(i, &primary)
                                            );
                                        }
                                        doc["ninja"] = json!(i);
                                    }
                                    None => say!(
                                        io.out,
                                        "poe.ninja: no price for this unique{stale_note}"
                                    ),
                                },
                                Err(e) => say!(io.out, "poe.ninja: unreadable response ({e})"),
                            }
                        }
                    }
                }
            }
        }
    }

    // trade listings or exchange
    let mut listings: Vec<Listing> = Vec::new();
    let mut final_link = p.link.clone();
    if let Some((want, have, status)) = &exchange_parts {
        let body = exchange::build_exchange(want, have, status).to_string();
        let link = exchange_link(
            realm,
            &league,
            &exchange::exchange_link_query(want, have, status),
        );
        match sessions.trade().exchange(&league, &body) {
            Ok(resp) => match appraiser_net::decode::decode_exchange(&resp) {
                Ok((_, offers)) => {
                    // CF3 reference: poe.ninja's rate for the pair (have per want) when available
                    let reference = if ninja_ok {
                        if currency_ov.is_none() {
                            if let NinjaData::Fresh(b) | NinjaData::Stale(b, _) =
                                ninja_get(&mut sessions, true, &league, "Currency", max_age, env)
                            {
                                currency_ov = appraiser_net::decode::decode_ninja_exchange(&b).ok();
                            }
                        }
                        currency_ov.as_ref().and_then(|ov| {
                            let pv =
                                |id: &str| ov.lines.iter().find(|l| l.id == id).map(|l| l.value);
                            match (pv(want), pv(have)) {
                                (Some(w), Some(h)) if h > 0.0 => Some(w / h),
                                _ => None,
                            }
                        })
                    } else {
                        None
                    };
                    let s = exchange::summarize_exchange(&offers, reference);
                    if !json_mode {
                        say!(io.out, "{}", exchange_line(&s, want, have, status));
                    }
                    doc["exchange"] = json!(s);
                    // LS3-1: per offer only the amounts, stock and currency ids (no account,
                    // listing id or whisper text)
                    doc["exchange"]["offers_detail"] = json!(offers
                        .iter()
                        .map(|o| json!({
                            "pay_amount": o.pay_amount,
                            "pay_currency": o.pay_currency,
                            "get_amount": o.get_amount,
                            "get_currency": o.get_currency,
                            "stock": o.stock,
                        }))
                        .collect::<Vec<_>>());
                }
                Err(e) => say!(io.err, "warning: unreadable exchange response ({e})"),
            },
            Err(e) => {
                sessions.close(io);
                site_changed_json(&e, json_mode, io);
                return Err(api_error(&e, &link, io));
            }
        }
        final_link = link;
    } else if matches!(plan, Plan::Trade | Plan::NinjaTrade) {
        if let Err(c) = refuse_nameless(&p, io) {
            sessions.close(io);
            return Err(c);
        }
        let result = if a.search_only {
            sessions
                .trade()
                .search(&league, &p.compact)
                .map(|s| (s, Vec::new()))
        } else {
            sessions
                .trade()
                .price(&league, &p.compact, a.listings as usize)
        };
        let (search, got) = match result {
            Ok(r) => r,
            Err(e) => {
                sessions.close(io);
                site_changed_json(&e, json_mode, io);
                return Err(api_error(&e, &p.link, io));
            }
        };
        listings = got;
        final_link = search_link_realm(realm, &league, &search.id);
        doc["search_id"] = json!(search.id);
        doc["total"] = json!(search.total);
        // IX: only when the site marked the result inexact
        if search.inexact {
            doc["inexact"] = json!(true);
            say!(io.err, "note: the trade site marked this result as inexact");
        }
        // XR7: the kept structure (KD1) of every listing, `null` without one
        if !a.search_only {
            doc["details"] = json!(listings
                .iter()
                .map(|l| l.detail.as_deref())
                .collect::<Vec<_>>());
            if let (Some(n), false) = (a.detail, json_mode) {
                print_detail(n as usize, &listings, io);
            }
        }
        if a.search_only {
            if !json_mode {
                say!(io.out, "Search: {} found", search.total);
            }
        } else {
            let summary = summarize(&listings, (env.clock.now_ms() / 1000) as i64);
            if !json_mode {
                print_summary(&summary, listings.len(), search.total, io);
            }
            doc["summary"] = json!(summary);
        }
    }

    // converted estimate (N9)
    if !listings.is_empty() && ninja_ok {
        if currency_ov.is_none() {
            if let NinjaData::Fresh(b) | NinjaData::Stale(b, _) =
                ninja_get(&mut sessions, true, &league, "Currency", max_age, env)
            {
                currency_ov = appraiser_net::decode::decode_ninja_exchange(&b).ok();
            }
        }
        if let Some(c) = currency_ov
            .as_ref()
            .and_then(|ov| ninja::convert(&listings, ov))
        {
            if !json_mode {
                // N2-1: the lowest names its own price
                let mut line = format!(
                    "Converted (poe.ninja rates): {} of {} listings convertible, lowest {} exalted ({} {})",
                    c.count,
                    listings.len(),
                    fmt_num(c.lowest_exalted.0),
                    fmt_num(c.lowest_amount.0),
                    c.lowest_currency
                );
                // N2-2: and the lowest among common currencies when the cheapest is a stray
                if let Some(cl) = &c.common_lowest {
                    line.push_str(&format!(
                        ", lowest among common currencies: {} exalted ({} {})",
                        fmt_num(cl.exalted.0),
                        fmt_num(cl.amount.0),
                        cl.currency
                    ));
                }
                if let Some(m) = c.median_exalted {
                    line.push_str(&format!(", median {} exalted", fmt_num(m.0)));
                }
                if let Some(m) = c.median_divine {
                    line.push_str(&format!(" ({} divine)", fmt_num(m.0)));
                }
                if let Some(l) = &c.label {
                    line.push_str(&format!(", {l}"));
                }
                if c.skipped > 0 {
                    line.push_str(&format!(", {} skipped (no rate)", c.skipped));
                }
                say!(io.out, "{line}");
            }
            doc["converted"] = json!(c);
        }
    }

    // related items (RI3)
    if let Some(group) = p
        .item
        .base_type
        .as_deref()
        .and_then(|b| related::group_for(related::GROUPS, b))
    {
        let base = p.item.base_type.clone().unwrap_or_default();
        let drops = related::drops(group.boss, p.catalog.pack.uniques());
        let mut rel = Vec::new();
        let mut prices: HashMap<String, String> = HashMap::new();
        if ninja_ok {
            let mut kinds: Vec<(bool, String)> = Vec::new();
            let group_of = |name: &str| {
                p.catalog
                    .static_entries
                    .as_deref()
                    .and_then(|s| exchange::static_id(s, name))
                    .map(|e| e.group.clone())
            };
            for m in group.members.iter().filter(|m| **m != base) {
                let k = ninja::exchange_type_for(group_of(m).as_deref()).to_string();
                if !kinds.contains(&(true, k.clone())) {
                    kinds.push((true, k));
                }
            }
            for d in &drops {
                let class = p
                    .catalog
                    .pack
                    .base(&d.base_type)
                    .and_then(appraiser_core::tiers::class_for_base);
                if let Some(k) = class.and_then(ninja::item_type_for_class) {
                    if !kinds.contains(&(false, k.to_string())) {
                        kinds.push((false, k.to_string()));
                    }
                }
            }
            for (exchange_kind, k) in kinds.into_iter().take(3) {
                if let NinjaData::Fresh(b) | NinjaData::Stale(b, _) =
                    ninja_get(&mut sessions, exchange_kind, &league, &k, max_age, env)
                {
                    if exchange_kind {
                        if let Ok(ov) = appraiser_net::decode::decode_ninja_exchange(&b) {
                            for l in &ov.lines {
                                if let Some(n) = &l.name {
                                    prices
                                        .insert(n.clone(), format!("{} divine", fmt_num(l.value)));
                                }
                            }
                        }
                    } else if let Ok(items) = appraiser_net::decode::decode_ninja_items(&b) {
                        let primary =
                            ninja::overview_primary(&b).unwrap_or_else(|| "divine".into());
                        for i in &items {
                            prices.insert(i.name.clone(), ninja_item_text(i, &primary));
                        }
                    }
                }
            }
        }
        if !json_mode {
            say!(io.out, "Related ({}):", group.boss);
        }
        for m in group.members.iter().filter(|m| **m != base) {
            let price = prices.get(*m).cloned();
            if !json_mode {
                say!(
                    io.out,
                    "  {m}: {}",
                    price.clone().unwrap_or_else(|| "price unknown".into())
                );
            }
            rel.push(json!({ "name": m, "price": price }));
        }
        for d in &drops {
            let price = prices.get(&d.name).cloned();
            if !json_mode {
                say!(
                    io.out,
                    "  {} ({}): {}",
                    d.name,
                    d.base_type,
                    price.clone().unwrap_or_else(|| "price unknown".into())
                );
            }
            rel.push(json!({ "name": d.name, "base_type": d.base_type, "price": price }));
        }
        doc["related"] = json!(rel);
    }

    sessions.close(io);
    if json_mode {
        if plan != Plan::Ninja {
            doc["link"] = json!(final_link);
        }
        let waits = sessions_waits_json(&sessions);
        if !waits.is_empty() {
            doc["waits"] = json!(waits);
        }
        say!(io.out, "{doc}");
    } else if plan != Plan::Ninja {
        say!(io.out, "Link: {final_link}");
    }
    Ok(code)
}

/// The exchange summary line (CF3).
fn exchange_line(s: &exchange::ExchangeSummary, want: &str, have: &str, status: &str) -> String {
    let pay = s.pay_currency.clone().unwrap_or_else(|| have.to_string());
    let mut line = format!(
        "Exchange ({want} for {pay}, status {status}): {} offers, {} counted, {} outliers set aside",
        s.offers, s.counted, s.outliers
    );
    if let Some(l) = s.lowest_ratio {
        line.push_str(&format!(", lowest {} {pay} each", fmt_num(l.0)));
    }
    // E3: a thin book gives no median
    match (&s.median_ratio, &s.label) {
        (Some(m), _) => line.push_str(&format!(", median {}", fmt_num(m.0))),
        (None, Some(_)) => line.push_str(", the book is too thin to price"),
        _ => {}
    }
    line.push_str(&format!(", stock {}", fmt_num(s.total_stock.0)));
    if let (Some(r), Some(src)) = (&s.reference, &s.reference_source) {
        line.push_str(&format!(", reference {} ({src})", fmt_num(r.0)));
    }
    line
}

fn unreachable_body() -> (String, Option<u64>) {
    (String::new(), None)
}

fn sessions_waits_json(s: &Sessions) -> Vec<Value> {
    s.waits()
        .iter()
        .map(|w| json!({ "policy": w.policy, "wait_ms": w.wait_ms }))
        .collect()
}

fn print_quote(q: &ninja::CurrencyQuote, name: &str, stale: &str, json_mode: bool, io: &mut Io) {
    if json_mode {
        return;
    }
    let mut line = format!(
        "poe.ninja: 1 {name} = {} {}",
        fmt_num(q.rate_primary.0),
        q.primary
    );
    if let Some(e) = q.rate_exalted {
        line.push_str(&format!(" = {} exalted", fmt_num(e.0)));
    }
    if let Some(c) = q.change_pct {
        line.push_str(&format!("; 7-day {}%", fmt_num(c.0)));
    }
    if !q.sparkline.is_empty() {
        let pts: Vec<String> = q.sparkline.iter().map(|x| fmt_num(x.0)).collect();
        line.push_str(&format!(" ({})", pts.join(", ")));
    }
    if let Some(v) = q.volume {
        line.push_str(&format!("; volume {}", fmt_num(v.0)));
    }
    line.push_str(stale);
    say!(io.out, "{line}");
    if let (Some(tp), Some(stack)) = (q.stack_total_primary, q.stack_total_exalted.map(|e| e.0)) {
        say!(
            io.out,
            "  stack of {}: {} {} ({} exalted)",
            stack_count(q, tp.0),
            fmt_num(tp.0),
            q.primary,
            fmt_num(stack)
        );
    }
}

fn stack_count(q: &ninja::CurrencyQuote, total: f64) -> String {
    if q.rate_primary.0 > 0.0 {
        fmt_num((total / q.rate_primary.0).round())
    } else {
        "?".into()
    }
}

fn print_summary(
    summary: &appraiser_core::price::Summary,
    fetched: usize,
    total: u64,
    io: &mut Io,
) {
    say!(
        io.out,
        "Summary ({}): {} listings fetched of {} found",
        summary.note,
        fetched,
        total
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
}

// ---------------------------------------------------------------- leagues, candidates, refresh

fn cmd_leagues(a: LeaguesArgs, io: &mut Io, env: &Env) -> i32 {
    let realm = match realm_of(&a.realm, io) {
        Ok(r) => r,
        Err(c) => return c,
    };
    let base = match loopback_url(&a.base_url, "--base-url", io) {
        Ok(b) => trade_base(realm, b),
        Err(c) => return c,
    };
    let mut sessions =
        match Sessions::open(base, appraiser_net::client::NINJA_BASE.to_string(), io, env) {
            Ok(s) => s,
            Err(c) => return c,
        };
    let result = sessions.trade().leagues();
    sessions.close(io);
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
        Err(e) => api_error(
            &e,
            &format!("{}/trade2", appraiser_core::link::site_for(realm)),
            io,
        ),
    }
}

fn cmd_candidates(a: CandidatesArgs, io: &mut Io, env: &Env) -> i32 {
    let inner = |io: &mut Io| -> Result<i32, i32> {
        let realm = realm_of(&a.realm, io)?;
        let ninja_override = loopback_url(&a.ninja_url, "--ninja-url", io)?;
        let max_age = ninja_max_age(a.ninja_max_age, io)?;
        let text = read_input(&a.input, io)?;
        let lang = lang::detect(&text).unwrap_or(Language::En);
        let catalog = load_catalog(&a.data_dir, realm, lang, true, io, env)?;
        let item = parse_item(&text, &catalog.pack, io)?;
        if !(item.rarity.as_deref() == Some("Unique") && item.unidentified) {
            say!(
                io.err,
                "error: candidates are listed for an unidentified unique only"
            );
            return Err(exit::USAGE);
        }
        let list = candidates(
            &item,
            &catalog.pack,
            catalog.trade_items.as_deref(),
            realm == Realm::Tw,
        );
        let mut prices: Vec<Option<NinjaItem>> = vec![None; list.len()];
        let mut candidate_primary = "divine".to_string();
        if realm == Realm::Intl {
            if let Some(kind) = item
                .item_class
                .as_deref()
                .and_then(ninja::item_type_for_class)
            {
                let mut sessions = Sessions::open(
                    INTL_BASE.to_string(),
                    ninja_override.unwrap_or_else(|| appraiser_net::client::NINJA_BASE.to_string()),
                    io,
                    env,
                )?;
                match ninja_get(&mut sessions, false, &a.league, kind, max_age, env) {
                    NinjaData::Fresh(b) | NinjaData::Stale(b, _) => {
                        candidate_primary =
                            ninja::overview_primary(&b).unwrap_or_else(|| "divine".into());
                        if let Ok(items) = appraiser_net::decode::decode_ninja_items(&b) {
                            for (i, c) in list.iter().enumerate() {
                                prices[i] =
                                    find_ninja_item(&items, &c.name, Some(&c.base_type)).cloned();
                            }
                        }
                    }
                    NinjaData::Unavailable(m) => say!(io.err, "note: {m}"),
                    NinjaData::Failed(e) => say!(io.err, "note: poe.ninja: {e}"),
                }
                sessions.close(io);
            }
        }
        if a.json {
            let v: Vec<Value> = list
                .iter()
                .zip(&prices)
                .map(|(c, p)| json!({ "name": c.name, "base_type": c.base_type, "from_trade_site": c.from_trade_site, "ninja": p }))
                .collect();
            say!(io.out, "{}", json!({ "candidates": v }));
        } else {
            say!(
                io.out,
                "Candidates for {} ({}):",
                item.base_type.as_deref().unwrap_or("?"),
                list.len()
            );
            for (c, p) in list.iter().zip(&prices) {
                let price = p
                    .as_ref()
                    .map(|i| ninja_item_text(i, &candidate_primary))
                    .unwrap_or_else(|| "price unknown".into());
                let mark = if c.from_trade_site {
                    " (trade site)"
                } else {
                    ""
                };
                say!(io.out, "  {}{mark}: {price}", c.name);
            }
        }
        Ok(exit::OK)
    };
    match inner(io) {
        Ok(c) | Err(c) => c,
    }
}

fn cmd_refresh(a: RefreshArgs, io: &mut Io, env: &Env) -> i32 {
    let realm = match realm_of(&a.realm, io) {
        Ok(r) => r,
        Err(c) => return c,
    };
    let base = match loopback_url(&a.base_url, "--base-url", io) {
        Ok(b) => trade_base(realm, b),
        Err(c) => return c,
    };
    let Some(cache) = cache_dir(env) else {
        say!(io.err, "error: no cache folder; set APPRAISER_CACHE_DIR");
        return exit::USAGE;
    };
    let mut sessions =
        match Sessions::open(base, appraiser_net::client::NINJA_BASE.to_string(), io, env) {
            Ok(s) => s,
            Err(c) => return c,
        };
    // UL5: a first intl refresh is measured against the pack's stat count, as in the tray. The
    // TW realm has no list in the pack (its stats come only from a refresh), so a first TW
    // refresh is measured only by "parses and is not empty"; later ones by the previous refresh.
    let pack_stats = if realm == Realm::Intl {
        let checkout = fallback_data_dir();
        let envdir = env.vars.get("APPRAISER_DATA_DIR").map(OsStr::new);
        resolve_data_dir(a.data_dir.as_deref(), envdir, checkout.as_deref())
            .and_then(|d| load_pack(&d).ok())
            .map(|(p, _)| p.stats().len())
            .unwrap_or(0)
    } else {
        0
    };
    for kind in refresh::KINDS {
        match sessions.trade().data(kind) {
            Ok(body) => {
                // UL5: a list under half the size of the one in use is kept aside
                let pack = if kind == "stats" { pack_stats } else { 0 };
                match refresh::save_guarded(&cache, realm.name(), kind, &body, env.clock.now_ms(), pack) {
                    Ok(refresh::SaveOutcome::Saved(p)) => {
                        say!(io.out, "saved {kind} to {}", p.display())
                    }
                    Ok(refresh::SaveOutcome::Rejected { path, reason }) => say!(
                        io.err,
                        "warning: {kind} rejected ({reason}); kept aside as {}; the previous list stays in use",
                        path.display()
                    ),
                    Err(e) => say!(io.err, "warning: {kind} not saved ({e})"),
                }
            }
            Err(e) => {
                sessions.close(io);
                return api_error(
                    &e,
                    &format!("{}/trade2", appraiser_core::link::site_for(realm)),
                    io,
                );
            }
        }
    }
    sessions.close(io);
    exit::OK
}

// ---------------------------------------------------------------- dev tiles (holdings round 2)
// Feature `dev-tools` only: `cargo build -p appraiser-cli --features dev-tools`.

#[cfg(feature = "dev-tools")]
mod dev {
    use super::*;

    /// `appraiser dev tiles`: the same core name stage and tile builder as the app's scan, on a saved
    /// screenshot (scale 1: the word boxes are in its pixels). Reads the two inputs and the cached
    /// static list; writes the mosaic and the rectangles, nothing else.
    pub(super) fn cmd_dev_tiles(a: TilesArgs, io: &mut Io, env: &Env) -> i32 {
        let fail = |io: &mut Io, m: String| {
            say!(io.err, "error: {m}");
            exit::USAGE
        };
        let Some(cache) = cache_dir(env) else {
            return fail(io, "no cache folder".into());
        };
        let entries =
            match appraiser_data::refresh::load_static(&cache, &a.realm, env.clock.now_ms()).0 {
                Some(l) => l.value,
                None => {
                    return fail(
                        io,
                        format!(
                    "no static list for {} in the cache: run `appraiser data refresh --realm {}`",
                    a.realm, a.realm
                ),
                    )
                }
            };
        let image = match read_png(&a.png) {
            Ok(i) => i,
            Err(e) => return fail(io, format!("{}: {e}", a.png.display())),
        };
        let words: Vec<serde_json::Value> = match std::fs::read_to_string(&a.words)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
        {
            Ok(w) => w,
            Err(e) => return fail(io, format!("{}: {e}", a.words.display())),
        };
        let num = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap_or(0.0);
        let words: Vec<appraiser_core::reward::OcrWord> = words
            .iter()
            .enumerate()
            .map(|(i, w)| appraiser_core::reward::OcrWord {
                text: w["text"].as_str().unwrap_or_default().to_string(),
                left: num(w, "left"),
                top: num(w, "top"),
                width: num(w, "width"),
                height: num(w, "height"),
                line: w["line"].as_u64().map(|l| l as usize).unwrap_or(i),
            })
            .collect();
        let stage = appraiser_core::reward::holdings_names(&words, &entries);
        let mosaic = appraiser_core::reward::build_mosaic(&image, &stage, 1.0, a.max_dim);
        let tiles: Vec<serde_json::Value> = mosaic
            .tiles
            .iter()
            .map(|t| {
                let c = &stage.cells[t.cell];
                let (name, id) = match &c.name {
                    appraiser_core::reward::CellName::Matched(e) => {
                        (e.text.clone(), Some(e.id.clone()))
                    }
                    appraiser_core::reward::CellName::NameOnly(n)
                    | appraiser_core::reward::CellName::Unrecognised(n) => (n.clone(), None),
                };
                serde_json::json!({
                    "name": name,
                    "id": id,
                    "panel_qty": c.panel_qty,
                    "rect": [t.rect.x0, t.rect.y0, t.rect.x1, t.rect.y1],
                    "slot": t.slot.map(|s| [s.0, s.1, s.2, s.3]),
                    "mask_ok": t.mask_ok,
                    "edge": t.edge,
                    "tallest": t.tallest,
                    "white": t.white,
                })
            })
            .collect();
        let rects = serde_json::json!({
            "h": stage.h,
            "factor": mosaic.factor,
            "mosaic": {"width": mosaic.image.width, "height": mosaic.image.height},
            "digit_min": appraiser_core::reward::DIGIT_ACCEPT * appraiser_core::reward::DIGIT_H * mosaic.h,
            "tiles": tiles,
        });
        if let Err(e) = write_grey_png(&a.out_mosaic, &mosaic.image) {
            return fail(io, format!("{}: {e}", a.out_mosaic.display()));
        }
        let text = serde_json::to_string_pretty(&rects).unwrap_or_default();
        if let Err(e) = std::fs::write(&a.out_rects, text) {
            return fail(io, format!("{}: {e}", a.out_rects.display()));
        }
        say!(
            io.out,
            "{} tiles ({} placed), mosaic {}x{}",
            mosaic.tiles.len(),
            mosaic.tiles.iter().filter(|t| t.slot.is_some()).count(),
            mosaic.image.width,
            mosaic.image.height
        );
        exit::OK
    }

    /// A PNG as BGRA pixels (any colour type, 8 or 16 bits).
    fn read_png(p: &std::path::Path) -> Result<appraiser_core::reward::Image, String> {
        let f = std::fs::File::open(p).map_err(|e| e.to_string())?;
        let mut dec = png::Decoder::new(std::io::BufReader::new(f));
        dec.set_transformations(png::Transformations::normalize_to_color8());
        let mut r = dec.read_info().map_err(|e| e.to_string())?;
        let mut buf = vec![0; r.output_buffer_size().ok_or("too large")?];
        let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
        let (w, h) = (info.width, info.height);
        let n = match info.color_type {
            png::ColorType::Rgba => 4,
            png::ColorType::Rgb => 3,
            png::ColorType::GrayscaleAlpha => 2,
            png::ColorType::Grayscale => 1,
            png::ColorType::Indexed => return Err("indexed colour after expansion".into()),
        };
        let mut bgra = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize {
            let row = &buf[y * info.line_size..];
            for x in 0..w as usize {
                let p = &row[x * n..x * n + n];
                let (r, g, b) = if n >= 3 {
                    (p[0], p[1], p[2])
                } else {
                    (p[0], p[0], p[0])
                };
                bgra.extend_from_slice(&[b, g, r, 255]);
            }
        }
        Ok(appraiser_core::reward::Image {
            width: w,
            height: h,
            bgra,
        })
    }

    fn write_grey_png(
        p: &std::path::Path,
        img: &appraiser_core::reward::Image,
    ) -> Result<(), String> {
        let f = std::fs::File::create(p).map_err(|e| e.to_string())?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), img.width, img.height);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        let grey: Vec<u8> = img.bgra.chunks_exact(4).map(|p| p[0]).collect();
        enc.write_header()
            .and_then(|mut w| w.write_image_data(&grey))
            .map_err(|e| e.to_string())
    }
}
#[cfg(feature = "dev-tools")]
use dev::cmd_dev_tiles;
