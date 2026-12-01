//! Loop round 4 (section (o)): the expanded-row flows `ui-tests/round4.test.js` renders, and the
//! KD3 canary body.

#![allow(dead_code)]

use crate::f1_views::*;
use crate::r3_views::{r, table, with_trade};
use appraiser_app::bridge;
use appraiser_app::AppState;
use appraiser_net::mock::{MockResponse, MockServer};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const RARE: &str = "Item Class: Rings\nRarity: Rare\nSynth Loop\nSapphire Ring\n--------\nItem Level: 80\n--------\n+24% to Cold Resistance (implicit)\n--------\n+11 to Strength\n";

pub fn fetch_fixture() -> String {
    std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/http/fetch_detail.json"),
    )
    .unwrap()
}

/// KD3: the fixture with a marker in every forbidden field and in ten unknown fields at
/// different depths.
pub fn canary_body() -> String {
    let mut v: Value = serde_json::from_str(&fetch_fixture()).unwrap();
    for (i, e) in v["result"].as_array_mut().unwrap().iter_mut().enumerate() {
        e["id"] = json!(format!("CANARY-listing-id-{i}"));
        e["extra7"] = json!("CANARY-extra7");
        let l = &mut e["listing"];
        l["account"] = json!({"name": "CANARY-account", "online": {"league": "CANARY-online"}, "lastCharacterName": "CANARY-char"});
        l["whisper"] = json!("CANARY-whisper");
        l["whisper_token"] = json!("CANARY-token");
        l["stash"] = json!({"name": "CANARY-stash", "x": "CANARY-x", "y": "CANARY-y"});
        l["extra1"] = json!({"deep": "CANARY-extra1"});
        l["price"]["extra9"] = json!("CANARY-extra9");
        l["fee"] = json!("CANARY-fee");
        l["method"] = json!("CANARY-method");
        if e["item"].is_object() {
            let it = &mut e["item"];
            it["id"] = json!("CANARY-item-id");
            it["note"] = json!("CANARY-note");
            it["icon"] = json!("CANARY-icon");
            it["extra2"] = json!("CANARY-extra2");
            it["league"] = json!("CANARY-league");
            it["realm"] = json!("CANARY-realm");
            it["extended"]["extra6"] = json!("CANARY-extra6");
            if let Some(p) = it["properties"].as_array_mut().and_then(|a| a.first_mut()) {
                p["extra3"] = json!("CANARY-extra3");
            }
            if let Some(m) = it["explicitMods"]
                .as_array_mut()
                .and_then(|a| a.first_mut())
            {
                m["extra4"] = json!("CANARY-extra4");
                m["mods"][0]["extra5"] = json!("CANARY-extra5");
                m["mods"][0]["name"] = json!("CANARY-affix");
            }
            if let Some(q) = it["requirements"]
                .as_array_mut()
                .and_then(|a| a.first_mut())
            {
                q["extra10"] = json!("CANARY-extra10");
            }
        }
    }
    v["extra8"] = json!("CANARY-extra8");
    v.to_string()
}

pub fn market(fetch: String, inexact: bool) -> MockServer {
    MockServer::start(move |r, _| {
        if r.method == "POST" {
            MockResponse::json(
                200,
                &json!({"id": "Q", "result": ["CANARY-id-1", "CANARY-id-2", "CANARY-id-3", "CANARY-id-4"], "total": 4, "inexact": inexact}).to_string(),
            )
        } else {
            MockResponse::json(200, &fetch)
        }
    })
}

pub struct Shown {
    pub name: String,
    pub gate: &'static str,
    pub view: Value,
    pub texts: Vec<String>,
    pub absent: Vec<String>,
    pub actions: Vec<Value>,
}

/// An app with the detail fixture's four listings fetched.
pub fn searched(name: &str, lang: &str, m: &MockServer) -> AppState {
    let mut a = with_trade(name, lang, m);
    a.open_text(RARE).unwrap();
    // tick "+11 to Strength" (absorbed into the totals by default) so XR3 can mark its line
    bridge::act(&mut a, json!({"action": "toggle", "index": 2})).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    a
}

