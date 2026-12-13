//! Phase 4.3 (section (p)) in the core: U2 thresholds on synthetic uniques, and U7 over the real
//! pack when one is present (APPRAISER_DATA_DIR or the checkout's data/generated).
use appraiser_core::identify::{identify_by_stats, UniqueMatch};
use appraiser_core::tiers::class_for_base;
use std::path::PathBuf;

fn real_pack() -> Option<appraiser_core::pack::Pack> {
    let dir = std::env::var_os("APPRAISER_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/generated"));
    appraiser_data::load_pack(&dir).ok().map(|(p, _)| p)
}

/// U7's counts over a real pack (printed as they are taken).
struct U7 {
    n: usize,
    itself: usize,
    offered_with: usize,
    offered_without: usize,
    none: usize,
    shared_tested: usize,
    wrong: Vec<String>,
    loo_all: Vec<String>,
    loo_shared: Vec<String>,
    short_identified: Vec<String>,
}

fn u7_measure(pack: &appraiser_core::pack::Pack) -> U7 {
    use appraiser_core::identify::identify_excluding;
    // one entry per name: its class and the union of its variants' hashes (U2's U)
    let mut uniques: Vec<(String, &str, Vec<String>)> = Vec::new();
    for (u, stats) in pack.uniques().iter().zip(pack.unique_stats()) {
        let Some(class) = pack.base(&u.base_type).and_then(class_for_base) else {
            continue;
        };
        match uniques.iter_mut().find(|e| e.0 == u.name) {
            Some(e) => e.2.extend(stats.iter().cloned()),
            None => uniques.push((u.name.clone(), class, stats.clone())),
        }
    }
    let hash = |s: &str| s.split_once('.').map_or(s, |(_, h)| h).to_string();
    for e in uniques.iter_mut() {
        e.2.sort_by_key(|s| hash(s));
        e.2.dedup_by_key(|s| hash(s));
    }
    uniques.retain(|e| !e.2.is_empty());
    let n = uniques.len();
    let (mut itself, mut offered_with, mut offered_without, mut none) = (0, 0, 0, 0);
    let mut wrong = Vec::new();
    let mut loo_all = Vec::new();
    let mut loo_shared = Vec::new();
    let mut shared_tested = 0;
    let mut short_identified = Vec::new();
    let mut short = 0;
    for (name, class, stats) in &uniques {
        let ids: Vec<&str> = stats.iter().map(String::as_str).collect();
        let is_short = ids.len() <= 2;
        short += usize::from(is_short);
        // in the pack
        match identify_by_stats(class, &ids, pack) {
            UniqueMatch::Identified(c) if &c.name == name => {
                itself += 1;
                if is_short {
                    short_identified.push(format!("in pack: {name}"));
                }
            }
            UniqueMatch::Identified(c) => wrong.push(format!(
                "{name} identified as {} ({} of {}, its {})",
                c.name, c.agree, c.of, c.own
            )),
            UniqueMatch::Offered(cs) if cs.iter().any(|c| &c.name == name) => offered_with += 1,
            UniqueMatch::Offered(_) => offered_without += 1,
            UniqueMatch::None => none += 1,
        }
        // leave one out, all lines
        if let UniqueMatch::Identified(c) = identify_excluding(class, &ids, pack, Some(name)) {
            let line = format!(
                "{name} -> {} (agree {}, item {}, its {}; explained {:.2}, covered {:.2})",
                c.name,
                c.agree,
                c.of,
                c.own,
                c.explained(),
                c.covered()
            );
            if is_short {
                short_identified.push(format!("leave one out, all: {line}"));
            }
            loo_all.push(line);
        }
        // leave one out, shared lines only
        let shared: Vec<&str> = ids
            .iter()
            .copied()
            .filter(|id| {
                uniques.iter().any(|(o, oc, os)| {
                    o != name && oc == class && os.iter().any(|s| hash(s) == hash(id))
                })
            })
            .collect();
        if shared.is_empty() {
            continue;
        }
        shared_tested += 1;
        if let UniqueMatch::Identified(c) = identify_excluding(class, &shared, pack, Some(name)) {
            let line = format!(
                "{name} ({} shared of {}) -> {} (agree {}, item {}, its {}; explained {:.2}, covered {:.2})",
                shared.len(), ids.len(), c.name, c.agree, c.of, c.own, c.explained(), c.covered()
            );
            if is_short {
                short_identified.push(format!("leave one out, shared: {line}"));
            }
            loo_shared.push(line);
        }
    }
    let pct = |x: usize| x as f64 * 100.0 / n.max(1) as f64;
    println!("U7: {n} uniques (one per name, variants merged), {short} of them with one or two modifiers");
    println!(
        "U7 in pack: identified as itself {itself} ({:.1}%); offered with itself {offered_with}; identified or offered with itself {} ({:.1}%); offered without itself {offered_without}; neither {none}; identified as a different unique {}",
        pct(itself),
        itself + offered_with,
        pct(itself + offered_with),
        wrong.len()
    );
    println!(
        "U7 leave one out, all lines: identified as anything {} of {n}",
        loo_all.len()
    );
    for l in &loo_all {
        println!("U7   {l}");
    }
    println!(
        "U7 leave one out, shared lines only: identified as anything {} of {shared_tested} with a shared line",
        loo_shared.len()
    );
    for l in &loo_shared {
        println!("U7   {l}");
    }
    println!(
        "U7 one- or two-modifier uniques identified: {}",
        short_identified.len()
    );
    U7 {
        n,
        itself,
        offered_with,
        offered_without,
        none,
        shared_tested,
        wrong,
        loo_all,
        loo_shared,
        short_identified,
    }
}

