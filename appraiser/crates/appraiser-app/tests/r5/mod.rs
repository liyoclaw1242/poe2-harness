//! Phase 4.3 (section (p)): the flows `ui-tests/phase43.test.js` renders with `render.js`.

#![allow(dead_code)]

use crate::f1_views::*;
use crate::r3_views::{r, table};
use appraiser_app::bridge;
use serde_json::{json, Value};
use std::path::Path;

pub struct Shown {
    pub name: String,
    pub gate: &'static str,
    pub kind: &'static str,
    pub view: Value,
    pub texts: Vec<String>,
    pub actions: Vec<Value>,
}

fn zh_amulet(lines: &str) -> String {
    let t = zh_text("unique_amulet");
    let head = &t[..t.find("增加 16%").unwrap()];
    format!("{head}{lines}\n")
}

pub fn shown(lang: &str) -> Vec<Shown> {
    let t = table(lang);
    let mut out = Vec::new();
    let mut push = |name: &str,
                    gate: &'static str,
                    kind: &'static str,
                    view: Value,
                    texts: Vec<String>,
                    actions: Vec<Value>| {
        out.push(Shown {
            name: name.into(),
            gate,
            kind,
            view,
            texts,
            actions,
        });
    };
    let mut a = app_intl_both(&format!("r5-a5-{lang}"), lang, None, None);
    a.open_text(&zh_text("currency_stack")).unwrap();
    push(
        "a5_matched",
        "A5",
        "panel",
        bridge::get_view(&a),
        vec![r(&t, "search.zh_matched", &[]), "崇高石".into()],
        vec![],
    );
    let mut a = app_intl_both(&format!("r5-u3-{lang}"), lang, None, None);
    a.open_text(&zh_text("unique_amulet")).unwrap();
    push(
        "u3_identified",
        "U3",
        "panel",
        bridge::get_view(&a),
        vec![
            r(
                &t,
                "search.zh_identified",
                &[
                    ("name", "Hollow Choir".into()),
                    ("agree", "4".into()),
                    ("of", "5".into()),
                ],
            ),
            r(
                &t,
                "search.zh_evidence",
                &[("agree", "4".into()), ("own", "4".into())],
            ),
            r(&t, "search.zh_by_mods", &[]),
            "空洞聖歌".into(),
        ],
        vec![
            json!({"action": "choose_unique", "index": 0}),
            json!({"action": "choose_unique", "index": 1}),
        ],
    );
    // U5 by choice: "none of these" on the identified unique
    bridge::act(&mut a, json!({"action": "choose_unique", "index": 1})).unwrap();
    push(
        "u5_by_choice",
        "U5",
        "panel",
        bridge::get_view(&a),
        vec![
            r(&t, "search.zh_none", &[]),
            r(&t, "search.zh_by_mods", &[]),
        ],
        vec![json!({"action": "choose_unique", "index": 1})],
    );
    // 0.4.1 Z4/R5: named from the table: the named unique first, "none of these" last
    let mut a = app_intl_named(&format!("r5-un-{lang}"), lang);
    a.open_text(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/items/zh/unique_ring_andvarius.txt"),
        )
        .unwrap(),
    )
    .unwrap();
    push(
        "u_named",
        "Z4",
        "panel",
        bridge::get_view(&a),
        vec![
            r(&t, "zh.named", &[("en", "Andvarius".into())]),
            r(&t, "search.zh_by_mods", &[]),
            "貪慾之記".into(),
        ],
        vec![
            json!({"action": "choose_unique", "index": 0}),
            json!({"action": "choose_unique", "index": 1}),
        ],
    );
    let mut a = app_intl_both(&format!("r5-u4-{lang}"), lang, None, None);
    a.open_text(&zh_amulet("+40 最大魔力")).unwrap();
    push(
        "u4_offered",
        "U4",
        "panel",
        bridge::get_view(&a),
        vec![
            r(&t, "search.zh_choose", &[]),
            r(
                &t,
                "search.zh_candidate",
                &[
                    ("name", "Hollow Choir".into()),
                    ("agree", "1".into()),
                    ("of", "1".into()),
                ],
            ),
            r(
                &t,
                "search.zh_candidate",
                &[
                    ("name", "Decoy Choir".into()),
                    ("agree", "1".into()),
                    ("of", "1".into()),
                ],
            ),
        ],
        vec![
            json!({"action": "choose_unique", "index": 0}),
            json!({"action": "choose_unique", "index": 1}),
            json!({"action": "choose_unique", "index": 2}),
        ],
    );
    let mut a = app_intl_both(&format!("r5-u5-{lang}"), lang, None, None);
    a.open_text(&zh_amulet("+18 點力量")).unwrap();
    push(
        "u5_none",
        "U5",
        "panel",
        bridge::get_view(&a),
        vec![
            r(&t, "search.zh_none", &[]),
            r(&t, "search.zh_by_mods", &[]),
        ],
        vec![json!({"action": "choose_unique", "index": 0})],
    );
    // B12a: a matched stackable without its English name: no Search, and why
    let mut a = app_in(
        &format!("r5-a6-{lang}"),
        lang,
        "intl",
        Some(L),
        &["tw"],
        no_net(),
        None,
        appraiser_shell::fake::FakePlatform::default(),
    );
    a.open_text(&zh_text("currency_stack")).unwrap();
    push(
        "a6_search_disabled",
        "A6",
        "panel",
        bridge::get_view(&a),
        vec![r(&t, "search.needs_english_name", &[])],
        vec![],
    );
    let mut a = app_intl_both(&format!("r5-c2-{lang}"), lang, None, None);
    a.open_text(
        "物品種類: 技能寶石\n稀有度: 寶石\n火球\n--------\n等級: 5\n--------\n物品等級: 1\n",
    )
    .unwrap();
    push(
        "c2_needs_name",
        "C2",
        "panel",
        bridge::get_view(&a),
        vec![
            r(&t, "err.needs_english_name", &[]),
            r(&t, "btn.open_site", &[]),
        ],
        vec![json!({"action": "trade"})],
    );
    let mut a = app_intl_both(&format!("r5-c2b-{lang}"), lang, None, None);
    a.open_text(&zh_text("rare_ring")).unwrap();
    push(
        "c2_base_disabled",
        "C2",
        "panel",
        bridge::get_view(&a),
        vec![r(&t, "search.base_disabled_zh", &[])],
        vec![],
    );
    let mut a = app_intl_both(&format!("r5-s1-{lang}"), lang, None, None);
    a.open_text("Item Class: Rings\nRarity: Rare\nSynth Loop\nSapphire Ring\n--------\nItem Level: 80\n--------\n+11 to Strength\n").unwrap();
    push(
        "s1_press_search",
        "S1 S2",
        "panel",
        bridge::get_view(&a),
        vec![r(&t, "panel.press_search", &[])],
        vec![json!({"action": "search"})],
    );
    push(
        "s3_setting",
        "S3",
        "settings",
        bridge::get_settings(&a),
        vec![
            r(&t, "set.auto_search", &[]),
            r(&t, "help.auto_search", &[]),
        ],
        vec![],
    );
    out
}

pub fn export(dir: &Path) -> usize {
    let d = dir.join("r5");
    std::fs::create_dir_all(&d).unwrap();
    let mut n = 0;
    for lang in LANGS {
        for s in shown(lang) {
            let v = json!({"name": s.name, "gate": s.gate, "kind": s.kind, "lang": lang, "view": s.view, "texts": s.texts, "actions": s.actions});
            std::fs::write(
                d.join(format!("shown.{}.{lang}.json", s.name)),
                v.to_string(),
            )
            .unwrap();
            n += 1;
        }
    }
    n
}
