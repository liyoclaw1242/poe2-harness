//! Loop round 2 (section (m)), T2 and T3: the flows whose views the JavaScript tests render with
//! `render.js` and search, in both languages. Each exported file carries the view, the texts and
//! controls that must appear (computed here from the i18n tables), and the texts that must not.
//! The T3 walk files carry the request bodies the panel can send.

#![allow(dead_code)]

use crate::f1_views::*;
use appraiser_app::bridge;
use appraiser_app::AppState;
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_shell::fake::FakePlatform;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const UNKNOWN_RARE: &str = "Item Class: Brand New Things\nRarity: Rare\nOdd Thing\nNovel Base\n--------\nItem Level: 70\n--------\n+11 to Strength\n+52 to maximum Life\n";
pub const UNKNOWN_NORMAL: &str =
    "Item Class: Brand New Things\nRarity: Normal\nNovel Base\n--------\nItem Level: 33\n";
pub const MOSTLY_UNKNOWN: &str = "Item Class: Rings\nRarity: Rare\nGloom Loop\nSapphire Ring\n--------\nItem Level: 79\n--------\n+11 to Strength\nGrants a brand new effect\nAnother unknown power of 5\nYet another 12% novelty\n";
pub const FLAVOUR_UNIQUE: &str = "Item Class: Rings\nRarity: Unique\nTest Band\nSapphire Ring\n--------\nItem Level: 70\n--------\n+24% to Cold Resistance (implicit)\n--------\n+52 to maximum Life\n--------\nA ring of old\nforged in the dark\nby hands unknown\nfor none to hold\n";
pub const RARE: &str = "Item Class: Rings\nRarity: Rare\nSynth Loop\nSapphire Ring\n--------\nItem Level: 80\n--------\n+24% to Cold Resistance (implicit)\n--------\n+11 to Strength\n";

pub const RELEASES: &str = "https://github.com/liyoclaw1242/poe2-harness/releases";

fn http(name: &str) -> String {
    std::fs::read_to_string(crate_dir().join("../../tests/fixtures/http").join(name)).unwrap()
}

