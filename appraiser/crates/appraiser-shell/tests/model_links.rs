//! PM2–PM4, PM6 (state), PM7 (texts), RP1–RP5, ST1–ST4, UI14.

use appraiser_core::item::parse;
use appraiser_core::query::{QueryOptions, Realm};
use appraiser_data::testpack;
use appraiser_shell::datadir;
use appraiser_shell::model::*;
use appraiser_shell::opener::url_openable;
use appraiser_shell::report::*;
use appraiser_shell::settings::*;
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/items")
            .join(format!("{name}.txt")),
    )
    .unwrap()
}

fn session(name: &str) -> PanelSession {
    let pack = testpack::mini_pack();
    let text = fixture(name);
    let item = parse(&text, &pack).unwrap();
    let tiers = appraiser_core::tiers::infer_tiers(&item, &pack);
    let opts = QueryOptions {
        pseudo: true,
        ..Default::default()
    };
    PanelSession::new(text, item, tiers, opts, "Test League".into()).expect("session")
}

#[test]
fn pm2_open_plan_by_item_kind() {
    let pack = testpack::mini_pack();
    let item = |n: &str| parse(&fixture(n), &pack).unwrap();
    let u = open_plan(&item("unique_amulet"), Realm::Intl, None);
    assert!(u.search && !u.exchange);
    assert!(
        matches!(u.ninja, Some(NinjaRequest::Items { ref kind, .. }) if kind == "UniqueAccessories")
    );
    let c = open_plan(&item("currency_stack"), Realm::Intl, Some("Currency"));
    assert!(!c.search && !c.exchange);
    assert!(matches!(c.ninja, Some(NinjaRequest::Exchange { ref kind, .. }) if kind == "Currency"));
    let r = open_plan(&item("rare_ring"), Realm::Intl, None);
    assert_eq!(r, OpenPlan::default(), "a rare waits for Search");
    let ctw = open_plan(&item("currency_stack"), Realm::Tw, Some("Currency"));
    assert!(ctw.exchange && ctw.ninja.is_none() && !ctw.search);
    let utw = open_plan(&item("unique_amulet"), Realm::Tw, None);
    assert!(utw.search && utw.ninja.is_none());
}

