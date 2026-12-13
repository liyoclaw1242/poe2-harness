//! 0.4.1 (docs/research/2026-12-13-zh-unique-names-and-league-refresh.md), part A in the core:
//! a zh unique on the international realm is named from the poe2db table (Z1–Z8, R1–R7).
//! The fixture table and the test pack are used; the real table is only read by tz1.

use appraiser_core::identify::UniqueMatch;
use appraiser_core::item::parse;
use appraiser_core::query::{build_query, QueryOptions};
use appraiser_core::zh_intl::{apply, resolve, unique_candidates, ZhResolution, ZhUniqueNames};
use appraiser_data::testpack;
use std::path::PathBuf;

fn ws() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(ws().join(rel)).unwrap()
}

fn fixture_table() -> ZhUniqueNames {
    ZhUniqueNames::from_json(&read("tests/fixtures/zh/unique_names.json")).unwrap()
}

fn table_of(entries: &[(&str, &str, &str)]) -> ZhUniqueNames {
    let e: Vec<serde_json::Value> = entries
        .iter()
        .map(|(n, b, en)| serde_json::json!({"zh_name": n, "zh_base": b, "en_name": en}))
        .collect();
    ZhUniqueNames::from_json(
        &serde_json::json!({"source": "t", "fetched": "2026-12-13", "licence": "t", "entries": e})
            .to_string(),
    )
    .unwrap()
}

fn zh_pack() -> appraiser_core::pack::Pack {
    testpack::mini_pack_zh().with_uniques(testpack::uniques())
}

