//! Gates M1–M9: modifier line → trade stat id.

mod common;

use appraiser_core::pack::{Pack, StatEntry};
use appraiser_core::query::{build_query, ModSelection, QueryOptions};
use appraiser_core::stats::{match_stat, LocalPolicy, MatchOptions, MatchOutcome, ModKind};
use appraiser_data::testpack;
use common::*;

fn pack_with(extra: &[(&str, &str)]) -> Pack {
    let mut stats = testpack::stats();
    for (id, text) in extra {
        stats.push(StatEntry {
            id: id.to_string(),
            text: text.to_string(),
            kind: "explicit".into(),
            alt_texts: Vec::new(),
        });
    }
    Pack::new(stats, testpack::mods(), testpack::bases())
}

#[test]
fn m1_numbers_become_hash_plus_dropped_whitespace_normalised() {
    let pack = testpack::mini_pack();
    let mods = mods_of(
        "Rings",
        &["+52 to maximum Life", "  +52   to maximum   Life  "],
        &pack,
    );
    assert_eq!(mods.len(), 2);
    assert_eq!(mods[0].template, "+# to maximum Life");
    assert_eq!(stat_id(&mods[0]), Some("explicit.stat_3299347043"));
    assert_eq!(stat_id(&mods[1]), Some("explicit.stat_3299347043"));
    let crit = mods_of("Rings", &["+1.5% to Critical Hit Chance"], &pack);
    assert_eq!(crit[0].values[0].0, 1.5);
    assert_eq!(stat_id(&crit[0]), Some("explicit.stat_518292764"));
}

#[test]
fn m1_kind_group_first_then_explicit_marked_fallback() {
    let pack = testpack::mini_pack();
    let mods = mods_of(
        "Body Armours",
        &[
            "+12% to Fire Resistance (rune)",
            "+20 to maximum Life (rune)",
        ],
        &pack,
    );
    let own = mods[0].stat.as_ref().expect("rune line matched");
    assert_eq!(own.id, "rune.stat_3372524247");
    assert!(!own.fallback);
    let fb = mods[1].stat.as_ref().expect("fallback match");
    assert_eq!(fb.id, "explicit.stat_3299347043");
    assert!(fb.fallback, "found in explicit. after rune. had no entry");
}

#[test]
fn m2_reduced_uses_increased_entry_negated_when_only_that_exists() {
    let pack = testpack::mini_pack();
    let m = &mods_of("Rings", &["12% reduced Attribute Requirements"], &pack)[0];
    let s = m.stat.as_ref().expect("matched through the opposite word");
    assert_eq!(s.id, "explicit.stat_3639275092");
    assert_eq!(s.value.unwrap().0, -12.0);
    assert!(s.negated);
}

#[test]
fn m2_direct_entry_wins_when_both_exist() {
    let pack = pack_with(&[(
        "explicit.stat_9000000001",
        "#% reduced Attribute Requirements",
    )]);
    let m = &mods_of("Rings", &["12% reduced Attribute Requirements"], &pack)[0];
    let s = m.stat.as_ref().expect("direct match");
    assert_eq!(s.id, "explicit.stat_9000000001");
    assert_eq!(s.value.unwrap().0, 12.0);
    assert!(!s.negated);
}

#[test]
fn m9_literal_numbers_in_stat_text_must_equal_the_line() {
    let pack = testpack::mini_pack();
    let mods = mods_of(
        "Rings",
        &[
            "1% increased Attack Speed per 10 Dexterity",
            "2% increased Attack Speed per 20 Dexterity",
            "1% increased Attack Speed per 15 Dexterity",
        ],
        &pack,
    );
    assert_eq!(mods.len(), 2, "the 'per 15' line matches nothing");
    let a = mods[0].stat.as_ref().unwrap();
    assert_eq!(a.id, "explicit.stat_889691035");
    assert_eq!(
        a.value.unwrap().0,
        1.0,
        "the literal 10 is not the filter value"
    );
    let b = mods[1].stat.as_ref().unwrap();
    assert_eq!(b.id, "explicit.stat_720908147");
    assert_eq!(b.value.unwrap().0, 2.0);
}

