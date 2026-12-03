//! Item compare, phase 3b (docs/research/2026-12-04-appraiser-compare-phase3b.md) with the
//! channel-driven in-process fake engine of tests/cp: flask and charm toggle rows ("Activating
//! this flask"), jewel socket labels, "no change in the values shown", a charm limit already
//! reached, item sockets and the other weapon set, and the "no allocated socket" skip line (J5,
//! edits 1, 3, 6, 7, 11, 12). The real-engine test is in tests/engine.rs (`en2_p3b`).

#[path = "cp/mod.rs"]
mod cp;

use appraiser_app::bridge;
use appraiser_app::compare;
use cp::*;
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn en(k: &str) -> String {
    appraiser_app::i18n::key("en", k)
}

fn crate_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn rows(v: &Value) -> Vec<(String, Vec<String>)> {
    v["compare"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["slot"].as_str().unwrap().to_string(),
                r["lines"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|l| l.as_str().unwrap().to_string())
                    .collect(),
            )
        })
        .collect()
}

fn skipped(v: &Value) -> Vec<String> {
    v["compare"]["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_string())
        .collect()
}

fn view_of(name: &str, lang: &str) -> Value {
    let (mut a, _ctl) = app_with_build(&format!("p3b-view-{name}-{lang}"), lang);
    bridge::paste_parse(&mut a, ring()).unwrap();
    wait_compare(&mut a);
    let r = views_3b().into_iter().find(|v| v.0 == name).unwrap().1;
    a.set_compare_result_for_test(r);
    bridge::get_view(&a)
}

fn keys(x: &Value) -> BTreeSet<String> {
    x.as_object().unwrap().keys().cloned().collect()
}

const ROW_FIELDS: [&str; 19] = [
    "slot",
    "equipped",
    "mult",
    "value_before",
    "value_after",
    "full_dps",
    "ehp",
    "life",
    "es",
    "mana",
    "str",
    "dex",
    "int",
    "spirit",
    "spirit_unreserved",
    "movement",
    "max_hit",
    "resists",
    "requirements",
];

#[test]
fn j5_edit11_the_reference_rows_carry_the_exact_keys() {
    let row: BTreeSet<String> = ROW_FIELDS.iter().map(|s| s.to_string()).collect();
    let toggle: BTreeSet<String> = row
        .iter()
        .filter(|k| *k != "equipped")
        .cloned()
        .chain(
            ["kind", "action", "equipped_items", "already_active"]
                .iter()
                .map(|s| s.to_string()),
        )
        .collect();
    let flask = &ref_result(6)["slots"][0];
    assert_eq!(keys(flask), toggle);
    let mut charm_keys = toggle.clone();
    charm_keys.insert("charms_empty".into());
    assert_eq!(keys(&ref_result(7)["slots"][0]), charm_keys);
    for x in ref_result(8)["slots"].as_array().unwrap() {
        let mut want = row.clone();
        want.insert("socket".into());
        assert_eq!(keys(x), want);
    }
    // J6: the ring and two-handed rows keep phase 2's keys
    for i in [3, 4, 5] {
        for x in ref_result(i)["slots"].as_array().unwrap() {
            let k = keys(x);
            assert!(k.is_superset(&row) && k.len() <= row.len() + 1, "{k:?}");
            assert!(!k.contains("socket") && !k.contains("kind"));
        }
    }
    // edit 11: a toggle row's own requirement is the level only
    for i in [6, 7] {
        let own = ref_result(i)["slots"][0]["requirements"]["own"].clone();
        assert!(own.as_array().unwrap().iter().all(|r| r["attr"] == "Level"));
    }
}

#[test]
fn j5_flask_charm_and_jewel_rows_through_the_fake_engine() {
    let (mut a, ctl) = app_with_build("p3b-fake", "en");
    // the flask: one activate row, the equipped flask named for reference, nothing changes
    bridge::paste_parse(&mut a, flask()).unwrap();
    let v = wait_compare(&mut a);
    assert_eq!(v["compare"]["state"], "rows", "{v}");
    let r = rows(&v);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].0, "Activating this flask (Flask 1)");
    assert_eq!(r[0].1[0], "Sunder ×1.00");
    assert!(r[0].1.contains(&en("cmp.no_change")), "{:?}", r[0].1);
    assert!(r[0].1.contains(
        &"Equipped in Flask 1: Effervescent Ultimate Life Flask of the Medic (not active)".into()
    ));
    assert!(!r[0].1.iter().any(|l| l.contains("already")));
    // the charm: EHP changes, both equipped charms named, no "no change"
    bridge::paste_parse(&mut a, charm()).unwrap();
    let v = wait_compare(&mut a);
    let r = rows(&v);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].0, "Activating this charm");
    assert!(
        r[0].1.iter().any(|l| l.starts_with("EHP +")),
        "{:?}",
        r[0].1
    );
    assert!(!r[0].1.contains(&en("cmp.no_change")));
    assert!(r[0]
        .1
        .contains(&"Equipped in Charm 1: Sapphire Charm (not active)".into()));
    assert!(r[0].1.contains(
        &"Equipped in Charm 2: Mistbound Thawing Charm of the Verdant (not active)".into()
    ));
    assert!(!r[0].1.iter().any(|l| l.contains("charm slots")));
    // the jewel: PoB's socket numbers, never the node id
    bridge::paste_parse(&mut a, jewel()).unwrap();
    let v = wait_compare(&mut a);
    let heads: Vec<String> = rows(&v).into_iter().map(|r| r.0).collect();
    assert_eq!(
        heads,
        [
            "Jewel socket 1: Carrion Spark, Ruby",
            "Jewel socket 2: Brood Ember, Ruby",
            "Jewel socket 3: Split Personality, Ruby"
        ]
    );
    assert!(!v["compare"].to_string().contains("7960"));
    // each row's numbers are the reference's (edit 8 comparison in tests/engine.rs uses the same)
    let want = ref_result(8);
    for (row, x) in v["compare"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .zip(want["slots"].as_array().unwrap())
    {
        assert_eq!(row["values"]["mult"], x["mult"]);
        assert_eq!(row["values"]["ehp_after"], x["ehp"]["after"]);
    }
    let sent: Vec<String> = ctl
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("compare_item"))
        .collect();
    let main = reference()["main"]["index"].as_i64().unwrap();
    assert!(sent.contains(&format!("compare_item Ultimate Life Flask {main}")));
    assert!(sent.contains(&format!("compare_item For Utopia {main}")));
    assert!(sent.contains(&format!("compare_item Grim Spark {main}")));
}