pub fn shown(lang: &str) -> Vec<Shown> {
    let t = table(lang);
    let mut out = Vec::new();
    let m = market(fetch_fixture(), true);
    let mut a = searched(&format!("r4-xr-{lang}"), lang, &m);
    let v = bridge::get_view(&a);
    out.push(Shown {
        name: "xr_rows".into(),
        gate: "XR1 XR6 IX",
        view: v,
        texts: vec![r(&t, "xr.lock_hint", &[]), r(&t, "note.inexact", &[])],
        absent: vec![r(&t, "xr.kind.explicit", &[])],
        actions: (0..4)
            .map(|i| json!({"action": "expand_listing", "index": i}))
            .collect(),
    });
    bridge::act(&mut a, json!({"action": "expand_listing", "index": 1})).unwrap();
    out.push(Shown {
        name: "xr_expanded".into(),
        gate: "XR2 TX1 TX2",
        view: bridge::get_view(&a),
        texts: vec![
            "Synthetic Loop 2".into(),
            r(&t, "xr.item_level", &[("level", "81".into())]),
            r(&t, "xr.corrupted", &[]),
            r(&t, "xr.sockets", &[("count", "2".into())]),
            r(&t, "xr.properties", &[]),
            r(
                &t,
                "xr.property_line",
                &[("name", "Quality".into()), ("value", "+20%".into())],
            ),
            r(&t, "xr.kind.implicit", &[]),
            r(&t, "xr.kind.rune", &[]),
            r(&t, "xr.kind.fractured", &[]),
            r(&t, "xr.kind.explicit", &[]),
            "Adds 3 to 7 Physical Damage to Attacks".into(),
            "P6".into(),
            r(&t, "xr.needs_level", &[("level", "14".into())]),
            "+10% to Lightning Resistance".into(),
        ],
        absent: vec!["[Physical]".into(), "[Fire]".into()],
        actions: vec![
            json!({"action": "collapse_listing"}),
            json!({"action": "expand_listing", "index": 0}),
        ],
    });
    bridge::act(&mut a, json!({"action": "expand_listing", "index": 0})).unwrap();
    out.push(Shown {
        name: "xr_marked".into(),
        gate: "XR3 XR1",
        view: bridge::get_view(&a),
        texts: vec![r(&t, "xr.in_search", &[]), "+11 to [Strength".into()],
        // one row at a time: the other listing's lines are gone
        absent: vec!["Adds 3 to 7 Physical Damage to Attacks".into()],
        actions: vec![],
    });
    bridge::act(&mut a, json!({"action": "expand_listing", "index": 2})).unwrap();
    out.push(Shown {
        name: "xr_no_detail".into(),
        gate: "KD5",
        view: bridge::get_view(&a),
        texts: vec![r(&t, "xr.no_detail", &[])],
        absent: vec![],
        actions: vec![],
    });
    out
}

/// KD3: the views of a search over the canary body with every listing expanded in turn.
pub fn canary_views(lang: &str) -> (AppState, Vec<Value>) {
    let m = market(canary_body(), false);
    let mut a = searched(&format!("r4-canary-{lang}"), lang, &m);
    let mut views = vec![bridge::get_view(&a)];
    for i in 0..4 {
        bridge::act(&mut a, json!({"action": "expand_listing", "index": i})).unwrap();
        views.push(bridge::get_view(&a));
    }
    (a, views)
}

pub fn export(dir: &Path) -> usize {
    let d = dir.join("r4");
    std::fs::create_dir_all(&d).unwrap();
    let mut n = 0;
    for lang in LANGS {
        for s in shown(lang) {
            let v = json!({"name": s.name, "gate": s.gate, "lang": lang, "view": s.view, "texts": s.texts, "absent": s.absent, "actions": s.actions});
            std::fs::write(
                d.join(format!("shown.{}.{lang}.json", s.name)),
                v.to_string(),
            )
            .unwrap();
            n += 1;
        }
        let (_, views) = canary_views(lang);
        for (i, v) in views.into_iter().enumerate() {
            std::fs::write(
                d.join(format!("canary.{i}.{lang}.json")),
                json!({"lang": lang, "view": v}).to_string(),
            )
            .unwrap();
            n += 1;
        }
    }
    n
}
