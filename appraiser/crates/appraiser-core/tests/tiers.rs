//! Gates TI1 (table shape), TI2, TI3, TI4, TI5, TI6, TI7 on hand-built packs.

mod common;

use appraiser_core::num::Num;
use appraiser_core::pack::{ModEntry, ModLine, Pack, SpawnWeight};
use appraiser_core::tiers::*;
use appraiser_data::testpack;
use common::*;

fn m(
    key: &str,
    group: &str,
    level: u32,
    lines: &[(&str, &[[f64; 2]])],
    hashes: &[u64],
    tags: &[(&str, i64)],
) -> ModEntry {
    ModEntry {
        key: key.into(),
        source: "ModItem".into(),
        affix_type: "Prefix".into(),
        affix_name: key.into(),
        group: group.into(),
        level,
        lines: lines
            .iter()
            .map(|(t, r)| ModLine {
                text: t.to_string(),
                ranges: r.iter().map(|x| [Num(x[0]), Num(x[1])]).collect(),
            })
            .collect(),
        spawn_weights: tags
            .iter()
            .map(|(t, w)| SpawnWeight {
                tag: t.to_string(),
                weight: *w,
            })
            .collect(),
        trade_hashes: hashes.to_vec(),
    }
}

fn pack_with(extra: Vec<ModEntry>) -> Pack {
    let mut mods = testpack::mods();
    mods.extend(extra);
    Pack::new(testpack::stats(), mods, testpack::bases())
}

#[test]
fn ti1_table_shape() {
    assert_eq!(class_for_base_type("Two Hand Mace"), Some("Two Hand Maces"));
    assert_eq!(class_for_base_type("Ring"), Some("Rings"));
    assert_eq!(class_for_base_type("Flask"), None);
    assert!(NO_CLASS_TYPES.contains(&"Flask"));
}

#[test]
fn ti2_first_tag_the_base_carries_decides() {
    let blocked = m("T", "G", 1, &[], &[], &[("ring", 0), ("default", 1)]);
    let tags = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(
        !can_spawn(&blocked, &tags(&["default", "ring"])),
        "first match is zero"
    );
    assert!(can_spawn(&blocked, &tags(&["amulet", "default"])));
    assert!(!can_spawn(&blocked, &tags(&["amulet"])), "no tag carried");
}

#[test]
fn ti3_ti4_candidates_ranks_and_label() {
    let pack = testpack::mini_pack();
    let ring = fixture("rare_ring", &pack);
    let t = infer_tiers(&ring, &pack);
    let str_t = t
        .iter()
        .find(|x| x.index == 6)
        .expect("strength modifier inferred");
    assert_eq!(str_t.label, "inferred");
    assert_eq!(str_t.candidates.len(), 1);
    let c = &str_t.candidates[0];
    assert_eq!(
        (
            c.key.as_str(),
            c.level,
            c.rank_from_lowest,
            c.rank_from_highest,
            c.tier_count
        ),
        ("Strength2", 11, 2, 2, 3)
    );
    assert_eq!(c.range, vec![[9.0, 12.0]]);
    assert_eq!(
        c.tier,
        if TIER_ONE_IS_LOWEST {
            c.rank_from_lowest
        } else {
            c.rank_from_highest
        }
    );
    let life = t.iter().find(|x| x.index == 4).unwrap();
    assert_eq!(
        life.label, "unknown",
        "52 is outside every life tier of the mini pack"
    );
    assert!(life.candidates.is_empty());
    let low = parse_ok("Item Class: Rings\nRarity: Rare\nT\nSapphire Ring\n--------\nItem Level: 10\n--------\n+11 to Strength\n", &pack);
    assert_eq!(
        infer_tiers(&low, &pack)[0].label,
        "unknown",
        "required level above item level"
    );
}

