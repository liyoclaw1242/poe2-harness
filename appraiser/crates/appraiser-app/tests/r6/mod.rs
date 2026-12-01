//! Round 5 (section (q)): the flows `ui-tests/round5.test.js` renders with `render.js`, in both
//! languages: UD rows (and a disabled one), TL tier lines, WT/WP waystone and tablet rows.

#![allow(dead_code)]

use crate::f1_views::*;
use crate::r3_views::{r, table};
use appraiser_app::bridge;
use serde_json::{json, Value};
use std::path::Path;

pub struct Shown {
    pub name: String,
    pub gate: &'static str,
    pub view: Value,
    pub texts: Vec<String>,
    pub actions: Vec<Value>,
    /// Texts that must not be in the tree.
    pub absent: Vec<String>,
}

/// An intl app whose cached stat list lacks the unrevealed pseudo stats (UD3).
fn app_without_unrevealed(name: &str, lang: &str) -> appraiser_app::AppState {
    let a = app_intl_both(name, lang, None, None);
    let entries: Vec<Value> = appraiser_data::testpack::stats()
        .iter()
        .filter(|s| !s.id.contains("unrevealed"))
        .map(|s| json!({"id": s.id, "text": s.text, "type": s.kind}))
        .collect();
    appraiser_data::refresh::save(
        &cache_of(name, lang),
        "intl",
        "stats",
        &json!({"result": [{"id": "all", "entries": entries}]}).to_string(),
        appraiser_net::SystemClock.now_ms(),
    )
    .unwrap();
    a
}

use appraiser_net::Clock;

pub fn shown(lang: &str) -> Vec<Shown> {
    let t = table(lang);
    let mut out = Vec::new();
    let one = |k: &str| r(&t, k, &[("count", "1".into())]);

    let mut a = app_intl_both(&format!("r6-ud-{lang}"), lang, None, None);
    a.open_text(&item_text("rare_unrevealed")).unwrap();
    out.push(Shown {
        name: "ud_rows".into(),
        gate: "UD2 TL1",
        view: bridge::get_view(&a),
        texts: vec![
            one("filter.unrevealed_prefix_one"),
            one("filter.unrevealed_suffix_one"),
        ],
        actions: vec![
            json!({"action": "set_filter", "name": "unrevealed_prefix", "on": true}),
            json!({"action": "set_filter", "name": "unrevealed_suffix", "on": true}),
        ],
        absent: vec![
            "Desecrated Prefix".into(),
            "pseudo.pseudo_number_of_unrevealed_prefix_mods".into(),
        ],
    });
    bridge::act(
        &mut a,
        json!({"action": "set_filter", "name": "unrevealed_prefix", "on": true}),
    )
    .unwrap();
    out.push(Shown {
        name: "ud_ticked".into(),
        gate: "UD2",
        view: bridge::get_view(&a),
        texts: vec![one("filter.unrevealed_prefix_one")],
        actions: vec![json!({"action": "set_filter", "name": "unrevealed_prefix", "on": false})],
        absent: vec![],
    });

    let mut a = app_without_unrevealed(&format!("r6-ud3-{lang}"), lang);
    a.open_text(&item_text("rare_unrevealed")).unwrap();
    out.push(Shown {
        name: "ud3_disabled".into(),
        gate: "UD3",
        view: bridge::get_view(&a),
        texts: vec![
            one("filter.unrevealed_prefix_one"),
            r(&t, "filter.not_on_realm", &[]),
        ],
        actions: vec![],
        absent: vec![],
    });

    let mut a = app_intl_both(&format!("r6-wt-{lang}"), lang, None, None);
    a.open_text(&item_text("waystone_rare")).unwrap();
    for name in appraiser_core::endgame::MAP_FILTERS {
        bridge::act(
            &mut a,
            json!({"action": "set_filter", "name": name, "on": true}),
        )
        .unwrap();
    }
    let mut texts: Vec<String> = appraiser_core::endgame::MAP_FILTERS
        .iter()
        .map(|n| r(&t, &format!("filter.{n}"), &[]))
        .collect();
    texts.extend([
        r(&t, "filter.map_tier", &[]),
        r(&t, "wp.unbound", &[]),
        "Item Quantity: +32% (augmented)".into(),
        "Waystone Drop Chance: +120% (augmented)".into(),
    ]);
    out.push(Shown {
        name: "wt_waystone_all_rows".into(),
        gate: "WT3 WP2 WP3 C2",
        view: bridge::get_view(&a),
        texts,
        actions: vec![
            json!({"action": "set_filter", "name": "map_tier", "on": false}),
            json!({"action": "set_filter", "name": "map_bonus", "on": false}),
        ],
        absent: vec![],
    });

    let mut a = app_intl_both(&format!("r6-tab-{lang}"), lang, None, None);
    a.open_text(&item_text("tablet_magic")).unwrap();
    out.push(Shown {
        name: "wt_tablet_uses".into(),
        gate: "WT4",
        view: bridge::get_view(&a),
        texts: vec![r(&t, "filter.uses_remaining", &[])],
        actions: vec![json!({"action": "set_filter", "name": "uses_remaining", "on": false})],
        absent: vec!["pseudo.pseudo_number_of_uses_remaining".into()],
    });

    // TL1 on an item with known tiers (the tier line names the item level that tier needs)
    let mut a = app_intl_both(&format!("r6-tl-{lang}"), lang, None, None);
    a.open_text(&item_text("rare_ring")).unwrap();
    let v = bridge::get_view(&a);
    let tl: Vec<String> = v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x["tier_label"].as_str().map(str::to_string))
        .collect();
    // the words before {levels} in this language ("needs item level" / "需要物品等級")
    let words = t["tier.label"]
        .split("{levels}")
        .next()
        .unwrap()
        .rsplit(['，', ','])
        .next()
        .unwrap()
        .trim()
        .to_string();
    // TL1: a known tier names its level; an unknown tier names none
    let unknown = &t["tier.unknown"];
    let tl: Vec<String> = tl.into_iter().filter(|x| x != unknown).collect();
    // ... followed by the level itself
    assert!(
        !tl.is_empty()
            && tl.iter().all(|x| {
                x.split(words.as_str()).nth(1).is_some_and(|rest| {
                    let rest = rest.trim();
                    !rest.is_empty() && rest.split(" / ").all(|l| l.parse::<u32>().is_ok())
                })
            }),
        "{tl:?} / {words}"
    );
    out.push(Shown {
        name: "tl_tier_levels".into(),
        gate: "TL1",
        view: v,
        texts: tl,
        actions: vec![],
        absent: vec![],
    });
    out
}

