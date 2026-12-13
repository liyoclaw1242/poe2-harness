//! F1-6, F1-7: the fixture flows of the tray in each interface language, shared by the Rust
//! checks (phase42_app.rs) and the JavaScript render checks (exported by tauri_gates.rs).

#![allow(dead_code)]

use appraiser_app::bridge;
use appraiser_app::{AppConfig, AppState, TransportFactory};
use appraiser_core::pack::{Meta, SCHEMA_VERSION};
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::{Clock, ReqwestTransport, SystemClock, Transport};
use appraiser_shell::fake::FakePlatform;
use appraiser_shell::settings::{self, Settings};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub const LANGS: [&str; 2] = ["en", "zh-TW"];
pub const L: &str = "Test League";
pub const TW_L: &str = "標準模式";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
fn fixtures() -> PathBuf {
    crate_dir().join("../../tests/fixtures")
}
pub fn item_text(name: &str) -> String {
    std::fs::read_to_string(fixtures().join("items").join(format!("{name}.txt"))).unwrap()
}
pub fn zh_text(name: &str) -> String {
    std::fs::read_to_string(fixtures().join("items/zh").join(format!("{name}.txt"))).unwrap()
}
fn http(name: &str) -> String {
    std::fs::read_to_string(fixtures().join("http").join(name)).unwrap()
}
fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("f1-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub const UNIQUE: &str = "Item Class: Rings\nRarity: Unique\nTest Band\nSapphire Ring\n--------\nItem Level: 70\n--------\n+24% to Cold Resistance (implicit)\n--------\n+52 to maximum Life\n";

fn data_dir() -> PathBuf {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        let d = tmp("pack");
        appraiser_data::write_pack_full(
            &d,
            &appraiser_data::testpack::stats(),
            &appraiser_data::testpack::mods(),
            &appraiser_data::testpack::bases(),
            &appraiser_data::testpack::uniques(),
            &Meta {
                schema_version: SCHEMA_VERSION,
                pob_commit: "0".repeat(40),
                generated_at: "x".into(),
            },
        )
        .unwrap();
        d
    })
    .clone()
}

fn refreshed(cache: &Path, realm: &str) {
    let now = SystemClock.now_ms();
    let stats: Vec<_> = if realm == "tw" {
        appraiser_data::testpack::zh_stats()
            .into_iter()
            .chain(
                appraiser_data::testpack::stats()
                    .into_iter()
                    .filter(|s| s.id.starts_with("pseudo.")),
            )
            .collect()
    } else {
        appraiser_data::testpack::stats()
    };
    // as the site publishes them: a second text of an id is an entry of its own (WT2)
    let entries: Vec<Value> = stats
        .iter()
        .flat_map(|s| {
            std::iter::once(&s.text)
                .chain(&s.alt_texts)
                .map(|t| json!({"id": s.id, "text": t, "type": s.kind}))
                .collect::<Vec<_>>()
        })
        .collect();
    appraiser_data::refresh::save(
        cache,
        realm,
        "stats",
        &json!({"result": [{"id": "all", "entries": entries}]}).to_string(),
        now,
    )
    .unwrap();
    let mut groups: HashMap<String, Vec<Value>> = HashMap::new();
    for e in appraiser_data::testpack::static_entries(realm) {
        groups
            .entry(e.group.clone())
            .or_default()
            .push(json!({"id": e.id, "text": e.text}));
    }
    let result: Vec<Value> = groups
        .into_iter()
        .map(|(g, es)| json!({"id": g, "entries": es}))
        .collect();
    appraiser_data::refresh::save(
        cache,
        realm,
        "static",
        &json!({"result": result}).to_string(),
        now,
    )
    .unwrap();
}

pub fn real_transport() -> TransportFactory {
    // loopback only: a test never reaches a real site, whatever base it was given
    struct LoopbackOnly(ReqwestTransport);
    impl Transport for LoopbackOnly {
        fn send(
            &self,
            req: &appraiser_net::transport::HttpRequest,
        ) -> Result<appraiser_net::transport::HttpResponse, appraiser_net::transport::TransportError>
        {
            if req.url.starts_with("http://127.0.0.1:") || req.url.starts_with("http://localhost:")
            {
                self.0.send(req)
            } else {
                Err(appraiser_net::transport::TransportError::Connect(format!(
                    "a test refused a request off loopback: {}",
                    req.url
                )))
            }
        }
    }
    Arc::new(|| {
        ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10))
            .map(|t| Box::new(LoopbackOnly(t)) as Box<dyn Transport>)
            .map_err(|e| e.to_string())
    })
}

