//! Gates RL2 and ZH1–ZH8: Traditional Chinese item text.

mod common;

use appraiser_core::item::{parse, ParseError};
use appraiser_core::lang::{Language, ZH_CLASSES, ZH_TW};
use appraiser_core::pack::{Pack, StatEntry};
use appraiser_core::query::{build_query, QueryOptions};
use appraiser_core::stats::{match_stat_lang, LocalPolicy, MatchOptions, MatchOutcome, ModKind};
use appraiser_data::testpack;
use common::*;

const ZH_FIXTURES: [&str; 8] = [
    "rare_ring",
    "rare_body_armour",
    "rare_weapon",
    "magic_wand",
    "unique_amulet",
    "unique_unidentified",
    "currency_stack",
    "advanced_rare",
];

fn zh_text(name: &str) -> String {
    read(&format!("items/zh/{name}.txt"))
}

fn zh_expected(name: &str) -> serde_json::Value {
    serde_json::from_str(&read(&format!("items/zh/{name}.expected.json"))).unwrap()
}

#[test]
fn rl2_language_is_detected_from_the_rarity_key() {
    let pack = testpack::mini_pack_zh();
    assert_eq!(
        appraiser_core::lang::detect(&zh_text("rare_ring")),
        Some(Language::ZhTw)
    );
    assert_eq!(
        appraiser_core::lang::detect(&item_text("rare_ring")),
        Some(Language::En)
    );
    assert_eq!(
        appraiser_core::lang::detect("物品種類: 戒指\n幽暗之環\n"),
        None
    );
    let zh = parse_ok(&zh_text("rare_ring"), &pack);
    assert_eq!(zh.language, Some(Language::ZhTw));
    assert_eq!(
        fixture("rare_ring", &pack).language,
        None,
        "English stays as in phase 1"
    );
    assert_eq!(
        parse("物品種類: 戒指\n幽暗之環\n--------\n+5 點力量", &pack),
        Err(ParseError::MissingRarity)
    );
}

