//! Round 5 (section (q)) in the core: UD unrevealed modifiers, TL tier levels, WT waystones and
//! tablets, WP property lines.
mod common;

use appraiser_core::endgame::{bind, Source, PROPERTY_TABLE};
use appraiser_core::item::parse;
use appraiser_core::query::{build_query, QueryOptions};
use appraiser_data::testpack;
use common::*;
use serde_json::{json, Value};

/// The English round-5 fixtures, with the stat ids their expected files name.
pub const R5: [&str; 5] = [
    "waystone_magic",
    "waystone_rare",
    "tablet_magic",
    "tablet_rare",
    "rare_unrevealed",
];
pub const R5_ZH: [&str; 3] = ["waystone_rare", "tablet_magic", "rare_unrevealed"];

fn zh_pack() -> appraiser_core::pack::Pack {
    testpack::mini_pack_zh()
}

fn zh_item(name: &str) -> appraiser_core::item::Item {
    parse(&read(&format!("items/zh/{name}.txt")), &zh_pack()).unwrap()
}

fn and_ids(body: &Value) -> Vec<String> {
    body["query"]["stats"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| g["filters"].as_array().cloned().unwrap_or_default())
        .filter_map(|f| f["id"].as_str().map(str::to_string))
        .collect()
}

#[test]
fn r5_every_fixture_equals_its_expected_file() {
    let write = std::env::var_os("APPRAISER_WRITE_EXPECTED").is_some();
    let pack = zh_pack();
    for (dir, names) in [("items", &R5[..]), ("items/zh", &R5_ZH[..])] {
        for name in names {
            let item = parse(&read(&format!("{dir}/{name}.txt")), &pack).unwrap();
            let got = to_value(&item);
            let path = fixtures_dir().join(format!("{dir}/{name}.expected.json"));
            if write {
                std::fs::write(&path, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
            }
            let want: Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(got, want, "{dir}/{name}");
        }
    }
}

fn on() -> QueryOptions {
    QueryOptions {
        pseudo: true,
        ..QueryOptions::default()
    }
}

#[test]
fn wt6_goldens_for_the_four_english_fixtures_under_defaults() {
    let write = std::env::var_os("APPRAISER_WRITE_EXPECTED").is_some();
    let pack = testpack::mini_pack();
    for name in &R5[..4] {
        let got = build_query(&fixture(name, &pack), &on()).unwrap().body;
        let path = fixtures_dir().join(format!("queries/{name}.default.json"));
        if write {
            std::fs::write(&path, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
        }
        let want: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn ud1_unrevealed_lines_are_counted_never_matched_or_unmatched() {
    for (item, label) in [
        (fixture("rare_unrevealed", &testpack::mini_pack()), "en"),
        (zh_item("rare_unrevealed"), "zh"),
    ] {
        assert_eq!(
            (item.unrevealed_prefixes, item.unrevealed_suffixes),
            (1, 1),
            "{label}"
        );
        assert!(item.unmatched.is_empty(), "{label}: {:?}", item.unmatched);
        assert!(
            item.modifiers.iter().all(|m| !m
                .lines
                .iter()
                .any(|l| l.contains("Desecrated") || l.contains("褻瀆"))),
            "{label}"
        );
        assert_eq!(item.modifiers.len(), 2, "{label}");
    }
    // two of a kind count as two
    let t = item_text("rare_unrevealed").replace("Desecrated Suffix", "Desecrated Prefix");
    let i = parse(&t, &testpack::mini_pack()).unwrap();
    assert_eq!((i.unrevealed_prefixes, i.unrevealed_suffixes), (2, 0));
}

#[test]
fn ud2_ud3_the_pseudo_stat_with_the_count_only_when_ticked_and_listed() {
    let pack = testpack::mini_pack();
    let item = fixture("rare_unrevealed", &pack);
    let none = build_query(&item, &on()).unwrap();
    assert!(
        !and_ids(&none.body).iter().any(|i| i.contains("unrevealed")),
        "off by default"
    );
    let ticked = build_query(
        &item,
        &QueryOptions {
            unrevealed: vec![("prefix".into(), 1.0)],
            ..on()
        },
    )
    .unwrap();
    let f: Vec<Value> = ticked.body["query"]["stats"][0]["filters"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        f.contains(
            &json!({"id": "pseudo.pseudo_number_of_unrevealed_prefix_mods", "value": {"min": 1}})
        ),
        "{f:?}"
    );
    assert_eq!(ticked.body["query"]["stats"][0]["type"], "and");
    assert!(!and_ids(&ticked.body).iter().any(|i| i.contains("suffix")));
    // UD3: a realm list without the id sends nothing
    let ids: std::collections::HashSet<String> = testpack::stats()
        .into_iter()
        .map(|s| s.id)
        .filter(|i| !i.contains("unrevealed"))
        .collect();
    let gone = build_query(
        &item,
        &QueryOptions {
            unrevealed: vec![("prefix".into(), 1.0)],
            realm_ids: Some(std::sync::Arc::new(ids)),
            ..on()
        },
    )
    .unwrap();
    assert!(!and_ids(&gone.body).iter().any(|i| i.contains("unrevealed")));
}

#[test]
fn ud4_revealed_lines_keep_their_tiers() {
    let pack = testpack::mini_pack();
    let with = fixture("rare_unrevealed", &pack);
    let without = parse(
        &item_text("rare_unrevealed")
            .replace("Desecrated Prefix\n", "")
            .replace("Desecrated Suffix\n", ""),
        &pack,
    )
    .unwrap();
    let a = appraiser_core::tiers::infer_tiers(&with, &pack);
    let b = appraiser_core::tiers::infer_tiers(&without, &pack);
    assert_eq!(a, b);
    assert_eq!(
        a.len(),
        with.modifiers.len(),
        "no tier line for the unrevealed ones"
    );
}

#[test]
fn tl2_no_candidate_needs_more_than_the_item_level() {
    let pack = testpack::mini_pack();
    let mut seen = 0;
    for name in FIXTURES.iter().chain(R5.iter()) {
        let item = fixture(name, &pack);
        let Some(l) = item.item_level else { continue };
        for t in appraiser_core::tiers::infer_tiers(&item, &pack) {
            for c in &t.candidates {
                seen += 1;
                assert!(c.level <= l, "{name}: a candidate needs {} > {l}", c.level);
            }
        }
    }
    assert!(seen > 0);
}

#[test]
fn wt1_wt3_wt4_categories_rarity_tier_and_uses() {
    let pack = testpack::mini_pack();
    let tf = |b: &Value| b["query"]["filters"]["type_filters"]["filters"].clone();
    // waystones: category, rarity, the tier row on, modifiers unticked
    for (name, rarity, tier) in [
        ("waystone_magic", "magic", 12),
        ("waystone_rare", "nonunique", 15),
    ] {
        let q = build_query(&fixture(name, &pack), &on()).unwrap();
        assert_eq!(tf(&q.body)["category"]["option"], "map.waystone", "{name}");
        assert_eq!(tf(&q.body)["rarity"]["option"], rarity, "{name}");
        assert_eq!(
            q.body["query"]["filters"]["map_filters"]["filters"]["map_tier"],
            json!({"min": tier, "max": tier}),
            "{name}"
        );
        assert!(q.filters.is_empty(), "{name}: modifiers start unticked");
        assert!(
            q.body["query"].get("type").is_none(),
            "{name}: no base-type search"
        );
        // the tier row off
        let off = build_query(
            &fixture(name, &pack),
            &QueryOptions {
                map_tier: false,
                ..on()
            },
        )
        .unwrap();
        assert!(
            off.body["query"]["filters"].get("map_filters").is_none(),
            "{name}"
        );
    }
    // tablets: category, rarity, modifiers ticked, uses on
    for (name, rarity, uses) in [
        ("tablet_magic", "magic", 8),
        ("tablet_rare", "nonunique", 5),
    ] {
        let item = fixture(name, &pack);
        let q = build_query(&item, &on()).unwrap();
        assert_eq!(tf(&q.body)["category"]["option"], "map.tablet", "{name}");
        assert_eq!(tf(&q.body)["rarity"]["option"], rarity, "{name}");
        assert_eq!(
            q.filters.len(),
            item.modifiers.len(),
            "{name}: modifiers ticked"
        );
        let f = q.body["query"]["stats"][0]["filters"]
            .as_array()
            .unwrap()
            .clone();
        assert!(
            f.contains(
                &json!({"id": "pseudo.pseudo_number_of_uses_remaining", "value": {"min": uses}})
            ),
            "{name}: {f:?}"
        );
        let off = build_query(
            &item,
            &QueryOptions {
                uses_remaining: false,
                ..on()
            },
        )
        .unwrap();
        assert!(
            !and_ids(&off.body).iter().any(|i| i.contains("uses")),
            "{name}"
        );
    }
    // a tablet without a uses line has no uses filter
    let t = item_text("tablet_magic").replace("--------\n8 uses remaining\n", "");
    let i = parse(&t, &pack).unwrap();
    assert_eq!(i.uses_remaining, None);
    assert!(!and_ids(&build_query(&i, &on()).unwrap().body)
        .iter()
        .any(|x| x.contains("uses")));
}

#[test]
fn wt4_uses_are_read_in_two_forms_and_no_other() {
    let pack = testpack::mini_pack();
    let with = |line: &str| {
        let t = item_text("tablet_magic").replace("8 uses remaining", line);
        parse(&t, &pack).unwrap().uses_remaining
    };
    assert_eq!(with("8 uses remaining"), Some(8));
    assert_eq!(with("8 uses remaining (Tablets)"), Some(8));
    assert_eq!(with("Uses Remaining: 6"), Some(6), "the WP1 table key");
    for other in [
        "8 charges remaining",
        "uses remaining 8",
        "Remaining Uses: 8",
        "8 uses left",
    ] {
        assert_eq!(with(other), None, "{other}");
    }
    // zh: the pseudo stat's own text
    assert_eq!(zh_item("tablet_magic").uses_remaining, Some(8));
}

#[test]
fn wt2_zh_twins_match_the_same_stat_ids() {
    let pack = testpack::mini_pack();
    let ids = |i: &appraiser_core::item::Item| {
        i.modifiers
            .iter()
            .filter_map(|m| m.stat.as_ref().map(|s| s.id.clone()))
            .collect::<Vec<_>>()
    };
    let en = ids(&fixture("waystone_rare", &pack));
    let zh = ids(&zh_item("waystone_rare"));
    assert!(
        !zh.is_empty() && zh.iter().all(|i| en.contains(i)),
        "{zh:?} {en:?}"
    );
    assert_eq!(
        ids(&zh_item("tablet_magic")),
        vec!["explicit.stat_3350944114".to_string()]
    );
    // both texts the list gives for one id match it
    assert_eq!(
        ids(&fixture("tablet_magic", &pack)),
        ids(&fixture("tablet_rare", &pack))[..1].to_vec()
    );
    // the zh twins build the same kind of search on intl (stat ids and category)
    let q = build_query(&zh_item("waystone_rare"), &on()).unwrap();
    assert_eq!(
        q.body["query"]["filters"]["type_filters"]["filters"]["category"]["option"],
        "map.waystone"
    );
}

#[test]
fn wt5_a_unique_tablet_follows_the_unique_rules() {
    let pack = testpack::mini_pack();
    let t = "Item Class: Tablets\nRarity: Unique\nThe Grey Ledger\nBreach Tablet\n--------\nItem Level: 80\n--------\nDelirium Fog in Map dissipates 30% faster\n";
    let q = build_query(&parse(t, &pack).unwrap(), &on()).unwrap();
    assert_eq!(q.body["query"]["name"], "The Grey Ledger");
    assert_eq!(q.body["query"]["type"], "Breach Tablet");
    assert!(q.body["query"]["filters"]["type_filters"]["filters"]
        .get("category")
        .is_none());
}

#[test]
fn wp1_table_targets_are_site_filters_and_sources_are_marked() {
    let site = [
        "map_packsize",
        "map_magic_monsters",
        "map_iir",
        "map_rare_monsters",
        "map_revives",
        "map_bonus",
        "map_gold",
        "map_experience",
        "uses_remaining",
    ];
    for (lang, name, target, source) in PROPERTY_TABLE {
        assert!(site.contains(target), "{name} -> {target}");
        if *lang == appraiser_core::lang::Language::ZhTw {
            assert_eq!(
                *source,
                Source::SiteLabel,
                "zh entries are the TW site's labels only: {name}"
            );
        }
        println!("WP1 {lang:?} | {name} | {target} | {source:?}");
    }
}

#[test]
fn wp2_wp3_bound_lines_and_lines_shown_unused() {
    let pack = testpack::mini_pack();
    let b = bind(&fixture("waystone_rare", &pack));
    let bound: Vec<&str> = b.iter().filter_map(|l| l.target).collect();
    // nine lines: "Monster Rarity" and "Rare Monsters" both map to map_rare_monsters
    assert_eq!(bound.len(), 9, "{b:?}");
    for f in appraiser_core::endgame::MAP_FILTERS {
        assert!(bound.contains(&f), "{f}");
    }
    let unbound: Vec<&str> = b
        .iter()
        .filter(|l| l.target.is_none())
        .map(|l| l.text.as_str())
        .collect();
    assert_eq!(unbound, vec!["Item Quantity: +32% (augmented)"]);
    // a ticked row sends map_filters with the tolerance minimum; an unbound line never does
    let q = build_query(
        &fixture("waystone_rare", &pack),
        &QueryOptions {
            map_filters: vec![("map_bonus".into(), 108.0)],
            ..on()
        },
    )
    .unwrap();
    let mf = &q.body["query"]["filters"]["map_filters"]["filters"];
    assert_eq!(mf["map_bonus"], json!({"min": 108}));
    assert_eq!(
        mf.as_object().unwrap().len(),
        2,
        "tier and the one ticked row: {mf}"
    );
    // a name outside the closed set is never sent
    let q = build_query(
        &fixture("waystone_rare", &pack),
        &QueryOptions {
            map_filters: vec![("item_quantity".into(), 1.0)],
            ..on()
        },
    )
    .unwrap();
    assert!(q.body["query"]["filters"]["map_filters"]["filters"]
        .get("item_quantity")
        .is_none());
    // zh: the TW labels bind; an unknown zh line is unused
    let z = bind(&zh_item("waystone_rare"));
    assert_eq!(
        z.iter().filter_map(|l| l.target).collect::<Vec<_>>(),
        vec!["map_bonus"]
    );
    assert_eq!(z.iter().filter(|l| l.target.is_none()).count(), 1);
}