/// Round 2: ignored on PoB 1.0 data, for D7's reason: 1.0 reworded unique lines ("Rain Skills
/// fire an additional Projectile", "Intimidate enemies when they Hit you", ...) that PoB's
/// `TradeSiteStats.lua`, not refreshed for 1.0, does not carry, so six uniques resolve too few
/// lines and are offered instead of identified (93.8% at 76a451c47; 95.2% on 0.5's pack). The
/// gates stay; `u7b_counts_on_the_1_0_pack_are_pinned` pins the counts until PoB refreshes the file.
#[test]
#[ignore = "upstream: PoB's TradeSiteStats.lua not refreshed for 1.0 (u7b pins the counts)"]
fn u7_in_pack_leave_one_out_and_short_uniques_through_the_production_matcher() {
    let Some(pack) = real_pack() else {
        println!("U7: no generated pack here; skipped (run appraiser-datagen first)");
        return;
    };
    let U7 {
        n,
        itself,
        offered_with,
        wrong,
        loo_all,
        loo_shared,
        short_identified,
        ..
    } = u7_measure(&pack);
    let pct = |x: usize| x as f64 * 100.0 / n.max(1) as f64;
    assert!(
        wrong.is_empty(),
        "identified as a different unique: {wrong:?}"
    );
    assert!(
        pct(itself) >= 95.0,
        "identified as itself {:.1}%",
        pct(itself)
    );
    assert!(
        pct(itself + offered_with) >= 99.0,
        "identified or offered with itself {:.1}%",
        pct(itself + offered_with)
    );
    assert!(loo_all.is_empty(), "leave one out, all lines: {loo_all:?}");
    assert!(
        loo_shared.len() <= 2,
        "leave one out, shared lines: {loo_shared:?}"
    );
    assert!(
        short_identified.is_empty(),
        "one- or two-modifier uniques identified: {short_identified:?}"
    );
}

/// Round 2 companion of the ignored U7, always run when a pack is present: U7's exact counts on
/// the pack made from PoB 76a451c47, so a matcher or identification regression cannot hide
/// behind the ignore. Another pack (another PoB) fails here: regenerate, or re-record on purpose.
#[test]
fn u7b_counts_on_the_1_0_pack_are_pinned() {
    let dir = std::env::var_os("APPRAISER_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/generated"));
    let Ok((pack, meta)) = appraiser_data::load_pack(&dir) else {
        // CI generates the pack before testing (appraiser.yml), so there it is never skipped
        assert!(
            std::env::var_os("CI").is_none(),
            "U7b: no generated pack at {} in CI (the workflow generates it before Test)",
            dir.display()
        );
        println!("U7b: no generated pack here; skipped (run appraiser-datagen first)");
        return;
    };
    assert_eq!(
        meta.pob_commit, "76a451c47424c483ed5efb1e90d8ce1db524119a",
        "U7b's counts are for the pack of PoB 76a451c47"
    );
    let u = u7_measure(&pack);
    assert_eq!(
        (u.n, u.itself, u.offered_with, u.offered_without, u.none),
        (419, 393, 26, 0, 0),
        "U7 counts (uniques, itself, offered with, offered without, neither) moved: run U7 with \
         --ignored; if it identifies >= 95% as itself, remove its #[ignore], else re-record here"
    );
    assert_eq!(
        u.shared_tested, 390,
        "U7 shared-line count moved: run U7 with --ignored; if it identifies >= 95% as itself, \
         remove its #[ignore], else re-record here"
    );
    assert!(u.wrong.is_empty(), "{:?}", u.wrong);
    assert!(u.loo_all.is_empty(), "{:?}", u.loo_all);
    assert!(u.loo_shared.is_empty(), "{:?}", u.loo_shared);
    assert!(u.short_identified.is_empty(), "{:?}", u.short_identified);
}