/// Round 5 walk views: (name, view, request body) for the rendered-tree walk of `walk.js`.
pub fn walks(lang: &str) -> Vec<(String, Value, Value)> {
    let mut out = Vec::new();
    let mut push = |name: &str, a: &appraiser_app::AppState| {
        let m = a.panel().expect("panel");
        let mut view = bridge::get_view(a);
        view["_walk_class"] = json!(m.class_text);
        out.push((
            name.to_string(),
            view,
            serde_json::from_str(&m.request_preview).unwrap(),
        ));
    };
    let mut a = app_intl_both(&format!("r6w-wt-{lang}"), lang, None, None);
    a.open_text(&item_text("waystone_rare")).unwrap();
    push("waystone_unbound_defaults", &a);
    for name in appraiser_core::endgame::MAP_FILTERS {
        bridge::act(
            &mut a,
            json!({"action": "set_filter", "name": name, "on": true}),
        )
        .unwrap();
    }
    push("waystone_every_row", &a);
    a.open_text(&zh_text("waystone_rare")).unwrap();
    bridge::act(
        &mut a,
        json!({"action": "set_filter", "name": "map_bonus", "on": true}),
    )
    .unwrap();
    push("waystone_zh_twin", &a);
    a.open_text(&item_text("tablet_rare")).unwrap();
    bridge::act(
        &mut a,
        json!({"action": "set_filter_bound", "name": "uses_remaining", "min": 4}),
    )
    .unwrap();
    push("tablet_uses", &a);
    a.open_text(&item_text("rare_unrevealed")).unwrap();
    for k in ["unrevealed_prefix", "unrevealed_suffix"] {
        bridge::act(
            &mut a,
            json!({"action": "set_filter", "name": k, "on": true}),
        )
        .unwrap();
    }
    push("rare_both_unrevealed", &a);
    out
}

pub fn export(dir: &Path) -> usize {
    let d = dir.join("r6");
    std::fs::create_dir_all(&d).unwrap();
    let mut n = 0;
    for lang in LANGS {
        for s in shown(lang) {
            let v = json!({"name": s.name, "gate": s.gate, "lang": lang, "view": s.view, "texts": s.texts, "actions": s.actions, "absent": s.absent});
            std::fs::write(
                d.join(format!("shown.{}.{lang}.json", s.name)),
                v.to_string(),
            )
            .unwrap();
            n += 1;
        }
        for (name, view, body) in walks(lang) {
            let v =
                json!({"name": name, "lang": lang, "view": view, "body": body, "exchange": null});
            std::fs::write(d.join(format!("walk.{name}.{lang}.json")), v.to_string()).unwrap();
            n += 1;
        }
    }
    n
}
