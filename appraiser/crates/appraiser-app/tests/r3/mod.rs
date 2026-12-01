//! Loop round 3 (section (n)), T2 and T3: flows whose views `ui-tests/round3.test.js` renders with
//! `render.js`, in both languages, and the walk files over every new request shape.

#![allow(dead_code)]

use crate::f1_views::*;
use appraiser_app::bridge;
use appraiser_app::AppState;
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_shell::fake::FakePlatform;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn table(lang: &str) -> BTreeMap<String, String> {
    let p = crate_dir().join("i18n").join(format!("{lang}.json"));
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// A table text with its placeholders filled; `@key` is that key's text.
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

pub fn offline(name: &str, lang: &str) -> AppState {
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

pub fn with_trade(name: &str, lang: &str, m: &MockServer) -> AppState {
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

/// ISO 8601 (UTC) of a Unix time in seconds.
pub fn iso(t: i64) -> String {
    let days = t.div_euclid(86_400);
    let secs = t.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

pub struct Shown {
    pub name: String,
    pub gate: &'static str,
    pub view: Value,
    pub texts: Vec<String>,
    pub absent: Vec<String>,
    pub actions: Vec<Value>,
}

fn shown_of(name: &str, gate: &'static str, a: &AppState) -> Shown {
    Shown {
        name: name.into(),
        gate,
        view: bridge::get_view(a),
        texts: Vec::new(),
        absent: Vec::new(),
        actions: Vec::new(),
    }
}

/// The rare weapon at item level 100 (the test pack rolls nothing on its base, so no cap).
pub fn weapon_at_100() -> String {
    item_text("rare_weapon").replace("Item Level: 79", "Item Level: 100")
}

/// The rare ring at item level 100, above its base's cap in the test pack.
pub fn ring_at_100() -> String {
    item_text("rare_ring").replace("Item Level: 79", "Item Level: 100")
}

pub fn shown(lang: &str) -> Vec<Shown> {
    let t = table(lang);
    let mut out = Vec::new();
    // PF1, PF3, CQ1–CQ3, C2: the block, collapsed to one line while nothing is ticked
    let mut a = offline(&format!("r3-pf-{lang}"), lang);
    a.open_text(&item_text("rare_weapon")).unwrap();
    let mut s = shown_of("pf_rows", "PF1 PF3 CQ1 CQ2 CQ3 C2", &a);
    s.texts = vec![
        r(&t, "filters.summary_none", &[]),
        r(&t, "pf.heading", &[]),
        r(&t, "filter.pdps", &[]),
        r(&t, "filter.aps", &[]),
        r(&t, "filter.quality", &[]),
        r(&t, "filter.sockets", &[]),
        r(&t, "filter.ilvl", &[]),
        r(&t, "filter.corrupted", &[]),
        r(&t, "opt.corrupted.any", &[]),
    ];
    s.absent = vec![r(&t, "filter.ar", &[])];
    s.actions = vec![
        json!({"action": "set_filter", "name": "pdps", "on": true}),
        json!({"action": "set_filter", "name": "quality", "on": true}),
        json!({"action": "set_filter", "name": "sockets", "on": true}),
        json!({"action": "set_filter", "name": "ilvl", "on": true}),
    ];
    out.push(s);
    bridge::act(
        &mut a,
        json!({"action": "set_filter", "name": "pdps", "on": true}),
    )
    .unwrap();
    let mut s = shown_of("pf_ticked", "PF2 C2", &a);
    s.texts = vec![r(&t, "filters.summary", &[("count", "1".into())])];
    s.absent = vec![r(&t, "filters.summary_none", &[])];
    s.actions = vec![json!({"action": "set_filter", "name": "pdps", "on": false})];
    out.push(s);
    // IL3: the capped row says what it did
    let mut a = offline(&format!("r3-il-{lang}"), lang);
    a.open_text(&ring_at_100()).unwrap();
    bridge::act(
        &mut a,
        json!({"action": "set_filter", "name": "ilvl", "on": true}),
    )
    .unwrap();
    let cap = a
        .panel()
        .unwrap()
        .search_options
        .filters
        .as_ref()
        .unwrap()
        .ilvl_cap
        .expect("a cap");
    let mut s = shown_of("il_capped", "IL1 IL2 IL3", &a);
    s.texts = vec![r(
        &t,
        "il.capped",
        &[
            ("min", cap.to_string()),
            ("level", "100".into()),
            ("cap", cap.to_string()),
        ],
    )];
    out.push(s);
    // CQ4: the hint on a corrupted item
    let mut a = offline(&format!("r3-cq4-{lang}"), lang);
    a.open_text(
        &item_text("rare_weapon").replace("Item Level: 79", "Item Level: 79\n--------\nCorrupted"),
    )
    .unwrap();
    let mut s = shown_of("cq4_hint", "CQ4", &a);
    s.texts = vec![r(&t, "cq.sockets_hint", &[])];
    out.push(s);
    // AG1, AG2: the age of each listing, and the oldest and newest
    let now = appraiser_net::Clock::now_ms(&appraiser_net::SystemClock) as i64 / 1000;
    let fetch = format!(
        r#"{{"result":[{{"id":"listing-id-aaa","listing":{{"price":{{"amount":1,"currency":"exalted"}},"indexed":"{}","whisper":"@secret_seller hi","account":{{"name":"secret_seller","lastCharacterName":"SecretChar"}}}}}},{{"id":"listing-id-bbb","listing":{{"price":{{"amount":2,"currency":"exalted"}},"indexed":"{}","account":{{"name":"secret_seller"}}}}}},{{"id":"listing-id-ccc","listing":{{"price":{{"amount":3,"currency":"exalted"}}}}}},{{"id":"listing-id-ddd","listing":{{"price":{{"amount":4,"currency":"exalted"}},"indexed":"{}"}}}}]}}"#,
        iso(now - 3 * 3600 - 60),
        iso(now - 2 * 86_400 - 60),
        // a time in the future (clock skew): "just now"
        iso(now + 600)
    );
    let m = MockServer::start(move |r, _| {
        if r.method == "POST" {
            MockResponse::json(
                200,
                r#"{"id":"Q","result":["listing-id-aaa","listing-id-bbb","listing-id-ccc","listing-id-ddd"],"total":4}"#,
            )
        } else {
            MockResponse::json(200, &fetch)
        }
    });
    let mut a = with_trade(&format!("r3-ag-{lang}"), lang, &m);
    a.open_text(&item_text("rare_weapon")).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    let mut s = shown_of("ag_ages", "AG1 AG2", &a);
    let line = |amount: &str, n: &str, unit: &str| {
        r(
            &t,
            "price.listing_aged",
            &[
                ("amount", amount.into()),
                ("currency", "exalted".into()),
                ("n", n.into()),
                ("age_unit", unit.into()),
            ],
        )
    };
    s.texts = vec![
        line("1", "3", "@age.hours"),
        line("2", "2", "@age.days"),
        // a listing without a readable time shows no age rather than a guess
        r(
            &t,
            "price.listing",
            &[("amount", "3".into()), ("currency", "exalted".into())],
        ),
        r(
            &t,
            "price.listing_now",
            &[("amount", "4".into()), ("currency", "exalted".into())],
        ),
        r(
            &t,
            "price.ages_now",
            &[("on", "2".into()), ("ou", "@age.days".into())],
        ),
    ];
    out.push(s);
    // V4: the too-complex advice names the Properties block
    let m = MockServer::start(|_, _| {
        MockResponse::json(
            400,
            r#"{"error":{"code":1,"message":"Query is too complex (synthetic)"}}"#,
        )
    });
    let mut a = with_trade(&format!("r3-v4-{lang}"), lang, &m);
    a.open_text(&item_text("rare_weapon")).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    let mut s = shown_of("v4_too_complex", "V4", &a);
    s.texts = vec![r(&t, "err.too_complex", &[])];
    out.push(s);
    out
}

/// The actions of T3's walk: each control alone, then all of them on.
pub fn control_sets() -> Vec<(&'static str, Vec<Value>)> {
    let on = |n: &str| json!({"action": "set_filter", "name": n, "on": true});
    let mut v: Vec<(&'static str, Vec<Value>)> = vec![("defaults", vec![])];
    for (label, n) in [
        ("pdps", "pdps"),
        ("aps", "aps"),
        ("ar", "ar"),
        ("es", "es"),
        ("ilvl", "ilvl"),
        ("quality", "quality"),
        ("sockets", "sockets"),
    ] {
        v.push((label, vec![on(n)]));
    }
    v.push((
        "corrupted_yes",
        vec![json!({"action": "set_corrupted", "value": "yes"})],
    ));
    v.push((
        "corrupted_no",
        vec![json!({"action": "set_corrupted", "value": "no"})],
    ));
    v.push((
        "all",
        [
            "pdps", "edps", "dps", "aps", "crit", "ar", "ev", "es", "block", "spirit", "ilvl",
            "quality", "sockets",
        ]
        .iter()
        .map(|n| on(n))
        .chain([json!({"action": "set_corrupted", "value": "yes"})])
        .collect(),
    ));
    v
}

pub fn walks(lang: &str) -> Vec<(String, Value, Value, Value)> {
    let mut out = Vec::new();
    let mut push = |name: String, a: &AppState| {
        let m = a.panel().expect("panel");
        if m.request_preview.is_empty() {
            return;
        }
        let mut view = bridge::get_view(a);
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
        "jewel",
        "gem",
        "currency_stack",
        "waystone",
    ];
    for f in fixtures {
        for (label, acts) in control_sets() {
            let mut a = offline(&format!("r3-walk-{lang}-{f}-{label}"), lang);
            if a.open_text(&item_text(f)).is_err() {
                continue;
            }
            for act in &acts {
                let _ = bridge::act(&mut a, act.clone());
            }
            push(format!("{f}+{label}"), &a);
        }
    }
    let mut tw = app_in(
        &format!("r3-walktw-{lang}"),
        lang,
        "tw",
        Some(TW_L),
        &["tw"],
        no_net(),
        None,
        FakePlatform::default(),
    );
    if tw.open_text(&zh_text("currency_stack")).is_ok() {
        for (_, acts) in control_sets() {
            for act in &acts {
                let _ = bridge::act(&mut tw, act.clone());
            }
        }
        push("zh/currency_stack+all".into(), &tw);
    }
    out
}

pub fn export(dir: &Path) -> usize {
    let d = dir.join("r3");
    std::fs::create_dir_all(&d).unwrap();
    let mut n = 0;
    for lang in LANGS {
        for s in shown(lang) {
            let v = json!({"name": s.name, "gate": s.gate, "lang": lang, "kind": "panel", "view": s.view,
                "texts": s.texts, "absent": s.absent, "actions": s.actions});
            std::fs::write(
                d.join(format!("shown.{}.{lang}.json", s.name)),
                v.to_string(),
            )
            .unwrap();
            n += 1;
        }
        for (name, view, body, exchange) in walks(lang) {
            let v = json!({"name": name, "lang": lang, "view": view, "body": body, "exchange": exchange});
            std::fs::write(
                d.join(format!(
                    "walk.{}.{lang}.json",
                    name.replace(['/', '+'], "_")
                )),
                v.to_string(),
            )
            .unwrap();
            n += 1;
        }
    }
    n
}