#[test]
fn pm3_pm4_toggles_and_bounds_send_nothing_and_are_sent_as_shown() {
    let mut s = session("rare_ring");
    let m = s.model().clone();
    assert!(!m.rows.is_empty() && !m.pseudo.is_empty());
    let acc = m.rows.iter().find(|r| r.index == 2).unwrap();
    assert!(
        // B11 (deliberate update): 35 at 10% is 32
        acc.checked && acc.min == Some(32.0),
        "Q6 default bounds: {acc:?}"
    );
    let link0 = m.trade_link.clone();
    assert_eq!(s.apply(&PanelAction::Toggle(2)), PanelEffect::Nothing);
    assert!(
        !s.model()
            .rows
            .iter()
            .find(|r| r.index == 2)
            .unwrap()
            .checked
    );
    assert!(!s.body().contains("803737631"), "toggled off at once");
    assert_ne!(s.model().trade_link, link0, "Trade link follows");
    assert_eq!(s.apply(&PanelAction::Toggle(2)), PanelEffect::Nothing);
    assert_eq!(
        s.apply(&PanelAction::SetBound {
            index: 2,
            min: Some(33.0),
            max: None
        }),
        PanelEffect::Nothing
    );
    assert!(
        s.body()
            .contains(r#"{"id":"explicit.stat_803737631","value":{"min":33}}"#),
        "{}",
        s.body()
    );
    assert_eq!(
        s.apply(&PanelAction::Step { index: 2, up: true }),
        PanelEffect::Nothing
    );
    assert!(s.body().contains(r#""value":{"min":34}"#), "{}", s.body());
    assert_eq!(s.model().request_preview, s.body());
    let e = s.apply(&PanelAction::Search);
    assert_eq!(
        e,
        PanelEffect::Search {
            league: "Test League".into(),
            body: s.body()
        }
    );
    assert!(
        matches!(s.apply(&PanelAction::Trade), PanelEffect::Open(ref u) if u.starts_with("https://www.pathofexile.com/trade2/search/poe2/Test%20League?q="))
    );
}

#[test]
fn rp1_trade_uses_k2_once_a_search_id_exists() {
    let mut s = session("rare_ring");
    s.set_search_id("Qx".into());
    assert_eq!(
        s.apply(&PanelAction::Trade),
        PanelEffect::Open("https://www.pathofexile.com/trade2/search/poe2/Test%20League/Qx".into())
    );
    assert_eq!(s.apply(&PanelAction::Report), PanelEffect::Report);
    assert_eq!(s.apply(&PanelAction::Close), PanelEffect::Close);
}

#[test]
fn pm6_rate_states_and_pm7_error_texts() {
    assert_eq!(RateState::Idle.countdown_s(0), None);
    assert_eq!(
        RateState::Waiting {
            deadline_ms: 10_500
        }
        .countdown_s(5_000),
        Some(6)
    );
    assert_eq!(
        RateState::Blocked { until_ms: 130_000 }.countdown_s(10_000),
        Some(120)
    );
    let mut s = session("rare_ring");
    s.set_rate(RateState::Waiting { deadline_ms: 9 });
    assert_eq!(s.model().rate, RateState::Waiting { deadline_ms: 9 });
    let texts = [
        ErrorState::NoDataPack("cargo run -p appraiser-datagen".into()),
        ErrorState::Unsupported("needs the English name".into()),
        ErrorState::Challenge {
            message: "challenge".into(),
            link: "https://www.pathofexile.com/trade2".into(),
        },
        ErrorState::InvalidLimit("3 invalid requests".into()),
        ErrorState::Network("connection refused".into()),
    ];
    for e in &texts {
        assert!(!e.text().is_empty(), "{e:?}");
    }
    assert!(texts[0].text().contains("appraiser-datagen"));
    assert!(
        texts[2]
            .text()
            .contains("https://www.pathofexile.com/trade2")
            && texts[2].text().contains("browser")
    );
    s.set_error(Some(texts[4].clone()));
    assert_eq!(s.model().error, Some(texts[4].clone()));
    s.push_price(PriceBlock {
        kind: PriceKind::Listings,
        // F1 (deliberate update): price lines are messages
        lines: vec![appraiser_core::msg::Msg::new("price.currency_plain")
            .p("currency", "exalted")
            .p("count", 3)
            .p("lowest", 1)],
    });
    assert_eq!(s.model().prices.len(), 1);
}

#[test]
fn rp2_rp3_rp4_report_link() {
    let mut req = json!({"query":{"status":{"option":"securable"},"filters":{"trade_filters":{"filters":{"account":{"input":"someone"}}}},"Session_Token":"x","stats":[{"type":"and","filters":[{"id":"explicit.stat_1","value":{"min":1}}]}]},"sort":{"price":"asc"}});
    redact(&mut req);
    let s = req.to_string();
    assert!(
        !s.contains("account") && !s.contains("Session_Token") && s.contains("explicit.stat_1"),
        "{s}"
    );
    let text = "Item Class: Rings\nRarity: Rare\nX\nY\n--------\n+5 to Strength\n--------\nNote: ~b/o 5 exalted\n";
    assert!(!strip_note(text).contains("Note:"));
    let url = report_url("0.1.0", "intl", "en", text, &req);
    assert!(
        url.starts_with("https://github.com/liyoclaw1242/poe2-harness/issues/new?title="),
        "{url}"
    );
    let decoded =
        appraiser_core::link::percent_decode(url.split("&body=").nth(1).unwrap()).unwrap();
    for part in ["0.1.0", "intl", "en", "+5 to Strength", "explicit.stat_1"] {
        assert!(decoded.contains(part), "{part} in body");
    }
    assert!(!decoded.contains("Note:") && !decoded.contains("someone"));
    let long = "Item Class: Rings\nRarity: Rare\n".to_string() + &"+5 to Strength\n".repeat(2_000);
    let u2 = report_url("0.1.0", "intl", "en", &long, &req);
    assert!(u2.len() <= MAX_URL_LEN, "{}", u2.len());
    assert!(
        appraiser_core::link::percent_decode(u2.split("&body=").nth(1).unwrap())
            .unwrap()
            .contains(CUT_MARKER)
    );
}

#[test]
fn rp5_opener_allows_only_known_urls() {
    for ok in [
        "https://www.pathofexile.com/trade2/search/poe2/Standard?q=%7B%7D",
        "https://pathofexile.tw/trade2/exchange/poe2/x",
        "https://poe.ninja/poe2/economy",
        "https://github.com/liyoclaw1242/poe2-harness/issues/new?title=a&body=b",
    ] {
        assert!(url_openable(ok), "{ok}");
    }
    for bad in [
        "http://www.pathofexile.com/",
        "https://evil.example/",
        "https://www.pathofexile.com.evil.example/",
        "https://www.pathofexile.com:8443/",
        "https://github.com/someone/else/issues/new",
        "https://github.com/liyoclaw1242/poe2-harness/pulls",
        "file:///C:/Windows/System32/calc.exe",
        "javascript:alert(1)",
    ] {
        assert!(!url_openable(bad), "{bad}");
    }
    let userinfo = format!("https://user{}www.pathofexile.com/", '@');
    assert!(!url_openable(&userinfo), "user info refused");
}

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("shell-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn st1_st2_st3_settings_file() {
    let d = tmp("settings");
    let l = load(&d);
    assert_eq!(l.settings, Settings::default());
    assert!(l.warnings.is_empty());
    let s = &l.settings;
    assert_eq!(
        (
            s.realm.as_str(),
            s.status.as_str(),
            s.tolerance,
            s.pseudo,
            s.hotkey.as_str()
        ),
        // B5-1 (deliberate update): the default price-check hotkey is Ctrl+F2
        ("intl", "securable", 10, true, "Ctrl+F2")
    );
    assert!(s.leagues.is_empty());
    let mut s2 = Settings::default();
    s2.leagues.insert("intl".into(), "Standard".into());
    s2.extra.insert("future_key".into(), json!(42));
    save(&d, &s2).unwrap();
    let names: Vec<String> = std::fs::read_dir(&d)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        vec![SETTINGS_FILE.to_string()],
        "no temporary file left"
    );
    let back = load(&d).settings;
    assert_eq!(
        back.leagues.get("intl").map(String::as_str),
        Some("Standard")
    );
    assert_eq!(
        back.extra.get("future_key"),
        Some(&json!(42)),
        "unknown keys kept"
    );
    std::fs::write(d.join(SETTINGS_FILE), "{ not json").unwrap();
    let bad = load(&d);
    assert_eq!(bad.settings, Settings::default());
    assert_eq!(bad.warnings.len(), 1);
    assert!(std::fs::read_dir(&d).unwrap().count() >= 1);
    assert!(
        !d.join(SETTINGS_FILE).exists()
            || std::fs::read_to_string(d.join(SETTINGS_FILE)).unwrap() != "{ not json",
        "bad file renamed aside, not left in place"
    );
    assert!(
        std::fs::read_dir(&d).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains("bad")),
        "kept aside"
    );
    let mut vars = HashMap::new();
    vars.insert(
        "APPDATA".to_string(),
        "C:\\Users\\x\\AppData\\Roaming".to_string(),
    );
    vars.insert("HOME".to_string(), "/home/x".to_string());
    assert!(config_dir(&vars).unwrap().ends_with(APP_DIR));
}

#[test]
fn st4_hotkey_rules() {
    assert_eq!(
        parse_hotkey("Ctrl+D").unwrap(),
        appraiser_shell::platform::Hotkey {
            ctrl: true,
            alt: false,
            shift: false,
            key: "D".into()
        }
    );
    assert!(parse_hotkey("Ctrl+Shift+F5").is_ok());
    for bad in [
        "D",
        "Ctrl",
        "Ctrl+Alt",
        "Ctrl+C",
        "ctrl+v",
        "Ctrl+Alt+C",
        "Alt+F4",
        "Alt+Tab",
        "Ctrl+Enter",
        "Ctrl+X",
        "Ctrl+A",
        "Ctrl+F",
        "",
    ] {
        assert!(parse_hotkey(bad).is_err(), "{bad}");
    }
    let d = tmp("hotkey");
    let s = Settings {
        hotkey: "Ctrl+C".into(),
        ..Settings::default()
    };
    save(&d, &s).unwrap();
    let l = load(&d);
    // B5-1 (deliberate update)
    assert_eq!(l.hotkey.to_string(), "Ctrl+F2", "falls back to the default");
    assert!(
        l.warnings.iter().any(|w| w.contains("Ctrl+C")),
        "{:?}",
        l.warnings
    );
}

#[test]
fn ui14_data_dir_lookup_order() {
    let exe = Path::new("/app");
    let yes = |_: &Path| true;
    let no = |_: &Path| false;
    let cli = Path::new("/cli");
    let env = std::ffi::OsStr::new("/env");
    let co = Path::new("/checkout");
    assert_eq!(
        datadir::resolve(Some(cli), Some(exe), Some(env), Some(co), &yes),
        Some(cli.to_path_buf())
    );
    assert_eq!(
        datadir::resolve(None, Some(exe), Some(env), Some(co), &yes),
        Some(exe.join("data"))
    );
    assert_eq!(
        datadir::resolve(None, Some(exe), Some(env), Some(co), &no),
        Some(PathBuf::from("/env"))
    );
    assert_eq!(
        datadir::resolve(None, None, None, Some(co), &no),
        Some(co.to_path_buf())
    );
}
