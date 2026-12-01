//! Gates Q1–Q9: trade2 request body.

mod common;

use appraiser_core::item::Item;
use appraiser_core::query::*;
use appraiser_data::testpack;
use common::*;
use serde_json::Value;

/// Category ids from trade2 `data/filters`, as embedded in the design document (Q2).
const SITE_CATEGORIES: &[&str] = &[
    "weapon",
    "weapon.onemelee",
    "weapon.unarmed",
    "weapon.claw",
    "weapon.dagger",
    "weapon.onesword",
    "weapon.oneaxe",
    "weapon.onemace",
    "weapon.spear",
    "weapon.flail",
    "weapon.twomelee",
    "weapon.twosword",
    "weapon.twoaxe",
    "weapon.twomace",
    "weapon.warstaff",
    "weapon.talisman",
    "weapon.ranged",
    "weapon.bow",
    "weapon.crossbow",
    "weapon.caster",
    "weapon.wand",
    "weapon.sceptre",
    "weapon.staff",
    "weapon.rod",
    "armour",
    "armour.helmet",
    "armour.chest",
    "armour.gloves",
    "armour.boots",
    "armour.quiver",
    "armour.shield",
    "armour.focus",
    "armour.buckler",
    "accessory",
    "accessory.amulet",
    "accessory.belt",
    "accessory.ring",
    "gem",
    "gem.activegem",
    "gem.supportgem",
    "gem.metagem",
    "jewel",
    "flask",
    "flask.life",
    "flask.mana",
    "flask.charm",
    "map",
    "map.waystone",
    "map.fragment",
    "map.logbook",
    "map.breachstone",
    "map.barya",
    "map.bosskey",
    "map.ultimatum",
    "map.tablet",
    "card",
    "sanctum.relic",
    "currency",
    "currency.omen",
    "currency.socketable",
    "currency.rune",
    "currency.soulcore",
    "currency.idol",
];

// PS6 (deliberate update): phase-1 goldens are the `.nopseudo` variants; the others are the
// pseudo-on default. ME and PF goldens have their own tests.
fn options_for(variant: &str) -> QueryOptions {
    let (variant, pseudo) = match variant.strip_suffix(".nopseudo") {
        Some(v) => (v, false),
        None => (variant, true),
    };
    let mut o = QueryOptions {
        pseudo,
        ..QueryOptions::default()
    };
    match variant {
        "default" => {}
        "available" => o.status = "available".into(),
        "base" => o.include_base = true,
        "tol0" => o.tolerance_pct = 0,
        "mods_1_3" => o.mods = ModSelection::Indices(vec![1, 3]),
        other => panic!("unknown golden variant {other}"),
    }
    o
}

fn goldens() -> Vec<(String, String, Value)> {
    let dir = fixtures_dir().join("queries");
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap() {
        let p = e.unwrap().path();
        let file = p.file_name().unwrap().to_string_lossy().to_string();
        let stem = file.strip_suffix(".json").unwrap();
        let (fixture, variant) = stem.split_once('.').unwrap();
        if variant.starts_with("mech_") || variant.starts_with("props") {
            continue;
        }
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        out.push((fixture.to_string(), variant.to_string(), v));
    }
    out.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    out
}

fn build_ok(item: &Item, o: &QueryOptions) -> BuiltQuery {
    let r = build_query(item, o);
    assert!(r.is_ok(), "build failed: {:?}", r.as_ref().err());
    r.unwrap()
}

fn assert_top_level_order(s: &str) {
    assert!(s.starts_with("{\"query\":"), "{s}");
    assert!(s.ends_with(",\"sort\":{\"price\":\"asc\"}}"), "{s}");
}

#[test]
fn q1_skeleton_status_default_and_accepted_set() {
    let pack = testpack::mini_pack();
    let q = build_ok(&fixture("rare_ring", &pack), &QueryOptions::default());
    assert_eq!(q.body["query"]["status"]["option"], "securable");
    assert_eq!(q.body["query"]["stats"][0]["type"], "and");
    assert_eq!(q.body["sort"]["price"], "asc");
    assert_top_level_order(&q.to_compact());
    for s in ["securable", "available", "onlineleague", "online", "any"] {
        assert_eq!(parse_status(s), Ok(s.to_string()));
    }
    for s in ["", "Securable", "instant", "offline"] {
        assert!(
            matches!(parse_status(s), Err(QueryError::InvalidStatus(_))),
            "{s}"
        );
    }
}