#[test]
fn edit3_edit1_a_full_charm_limit_and_an_active_same_item_are_said() {
    let v = view_of("charm_full", "en");
    let r = rows(&v);
    let lines = &r[0].1;
    assert!(lines.contains(
        &"The build's charm slots are all in use; PoB counts this charm ahead of the equipped ones."
            .into()
    ));
    assert!(lines.contains(&"An item with this name is active in Charm 2.".into()));
    assert!(lines.contains(&"Equipped in Charm 1: Sapphire Charm (active)".into()));
    // no deactivating line exists (edit 1)
    for lang in ["en", "zh-TW"] {
        let t = std::fs::read_to_string(crate_dir().join(format!("i18n/{lang}.json"))).unwrap();
        assert!(!t.to_lowercase().contains("deactivat") && !t.contains("停用這個"));
    }
}

#[test]
fn edit7_item_socket_labels_the_other_weapon_set_and_an_unknown_socket() {
    let v = view_of("item_sockets", "en");
    let heads: Vec<String> = rows(&v).into_iter().map(|r| r.0).collect();
    assert_eq!(
        heads,
        [
            "Helmet socket 1: empty",
            "Helmet socket 2: empty",
            "Another slot: empty"
        ]
    );
    assert_eq!(
        skipped(&v),
        [
            "Weapon 1 (swap) socket 1: the other weapon set, not compared",
            "Another slot: the other weapon set, not compared"
        ]
    );
    // jewel rows also say when nothing changes; ring rows never do (J6)
    let ring_row = &ref_result(3)["slots"][0];
    let (_, lines) = compare::row_msgs(ring_row, Some("Sunder"));
    assert!(!lines.iter().any(|m| m.key == "cmp.no_change"));
    let mut same = ref_result(8)["slots"][0].clone();
    for k in ["value_before", "value_after"] {
        same[k] = json!(1.0);
    }
    same["resists"] = json!([]);
    same["max_hit"] = json!([]);
    for k in [
        "full_dps",
        "spirit_unreserved",
        "ehp",
        "life",
        "es",
        "mana",
        "str",
        "dex",
        "int",
        "spirit",
        "movement",
    ] {
        same[k] = json!({"before": 5, "after": 5, "delta": 0});
    }
    assert!(compare::no_change(&same));
    let (_, lines) = compare::row_msgs(&same, Some("Sunder"));
    assert!(lines.iter().any(|m| m.key == "cmp.no_change"));
    assert!(!compare::no_change(&ref_result(8)["slots"][0]));
}