#[test]
fn ti5_stated_tier_kept_and_disagreement_noted() {
    let pack = testpack::mini_pack();
    let adv = fixture("advanced_rare", &pack);
    let t = infer_tiers(&adv, &pack);
    let s = t.iter().find(|x| x.index == 6).unwrap();
    assert_eq!(s.stated, Some(7));
    assert!(s.note.as_deref().unwrap_or("").contains("stated"), "{s:?}");
}

#[test]
fn ti6_hybrid_shared_key_first() {
    let hybrid = m(
        "HybridAccuracyPhys1",
        "HybridAccuracyPhys",
        1,
        &[
            ("+(30-40) to Accuracy Rating", &[[30.0, 40.0]]),
            (
                "Adds (2-4) to (6-8) Physical Damage to Attacks",
                &[[2.0, 4.0], [6.0, 8.0]],
            ),
        ],
        &[803737631, 3032590688],
        &[("ring", 1), ("default", 0)],
    );
    let acc = m(
        "Accuracy3",
        "Accuracy",
        1,
        &[("+(30-40) to Accuracy Rating", &[[30.0, 40.0]])],
        &[803737631],
        &[("ring", 1), ("default", 0)],
    );
    let pack = pack_with(vec![acc, hybrid]);
    for name in ["rare_ring", "advanced_rare"] {
        let t = infer_tiers(&fixture(name, &pack), &pack);
        let a = t.iter().find(|x| x.index == 2).unwrap();
        assert_eq!(a.candidates.len(), 2, "{name}");
        assert_eq!(
            a.candidates[0].key, "HybridAccuracyPhys1",
            "{name}: shared key first"
        );
    }
}

#[test]
fn ti7_unknown_base_uses_candidates_common_to_the_class() {
    let pack = testpack::mini_pack();
    let magic = parse_ok("Item Class: Rings\nRarity: Magic\nMystic Ring of the Wrestler\n--------\nItem Level: 40\n--------\n+11 to Strength\n", &pack);
    assert_eq!(magic.base_type, None);
    let t = infer_tiers(&magic, &pack);
    assert_eq!(t.len(), 1);
    assert!(t[0].base_unknown);
    assert_eq!(
        t[0].candidates
            .iter()
            .map(|c| c.key.as_str())
            .collect::<Vec<_>>(),
        vec!["Strength2"]
    );
}

/// B4-1: tier 1 is the best tier.
#[test]
fn b4_1_tier_one_is_the_best() {
    let one_is_lowest = TIER_ONE_IS_LOWEST;
    assert!(!one_is_lowest, "tier 1 is the best");
    let pack = testpack::mini_pack();
    let item = fixture("rare_ring", &pack);
    for t in infer_tiers(&item, &pack) {
        for c in &t.candidates {
            assert_eq!(c.tier, c.rank_from_highest, "{c:?}");
        }
    }
}

fn cand(low: usize, n: usize) -> appraiser_core::tiers::TierCandidate {
    appraiser_core::tiers::TierCandidate {
        key: "X".into(),
        affix_type: "Prefix".into(),
        affix_name: "x".into(),
        level: 1,
        range: vec![[1.0, 2.0]],
        rank_from_lowest: low,
        rank_from_highest: n - low + 1,
        tier_count: n,
        tier: n - low + 1,
    }
}

/// B4-2, B4-3: a stated tier is compared with the rank from the highest; a stated tier above
/// our count says the counts differ.
#[test]
fn b4_2_b4_3_stated_tier_notes() {
    use appraiser_core::tiers::stated_tier_note;
    let c = [cand(2, 11)];
    assert_eq!(
        stated_tier_note(10, &c),
        None,
        "the owner's report: no disagreement"
    );
    let n = stated_tier_note(3, &c).expect("a real disagreement");
    assert!(n.contains("stated tier 3") && n.contains("10"), "{n}");
    let n = stated_tier_note(14, &c).expect("count note");
    assert!(n.contains("count"), "{n}");
    assert!(!n.contains("differs from the inferred"), "{n}");
}
