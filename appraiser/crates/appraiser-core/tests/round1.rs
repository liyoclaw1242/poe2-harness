//! Loop round 1, section (l): RR (rarity-aware search) and PC (buyout currency) in the core.
mod common;
use appraiser_core::query::{build_query, QueryError, QueryOptions, Realm};
use appraiser_data::testpack;
use common::*;
use serde_json::{json, Value};

fn body(name: &str, opts: &QueryOptions) -> Value {
    let pack = testpack::mini_pack();
    build_query(&fixture(name, &pack), opts).unwrap().body
}

fn type_filter(b: &Value, name: &str) -> Value {
    b["query"]["filters"]["type_filters"]["filters"][name].clone()
}

#[test]
fn rr1_default_rarity_follows_the_copied_item() {
    let d = QueryOptions::default();
    // red on f18acd8: the magic wand searched `nonunique`
    assert_eq!(
        type_filter(&body("magic_wand", &d), "rarity"),
        json!({ "option": "magic" })
    );
    for rare in ["rare_ring", "rare_body_armour", "rare_weapon", "jewel"] {
        assert_eq!(
            type_filter(&body(rare, &d), "rarity"),
            json!({ "option": "nonunique" }),
            "{rare}"
        );
    }
    // uniques unchanged: a name search, and `unique` for an unidentified one
    let u = body("unique_amulet", &d);
    assert!(u["query"]["name"].is_string());
    assert_eq!(type_filter(&u, "rarity"), Value::Null);
    assert_eq!(
        type_filter(&body("unique_unidentified", &d), "rarity"),
        json!({ "option": "unique" })
    );
}

#[test]
fn rr2_normal_equipment_searches_base_rarity_and_item_level() {
    let pack = testpack::mini_pack();
    let item = fixture("normal_base", &pack);
    let b = build_query(&item, &QueryOptions::default()).unwrap();
    assert!(!b.basic, "no longer a bare base-type search");
    assert_eq!(b.body["query"]["type"], json!("Iron Greaves"));
    assert_eq!(
        type_filter(&b.body, "rarity"),
        json!({ "option": "normal" })
    );
    assert_eq!(type_filter(&b.body, "ilvl"), json!({ "min": 15 }));
    // unticking removes the filter, nothing else
    let off = build_query(
        &item,
        &QueryOptions {
            normal_ilvl: false,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(type_filter(&off.body, "ilvl"), Value::Null);
    let mut without = b.body.clone();
    without["query"]["filters"]["type_filters"]["filters"]
        .as_object_mut()
        .unwrap()
        .remove("ilvl");
    assert_eq!(off.body, without);
    // the switch exists for Normal items only in this round
    let magic_off = body(
        "magic_wand",
        &QueryOptions {
            normal_ilvl: false,
            ..Default::default()
        },
    );
    assert_eq!(magic_off, body("magic_wand", &QueryOptions::default()));
}

#[test]
fn rr3_rr4_a_rarity_choice_overrides_the_default_with_the_site_ids() {
    for (choice, sent) in [
        ("as-copied", "magic"),
        ("normal", "normal"),
        ("magic", "magic"),
        ("rare", "rare"),
        ("nonunique", "nonunique"),
    ] {
        let o = QueryOptions {
            rarity: choice.into(),
            ..Default::default()
        };
        assert_eq!(
            type_filter(&body("magic_wand", &o), "rarity"),
            json!({ "option": sent }),
            "{choice}"
        );
    }
    // a unique is never changed by the choice
    let o = QueryOptions {
        rarity: "rare".into(),
        ..Default::default()
    };
    assert_eq!(
        body("unique_amulet", &o),
        body("unique_amulet", &QueryOptions::default())
    );
    let pack = testpack::mini_pack();
    let bad = build_query(
        &fixture("magic_wand", &pack),
        &QueryOptions {
            rarity: "white".into(),
            ..Default::default()
        },
    );
    assert!(matches!(bad, Err(QueryError::InvalidRarity(_))));
}

#[test]
fn rr5_traditional_chinese_magic_item_on_tw_searches_magic() {
    let pack = testpack::mini_pack_zh();
    let text = read("items/zh/magic_wand.txt");
    let item = appraiser_core::item::parse(&text, &pack).unwrap();
    let o = QueryOptions {
        realm: Realm::Tw,
        ..Default::default()
    };
    let b = build_query(&item, &o).unwrap().body;
    assert_eq!(type_filter(&b, "rarity"), json!({ "option": "magic" }));
    let r = build_query(
        &item,
        &QueryOptions {
            rarity: "nonunique".into(),
            ..o
        },
    )
    .unwrap()
    .body;
    assert_eq!(type_filter(&r, "rarity"), json!({ "option": "nonunique" }));
}

#[test]
fn pc1_price_currency_is_one_trade_filter_and_absent_for_any() {
    for name in FIXTURES {
        let pack = testpack::mini_pack();
        let item = fixture(name, &pack);
        let Ok(any) = build_query(&item, &QueryOptions::default()) else {
            continue;
        };
        assert!(
            any.body["query"]["filters"].get("trade_filters").is_none(),
            "{name}: `any` sends no price filter"
        );
        for c in ["exalted_divine", "exalted", "divine", "chaos"] {
            let o = QueryOptions {
                price_currency: c.into(),
                ..Default::default()
            };
            let b = build_query(&item, &o).unwrap().body;
            assert_eq!(
                b["query"]["filters"]["trade_filters"],
                json!({ "filters": { "price": { "option": c } } }),
                "{name} {c}"
            );
            // nothing else moves
            let mut rest = b.clone();
            let f = rest["query"]["filters"].as_object_mut().unwrap();
            f.remove("trade_filters");
            if f.is_empty() {
                rest["query"].as_object_mut().unwrap().remove("filters");
            }
            assert_eq!(rest, any.body, "{name} {c}");
        }
    }
    let pack = testpack::mini_pack();
    let bad = build_query(
        &fixture("rare_ring", &pack),
        &QueryOptions {
            price_currency: "mirror".into(),
            ..Default::default()
        },
    );
    assert!(matches!(bad, Err(QueryError::InvalidPriceCurrency(_))));
}