#[test]
fn q2_every_table_category_is_a_site_category() {
    assert!(!CATEGORY_TABLE.is_empty());
    for (class, cat) in CATEGORY_TABLE {
        assert!(
            SITE_CATEGORIES.contains(cat),
            "{class} → {cat} is not a site category"
        );
        assert_eq!(category_for_class(class), Some(*cat));
    }
    assert_eq!(category_for_class("Rings"), Some("accessory.ring"));
    assert_eq!(category_for_class("Body Armours"), Some("armour.chest"));
    assert_eq!(category_for_class("Two Hand Maces"), Some("weapon.twomace"));
    assert_eq!(category_for_class("Stackable Currency"), None);
}

#[test]
fn q_golden_files_equal_built_requests() {
    let pack = testpack::mini_pack();
    let all = goldens();
    assert!(all.len() >= 27, "golden files present");
    let mut failures = Vec::new();
    for (fixture_name, variant, want) in &all {
        let item = fixture(fixture_name, &pack);
        match build_query(&item, &options_for(variant)) {
            Ok(q) => {
                assert_top_level_order(&q.to_compact());
                if q.body != *want {
                    failures.push(format!(
                        "{fixture_name}.{variant}:\n  got  {}\n  want {want}",
                        q.body
                    ));
                }
            }
            Err(e) => failures.push(format!("{fixture_name}.{variant}: {e:?}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn q3_unique_by_name_and_unidentified_by_type() {
    let pack = testpack::mini_pack();
    let q = build_ok(&fixture("unique_amulet", &pack), &QueryOptions::default());
    assert_eq!(q.body["query"]["name"], "Hollow Choir");
    assert_eq!(q.body["query"]["type"], "Gold Amulet");
    assert!(q.body["query"].get("stats").is_none());
    assert!(q.body["query"].get("filters").is_none());
    let u = build_ok(
        &fixture("unique_unidentified", &pack),
        &QueryOptions::default(),
    );
    assert!(u.body["query"].get("name").is_none());
    assert_eq!(
        u.body["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"],
        "unique"
    );
}

#[test]
fn q4_basic_queries_for_currency_gems_waystones() {
    let pack = testpack::mini_pack();
    // round 5 WT1 (deliberate update): a waystone is searched by category, rarity and tier now
    for name in ["currency_stack", "gem"] {
        let q = build_ok(&fixture(name, &pack), &QueryOptions::default());
        assert!(q.basic, "{name} is basic");
        assert!(q.body["query"].get("stats").is_none(), "{name}");
    }
    let gem = build_ok(&fixture("gem", &pack), &QueryOptions::default());
    assert_eq!(
        gem.body["query"]["filters"]["misc_filters"]["filters"]["gem_level"]["min"],
        15
    );
    assert!(!build_ok(&fixture("rare_ring", &pack), &QueryOptions::default()).basic);
}

#[test]
fn q5_default_selection_and_overrides() {
    let pack = testpack::mini_pack();
    assert_eq!(parse_mod_selection("all"), Ok(ModSelection::All));
    assert_eq!(parse_mod_selection("none"), Ok(ModSelection::None));
    assert_eq!(
        parse_mod_selection("1,3"),
        Ok(ModSelection::Indices(vec![1, 3]))
    );
    assert_eq!(
        parse_mod_selection(" 2 , 4 "),
        Ok(ModSelection::Indices(vec![2, 4]))
    );
    for bad in ["0", "x", "1,,2", ""] {
        assert!(parse_mod_selection(bad).is_err(), "{bad}");
    }
    let ring = fixture("rare_ring", &pack);
    let d = build_ok(&ring, &QueryOptions::default());
    assert_eq!(d.filters.len(), 7, "implicit off by default");
    assert_eq!(d.filters[0].index, 2);
    let all = build_ok(
        &ring,
        &QueryOptions {
            mods: ModSelection::All,
            ..Default::default()
        },
    );
    assert_eq!(all.filters.len(), 8);
    let none = build_ok(
        &ring,
        &QueryOptions {
            mods: ModSelection::None,
            ..Default::default()
        },
    );
    assert!(none.body["query"].get("stats").is_none());
    let body_armour = fixture("rare_body_armour", &pack);
    let ba = build_ok(&body_armour, &QueryOptions::default());
    assert!(!ba.to_compact().contains("rune."), "rune off by default");
    let desecrated = build_ok(&fixture("rare_desecrated", &pack), &QueryOptions::default());
    let s = desecrated.to_compact();
    assert!(
        s.contains("desecrated.stat_2923486259") && !s.contains("enchant."),
        "{s}"
    );
    assert_eq!(
        build_query(
            &ring,
            &QueryOptions {
                mods: ModSelection::Indices(vec![99]),
                ..Default::default()
            }
        )
        .err(),
        Some(QueryError::ModIndexOutOfRange(99))
    );
}

fn b(v: f64, t: u32) -> (Option<f64>, Option<f64>) {
    let r = filter_bounds(v, t);
    (r.min.map(|x| x.0), r.max.map(|x| x.0))
}

#[test]
fn q6_bounds_required_cases() {
    // B11 (deliberate update): the allowance rounds down; see phase42.rs for the full table
    assert_eq!(b(80.0, 10), (Some(72.0), None));
    assert_eq!(b(1.0, 10), (Some(1.0), None));
    assert_eq!(b(3.0, 50), (Some(2.0), None));
    assert_eq!(b(10.0, 10), (Some(9.0), None));
    assert_eq!(b(1.5, 10), (Some(1.35), None));
    assert_eq!(b(0.05, 90), (Some(0.01), None));
    assert_eq!(b(-12.0, 10), (None, Some(-11.0)));
    assert_eq!(b(-1.0, 50), (None, Some(-1.0)));
    assert_eq!(b(-1.5, 10), (None, Some(-1.35)));
    assert_eq!(b(80.0, 0), (Some(80.0), None));
    assert_eq!(b(80.0, 100), (None, None));
    assert_eq!(b(0.0, 10), (None, None));
    assert_eq!(b(-12.0, 0), (None, Some(-12.0)));
}

#[test]
fn q6_presence_only_filter_has_no_value_key() {
    let pack = testpack::mini_pack();
    let q = build_ok(
        &fixture("rare_ring", &pack),
        &QueryOptions {
            tolerance_pct: 100,
            ..Default::default()
        },
    );
    let f = &q.body["query"]["stats"][0]["filters"][0];
    assert_eq!(f["id"], "explicit.stat_803737631");
    assert!(f.get("value").is_none(), "{f}");
}

#[test]
fn q7_deselected_modifiers_are_omitted() {
    let pack = testpack::mini_pack();
    let q = build_ok(
        &fixture("rare_ring", &pack),
        &QueryOptions {
            mods: ModSelection::Indices(vec![1, 3]),
            ..Default::default()
        },
    );
    let s = q.to_compact();
    assert_eq!(
        q.body["query"]["stats"][0]["filters"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(!s.contains("disabled"), "{s}");
}

fn assert_no_empty_or_null(v: &Value, path: &str) {
    match v {
        Value::Null => panic!("null at {path}"),
        Value::Object(m) => {
            assert!(!m.is_empty(), "empty object at {path}");
            for (k, x) in m {
                assert_no_empty_or_null(x, &format!("{path}.{k}"));
            }
        }
        Value::Array(a) => {
            assert!(!a.is_empty(), "empty array at {path}");
            for (i, x) in a.iter().enumerate() {
                assert_no_empty_or_null(x, &format!("{path}[{i}]"));
            }
        }
        _ => {}
    }
}

#[test]
fn q8_no_empty_groups_no_nulls_and_byte_identical() {
    let pack = testpack::mini_pack();
    for name in FIXTURES {
        let item = fixture(name, &pack);
        for mods in [ModSelection::Default, ModSelection::All, ModSelection::None] {
            let o = QueryOptions {
                mods,
                ..Default::default()
            };
            let a = build_ok(&item, &o);
            assert_no_empty_or_null(&a.body, name);
            assert_eq!(a.to_compact(), build_ok(&item, &o).to_compact(), "{name}");
        }
    }
}

#[test]
fn q9_realm_intl_only_in_phase_1() {
    // DR1 (deliberate update): tw is accepted from phase 2
    assert_eq!(parse_realm("intl"), Ok(Realm::Intl));
    assert_eq!(parse_realm("tw"), Ok(Realm::Tw));
    assert!(matches!(
        parse_realm("xx"),
        Err(QueryError::UnknownRealm(_))
    ));
}

#[test]
fn q5_requested_modifier_without_filter_is_noted() {
    let pack = testpack::mini_pack();
    let item = appraiser_core::item::parse(
        &rare_with(
            "Rings",
            &[
                "+30 to Spirit",
                "+52 to maximum Life",
                "Some unknown line 5",
            ],
        ),
        &pack,
    )
    .unwrap();
    let q = build_ok(
        &item,
        &QueryOptions {
            mods: ModSelection::Indices(vec![1, 2]),
            ..Default::default()
        },
    );
    assert_eq!(q.filters.len(), 1);
    assert_eq!(q.notes.len(), 1, "{:?}", q.notes);
    assert!(
        q.notes[0].contains("[1]") && q.notes[0].contains("ambiguous"),
        "{}",
        q.notes[0]
    );
    let d = build_ok(&item, &QueryOptions::default());
    assert!(d.notes.is_empty(), "default selection adds no notes");
}