pub fn no_net() -> TransportFactory {
    Arc::new(|| Err("no network in this test".into()))
}

/// The same, for other tests.
pub fn app_with_ninja_for_test(
    name: &str,
    lang: &str,
    trade: Option<String>,
    ninja: Option<String>,
) -> AppState {
    app_in_ninja(name, lang, trade, ninja)
}

/// An intl app with test trade and poe.ninja sites (for a unique's poe.ninja price block).
fn app_in_ninja(name: &str, lang: &str, trade: Option<String>, ninja: Option<String>) -> AppState {
    let settings_dir = tmp(&format!("{name}-{lang}-settings"));
    let cache = tmp(&format!("{name}-{lang}-cache"));
    let mut s = Settings {
        ui_language: lang.into(),
        ..Settings::default()
    };
    s.leagues.insert("intl".into(), L.into());
    settings::save(&settings_dir, &s).unwrap();
    refreshed(&cache, "intl");
    AppState::new(
        AppConfig {
            settings_dir,
            cache_dir: Some(cache),
            data_dir: Some(data_dir()),
            transport: real_transport(),
            clock: Arc::new(SystemClock),
            trade_base: trade,
            ninja_base: ninja,
            release: Default::default(),
            engine: None,
        },
        Box::new(FakePlatform::default()),
    )
}

/// Phase 4.3: an intl app with both realms' lists refreshed, and test trade and poe.ninja sites.
pub fn app_intl_both(
    name: &str,
    lang: &str,
    trade: Option<String>,
    ninja: Option<String>,
) -> AppState {
    let settings_dir = tmp(&format!("{name}-{lang}-settings"));
    let cache = tmp(&format!("{name}-{lang}-cache"));
    let mut s = Settings {
        ui_language: lang.into(),
        ..Settings::default()
    };
    s.leagues.insert("intl".into(), L.into());
    settings::save(&settings_dir, &s).unwrap();
    refreshed(&cache, "intl");
    refreshed(&cache, "tw");
    AppState::new(
        AppConfig {
            settings_dir,
            cache_dir: Some(cache),
            data_dir: Some(data_dir()),
            // without a test trade site there is no network at all: a None trade base would
            // otherwise mean the real site
            transport: if trade.is_some() {
                real_transport()
            } else {
                no_net()
            },
            clock: Arc::new(SystemClock),
            trade_base: trade,
            ninja_base: ninja,
            release: Default::default(),
            engine: None,
        },
        Box::new(FakePlatform::default()),
    )
}

/// 0.4.1: an intl app like [`app_intl_both`] whose data folder also holds the fixture zh unique
/// name table (no network).
pub fn app_intl_named(name: &str, lang: &str) -> AppState {
    static D: OnceLock<PathBuf> = OnceLock::new();
    let named = D
        .get_or_init(|| {
            let d = tmp("pack-named");
            for f in appraiser_data::PACK_FILES {
                std::fs::copy(data_dir().join(f), d.join(f)).unwrap();
            }
            std::fs::copy(
                fixtures().join("zh/unique_names.json"),
                d.join("unique_names_zh_tw.json"),
            )
            .unwrap();
            d
        })
        .clone();
    let settings_dir = tmp(&format!("{name}-{lang}-settings"));
    let cache = tmp(&format!("{name}-{lang}-cache"));
    let mut s = Settings {
        ui_language: lang.into(),
        ..Settings::default()
    };
    s.leagues.insert("intl".into(), L.into());
    settings::save(&settings_dir, &s).unwrap();
    refreshed(&cache, "intl");
    refreshed(&cache, "tw");
    AppState::new(
        AppConfig {
            settings_dir,
            cache_dir: Some(cache),
            data_dir: Some(named),
            transport: no_net(),
            clock: Arc::new(SystemClock),
            trade_base: None,
            ninja_base: None,
            release: Default::default(),
            engine: None,
        },
        Box::new(FakePlatform::default()),
    )
}

/// The cache folder of an app made by [`app_intl_both`] or [`app_in`].
pub fn cache_of(name: &str, lang: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("f1-{name}-{lang}-cache"))
}