#[test]
fn c3_base_signatures_per_class_measurement_only() {
    let Some(pack) = real_pack() else {
        println!("C3: no generated pack here; skipped");
        return;
    };
    use std::collections::{BTreeMap, HashMap};
    let mut per: BTreeMap<String, HashMap<String, usize>> = BTreeMap::new();
    for b in pack.bases() {
        let Some(class) = class_for_base(b) else {
            continue;
        };
        let s = b.sig.clone().unwrap_or_default();
        let key = format!(
            "{:?}|{}|{}|{}|{:?}|{:?}",
            b.implicit, s.str, s.dex, s.int, s.attack_rate, s.crit
        );
        *per.entry(class.to_string())
            .or_default()
            .entry(key)
            .or_insert(0) += 1;
    }
    let (mut all, mut told) = (0, 0);
    println!("C3: class | bases | told apart by signature");
    for (class, sigs) in &per {
        let n: usize = sigs.values().sum();
        let unique: usize = sigs.values().filter(|c| **c == 1).count();
        all += n;
        told += unique;
        println!("C3: {class} | {n} | {unique}");
    }
    println!(
        "C3: total | {all} | {told} ({:.0}%)",
        told as f64 * 100.0 / all.max(1) as f64
    );
}

use appraiser_core::item::parse;
use appraiser_core::zh_intl::{lists_agree, resolve, ZhResolution};
use appraiser_data::testpack;

fn fixture(rel: &str) -> String {
    std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/items")
            .join(rel),
    )
    .unwrap()
}

#[test]
fn u2_thresholds_identify_offer_and_never_guess() {
    let pack = testpack::mini_pack_with_uniques();
    let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let all = ids(&[
        "implicit.stat_3917489142",
        "explicit.stat_328541901",
        "explicit.stat_1050105434",
        "explicit.stat_1671376347",
    ]);
    let r = identify_by_stats(
        "Amulets",
        &all.iter().map(String::as_str).collect::<Vec<_>>(),
        &pack,
    );
    assert!(
        matches!(&r, UniqueMatch::Identified(c) if c.name == "Hollow Choir" && c.agree == 4 && c.of == 4),
        "{r:?}"
    );
    // U2 (2026-12-02): two agreeing hashes never identify, even fully explained
    let r = identify_by_stats(
        "Amulets",
        &["explicit.stat_328541901", "implicit.stat_3917489142"],
        &pack,
    );
    assert!(!matches!(r, UniqueMatch::Identified(_)), "{r:?}");
    // explained under 0.8 (two foreign hashes beside the four): offered
    let r = identify_by_stats(
        "Amulets",
        &[
            "implicit.stat_3917489142",
            "explicit.stat_328541901",
            "explicit.stat_1050105434",
            "explicit.stat_1671376347",
            "explicit.stat_1",
            "explicit.stat_2",
        ],
        &pack,
    );
    assert!(
        matches!(&r, UniqueMatch::Offered(cs) if cs[0].name == "Hollow Choir"),
        "{r:?}"
    );
    // the same item with Hollow Choir unknown to the pack: never identified as another
    let r = appraiser_core::identify::identify_excluding(
        "Amulets",
        &all.iter().map(String::as_str).collect::<Vec<_>>(),
        &pack,
        Some("Hollow Choir"),
    );
    assert!(!matches!(r, UniqueMatch::Identified(_)), "{r:?}");
    // one shared line, two candidates at the same score: offered, not guessed
    let r = identify_by_stats("Amulets", &["explicit.stat_1050105434"], &pack);
    match r {
        UniqueMatch::Offered(cs) => assert_eq!(cs.len(), 2),
        other => panic!("{other:?}"),
    }
    // nothing of the class shares a line
    assert_eq!(
        identify_by_stats("Amulets", &["explicit.stat_4080418644"], &pack),
        UniqueMatch::None
    );
    // another class never competes
    assert_eq!(
        identify_by_stats("Rings", &["explicit.stat_1050105434"], &pack),
        UniqueMatch::None
    );
}