fn tw_trade(name: &str, lang: &str, m: &MockServer) -> AppState {
    app_in(
        name,
        lang,
        "tw",
        Some(TW_L),
        &["tw"],
        real_transport(),
        Some(m.url()),
        FakePlatform::default(),
    )
}

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn table(lang: &str) -> BTreeMap<String, String> {
    let p = crate_dir().join("i18n").join(format!("{lang}.json"));
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// A table text with its placeholders filled; a value `@key` is that key's text (as `Msg::k`).
pub fn r(t: &BTreeMap<String, String>, key: &str, params: &[(&str, String)]) -> String {
    let mut s = t.get(key).unwrap_or_else(|| panic!("no key {key}")).clone();
    for (k, v) in params {
        let v = match v.strip_prefix('@') {
            Some(k2) => t[k2].clone(),
            None => v.clone(),
        };
        s = s.replace(&format!("{{{k}}}"), &v);
    }
    s
}

/// `YYYY-MM-DD` (UTC) of a time in milliseconds, as the tray writes list dates.
pub fn ymd(ms: u64) -> String {
    let days = (ms / 86_400_000) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn offline(name: &str, lang: &str) -> AppState {
    app_in(
        name,
        lang,
        "intl",
        Some(L),
        &["intl"],
        no_net(),
        None,
        FakePlatform::default(),
    )
}

fn with_trade(name: &str, lang: &str, m: &MockServer) -> AppState {
    app_in(
        name,
        lang,
        "intl",
        Some(L),
        &["intl"],
        real_transport(),
        Some(m.url()),
        FakePlatform::default(),
    )
}

/// One "shown" check: where the view goes (`panel`, `settings`, `menu`), the view, the texts
/// that must be in the rendered tree, the texts that must not, and the controls.
pub struct Shown {
    pub name: String,
    pub gate: &'static str,
    pub kind: &'static str,
    pub view: Value,
    pub texts: Vec<String>,
    pub absent: Vec<String>,
    pub actions: Vec<Value>,
}

fn panel(name: &str, gate: &'static str, a: &AppState) -> Shown {
    Shown {
        name: name.into(),
        gate,
        kind: "panel",
        view: bridge::get_view(a),
        texts: Vec::new(),
        absent: Vec::new(),
        actions: Vec::new(),
    }
}

fn search_ok(total: usize) -> String {
    let ids: Vec<String> = (0..total).map(|i| format!("\"id{i}\"")).collect();
    format!(
        r#"{{"id":"Q1","result":[{}],"total":{total}}}"#,
        ids.join(",")
    )
}

/// Ten fetched entries, three of them unreadable.
fn fetch_with_bad() -> String {
    let mut e: Vec<String> = (0..7)
        .map(|i| format!(r#"{{"id":"id{i}","listing":{{"price":{{"amount":{},"currency":"exalted"}},"indexed":"2026-11-30T10:00:00Z"}}}}"#, i + 1))
        .collect();
    e.push("\"junk\"".into());
    e.push("7".into());
    e.push("[1]".into());
    format!(r#"{{"result":[{}]}}"#, e.join(","))
}

/// Every T2 flow in one language.
pub fn shown(lang: &str) -> Vec<Shown> {
    let t = table(lang);
    let mut out = Vec::new();

    // UC1, UC2, UC4
    let mut a = offline(&format!("r2-uc-{lang}"), lang);
    a.open_text(UNKNOWN_RARE).unwrap();
    let mut s = panel("uc_rare", "UC1 UC2 UC4", &a);
    s.texts = vec![
        r(
            &t,
            "search.category_unknown",
            &[("class", "Brand New Things".into())],
        ),
        r(
            &t,
            "note.unknown_class",
            &[("class", "Brand New Things".into())],
        ),
        r(&t, "tier.unknown_class", &[]),
        r(&t, "search.base_toggle", &[]),
    ];
    s.actions = vec![json!({"action": "set_base", "on": true})];
    out.push(s);
    bridge::act(&mut a, json!({"action": "set_base", "on": true})).unwrap();
    let mut s = panel("uc_rare_base", "UC2", &a);
    s.texts = vec![r(&t, "search.base_type", &[("base", "Novel Base".into())])];
    s.actions = vec![json!({"action": "set_base", "on": false})];
    out.push(s);
    let mut a = offline(&format!("r2-ucn-{lang}"), lang);
    a.open_text(UNKNOWN_NORMAL).unwrap();
    let mut s = panel("uc_normal", "UC3", &a);
    s.texts = vec![
        r(&t, "search.base_type", &[("base", "Novel Base".into())]),
        // (n) deliberate update: the item-level row of round 3 states it
        r(
            &t,
            "il.own",
            &[("min", "33".into()), ("level", "33".into())],
        ),
        r(
            &t,
            "search.category_unknown",
            &[("class", "Brand New Things".into())],
        ),
    ];
    out.push(s);

    // UL1, UL2: the counts, the patch-day note with the list ages, the button
    let mut a = offline(&format!("r2-ul-{lang}"), lang);
    a.open_text(MOSTLY_UNKNOWN).unwrap();
    let today = ymd(appraiser_net::Clock::now_ms(&appraiser_net::SystemClock));
    let mut s = panel("ul_rare", "UL1 UL2", &a);
    s.texts = vec![
        r(
            &t,
            "ul.understood",
            &[("understood", "1".into()), ("total", "4".into())],
        ),
        r(&t, "ul.patch_day", &[]),
        r(
            &t,
            "ul.age_fetched",
            &[("list", "@list.stats".into()), ("date", today.clone())],
        ),
        // the test cache holds no item list: said so, not hidden
        r(&t, "ul.age_none", &[("list", "@list.items".into())]),
        r(
            &t,
            "ul.age_fetched",
            &[("list", "@list.static".into()), ("date", today.clone())],
        ),
        r(&t, "btn.update_lists", &[]),
    ];
    s.actions = vec![json!({"action": "refresh_data", "realm": "intl"})];
    out.push(s);
    // the same item with lists only from the pack
    let mut a = app_in(
        &format!("r2-ulpack-{lang}"),
        lang,
        "intl",
        Some(L),
        &[],
        no_net(),
        None,
        FakePlatform::default(),
    );
    if a.open_text(MOSTLY_UNKNOWN).is_ok() {
        let mut s = panel("ul_rare_pack", "UL2", &a);
        s.texts = vec![r(
            &t,
            "ul.age_pack",
            &[("list", "@list.stats".into()), ("date", "x".into())],
        )];
        out.push(s);
    }
    let mut a = offline(&format!("r2-ulu-{lang}"), lang);
    a.open_text(FLAVOUR_UNIQUE).unwrap();
    let mut s = panel("ul_unique_flavour", "UL2", &a);
    s.absent = vec![r(&t, "ul.patch_day", &[]), r(&t, "btn.update_lists", &[])];
    out.push(s);

    // TD3: unreadable listings counted
    let m = MockServer::start(|r, _| {
        if r.method == "POST" {
            MockResponse::json(200, &search_ok(10))
        } else {
            MockResponse::json(200, &fetch_with_bad())
        }
    });
    let mut a = with_trade(&format!("r2-td3-{lang}"), lang, &m);
    a.open_text(RARE).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    let mut s = panel("td_unreadable", "TD3", &a);
    s.texts = vec![r(
        &t,
        "td.unreadable",
        &[("skipped", "3".into()), ("all", "10".into())],
    )];
    out.push(s);

    // SC1, SC4: a fetch in a form this version does not read
    let m = MockServer::start(|r, _| {
        if r.method == "POST" {
            MockResponse::json(200, &search_ok(2))
        } else {
            MockResponse::json(200, r#"{"results":[{"listing":{}}]}"#)
        }
    });
    let mut a = with_trade(&format!("r2-sc-{lang}"), lang, &m);
    a.open_text(RARE).unwrap();
    let rows = bridge::get_view(&a)["rows"].clone();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    let mut s = panel("sc_fetch", "SC1", &a);
    assert_eq!(s.view["rows"], rows, "the filters stay as they are");
    s.texts = vec![r(&t, "err.site_changed", &[("what", "@what.fetch".into())])];
    s.actions = vec![
        json!({"action": "trade"}),
        json!({"action": "copy_link"}),
        json!({"action": "report"}),
    ];
    out.push(s);

    // SC5: three in a row
    let m = MockServer::start(|_, _| MockResponse::json(200, r#"{"surprise":1}"#));
    let mut a = with_trade(&format!("r2-sc5-{lang}"), lang, &m);
    a.open_text(RARE).unwrap();
    for st in ["online", "any", "available"] {
        bridge::act(&mut a, json!({"action": "set_status", "status": st})).unwrap();
        bridge::act(&mut a, json!({"action": "search"})).unwrap();
        settle(&mut a);
    }
    let mut s = panel("sc_newer", "SC5", &a);
    s.texts = vec![
        r(&t, "err.site_changed", &[("what", "@what.search".into())]),
        r(&t, "sc.newer_version", &[("url", RELEASES.into())]),
    ];
    out.push(s);

    // LG4
    let m = MockServer::start(|_, _| {
        MockResponse::json(
            400,
            r#"{"error":{"code":2,"message":"Unknown league (synthetic)"}}"#,
        )
    });
    let mut a = with_trade(&format!("r2-lg4-{lang}"), lang, &m);
    a.open_text(RARE).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    let mut s = panel("lg4_unknown", "LG4", &a);
    s.texts = vec![r(&t, "err.unknown_league", &[("league", L.into())])];
    out.push(s);

    // JS1: the result says what the job sent
    let m = MockServer::start(|r, _| {
        if r.method == "POST" {
            std::thread::sleep(Duration::from_millis(400));
            MockResponse::json(200, &search_ok(1))
        } else {
            MockResponse::json(
                200,
                r#"{"result":[{"id":"id0","listing":{"price":{"amount":1,"currency":"exalted"}}}]}"#,
            )
        }
    });
    let mut a = with_trade(&format!("r2-js1-{lang}"), lang, &m);
    a.open_text(RARE).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    bridge::act(&mut a, json!({"action": "set_status", "status": "any"})).unwrap();
    settle(&mut a);
    let mut s = panel("js1_first", "JS1", &a);
    s.texts = vec![r(
        &t,
        "price.searched_as",
        &[("status", "@opt.status.securable".into())],
    )];
    s.absent = vec![r(
        &t,
        "price.searched_as",
        &[("status", "@opt.status.any".into())],
    )];
    out.push(s);
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    let mut s = panel("js1_second", "JS1", &a);
    s.texts = vec![r(
        &t,
        "price.searched_as",
        &[("status", "@opt.status.any".into())],
    )];
    out.push(s);

    // JS2: the exchange block names the status its request was sent with
    let m = MockServer::start(|_, _| MockResponse::json(200, &http("exchange_array.json")));
    let mut a = tw_trade(&format!("r2-js2x-{lang}"), lang, &m);
    a.open_text(&zh_text("currency_stack")).unwrap();
    settle(&mut a);
    let mut s = panel("js2_exchange", "JS2", &a);
    s.texts = vec![r(
        &t,
        "price.exchange_status",
        &[("status", "@opt.status.any".into())],
    )];
    out.push(s);

    // JS2: the converted block says the unit it is shown in
    let trade = MockServer::start(|r, _| {
        if r.method == "POST" {
            MockResponse::json(200, &search_ok(2))
        } else {
            MockResponse::json(
                200,
                r#"{"result":[{"id":"id0","listing":{"price":{"amount":1,"currency":"divine"}}},{"id":"id1","listing":{"price":{"amount":2,"currency":"divine"}}}]}"#,
            )
        }
    });
    let ninja =
        MockServer::start(|_, _| MockResponse::json(200, &http("ninja/exchange_currency.json")));
    let mut a = app_with_ninja_for_test(
        &format!("r2-js2c-{lang}"),
        lang,
        Some(trade.url()),
        Some(ninja.url()),
    );
    a.open_text(RARE).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    let mut s = panel("js2_converted", "JS2", &a);
    s.texts = vec![r(&t, "price.shown_in", &[("unit", "@unit.exalted".into())])];
    out.push(s);
    // the unit toggle re-renders by design, and the line says the new unit
    bridge::act(
        &mut a,
        json!({"action": "set_display_currency", "currency": "divine"}),
    )
    .unwrap();
    let mut s = panel("js2_converted_divine", "JS2", &a);
    s.texts = vec![r(&t, "price.shown_in", &[("unit", "@unit.divine".into())])];
    out.push(s);

    // SC4: an unreadable exchange body fails its own block with the site-changed wording
    let m = MockServer::start(|_, _| MockResponse::json(200, "nonsense, not JSON"));
    let mut a = tw_trade(&format!("r2-sc4x-{lang}"), lang, &m);
    a.open_text(&zh_text("currency_stack")).unwrap();
    settle(&mut a);
    let mut s = panel("sc4_exchange", "SC4", &a);
    s.texts = vec![r(
        &t,
        "price.site_changed",
        &[("what", "@what.exchange".into())],
    )];
    out.push(s);
    // SC4: an unreadable poe.ninja body does not hide the trade listings
    let trade = MockServer::start(|r, _| {
        if r.method == "POST" {
            MockResponse::json(200, &search_ok(1))
        } else {
            MockResponse::json(
                200,
                r#"{"result":[{"id":"id0","listing":{"price":{"amount":3,"currency":"exalted"}}}]}"#,
            )
        }
    });
    let ninja = MockServer::start(|_, _| MockResponse::json(200, "not json at all"));
    let mut a = app_with_ninja_for_test(
        &format!("r2-sc4n-{lang}"),
        lang,
        Some(trade.url()),
        Some(ninja.url()),
    );
    a.open_text(UNIQUE).unwrap();
    settle(&mut a);
    let mut s = panel("sc4_ninja", "SC4", &a);
    s.texts = vec![
        r(&t, "price.site_changed", &[("what", "@what.ninja".into())]),
        r(
            &t,
            "price.fetched",
            &[("fetched", "1".into()), ("total", "1".into())],
        ),
    ];
    out.push(s);

    // LG1, LG2: the league list could not be fetched; a typed league
    let m = MockServer::start(|_, _| MockResponse::json(500, "{}"));
    let mut a = app_in(
        &format!("r2-lg1-{lang}"),
        lang,
        "intl",
        None,
        &["intl"],
        real_transport(),
        Some(m.url()),
        FakePlatform::default(),
    );
    a.refresh_leagues();
    settle(&mut a);
    out.push(Shown {
        name: "lg1_settings".into(),
        gate: "LG1 LG2",
        kind: "settings",
        view: bridge::get_settings(&a),
        texts: vec![
            r(
                &t,
                "lg.fetch_failed",
                &[("reason", "@lg.reason.server".into())],
            ),
            r(&t, "set.league_typed", &[]),
            r(&t, "help.league_typed", &[]),
        ],
        absent: Vec::new(),
        actions: Vec::new(),
    });

    // UL3: the Data line in the settings window and the menu; UL4: Update the lists in the menu
    let mut a = offline(&format!("r2-ul3-{lang}"), lang);
    let line = r(
        &t,
        "data.line",
        &[
            ("pack_date", "x".into()),
            ("commit", "00000000".into()),
            ("intl", today.clone()),
            ("tw", "@data.not_refreshed".into()),
        ],
    );
    out.push(Shown {
        name: "ul3_settings".into(),
        gate: "UL3",
        kind: "settings",
        view: bridge::get_settings(&a),
        texts: vec![line.clone()],
        absent: Vec::new(),
        actions: Vec::new(),
    });
    let menu = a.open_menu()["menu"].clone();
    out.push(Shown {
        name: "ul3_menu".into(),
        gate: "UL3 UL4",
        kind: "menu",
        view: menu,
        texts: vec![line, r(&t, "menu.update_lists", &[])],
        absent: Vec::new(),
        actions: vec![json!({"action": "refresh_data", "realm": "intl"})],
    });
    out
}

/// T3: the panel states every leaf of every request it can send; the walk runs in Node over the
/// rendered tree. (name, view, item-search body, exchange body or null).
pub fn walks(lang: &str) -> Vec<(String, Value, Value, Value)> {
    let mut out = Vec::new();
    let mut push = |name: String, a: &AppState| {
        let m = a.panel().expect("panel");
        if m.request_preview.is_empty() {
            return;
        }
        let mut view = bridge::get_view(a);
        // the class the category line names (the walk ties the category id to it)
        view["_walk_class"] = json!(m.class_text);
        out.push((
            name,
            view,
            serde_json::from_str(&m.request_preview).unwrap(),
            a.exchange_request().unwrap_or(Value::Null),
        ));
    };
    let fixtures = [
        "rare_ring",
        "rare_body_armour",
        "rare_weapon",
        "magic_wand",
        "normal_base",
        "unique_amulet",
        "unique_unidentified",
        "rare_desecrated",
        "jewel",
        "gem",
        "waystone",
        "advanced_rare",
    ];
    let mut a = offline(&format!("r2-walk-{lang}"), lang);
    for f in fixtures {
        if a.open_text(&item_text(f)).is_ok() {
            push(f.to_string(), &a);
            for act in [
                json!({"action": "set_base", "on": true}),
                json!({"action": "set_status", "status": "online"}),
                json!({"action": "set_price_currency", "currency": "divine"}),
                json!({"action": "set_rarity", "rarity": "nonunique"}),
            ] {
                if bridge::act(&mut a, act.clone()).is_ok() {
                    push(format!("{f}+{}", act["action"].as_str().unwrap()), &a);
                }
            }
        }
    }
    for (n, text) in [
        ("unknown_rare", UNKNOWN_RARE),
        ("unknown_normal", UNKNOWN_NORMAL),
        ("mostly_unknown", MOSTLY_UNKNOWN),
    ] {
        a.open_text(text).unwrap();
        push(n.into(), &a);
        if bridge::act(&mut a, json!({"action": "set_base", "on": true})).is_ok() {
            push(format!("{n}+base"), &a);
        }
    }
    let mut tw = app_in(
        &format!("r2-walktw-{lang}"),
        lang,
        "tw",
        Some(TW_L),
        &["tw"],
        no_net(),
        None,
        FakePlatform::default(),
    );
    for f in ["rare_ring", "magic_wand", "currency_stack", "unique_amulet"] {
        if tw.open_text(&zh_text(f)).is_ok() {
            push(format!("zh/{f}"), &tw);
        }
    }
    out
}

/// Writes the T2 and T3 files for the Node tests.
pub fn export(dir: &Path) -> usize {
    let d = dir.join("r2");
    std::fs::create_dir_all(&d).unwrap();
    let mut n = 0;
    for lang in LANGS {
        for s in shown(lang) {
            let v = json!({
                "name": s.name, "gate": s.gate, "lang": lang, "kind": s.kind, "view": s.view,
                "texts": s.texts, "absent": s.absent, "actions": s.actions,
            });
            std::fs::write(
                d.join(format!("shown.{}.{lang}.json", s.name)),
                v.to_string(),
            )
            .unwrap();
            n += 1;
        }
        for (name, view, body, exchange) in walks(lang) {
            let v = json!({"name": name, "lang": lang, "view": view, "body": body, "exchange": exchange});
            let file = name.replace(['/', '+'], "_");
            std::fs::write(d.join(format!("walk.{file}.{lang}.json")), v.to_string()).unwrap();
            n += 1;
        }
    }
    n
}
