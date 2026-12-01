//! Gates N1, N2, N3 (type table), N6, N9 (core side).

mod common;

use appraiser_core::ninja::*;
use appraiser_core::price::Listing;
use common::*;

fn ov() -> ExchangeOverview {
    parse_exchange_overview(&read("http/ninja/exchange_currency.json")).expect("parses")
}

#[test]
fn n1_exchange_lines_joined_by_id_tolerant_of_nulls() {
    let o = ov();
    assert_eq!(o.primary.as_deref(), Some("divine"));
    assert_eq!(o.rates.get("exalted"), Some(&400.0));
    let ids: Vec<&str> = o.lines.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["divine", "exalted", "chaos", "regal", "42"],
        "null value and id-less lines skipped"
    );
    let ex = &o.lines[1];
    assert_eq!(ex.name.as_deref(), Some("Exalted Orb"));
    assert_eq!(ex.category.as_deref(), Some("Currency"));
    assert_eq!(ex.sparkline.len(), 7);
    assert_eq!(ex.change, Some(-4.0));
    assert_eq!(
        o.lines[4].name.as_deref(),
        Some("Test Numeric Orb"),
        "numeric ids join"
    );
    assert_eq!(o.lines[3].change, None);
    assert!(
        parse_exchange_overview(&read("http/ninja/empty_lines.json"))
            .unwrap()
            .lines
            .is_empty()
    );
}

#[test]
fn n2_item_overview_dedup_and_confidence() {
    let items = parse_item_overview(&read("http/ninja/items_accessories.json")).expect("parses");
    let choir: Vec<&NinjaItem> = items.iter().filter(|i| i.name == "Hollow Choir").collect();
    assert_eq!(choir.len(), 1, "highest count kept");
    assert_eq!(choir[0].price, 0.5);
    assert_eq!(choir[0].count, Some(40));
    assert_eq!(choir[0].change, Some(-12.5));
    assert!(!choir[0].low_confidence);
    let low = items.iter().find(|i| i.name == "Test Band").unwrap();
    assert!(low.low_confidence, "count 1..4 is low confidence");
    assert!(items
        .iter()
        .any(|i| i.name == "No Count Band" && i.count.is_none()));
    assert!(
        items.iter().all(|i| i.name != "No Price Band"),
        "a line without a price is skipped"
    );
    assert!(ITEM_KEYS.price.contains(&"primaryValue"));
}

#[test]
fn n3_type_tables() {
    assert_eq!(item_type_for_class("Rings"), Some("UniqueAccessories"));
    assert_eq!(item_type_for_class("Body Armours"), Some("UniqueArmours"));
    assert_eq!(item_type_for_class("Two Hand Maces"), Some("UniqueWeapons"));
    assert_eq!(item_type_for_class("Jewels"), Some("UniqueJewels"));
    assert_eq!(item_type_for_class("Stackable Currency"), None);
    assert_eq!(exchange_type_for(Some("Fragments")), "Fragments");
    assert_eq!(exchange_type_for(Some("Waystones")), "Currency");
    assert_eq!(exchange_type_for(None), "Currency");
    for t in ITEM_TYPES {
        assert!(t.starts_with("Unique"));
    }
}

#[test]
fn n6_currency_quote() {
    let q = currency_quote(&ov(), "Exalted Orb", Some(12)).expect("quote");
    assert_eq!(q.primary, "divine");
    assert_eq!(q.rate_primary.0, 0.0025);
    assert_eq!(q.rate_exalted.map(|r| r.0), Some(1.0));
    assert_eq!(q.change_pct.map(|c| c.0), Some(-4.0));
    assert_eq!(q.sparkline.len(), 7);
    assert_eq!(q.volume.map(|v| v.0), Some(60.0));
    assert_eq!(q.stack_total_primary.map(|v| v.0), Some(0.03));
    assert_eq!(q.stack_total_exalted.map(|v| v.0), Some(12.0));
    assert!(currency_quote(&ov(), "Unknown Orb", None).is_none());
}

fn l(amount: f64, cur: &str) -> Listing {
    Listing {
        amount: Some(amount),
        currency: Some(cur.into()),
        indexed: None,
        detail: None,
    }
}

#[test]
fn n9_converted_estimate_with_few_rule() {
    let o = ov();
    let listings = vec![
        l(1.0, "divine"),
        l(200.0, "exalted"),
        l(40.0, "chaos"),
        l(3.0, "mystery-coin"),
    ];
    let c = convert(&listings, &o).expect("converted");
    assert_eq!(c.count, 3);
    assert_eq!(c.skipped, 1);
    // in exalted: divine 400, 200 exalted, 40 chaos = 2 divine*... 40 * 0.05 = 2 div = 800 ex
    assert_eq!(c.lowest_exalted.0, 200.0);
    assert_eq!(c.median_exalted.map(|m| m.0), Some(400.0));
    assert_eq!(c.lowest_divine, None, "lowest is below one divine");
    assert_eq!(c.median_divine.map(|m| m.0), Some(1.0));
    let few = convert(&[l(1.0, "divine"), l(2.0, "divine")], &o).unwrap();
    assert_eq!(few.median_exalted, None);
    assert_eq!(few.label.as_deref(), Some("few"));
    assert!(convert(&[l(3.0, "mystery-coin")], &o).is_none());
}

#[test]
fn ls3_exalted_listings_convert_to_themselves() {
    // the core rate and the exalted line can disagree slightly (seen in the live run)
    let body = r#"{"core":{"items":[],"rates":{"exalted":506.0},"primary":"divine"},
        "lines":[{"id":"exalted","primaryValue":0.001976},{"id":"divine","primaryValue":1}],"items":[]}"#;
    let o = parse_exchange_overview(body).unwrap();
    let c = convert(
        &[l(15.0, "exalted"), l(40.0, "exalted"), l(60.0, "exalted")],
        &o,
    )
    .unwrap();
    assert_eq!(c.lowest_exalted.0, 15.0);
    assert_eq!(c.median_exalted.map(|m| m.0), Some(40.0));
    assert_eq!(
        currency_quote(&o, "exalted", Some(3))
            .unwrap()
            .stack_total_exalted
            .map(|v| v.0),
        Some(3.0)
    );
}

#[test]
fn n2_live_keys_spark_line_and_primary() {
    let body = read("http/ninja/items_accessories.json");
    assert!(
        body.contains("\"sparkLine\""),
        "fixture follows the live shape"
    );
    assert_eq!(overview_primary(&body).as_deref(), Some("divine"));
    assert_eq!(ITEM_KEYS.change[0], "sparkLine.totalChange");
}
