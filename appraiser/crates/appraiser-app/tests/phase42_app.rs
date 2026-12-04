//! Phase 4.2 in the app: B8 (a configured league survives), B10-2 (tier label and title), R1
//! (lock unavailable), F1 (interface language).

#[path = "f1/mod.rs"]
mod f1_views;

use appraiser_app::bridge;
use appraiser_app::{AppConfig, Startup};
use appraiser_net::SystemClock;
use appraiser_shell::fake::FakePlatform;
use f1_views::*;
use regex_lite_free::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod regex_lite_free {
    /// Runs of three or more ASCII letters in a text.
    pub fn ascii_runs(t: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = String::new();
        for c in t.chars().chain(std::iter::once(' ')) {
            if c.is_ascii_alphabetic() {
                cur.push(c);
            } else {
                if cur.len() >= 3 {
                    out.push(cur.clone());
                }
                cur.clear();
            }
        }
        out
    }
}

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn table(lang: &str) -> BTreeMap<String, String> {
    let p = crate_dir().join("i18n").join(format!("{lang}.json"));
    serde_json::from_str(
        &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())),
    )
    .unwrap()
}

fn placeholders(t: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = t;
    while let Some(i) = rest.find('{') {
        let r = &rest[i + 1..];
        match r.find('}') {
            Some(j) => {
                out.insert(r[..j].to_string());
                rest = &r[j + 1..];
            }
            None => break,
        }
    }
    out
}

// ---------------------------------------------------------------- B8

#[test]
fn b8_1_b8_4_configured_league_not_stored_is_an_option() {
    let mut a = app_in(
        "b8",
        "en",
        "intl",
        Some("Forbidden Rites"),
        &["intl"],
        Arc::new(|| Err("no".into())),
        None,
        FakePlatform::default(),
    );
    // settings window (and the localhost page, which shares the view)
    let s = bridge::get_settings(&a);
    let opts = s["league_options"]["intl"]
        .as_array()
        .expect("league options");
    assert!(
        opts.iter()
            .any(|o| o["value"] == "Forbidden Rites" && o["unstored"] == true),
        "{s}"
    );
    assert!(opts.iter().any(|o| o["value"] == ""), "the empty choice");
    // the menu
    let m = a.open_menu();
    let mo = m["menu"]["league_options"]
        .as_array()
        .expect("menu league options");
    assert!(
        mo.iter()
            .any(|o| o["value"] == "Forbidden Rites" && o["unstored"] == true),
        "{m}"
    );
    assert_eq!(a.requests_sent(), 0, "no request to build the options");
}

// ---------------------------------------------------------------- B10-2

#[test]
fn b10_2_tier_label_and_title_are_separate() {
    let mut a = app_in(
        "b10",
        "en",
        "intl",
        Some(L),
        &["intl"],
        Arc::new(|| Err("no".into())),
        None,
        FakePlatform::default(),
    );
    a.open_text("Item Class: Rings\nRarity: Rare\nT\nSapphire Ring\n--------\nItem Level: 80\n--------\n+24% to Cold Resistance (implicit)\n--------\n+11 to Strength\n").unwrap();
    let v = bridge::get_view(&a);
    let row = v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["text"].as_str().unwrap_or("").contains("Strength"))
        .unwrap()
        .clone();
    let label = row["tier_label"].as_str().expect("tier_label");
    let title = row["tier_title"].as_str().expect("tier_title");
    assert!(label.starts_with('T') && label.contains(" / "), "{label}");
    assert!(
        title.contains("Strength2"),
        "the mod key is in the title: {title}"
    );
    assert!(!label.contains("Strength2"), "and not inline: {label}");
    assert!(row.get("tier").is_none() || row["tier"].is_null());
}

// ---------------------------------------------------------------- R1

#[test]
fn r1_lock_unavailable_is_its_own_outcome() {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join("r1");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    // a file where the settings folder should be: nothing can be created inside it
    let not_a_dir = base.join("settings");
    std::fs::write(&not_a_dir, "x").unwrap();
    let cfg = AppConfig {
        settings_dir: not_a_dir.clone(),
        cache_dir: None,
        data_dir: None,
        transport: Arc::new(|| Err("no".into())),
        clock: Arc::new(SystemClock),
        trade_base: None,
        ninja_base: None,
        release: Default::default(),
        engine: None,
    };
    let mut called = false;
    let r = appraiser_app::startup(cfg, || {
        called = true;
        Box::new(FakePlatform::default())
    });
    match r {
        Startup::LockUnavailable(msg) => assert!(msg.contains("tray.lock"), "{msg}"),
        _ => panic!("expected LockUnavailable"),
    }
    assert!(!called);
    assert_eq!(appraiser_app::LOCK_UNAVAILABLE_EXIT, 3);
    let note = std::fs::read_to_string(std::env::temp_dir().join("startup-error.txt")).unwrap();
    assert!(note.contains("tray.lock"), "{note}");
}