#[test]
fn edit12_no_allocated_socket_is_its_own_line_and_not_yet_is_gone() {
    for (lang, want) in [
        (
            "en",
            "No allocated jewel socket of the build takes this jewel.",
        ),
        ("zh-TW", "組建中沒有可放這顆珠寶的已配置珠寶插槽。"),
    ] {
        let v = view_of("no_socket", lang);
        assert_eq!(v["compare"]["state"], "rows");
        assert!(v["compare"]["rows"].as_array().unwrap().is_empty());
        assert_eq!(skipped(&v), [want]);
        assert_eq!(appraiser_app::i18n::key(lang, "cmp.skip_no_socket"), want);
    }
    let src = std::fs::read_to_string(crate_dir().join("src/compare.rs")).unwrap();
    assert!(!src.contains("not compared yet") && !src.contains("skip_not_yet"));
    for lang in ["en", "zh-TW"] {
        let t: Value = serde_json::from_str(
            &std::fs::read_to_string(crate_dir().join(format!("i18n/{lang}.json"))).unwrap(),
        )
        .unwrap();
        for k in [
            "cmp.skip_not_yet",
            "cmp.slot.flasks",
            "cmp.slot.charms",
            "cmp.slot.jewels",
        ] {
            assert!(t.get(k).is_none(), "{lang}: {k}");
        }
        // edit 11: the new slot names are in the closed table, in both languages
        for k in [
            "cmp.slot.flask1",
            "cmp.slot.flask2",
            "cmp.slot.charm",
            "cmp.slot.charm1",
            "cmp.slot.charm2",
            "cmp.slot.charm3",
        ] {
            assert!(t.get(k).is_some_and(|v| v.is_string()), "{lang}: {k}");
        }
    }
}

#[test]
fn j5_zh_tw_rows_use_the_tables() {
    let (mut a, _ctl) = app_with_build("p3b-zh", "zh-TW");
    bridge::paste_parse(&mut a, flask()).unwrap();
    let v = wait_compare(&mut a);
    let r = rows(&v);
    assert_eq!(r[0].0, "啟用這個藥劑（藥劑 1）");
    assert!(r[0].1.contains(&"顯示的數值沒有變化。".into()));
    bridge::paste_parse(&mut a, jewel()).unwrap();
    let v = wait_compare(&mut a);
    assert_eq!(rows(&v)[0].0, "珠寶插槽 1：Carrion Spark, Ruby");
}

/// J7: the Unreleased entry (both languages), the README, and the harness notes describe flasks,
/// charms and jewels; nothing says they are not compared yet.
#[test]
fn j7_changelog_readme_and_harness_notes() {
    let read = |p: &str| std::fs::read_to_string(crate_dir().join(p)).unwrap();
    let ch = read("../../CHANGELOG.md");
    // the entries above 0.1.0: Unreleased while in progress, then its release
    let top = &ch[..ch.find("## 0.1.0").expect("0.1.0 entry")];
    for want in [
        "藥劑",
        "護符",
        "珠寶插槽",
        "Flasks, charms and jewels",
        "activating",
        "Jewel socket 1",
    ] {
        assert!(top.contains(want), "the notes above 0.1.0 lack {want}");
    }
    let readme = read("../../README.md");
    assert!(
        readme.contains("Activating this flask/charm")
            && readme.contains("--layout-check <lang> jewel")
    );
    assert!(!readme.contains("flasks, charms, jewels;"));
    for p in [
        "../../../harness/SKILL.md",
        "../../../README.md",
        "../../../harness/pob_agent/cli.py",
    ] {
        let t = read(p);
        assert!(
            !t.contains("not compared yet") && !t.contains("暫不比較"),
            "{p}"
        );
    }
}

/// Code review item 1: a build with no charm slot (PoB's limit 0) counts no charm; the row says
/// nothing about charm slots.
#[test]
fn review1_a_zero_charm_limit_gets_no_charm_slots_line() {
    for lang in ["en", "zh-TW"] {
        let v = view_of("charm_zero", lang);
        let lines = &rows(&v)[0].1;
        let full = appraiser_app::i18n::key(lang, "cmp.charms_full");
        assert!(!lines.contains(&full), "{lang}: {lines:?}");
    }
    for lang in ["en", "zh-TW"] {
        assert!(!appraiser_app::i18n::key(lang, "cmp.charms_full").contains("{n}"));
    }
}

/// Code review item 2: a jewel in a Weapon 1 item socket names the off-hand PoB does not count.
#[test]
fn review2_a_weapon_1_socket_names_the_off_hand_pob_drops() {
    let v = view_of("weapon_socket", "en");
    let r = rows(&v);
    assert_eq!(r[0].0, "Weapon 1 socket 1: empty");
    assert!(r[0].1.contains(
        &"PoB does not count Weapon 2 S, Splintered Tower Shield for this socket (it treats a jewel here like a two-handed item)".into()
    ), "{:?}", r[0].1);
    let v = view_of("weapon_socket", "zh-TW");
    assert!(rows(&v)[0]
        .1
        .contains(&"PoB 計算這個插槽時不計入武器 2 S, Splintered Tower Shield（它把這裡的珠寶當成雙手物品處理）".into()));
}