#[test]
fn u8_u9_the_zh_amulet_twin_on_intl_resolves_and_english_and_tw_are_untouched() {
    let zh_pack = testpack::mini_pack_zh().with_uniques(testpack::uniques());
    let zh = parse(&fixture("zh/unique_amulet.txt"), &zh_pack).unwrap();
    match resolve(&zh, &zh_pack, true, None, None, None) {
        ZhResolution::Unique(UniqueMatch::Identified(c)) => {
            assert_eq!(
                (c.name.as_str(), c.base_type.as_str()),
                ("Hollow Choir", "Gold Amulet")
            )
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        resolve(&zh, &zh_pack, false, None, None, None),
        ZhResolution::Untouched,
        "TW keeps Chinese names"
    );
    let pack = testpack::mini_pack_with_uniques();
    let en = parse(&fixture("unique_amulet.txt"), &pack).unwrap();
    assert_eq!(
        resolve(&en, &pack, true, None, None, None),
        ZhResolution::Untouched,
        "English keeps its name"
    );
}

#[test]
fn a1_a2_a7_stackables_by_id_and_the_three_list_cases() {
    let zh_pack = testpack::mini_pack_zh();
    let item = parse(&fixture("zh/currency_stack.txt"), &zh_pack).unwrap();
    let tw = testpack::static_entries("tw");
    let intl = testpack::static_entries("intl");
    match resolve(&item, &zh_pack, true, Some(&tw), Some(&intl), None) {
        ZhResolution::Stackable(s) => {
            assert_eq!(s.id, "exalted");
            assert_eq!(s.english.as_deref(), Some("Exalted Orb"));
            assert_eq!(s.on_intl, Some(true));
        }
        other => panic!("{other:?}"),
    }
    let lacking: Vec<_> = intl.iter().filter(|e| e.id != "exalted").cloned().collect();
    assert!(
        matches!(resolve(&item, &zh_pack, true, Some(&tw), Some(&lacking), None), ZhResolution::Stackable(s) if s.on_intl == Some(false))
    );
    assert!(
        matches!(resolve(&item, &zh_pack, true, Some(&tw), None, None), ZhResolution::Stackable(s) if s.on_intl.is_none() && s.english.is_none())
    );
    assert_eq!(
        resolve(&item, &zh_pack, true, None, Some(&intl), None),
        ZhResolution::Untouched,
        "no TW list: NeedZhData applies"
    );
    // A7 on synthetic lists
    let e = |id: &str, g: &str, t: &str| appraiser_core::exchange::StaticEntry {
        id: id.into(),
        group: g.into(),
        text: t.into(),
    };
    let tw = vec![
        e("exalted", "Currency", "崇高石"),
        e("divine", "Currency", "神聖石"),
    ];
    let intl = vec![
        e("exalted", "Currency", "Exalted Orb"),
        e("divine", "Currency", "Divine Orb"),
    ];
    assert_eq!(lists_agree(&tw, &intl), Ok(2));
    let mut bad = intl.clone();
    bad[0].group = "Other".into();
    assert!(lists_agree(&tw, &bad).is_err());
    let mut dup = tw.clone();
    dup.push(dup[0].clone());
    assert!(lists_agree(&dup, &intl).is_err());
    // and on the cached real lists, when present
    if let Some(dir) = std::env::var_os("APPRAISER_TW_DATA") {
        let read = |f: &str| {
            appraiser_core::exchange::parse_static(
                &std::fs::read_to_string(PathBuf::from(&dir).join(f)).unwrap(),
            )
            .unwrap()
        };
        let n = lists_agree(
            &read("pathofexile.tw_static.json"),
            &read("www.pathofexile.com_static.json"),
        )
        .expect("the cached lists agree");
        println!("A7: cached TW and international static lists agree on {n} ids (same group, no repeated text)");
    }
}