// ---------------------------------------------------------------- F1

#[test]
fn f1_5_tables_have_the_same_keys_and_placeholders() {
    let en = table("en");
    let zh = table("zh-TW");
    assert_eq!(en.keys().collect::<Vec<_>>(), zh.keys().collect::<Vec<_>>());
    for (k, v) in &en {
        assert!(!v.trim().is_empty(), "empty en {k}");
        assert!(!zh[k].trim().is_empty(), "empty zh {k}");
        assert_eq!(placeholders(v), placeholders(&zh[k]), "{k}");
    }
    // every key used, every key used exists
    let mut sources = String::new();
    let mut stack = vec![
        crate_dir().join("src"),
        crate_dir().join("ui"),
        crate_dir().join("web"),
        crate_dir().join("../appraiser-shell/src"),
        crate_dir().join("../appraiser-core/src"),
    ];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else if ["rs", "js", "html"]
                .iter()
                .any(|x| p.extension().is_some_and(|e| e == *x))
            {
                sources.push_str(&std::fs::read_to_string(&p).unwrap());
            }
        }
    }
    for k in en.keys() {
        assert!(sources.contains(&format!("\"{k}\"")), "dead key {k}");
    }
    // keys referenced as Msg::new("…") or S("…") exist
    for pat in ["Msg::new(\"", "S(\"", "data-i18n=\""] {
        for (i, _) in sources.match_indices(pat) {
            let r = &sources[i + pat.len()..];
            let k = &r[..r.find('"').unwrap()];
            assert!(en.contains_key(k), "missing key {k} (from {pat})");
        }
    }
}

#[test]
fn f1_4_no_literal_messages_in_tray_sources() {
    let files = [
        "src/lib.rs",
        "src/bridge.rs",
        "src/catalog.rs",
        "src/hub.rs",
        "../appraiser-shell/src/model.rs",
    ];
    for f in files {
        let src = std::fs::read_to_string(crate_dir().join(f)).unwrap();
        for ctor in [
            "add_note(\"",
            "add_note(format!",
            "notes.push(format!",
            "notes.push(\"",
            "message = Some(format!",
            "message = Some(\"",
            "lines: vec![format!",
            "lines.push(format!",
            "ErrorState::Unsupported(format!",
        ] {
            assert!(!src.contains(ctor), "{f}: a literal message `{ctor}`");
        }
    }
}