/// An app in a language, with a realm and league (None: fresh settings), lists refreshed.
#[allow(clippy::too_many_arguments)]
pub fn app_in(
    name: &str,
    lang: &str,
    realm: &str,
    league: Option<&str>,
    lists: &[&str],
    transport: TransportFactory,
    trade: Option<String>,
    platform: FakePlatform,
) -> AppState {
    let settings_dir = tmp(&format!("{name}-{lang}-settings"));
    let cache = tmp(&format!("{name}-{lang}-cache"));
    let mut s = Settings {
        realm: realm.into(),
        ui_language: lang.into(),
        ..Settings::default()
    };
    if let Some(l) = league {
        s.leagues.insert(realm.into(), l.into());
    }
    settings::save(&settings_dir, &s).unwrap();
    for r in lists {
        refreshed(&cache, r);
    }
    AppState::new(
        AppConfig {
            settings_dir,
            cache_dir: Some(cache),
            data_dir: Some(data_dir()),
            transport,
            clock: Arc::new(SystemClock),
            trade_base: trade,
            ninja_base: None,
            release: Default::default(),
            engine: None,
        },
        Box::new(platform),
    )
}

pub fn settle(a: &mut AppState) {
    let start = Instant::now();
    loop {
        a.tick();
        if a.idle() || start.elapsed() > Duration::from_secs(15) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    a.tick();
}

/// One flow's view: name, language, kind (panel, settings, menu), the view, and the material
/// that may stay as it is (F1-7's list).
pub struct Flow {
    pub name: String,
    pub lang: String,
    pub kind: &'static str,
    pub view: Value,
    pub allowed: Vec<String>,
}

fn allowed_for(text: &str, extra: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = text
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with("---"))
        .collect();
    // and the values of its own `Key: value` lines (the copied class, rarity, …)
    let values: Vec<String> = v
        .iter()
        .filter_map(|l| l.split_once(": ").map(|(_, x)| x.trim().to_string()))
        .collect();
    v.extend(values);
    // the item's own words, ids and proper names
    v.extend(extra.iter().map(|s| s.to_string()));
    // currency ids (F1-7 allows them; F1-8 keeps them as they are)
    for realm in ["intl", "tw"] {
        v.extend(
            appraiser_data::testpack::static_entries(realm)
                .into_iter()
                .map(|e| e.id),
        );
    }
    // file-format names and the colour notation of the help lines (deviation, reported)
    v.extend(
        ["PNG", "JPEG", "WebP", "#rrggbb"]
            .iter()
            .map(|s| s.to_string()),
    );
    v.extend(
        [
            L,
            TW_L,
            "poe.ninja",
            "PoB",
            "Cloudflare",
            "GitHub",
            "Windows",
            "appraiser data refresh --realm tw",
            "Ctrl+F1",
            "Ctrl+F2",
            "Ctrl+F3",
            // the Remnant pricing spec: the reward key's default
            "Ctrl+F4",
            "Ctrl+Alt+C",
            "Ctrl+C",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    v
}

fn panel(name: &str, lang: &str, a: &AppState, text: &str, extra: &[&str]) -> Flow {
    Flow {
        name: name.into(),
        lang: lang.into(),
        kind: "panel",
        view: bridge::get_view(a),
        allowed: allowed_for(text, extra),
    }
}

/// Every flow of F1-6 that has a view, in one language.
pub fn flows(lang: &str) -> Vec<Flow> {
    let mut out = Vec::new();
    // rare
    let mut a = app_in(
        "rare",
        lang,
        "intl",
        Some(L),
        &["intl"],
        no_net(),
        None,
        FakePlatform::default(),
    );
    let t = item_text("rare_ring");
    a.open_text(&t).unwrap();
    out.push(panel("rare", lang, &a, &t, &[]));
    // unique with a poe.ninja price block
    let n =
        MockServer::start(|_, _| MockResponse::json(200, &http("ninja/items_accessories.json")));
    let tr = MockServer::start(|r, _| {
        if r.method == "POST" {
            MockResponse::json(200, &http("search_ring.json"))
        } else {
            MockResponse::json(200, &http("fetch_ring.json"))
        }
    });
    let mut a = app_in_ninja("unique", lang, Some(tr.url()), Some(n.url()));
    a.open_text(UNIQUE).unwrap();
    settle(&mut a);
    out.push(panel(
        "unique",
        lang,
        &a,
        UNIQUE,
        &["Test Band", "Sapphire Ring"],
    ));
    // currency on tw: the exchange, too thin to price (2 offers)
    let ex = MockServer::start(|_, _| MockResponse::json(200, &http("exchange_array.json")));
    let mut a = app_in(
        "thin",
        lang,
        "tw",
        Some(TW_L),
        &["tw"],
        real_transport(),
        Some(ex.url()),
        FakePlatform::default(),
    );
    let t = zh_text("currency_stack");
    a.open_text(&t).unwrap();
    settle(&mut a);
    out.push(panel(
        "thin_exchange",
        lang,
        &a,
        &t,
        &["divine", "exalted", "chaos"],
    ));
    // zh item on intl
    let mut a = app_in(
        "zh",
        lang,
        "intl",
        Some(L),
        &["intl", "tw"],
        no_net(),
        None,
        FakePlatform::default(),
    );
    let t = zh_text("rare_ring");
    a.open_text(&t).unwrap();
    out.push(panel("zh_item", lang, &a, &t, &[]));
    // NeedLeague
    let mut a = app_in(
        "nl",
        lang,
        "intl",
        None,
        &["intl"],
        no_net(),
        None,
        FakePlatform::default(),
    );
    let t = item_text("rare_ring");
    a.open_text(&t).unwrap();
    out.push(panel("need_league", lang, &a, &t, &[]));
    // NeedZhData
    let mut a = app_in(
        "nz",
        lang,
        "intl",
        Some(L),
        &["intl"],
        no_net(),
        None,
        FakePlatform::default(),
    );
    let t = zh_text("rare_ring");
    let _ = a.open_text(&t);
    out.push(panel("need_zh_data", lang, &a, &t, &[]));
    // blocked input
    let mut p = FakePlatform::with_game(&item_text("rare_ring"));
    p.send_error = Some("inserted 0 of 2 events".into());
    let mut a = app_in(
        "blocked",
        lang,
        "intl",
        Some(L),
        &["intl"],
        no_net(),
        None,
        p,
    );
    let _ = a.hotkey_pressed();
    out.push(panel("blocked_input", lang, &a, "", &[]));
    // challenge
    let ch = MockServer::start(|_, _| {
        MockResponse::html(403, &http("challenge.html")).with_header("cf-mitigated", "challenge")
    });
    let mut a = app_in(
        "challenge",
        lang,
        "intl",
        Some(L),
        &["intl"],
        real_transport(),
        Some(ch.url()),
        FakePlatform::default(),
    );
    let t = item_text("rare_ring");
    a.open_text(&t).unwrap();
    let _ = bridge::act(&mut a, json!({"action": "search"}));
    settle(&mut a);
    let link = bridge::get_view(&a)["trade_link"]
        .as_str()
        .unwrap_or("")
        .to_string();
    out.push(panel("challenge", lang, &a, &t, &[&link]));
    // rate limit: blocked for a while
    let rl =
        MockServer::start(|_, _| MockResponse::json(429, "{}").with_header("Retry-After", "120"));
    let mut a = app_in(
        "rate",
        lang,
        "intl",
        Some(L),
        &["intl"],
        real_transport(),
        Some(rl.url()),
        FakePlatform::default(),
    );
    a.open_text(&t).unwrap();
    let _ = bridge::act(&mut a, json!({"action": "search"}));
    settle(&mut a);
    out.push(panel("rate_limit", lang, &a, &t, &[]));
    // settings and menu
    let a = app_in(
        "settings",
        lang,
        "intl",
        Some(L),
        &["intl"],
        no_net(),
        None,
        FakePlatform::default(),
    );
    let sv = bridge::get_settings(&a);
    let path = sv["path"].as_str().unwrap_or("").to_string();
    out.push(Flow {
        name: "settings".into(),
        lang: lang.into(),
        kind: "settings",
        view: sv,
        allowed: allowed_for("", &[&path]),
    });
    let mut a = app_in(
        "menu",
        lang,
        "intl",
        Some(L),
        &["intl"],
        no_net(),
        None,
        FakePlatform::default(),
    );
    let mv = a.open_menu();
    out.push(Flow {
        name: "menu".into(),
        lang: lang.into(),
        kind: "menu",
        view: mv,
        allowed: allowed_for("", &[]),
    });
    out
}

/// Writes every flow of both languages as `<dir>/f1/<name>.<lang>.json` for the JS tests.
pub fn export(dir: &Path) -> usize {
    let d = dir.join("f1");
    std::fs::create_dir_all(&d).unwrap();
    let mut n = 0;
    for lang in LANGS {
        for f in flows(lang) {
            let v = json!({"kind": f.kind, "lang": f.lang, "view": f.view, "allowed": f.allowed});
            std::fs::write(d.join(format!("{}.{}.json", f.name, f.lang)), v.to_string()).unwrap();
            n += 1;
        }
    }
    n
}