#[test]
fn m3_weapon_and_armour_pick_local_ring_picks_global() {
    let pack = testpack::mini_pack();
    let weapon = fixture("rare_weapon", &pack);
    assert_eq!(
        stat_id(&weapon.modifiers[0]),
        Some("fractured.stat_691932474")
    );
    assert_eq!(
        stat_id(&weapon.modifiers[4]),
        Some("explicit.stat_210067635")
    );
    let armour = fixture("rare_body_armour", &pack);
    assert_eq!(
        stat_id(&armour.modifiers[1]),
        Some("explicit.stat_3484657501")
    );
    assert_eq!(
        stat_id(&armour.modifiers[2]),
        Some("explicit.stat_4052037485")
    );
    assert_eq!(
        stat_id(&armour.modifiers[3]),
        Some("explicit.stat_1062208444")
    );

    let on_ring = mods_of(
        "Rings",
        &[
            "+120 to Accuracy Rating (fractured)",
            "10% increased Attack Speed",
            "+80 to Armour",
            "+45 to maximum Energy Shield",
            "24% increased Armour",
        ],
        &pack,
    );
    let ids: Vec<_> = on_ring.iter().map(|m| stat_id(m).unwrap_or("-")).collect();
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
fn m4_two_value_line_gives_the_mean() {
    let pack = testpack::mini_pack();
    let m = &mods_of("Two Hand Maces", &["Adds 21 to 38 Fire Damage"], &pack)[0];
    let values: Vec<f64> = m.values.iter().map(|v| v.0).collect();
    assert_eq!(values, vec![21.0, 38.0]);
    assert_eq!(m.stat.as_ref().unwrap().value.unwrap().0, 29.5);
}

#[test]
fn m5_two_line_stat_matches_consecutive_lines() {
    let pack = testpack::mini_pack();
    let mods = mods_of(
        "Amulets",
        &[
            "Burning Enemies you kill have a 25% chance to Explode, dealing a",
            "tenth of their maximum Life as Fire Damage",
            "+10 to Strength",
        ],
        &pack,
    );
    assert_eq!(mods.len(), 2);
    assert_eq!(mods[0].lines.len(), 2);
    assert_eq!(stat_id(&mods[0]), Some("explicit.stat_1617268696"));
    assert_eq!(mods[0].stat.as_ref().unwrap().value.unwrap().0, 25.0);
    assert_eq!(stat_id(&mods[1]), Some("explicit.stat_4080418644"));
}

#[test]
fn m6_ambiguity_is_reported_and_off_by_default() {
    let pack = testpack::mini_pack();
    let item = parse_ok(
        &rare_with("Rings", &["+30 to Spirit", "+52 to maximum Life"]),
        &pack,
    );
    let m = &item.modifiers[0];
    assert!(m.stat.is_none());
    assert_eq!(
        m.candidates,
        vec!["explicit.stat_2704225257", "explicit.stat_3981240776"]
    );
    for mods in [ModSelection::Default, ModSelection::All] {
        let q = build_query(
            &item,
            &QueryOptions {
                mods,
                ..QueryOptions::default()
            },
        )
        .unwrap();
        let s = q.to_compact();
        assert!(
            !s.contains("2704225257") && !s.contains("3981240776"),
            "{s}"
        );
        assert!(s.contains("3299347043"), "{s}");
    }
}

#[test]
fn m6a_pob_hash_breaks_a_tie_between_duplicate_texts() {
    let pack = testpack::mini_pack();
    let m = &mods_of("Rings", &["+5 to all Attributes"], &pack)[0];
    let s = m.stat.as_ref().expect("resolved by PoB's trade hash");
    assert_eq!(s.id, "explicit.stat_1379411836");
    assert_eq!(s.resolved_by.as_deref(), Some("pob_hash"));
    // without the tie-break the same template is ambiguous
    let out = match_stat(
        &pack,
        ModKind::Explicit,
        "+# to all Attributes",
        &[Some(5.0)],
        MatchOptions {
            local: LocalPolicy::Global,
            pob_tie_break: false,
        },
    );
    assert!(
        matches!(out, MatchOutcome::Ambiguous(ref c) if c.len() == 2),
        "{out:?}"
    );
}

#[test]
fn m7_advanced_copy_matches_its_plain_twin() {
    let pack = testpack::mini_pack();
    let plain = ids_values(&fixture("rare_ring", &pack));
    let advanced = ids_values(&fixture("advanced_rare", &pack));
    assert_eq!(plain.len(), 8);
    assert_eq!(plain, advanced);
}

#[test]
fn m8_every_expected_modifier_names_a_stat_and_is_matched() {
    let pack = testpack::mini_pack();
    let mut checked = 0;
    for name in FIXTURES {
        let want = expected(name);
        let want_mods = want["modifiers"].as_array().cloned().unwrap_or_default();
        let item = fixture(name, &pack);
        assert_eq!(item.modifiers.len(), want_mods.len(), "{name}");
        for (got, w) in item.modifiers.iter().zip(&want_mods) {
            let wid = w["stat"]["id"]
                .as_str()
                .expect("expected file names the stat id");
            assert_eq!(stat_id(got), Some(wid), "{name}: {:?}", got.lines);
            checked += 1;
        }
    }
    assert!(checked >= 50, "checked {checked} modifiers");
}