#[test]
fn f1_3_get_strings_and_capabilities() {
    let a = app_in(
        "f13",
        "zh-TW",
        "intl",
        Some(L),
        &["intl"],
        Arc::new(|| Err("no".into())),
        None,
        FakePlatform::default(),
    );
    let s = bridge::get_strings(&a);
    assert_eq!(s["language"], "zh-TW");
    assert_eq!(s["strings"], serde_json::to_value(table("zh-TW")).unwrap());
    for e in std::fs::read_dir(crate_dir().join("capabilities")).unwrap() {
        let cap: Value =
            serde_json::from_str(&std::fs::read_to_string(e.unwrap().path()).unwrap()).unwrap();
        assert!(
            cap["permissions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p == "allow-get-strings"),
            "{cap}"
        );
    }
    // the owner's background upload adds an eleventh
    assert_eq!(bridge::COMMANDS.len(), 11);
    assert!(bridge::COMMANDS.contains(&"get_strings"));
}

#[test]
fn f1_1_f1_2_auto_language_and_switching() {
    let mut a = app_in(
        "f11",
        "auto",
        "intl",
        Some(L),
        &["intl", "tw"],
        Arc::new(|| Err("no".into())),
        None,
        FakePlatform::default(),
    );
    assert_eq!(a.language(), "en", "before any item");
    a.open_text(&zh_text("rare_ring")).unwrap();
    assert_eq!(a.language(), "zh-TW", "auto follows the item text");
    let dir = a.settings_dir().to_path_buf();
    let saved = appraiser_shell::settings::load(&dir).settings;
    assert_eq!(saved.ui_language, "auto");
    assert_eq!(
        saved.detected_language, "zh-TW",
        "remembered for the next start"
    );
    // an explicit choice is never overridden
    bridge::menu_action(
        &mut a,
        json!({"action": "set_ui_language", "language": "en"}),
    )
    .unwrap();
    a.open_text(&zh_text("rare_ring")).unwrap();
    assert_eq!(a.language(), "en");
    let v = bridge::get_view(&a);
    assert_eq!(v["language"], "en");
    let en_labels = a.tray_labels();
    bridge::menu_action(
        &mut a,
        json!({"action": "set_ui_language", "language": "zh-TW"}),
    )
    .unwrap();
    let v = bridge::get_view(&a);
    assert_eq!(v["language"], "zh-TW");
    let zh_labels = a.tray_labels();
    assert_ne!(en_labels, zh_labels, "the tray menu follows");
    for (_, l) in &zh_labels {
        let runs: Vec<String> = ascii_runs(l)
            .into_iter()
            .filter(|r| !["appraiser"].contains(&r.as_str()))
            .collect();
        assert!(runs.is_empty(), "{l}: {runs:?}");
    }
    for bad in [
        json!({"action": "set_ui_language", "language": "fr"}),
        json!({"action": "set_ui_language"}),
        json!({"action": "set_ui_language", "language": "en", "x": 1}),
    ] {
        assert!(bridge::menu_action(&mut a, bad.clone()).is_err(), "{bad}");
    }
}

/// Every text a view presents, gathered from the fields a page shows.
fn presented(v: &Value, kind: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |x: &Value| {
        if let Some(s) = x.as_str() {
            if !s.is_empty() {
                out.push(s.to_string());
            }
        }
    };
    match kind {
        "panel" => {
            for k in ["header", "error", "rate", "message", "meta"] {
                push(&v[k]);
            }
            for p in v["pseudo"].as_array().into_iter().flatten() {
                push(&p["text"]);
            }
            for r in v["rows"].as_array().into_iter().flatten() {
                push(&r["text"]);
                push(&r["tier_label"]);
            }
            for k in ["absorbed", "unmatched", "notes"] {
                for x in v[k].as_array().into_iter().flatten() {
                    push(x);
                }
            }
            for p in v["prices"].as_array().into_iter().flatten() {
                push(&p["title"]);
                for l in p["lines"].as_array().into_iter().flatten() {
                    push(l);
                }
            }
        }
        "menu" => {
            for k in ["rate", "rate_state"] {
                push(&v["menu"][k]);
            }
        }
        _ => {
            for x in v["notes"].as_array().into_iter().flatten() {
                push(x);
            }
            for (_, w) in v["warnings"].as_object().into_iter().flatten() {
                push(w);
            }
        }
    }
    out
}

#[test]
fn f1_6_f1_7_nothing_raw_and_no_english_in_chinese() {
    let en = table("en");
    for lang in LANGS {
        for f in flows(lang) {
            assert_eq!(
                f.view["language"].as_str().unwrap_or(lang),
                lang,
                "{}",
                f.name
            );
            for s in presented(&f.view, f.kind) {
                assert!(!en.contains_key(&s), "{} {lang}: raw key {s}", f.name);
                assert!(
                    !(s.contains('{')
                        && s.contains('}')
                        && placeholders(&s)
                            .iter()
                            .any(|p| p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))),
                    "{} {lang}: unreplaced placeholder in {s}",
                    f.name
                );
                if lang == "zh-TW" {
                    let mut t = s.clone();
                    let mut allowed = f.allowed.clone();
                    allowed.sort_by_key(|a| std::cmp::Reverse(a.len()));
                    for a in &allowed {
                        if !a.is_empty() {
                            t = t.replace(a.as_str(), " ");
                        }
                    }
                    // stat ids, currency ids and paths stay as they are
                    let t: String = t
                        .split_whitespace()
                        .filter(|w| {
                            !(w.contains('.')
                                || w.contains('/')
                                || w.contains('\\')
                                || w.contains('_')
                                || w.contains('-'))
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                    let runs = ascii_runs(&t);
                    assert!(
                        runs.is_empty(),
                        "{} zh-TW: English left in {s:?}: {runs:?}",
                        f.name
                    );
                }
            }
        }
    }
}

// ---------------------------------------------------------------- owner additions

#[test]
fn display_currency_toggle_converts_without_a_request_and_persists() {
    use appraiser_net::mock::{MockResponse, MockServer};
    let fx = crate_dir().join("../../tests/fixtures/http");
    let search = std::fs::read_to_string(fx.join("search_ring.json")).unwrap();
    let fetch = std::fs::read_to_string(fx.join("fetch_ring.json")).unwrap();
    let ninja = std::fs::read_to_string(fx.join("ninja/exchange_currency.json")).unwrap();
    let tr = MockServer::start(move |r, _| {
        if r.method == "POST" {
            MockResponse::json(200, &search)
        } else {
            MockResponse::json(200, &fetch)
        }
    });
    let n = MockServer::start(move |_, _| MockResponse::json(200, &ninja));
    let mut a = f1_views::app_with_ninja_for_test("unit", "en", Some(tr.url()), Some(n.url()));
    a.open_text(&item_text("rare_ring")).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    let start = std::time::Instant::now();
    while !a.idle() && start.elapsed() < std::time::Duration::from_secs(15) {
        a.tick();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    a.tick();
    let sent = a.requests_sent();
    let conv = |a: &appraiser_app::AppState| {
        bridge::get_view(a)["prices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["kind"] == "converted")
            .map(|p| p["lines"].to_string())
            .unwrap_or_default()
    };
    let ex = conv(&a);
    assert!(ex.contains("exalted"), "{ex}");
    bridge::act(
        &mut a,
        json!({"action": "set_display_currency", "currency": "divine"}),
    )
    .unwrap();
    let dv = conv(&a);
    assert!(dv.contains("divine") && dv != ex, "{dv}");
    assert!(
        dv.contains("poe.ninja") && dv.contains("min ago"),
        "rate source and age once: {dv}"
    );
    assert_eq!(a.requests_sent(), sent, "the toggle sends nothing");
    assert_eq!(
        appraiser_shell::settings::load(a.settings_dir())
            .settings
            .display_currency,
        "divine",
        "remembered"
    );
    for bad in [
        json!({"action": "set_display_currency", "currency": "mirror"}),
        json!({"action": "set_display_currency"}),
    ] {
        assert!(bridge::act(&mut a, bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn display_currency_without_a_rate_on_tw_shows_originals_and_one_note() {
    use appraiser_net::mock::{MockResponse, MockServer};
    let fx = crate_dir().join("../../tests/fixtures/http");
    let search = std::fs::read_to_string(fx.join("search_ring.json")).unwrap();
    let fetch = std::fs::read_to_string(fx.join("fetch_ring.json")).unwrap();
    let tr = MockServer::start(move |r, _| {
        if r.method == "POST" {
            MockResponse::json(200, &search)
        } else {
            MockResponse::json(200, &fetch)
        }
    });
    let transport: appraiser_app::TransportFactory = Arc::new(|| {
        appraiser_net::ReqwestTransport::new(
            std::time::Duration::from_secs(5),
            std::time::Duration::from_secs(10),
        )
        .map(|t| Box::new(t) as Box<dyn appraiser_net::Transport>)
        .map_err(|e| e.to_string())
    });
    let mut a = app_in(
        "unit-tw",
        "zh-TW",
        "tw",
        Some(TW_L),
        &["tw"],
        transport,
        Some(tr.url()),
        FakePlatform::default(),
    );
    a.open_text(&zh_text("rare_ring")).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    let start = std::time::Instant::now();
    while !a.idle() && start.elapsed() < std::time::Duration::from_secs(15) {
        a.tick();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    a.tick();
    let v = bridge::get_view(&a);
    let prices = v["prices"].as_array().unwrap();
    assert!(prices.iter().all(|p| p["kind"] != "converted"), "{v}");
    let listing = prices
        .iter()
        .find(|p| p["kind"] == "listings")
        .unwrap()
        .to_string();
    let note = table("zh-TW")["price.no_conversion"].clone();
    assert_eq!(
        listing.matches(note.as_str()).count(),
        1,
        "one note: {listing}"
    );
    assert!(!listing.contains('≈'), "no converted value without a rate");
    assert_eq!(tr.requests().len(), 2, "search and fetch only");
}

#[test]
fn set_background_stores_validates_and_removes() {
    let mut a = app_in(
        "bg",
        "en",
        "intl",
        Some(L),
        &["intl"],
        Arc::new(|| Err("no".into())),
        None,
        FakePlatform::default(),
    );
    let dir = a.settings_dir().to_path_buf();
    let png = [
        &[0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..],
        &[0u8; 16],
    ]
    .concat();
    let b64 = appraiser_shell::background::base64(&png);
    std::fs::write(dir.join("background.jpg"), [0xFF, 0xD8, 0xFF, 0]).unwrap();
    bridge::set_background(&mut a, json!({"action": "set", "data_b64": b64})).unwrap();
    assert!(dir.join("background.png").is_file());
    assert!(
        !dir.join("background.jpg").exists(),
        "other background files removed"
    );
    assert!(bridge::get_view(&a)["appearance"]["background"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,"));
    // bad input writes nothing
    std::fs::remove_file(dir.join("background.png")).unwrap();
    let big =
        appraiser_shell::background::base64(&[&png[..], &vec![0u8; 2 * 1024 * 1024]].concat());
    for bad in [
        json!({"action": "set", "data_b64": big}),
        json!({"action": "set", "data_b64": appraiser_shell::background::base64(b"just text")}),
        json!({"action": "set", "data_b64": "not base64 !!"}),
        json!({"action": "set", "data_b64": b64, "path": "C:/x.png"}),
        json!({"action": "set", "data_b64": b64, "name": "x.png"}),
        json!({"action": "upload", "data_b64": b64}),
    ] {
        assert!(
            bridge::set_background(&mut a, bad.clone()).is_err(),
            "accepted"
        );
        for f in ["background.png", "background.jpg", "background.webp"] {
            assert!(!dir.join(f).exists(), "{f} written");
        }
    }
    bridge::set_background(&mut a, json!({"action": "set", "data_b64": b64})).unwrap();
    bridge::set_background(&mut a, json!({"action": "remove"})).unwrap();
    assert!(!dir.join("background.png").exists(), "removed");
    // only the settings window may call it
    for e in std::fs::read_dir(crate_dir().join("capabilities")).unwrap() {
        let p = e.unwrap().path();
        let text = std::fs::read_to_string(&p).unwrap();
        assert_eq!(
            text.contains("allow-set-background"),
            p.file_name().unwrap() == "settings.json",
            "{}",
            p.display()
        );
    }
}

/// B10-3: the style rules that keep the panel within 420 px.
#[test]
fn b10_3_style_rules() {
    let css = std::fs::read_to_string(crate_dir().join("ui/style.css")).unwrap();
    let rule = |sel: &str| -> String {
        let i = css
            .find(&format!("{sel} {{"))
            .unwrap_or_else(|| panic!("no rule {sel}"));
        let r = &css[i..];
        r[..r.find('}').unwrap()].to_string()
    };
    assert!(rule(".panel").contains("overflow-x: hidden"));
    let text = rule(".row .line1 .text");
    let em: f64 = text
        .split("min-width:")
        .nth(1)
        .and_then(|x| x.trim().split("em").next())
        .and_then(|x| x.trim().parse().ok())
        .expect("min-width in em");
    assert!(em >= 8.0);
    assert!(text.contains("white-space: normal"));
    assert!(rule("input.bound").contains("width: 56px"));
    assert!(rule(".tier").contains("overflow-wrap: anywhere"));
    assert!(
        rule(".lines li, .price p, .note, .error, .rate, .meta, .header")
            .contains("overflow-wrap: anywhere")
    );
    assert!(!css.contains("nowrap"), "no nowrap on data text");
    assert!(rule(".help").contains("overflow-wrap: anywhere"));
}

/// B10-5: the measuring script is injected only under the `layout-check` feature, which is off
/// by default and absent from CI. The Windows smoke test (feature `smoke`, CI only) also injects
/// its painted signal and a command burst, from its own feature-gated module only.
#[test]
fn b10_5_layout_injection_only_under_the_feature() {
    for e in std::fs::read_dir(crate_dir().join("src")).unwrap() {
        let p = e.unwrap().path();
        let t = std::fs::read_to_string(&p).unwrap();
        let name = p.file_name().unwrap();
        if name != "layout_check.rs" && name != "smoke_run.rs" {
            assert!(!t.contains(".eval("), "{} injects script", p.display());
        }
    }
    let main = std::fs::read_to_string(crate_dir().join("src/main.rs")).unwrap();
    assert!(main.contains("#[cfg(feature = \"layout-check\")]\nmod layout_check;"));
    assert!(main.contains("#[cfg(feature = \"smoke\")]\nmod smoke_run;"));
    let manifest = std::fs::read_to_string(crate_dir().join("Cargo.toml")).unwrap();
    assert!(manifest.contains("layout-check = []"));
    assert!(!manifest.contains("default = [\"layout-check\""));
    let ci = std::fs::read_to_string(crate_dir().join("../../../.github/workflows/appraiser.yml"))
        .unwrap();
    assert!(!ci.contains("layout-check"));
}