#[test]
fn tz1_the_shipped_table_loads_and_names_pack_uniques() {
    let text = read("data/unique_names_zh_tw.json");
    let t = ZhUniqueNames::from_json(&text).expect("the table parses");
    assert_eq!(t.source, "https://poe2db.tw/tw/Unique_item");
    assert_eq!(t.fetched, "2026-12-13");
    assert_eq!(t.licence, "CC BY-NC-SA 3.0");
    assert!(t.entries.len() >= 400, "{} entries", t.entries.len());
    let mut pairs = std::collections::HashSet::new();
    for e in &t.entries {
        assert!(
            !e.zh_name.is_empty() && !e.zh_base.is_empty() && !e.en_name.is_empty(),
            "{e:?}"
        );
        assert!(
            pairs.insert((e.zh_name.clone(), e.zh_base.clone())),
            "duplicate pair {e:?}"
        );
    }
    // a duplicate pair is refused at load
    let dup = text.replacen(
        "\"en_name\": \"Andvarius\"",
        "\"en_name\": \"Andvarius\"},{\"zh_name\": \"貪慾之記\", \"zh_base\": \"金光戒指\", \"en_name\": \"Other\"",
        1,
    );
    assert!(ZhUniqueNames::from_json(&dup).is_err());
    // R1: pack-gated, at least 400 entries name a pack unique (normalised slugs, pack spelling)
    let dir = std::env::var_os("APPRAISER_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| ws().join("data/generated"));
    let Ok((pack, _)) = appraiser_data::load_pack(&dir) else {
        assert!(
            std::env::var_os("CI").is_none(),
            "tz1: no generated pack at {} in CI",
            dir.display()
        );
        println!("tz1: no generated pack here; the pack count is skipped");
        return;
    };
    let names: std::collections::HashSet<&str> =
        pack.uniques().iter().map(|u| u.name.as_str()).collect();
    let resolving = t
        .entries
        .iter()
        .filter(|e| names.contains(e.en_name.as_str()))
        .count();
    assert!(resolving >= 400, "{resolving} entries name a pack unique");
}

#[test]
fn tz2_the_andvarius_ring_on_intl_is_named_and_searched_by_name_only() {
    let pack = zh_pack();
    let item = parse(
        &read("tests/fixtures/items/zh/unique_ring_andvarius.txt"),
        &pack,
    )
    .unwrap();
    let names = fixture_table();
    let r = resolve(&item, &pack, true, None, None, Some(&names));
    let ZhResolution::NamedUnique { c, by_mods } = &r else {
        panic!("{r:?}");
    };
    assert_eq!(
        (c.name.as_str(), c.base_type.as_str()),
        ("Andvarius", "Gold Ring")
    );
    // the modifier route alone would not identify it (F2: Andvarius and Thief's Torment tie)
    assert!(
        !matches!(by_mods, UniqueMatch::Identified(_)),
        "{by_mods:?}"
    );
    // R2: searched by name only, never with a type
    let (it, opts) = apply(&item, &QueryOptions::default(), &r);
    assert!(opts.zh_resolved && !opts.unique_by_mods);
    let q = build_query(&it, &opts).unwrap();
    assert_eq!(q.body["query"]["name"], "Andvarius");
    assert!(q.body["query"].get("type").is_none(), "{}", q.body);
    // R5: the named unique first among the candidates ("choose another" can return to it)
    let cs = unique_candidates(&item, &pack, &r);
    assert_eq!(cs[0].name, "Andvarius");
    assert!(cs.iter().filter(|x| x.name == "Andvarius").count() == 1);
    // no table: the modifier route, as in 0.4.0
    assert!(matches!(
        resolve(&item, &pack, true, None, None, None),
        ZhResolution::Unique(_)
    ));
}

#[test]
fn tz2b_lookup_is_by_pair_then_by_a_name_with_one_entry_only() {
    let t = fixture_table();
    assert_eq!(t.lookup("貪慾之記", Some("金光戒指")), Some("Andvarius"));
    // the name alone, when the base is not the table's (one entry for the name)
    assert_eq!(t.lookup("貪慾之記", Some("另一個基底")), Some("Andvarius"));
    assert_eq!(t.lookup("貪慾之記", None), Some("Andvarius"));
    // 死亡之聲 names two uniques: the pair decides, the name alone does not
    assert_eq!(t.lookup("死亡之聲", Some("枝條法器")), Some("Deathrattle"));
    assert_eq!(t.lookup("死亡之聲", Some("另一個基底")), None);
    assert_eq!(t.lookup("沒有這個", Some("金光戒指")), None);
}

#[test]
fn tz3_a_name_not_in_the_table_keeps_the_modifier_route() {
    let pack = zh_pack();
    let item = parse(&read("tests/fixtures/items/zh/unique_amulet.txt"), &pack).unwrap();
    let names = fixture_table();
    match resolve(&item, &pack, true, None, None, Some(&names)) {
        ZhResolution::Unique(UniqueMatch::Identified(c)) => assert_eq!(c.name, "Hollow Choir"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn tz4_a_name_hit_the_pack_lacks_falls_back_to_modifiers() {
    let pack = zh_pack();
    let item = parse(&read("tests/fixtures/items/zh/unique_amulet.txt"), &pack).unwrap();
    let names = table_of(&[("空洞聖歌", "日耀項鍊", "Not In The Pack")]);
    match resolve(&item, &pack, true, None, None, Some(&names)) {
        ZhResolution::Unique(UniqueMatch::Identified(c)) => assert_eq!(c.name, "Hollow Choir"),
        other => panic!("{other:?}"),
    }
    // the fixture's own entry for a ring the pack lacks
    let ring =
        read("tests/fixtures/items/zh/unique_ring_andvarius.txt").replace("貪慾之記", "不在包裡");
    let item = parse(&ring, &pack).unwrap();
    assert!(matches!(
        resolve(&item, &pack, true, None, None, Some(&fixture_table())),
        ZhResolution::Unique(_)
    ));
}

#[test]
fn tz5_the_tw_realm_stays_untouched() {
    let pack = zh_pack();
    let names = fixture_table();
    for f in ["unique_ring_andvarius", "unique_amulet"] {
        let item = parse(&read(&format!("tests/fixtures/items/zh/{f}.txt")), &pack).unwrap();
        assert_eq!(
            resolve(&item, &pack, false, None, None, Some(&names)),
            ZhResolution::Untouched,
            "{f}"
        );
    }
    // an unidentified unique stays refused (U6, Z6)
    let item = parse(
        &read("tests/fixtures/items/zh/unique_unidentified.txt"),
        &pack,
    )
    .unwrap();
    assert_eq!(
        resolve(&item, &pack, true, None, None, Some(&names)),
        ZhResolution::Untouched
    );
}

#[test]
fn tz6_the_name_wins_over_a_confident_modifier_winner_which_is_listed_next() {
    let pack = zh_pack();
    let item = parse(&read("tests/fixtures/items/zh/unique_amulet.txt"), &pack).unwrap();
    // the table names the amulet Decoy Choir; its modifiers identify Hollow Choir with confidence
    let names = table_of(&[("空洞聖歌", "日耀項鍊", "Decoy Choir")]);
    let r = resolve(&item, &pack, true, None, None, Some(&names));
    let ZhResolution::NamedUnique { c, by_mods } = &r else {
        panic!("{r:?}");
    };
    assert_eq!(c.name, "Decoy Choir");
    assert!(
        matches!(by_mods, UniqueMatch::Identified(w) if w.name == "Hollow Choir"),
        "{by_mods:?}"
    );
    let cs = unique_candidates(&item, &pack, &r);
    assert_eq!(
        cs.iter()
            .take(2)
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Decoy Choir", "Hollow Choir"]
    );
    let (it, opts) = apply(&item, &QueryOptions::default(), &r);
    let q = build_query(&it, &opts).unwrap();
    assert_eq!(q.body["query"]["name"], "Decoy Choir");
}

#[test]
fn tz12_a_name_alone_hit_yields_to_a_confident_different_modifier_winner() {
    let pack = zh_pack();
    let item = parse(&read("tests/fixtures/items/zh/unique_amulet.txt"), &pack).unwrap();
    // the base is not the table's: only the name matches, and it names Decoy Choir while the
    // modifiers identify Hollow Choir with confidence -> the modifier route's result
    let names = table_of(&[("空洞聖歌", "另一個基底", "Decoy Choir")]);
    match resolve(&item, &pack, true, None, None, Some(&names)) {
        ZhResolution::Unique(UniqueMatch::Identified(c)) => assert_eq!(c.name, "Hollow Choir"),
        other => panic!("{other:?}"),
    }
    // the name alone naming the same unique the modifiers identify still names it
    let names = table_of(&[("空洞聖歌", "另一個基底", "Hollow Choir")]);
    assert!(matches!(
        resolve(&item, &pack, true, None, None, Some(&names)),
        ZhResolution::NamedUnique { ref c, .. } if c.name == "Hollow Choir"
    ));
}