#[test]
fn zh1_every_zh_fixture_equals_its_expected_file() {
    let pack = testpack::mini_pack_zh();
    let mut failures = Vec::new();
    for name in ZH_FIXTURES {
        match parse(&zh_text(name), &pack) {
            Ok(item) => {
                let got = to_value(&item);
                let want = zh_expected(name);
                if got != want {
                    failures.push(format!("{name}:\n  got  {got}\n  want {want}"));
                }
            }
            Err(e) => failures.push(format!("{name}: {e:?}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn zh2_twins_give_identical_stat_id_value_lists() {
    let pack = testpack::mini_pack_zh();
    for name in ZH_FIXTURES {
        let en = ids_values(&fixture(name, &pack));
        let zh = ids_values(&parse_ok(&zh_text(name), &pack));
        assert_eq!(en, zh, "{name}");
    }
    assert!(!ids_values(&parse_ok(&zh_text("rare_ring"), &pack)).is_empty());
}

#[test]
fn zh3_whitespace_is_ignored_on_both_sides() {
    let pack = testpack::mini_pack_zh();
    let text = "物品種類: 戒指\n稀有度: 稀有\n測試\n藍玉戒指\n--------\n物品等級: 80\n--------\n+52 最大生命\n+52最大生命\n+52　最大生命\n附加9至16物理傷害\n";
    let item = parse_ok(text, &pack);
    let ids: Vec<_> = item
        .modifiers
        .iter()
        .map(|m| stat_id(m).unwrap_or("-"))
        .collect();
    assert_eq!(
        ids,
        vec![
            "explicit.stat_3299347043",
            "explicit.stat_3299347043",
            "explicit.stat_3299347043",
            "explicit.stat_1940865751"
        ]
    );
    assert_eq!(
        item.modifiers[3].stat.as_ref().unwrap().value.unwrap().0,
        12.5
    );
}

#[test]
fn zh4_word_pairs_swap_in_both_directions_direct_wins() {
    let pack = testpack::mini_pack_zh();
    let opts = MatchOptions {
        local: LocalPolicy::Global,
        pob_tie_break: true,
    };
    // 減少 line, only the 增加 entry exists
    let a = match_stat_lang(
        &pack,
        Language::ZhTw,
        ModKind::Explicit,
        "減少 #% 能力值需求",
        &[Some(12.0)],
        opts,
    );
    match a {
        MatchOutcome::Matched(s) => {
            assert_eq!(s.id, "explicit.stat_3639275092");
            assert_eq!(s.value.unwrap().0, -12.0);
            assert!(s.negated);
        }
        other => panic!("{other:?}"),
    }
    // 增加 line, only the 減少 entry exists
    let b = match_stat_lang(
        &pack,
        Language::ZhTw,
        ModKind::Explicit,
        "增加 #% 藥劑充能使用",
        &[Some(10.0)],
        opts,
    );
    assert!(
        matches!(&b, MatchOutcome::Matched(s) if s.id == "explicit.stat_644456512" && s.negated),
        "{b:?}"
    );
    // both exist: the direct entry wins
    let mut zh = testpack::zh_stats();
    zh.push(StatEntry {
        id: "explicit.stat_9000000003".into(),
        text: "減少#%能力值需求".into(),
        kind: "explicit".into(),
        alt_texts: vec![],
    });
    let both = testpack::mini_pack().with_zh_stats(zh);
    let c = match_stat_lang(
        &both,
        Language::ZhTw,
        ModKind::Explicit,
        "減少 #% 能力值需求",
        &[Some(12.0)],
        opts,
    );
    assert!(
        matches!(&c, MatchOutcome::Matched(s) if s.id == "explicit.stat_9000000003" && !s.negated),
        "{c:?}"
    );
    assert_eq!(ZH_TW.word_pairs, [("增加", "減少"), ("更多", "更少")]);
}

#[test]
fn zh5_local_by_id_weapon_and_armour_local_ring_global() {
    let pack = testpack::mini_pack_zh();
    let w = parse_ok(&zh_text("rare_weapon"), &pack);
    assert_eq!(stat_id(&w.modifiers[0]), Some("fractured.stat_691932474"));
    assert_eq!(stat_id(&w.modifiers[4]), Some("explicit.stat_210067635"));
    let a = parse_ok(&zh_text("rare_body_armour"), &pack);
    assert_eq!(stat_id(&a.modifiers[1]), Some("explicit.stat_3484657501"));
    assert_eq!(stat_id(&a.modifiers[3]), Some("explicit.stat_1062208444"));
    let ring = "物品種類: 戒指\n稀有度: 稀有\n測試\n藍玉戒指\n--------\n物品等級: 80\n--------\n+120 命中值 (fractured)\n增加 10% 攻擊速度\n+80 護甲值\n+45 最大能量護盾\n增加 24% 護甲值\n";
    let r = parse_ok(ring, &pack);
    let ids: Vec<_> = r
        .modifiers
        .iter()
        .map(|m| stat_id(m).unwrap_or("-"))
        .collect();
    assert_eq!(
        ids,
        vec![
            "fractured.stat_803737631",
            "explicit.stat_681332047",
            "explicit.stat_809229260",
            "explicit.stat_3489782002",
            "explicit.stat_2866361420"
        ]
    );
}

#[test]
fn zh6_unknown_marker_unmatched_unknown_class_null_with_note() {
    let pack = testpack::mini_pack_zh();
    let text = "物品種類: 未知類別\n稀有度: 稀有\n測試\n某底材\n--------\n物品等級: 80\n--------\n+52 最大生命 (未知標記)\n+28 最大魔力\n--------\n已汙染\n";
    let item = parse_ok(text, &pack);
    assert_eq!(item.item_class, None);
    assert_eq!(item.item_class_text.as_deref(), Some("未知類別"));
    assert!(item.corrupted, "flag from the zh table");
    assert_eq!(item.modifiers.len(), 1);
    assert_eq!(
        item.unmatched.len(),
        1,
        "a marker the table lacks leaves the line unmatched"
    );
    let q = build_query(
        &item,
        &QueryOptions {
            realm: appraiser_core::query::Realm::Tw,
            ..Default::default()
        },
    )
    .expect("query");
    assert!(q.to_compact().contains("1050105434"));
    assert!(
        !q.to_compact().contains("category"),
        "no category for an unknown class"
    );
    assert!(
        q.notes.iter().any(|n| n.contains("item class")),
        "{:?}",
        q.notes
    );
    assert!(ZH_CLASSES.len() <= 45);
}

#[test]
fn zh7_pseudo_tiers_props_and_tie_break_match_english_twin() {
    let pack = testpack::mini_pack_zh();
    let o = QueryOptions {
        pseudo: true,
        realm: appraiser_core::query::Realm::Tw,
        ..Default::default()
    };
    let en = build_query(
        &fixture("rare_ring", &pack),
        &QueryOptions {
            realm: appraiser_core::query::Realm::Intl,
            ..o.clone()
        },
    )
    .unwrap();
    let zh = build_query(&parse_ok(&zh_text("rare_ring"), &pack), &o).unwrap();
    assert!(!en.pseudo.is_empty());
    assert_eq!(en.pseudo, zh.pseudo, "pseudo sums");
    assert_eq!(en.body["query"]["stats"], zh.body["query"]["stats"]);
    let ow = QueryOptions {
        props: vec!["pdps".into()],
        ..o.clone()
    };
    let enw = build_query(
        &fixture("rare_weapon", &pack),
        &QueryOptions {
            realm: appraiser_core::query::Realm::Intl,
            ..ow.clone()
        },
    )
    .unwrap();
    let zhw = build_query(&parse_ok(&zh_text("rare_weapon"), &pack), &ow).unwrap();
    assert!(!enw.props.is_empty());
    assert_eq!(enw.props, zhw.props, "property filters");
    let tie = parse_ok("物品種類: 戒指\n稀有度: 稀有\n測試\n藍玉戒指\n--------\n物品等級: 80\n--------\n+5 點全部能力值\n", &pack);
    assert_eq!(
        tie.modifiers[0]
            .stat
            .as_ref()
            .and_then(|s| s.resolved_by.as_deref()),
        Some("pob_hash")
    );
    let tiers_en = appraiser_core::tiers::infer_tiers(&fixture("rare_ring", &pack), &pack);
    let tiers_zh =
        appraiser_core::tiers::infer_tiers(&parse_ok(&zh_text("rare_ring"), &pack), &pack);
    let keys = |t: &[appraiser_core::tiers::TierInference]| -> Vec<Vec<String>> {
        t.iter()
            .map(|x| x.candidates.iter().map(|c| c.key.clone()).collect())
            .collect()
    };
    assert!(
        tiers_en.iter().any(|t| !t.candidates.is_empty()),
        "{tiers_en:?}"
    );
    assert_eq!(
        keys(&tiers_en),
        keys(&tiers_zh),
        "tiers through ids and classes"
    );
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() as usize) % n
        }
    }
}

#[test]
fn zh8_two_thousand_zh_mutations_do_not_panic() {
    let pack = testpack::mini_pack_zh();
    let texts: Vec<String> = ZH_FIXTURES.iter().map(|n| zh_text(n)).collect();
    let mut rng = Lcg(7);
    let mut ok = 0;
    for _ in 0..2000 {
        let mut lines: Vec<String> = texts[rng.below(texts.len())]
            .lines()
            .map(str::to_string)
            .collect();
        for _ in 0..(1 + rng.below(3)) {
            let n = lines.len();
            if n == 0 {
                break;
            }
            let i = rng.below(n);
            match rng.below(4) {
                0 => {
                    lines.remove(i);
                }
                1 => {
                    let l = lines[i].clone();
                    lines.insert(i, l);
                }
                2 => lines.truncate(i),
                _ => {
                    // cut inside a multi-byte sequence, then repair as the clipboard would
                    let bytes = lines[i].as_bytes();
                    let cut = rng.below(bytes.len() + 1);
                    lines[i] = String::from_utf8_lossy(&bytes[..cut]).into_owned();
                }
            }
        }
        let text = lines.join("\n");
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| parse(&text, &pack)));
        assert!(r.is_ok(), "parser panicked on:\n{text}");
        if matches!(r, Ok(Ok(ref i)) if i.language == Some(Language::ZhTw)) {
            ok += 1;
        }
    }
    assert!(
        ok > 500,
        "most mutated zh fixtures still parse as zh (got {ok})"
    );
}

#[test]
fn zh_without_a_zh_list_matches_nothing() {
    let pack: Pack = testpack::mini_pack();
    let item = parse_ok(&zh_text("rare_ring"), &pack);
    assert_eq!(item.language, Some(Language::ZhTw));
    assert!(item.modifiers.is_empty());
}
