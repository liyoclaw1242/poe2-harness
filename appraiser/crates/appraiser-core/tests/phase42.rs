//! Phase 4.2 in the core: B11 (tolerance rounds the allowance down; fixed-value tiers) and N2
//! (the converted estimate names its lowest).

mod common;

use appraiser_core::ninja::{convert, ExchangeOverview, NinjaLine};
use appraiser_core::price::Listing;
use appraiser_core::query::*;
use appraiser_core::tiers::{fixed_value_indices, infer_tiers};
use appraiser_data::testpack;
use common::*;
use std::collections::BTreeMap;

fn b(v: f64, t: u32) -> (Option<f64>, Option<f64>) {
    let r = filter_bounds(v, t);
    (r.min.map(|x| x.0), r.max.map(|x| x.0))
}

/// B11-2: the required cases.
#[test]
fn b11_2_allowance_rounds_down() {
    type Case = (f64, u32, (Option<f64>, Option<f64>));
    let cases: [Case; 16] = [
        (4.0, 10, (Some(4.0), None)),
        (80.0, 10, (Some(72.0), None)),
        (52.0, 10, (Some(47.0), None)),
        (31.0, 10, (Some(28.0), None)),
        (19.0, 10, (Some(18.0), None)),
        (10.0, 10, (Some(9.0), None)),
        (1.0, 10, (Some(1.0), None)),
        (3.0, 50, (Some(2.0), None)),
        (1.5, 10, (Some(1.35), None)),
        (0.05, 90, (Some(0.01), None)),
        (-12.0, 10, (None, Some(-11.0))),
        (-1.0, 50, (None, Some(-1.0))),
        (-1.5, 10, (None, Some(-1.35))),
        (80.0, 0, (Some(80.0), None)),
        (80.0, 100, (None, None)),
        (0.0, 10, (None, None)),
    ];
    for (v, t, want) in cases {
        assert_eq!(b(v, t), want, "{v} @ {t}%");
    }
}

/// B11-3: when every tier candidate of a modifier has a single value, the bound is the value.
#[test]
fn b11_3_fixed_value_tiers_get_no_allowance() {
    let pack = testpack::mini_pack();
    let item = parse_ok(
        "Item Class: Rings\nRarity: Rare\nT\nSapphire Ring\n--------\nItem Level: 80\n--------\n+24% to Cold Resistance (implicit)\n--------\n+11 to Strength\n",
        &pack,
    );
    let tiers = infer_tiers(&item, &pack);
    let fixed = fixed_value_indices(&tiers);
    // a candidate list made of single values marks the index; the mini pack's Strength tiers are
    // ranges, so nothing is fixed here
    assert!(fixed.is_empty(), "{fixed:?}");
    let opts = QueryOptions {
        fixed_values: vec![2],
        ..Default::default()
    };
    let q = build_query(&item, &opts).unwrap();
    let f = q
        .filters
        .iter()
        .find(|f| f.index == 2)
        .expect("strength filter");
    assert_eq!(
        f.min.map(|m| m.0),
        Some(11.0),
        "fixed value: the value itself"
    );
    let q = build_query(&item, &QueryOptions::default()).unwrap();
    let f = q.filters.iter().find(|f| f.index == 2).unwrap();
    assert_eq!(f.min.map(|m| m.0), Some(10.0), "11 @10%: allowance 1");
}

fn line(id: &str, value: f64) -> NinjaLine {
    NinjaLine {
        id: id.into(),
        name: None,
        category: None,
        value,
        volume: None,
        max_volume_currency: None,
        max_volume_rate: None,
        change: None,
        sparkline: Vec::new(),
    }
}

fn l(amount: f64, cur: &str) -> Listing {
    Listing {
        amount: Some(amount),
        currency: Some(cur.into()),
        indexed: None,
        detail: None,
    }
}

/// N2: the report's case, one cheap aug and nine regal.
#[test]
fn n2_lowest_names_its_own_price_and_the_common_lowest() {
    let ov = ExchangeOverview {
        primary: Some("divine".into()),
        rates: BTreeMap::new(),
        lines: vec![
            line("exalted", 0.0025),
            line("aug", 0.00002875),
            line("regal", 0.0005),
        ],
    };
    let mut listings = vec![l(1.0, "aug")];
    listings.extend((0..9).map(|i| l(1.0 + i as f64, "regal")));
    let c = convert(&listings, &ov).unwrap();
    assert_eq!(c.lowest_exalted.0, 0.0115);
    assert_eq!(c.lowest_amount.0, 1.0);
    assert_eq!(c.lowest_currency, "aug");
    let common = c
        .common_lowest
        .expect("aug has fewer than 3 listings, regal has 9");
    assert_eq!(common.currency, "regal");
    assert_eq!(common.amount.0, 1.0);
    assert_eq!(common.exalted.0, 0.2);
    // nothing extra when the lowest's own currency is common
    let only: Vec<Listing> = (0..5).map(|i| l(1.0 + i as f64, "regal")).collect();
    assert!(convert(&only, &ov).unwrap().common_lowest.is_none());
}

/// Display units: conversion through the fixture's rate table, and the precision per unit.
#[test]
fn display_units_conversion_and_precision() {
    use appraiser_core::ninja::{
        convert_to, parse_exchange_overview, round_unit, units_per_primary,
    };
    let ov = parse_exchange_overview(&read("http/ninja/exchange_currency.json")).unwrap();
    // fixture: primary divine; exalted line value 0.0025 divine
    assert_eq!(units_per_primary(&ov, "divine"), Some(1.0));
    assert_eq!(units_per_primary(&ov, "exalted"), Some(400.0));
    let chaos = units_per_primary(&ov, "chaos").expect("chaos rate");
    assert!(chaos > 0.0);
    assert_eq!(convert_to(1.0, "divine", &ov, "exalted"), Some(400.0));
    assert_eq!(convert_to(200.0, "exalted", &ov, "divine"), Some(0.5));
    assert!(
        convert_to(3.0, "mystery-coin", &ov, "exalted").is_none(),
        "never a guess"
    );
    assert_eq!(round_unit(0.123_456, "divine"), 0.12);
    assert_eq!(round_unit(517.4, "exalted"), 517.0);
    assert_eq!(round_unit(3.46, "exalted"), 3.5);
    assert_eq!(round_unit(12.6, "chaos"), 13.0);
    assert_eq!(round_unit(0.0115, "chaos"), 0.0);
}
