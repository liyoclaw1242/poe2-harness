//! Gates BX1–BX4 (core side): exchange body, static ids, response parsing, summary, link.

mod common;

use appraiser_core::exchange::*;
use appraiser_core::link::exchange_link;
use appraiser_core::query::{QueryError, Realm};
use appraiser_data::testpack;
use common::*;
use serde_json::json;

#[test]
fn bx1_body_and_status_rules() {
    let b = build_exchange("divine", "exalted", "online");
    assert_eq!(
        b,
        json!({"query":{"status":{"option":"online"},"have":["exalted"],"want":["divine"]},"sort":{"have":"asc"},"engine":"new"})
    );
    assert_eq!(parse_exchange_status("online"), Ok("online".into()));
    assert_eq!(
        parse_exchange_status("onlineleague"),
        Ok("onlineleague".into())
    );
    assert_eq!(parse_exchange_status("any"), Ok("any".into()));
    for s in ["securable", "available"] {
        assert!(
            matches!(
                parse_exchange_status(s),
                Err(QueryError::InvalidExchangeStatus(_))
            ),
            "{s}"
        );
    }
}

#[test]
fn bx2_static_ids_and_have_default() {
    let intl = testpack::static_entries("intl");
    assert!(testpack::STATIC.len() <= 40);
    assert_eq!(
        static_id(&intl, "Exalted Orb").map(|e| e.id.as_str()),
        Some("exalted")
    );
    assert_eq!(static_id(&intl, "exalted orb"), None, "exact match only");
    let tw = testpack::static_entries("tw");
    assert_eq!(
        static_id(&tw, "崇高石").map(|e| e.id.as_str()),
        Some("exalted")
    );
    assert_eq!(default_have("divine"), "exalted");
    assert_eq!(default_have("exalted"), "divine");
    let parsed = parse_static(&read("http/data_static.json")).expect("static");
    assert!(parsed
        .iter()
        .any(|e| e.id == "primary-calamity-fragment" && e.group == "Fragments"));
    assert!(
        parsed.iter().all(|e| e.id != "sep"),
        "separators are not entries"
    );
}

#[test]
fn bx3_object_and_array_results_and_summary() {
    let (id, offers) =
        parse_exchange_response(&read("http/exchange_object.json")).expect("object form");
    assert_eq!(id.as_deref(), Some("Xtest01"));
    assert_eq!(offers.len(), 3, "an offer without an amount is skipped");
    let (_, arr) = parse_exchange_response(&read("http/exchange_array.json")).expect("array form");
    assert_eq!(arr.len(), 2);
    // CF3 (deliberate update): counted offers, outliers against a reference, median of the rest
    let s = summarize_exchange(&offers, None);
    assert_eq!((s.offers, s.counted, s.outliers), (3, 3, 0));
    assert_eq!(s.pay_currency.as_deref(), Some("exalted"));
    assert_eq!(s.lowest_ratio.map(|r| r.0), Some(400.0));
    assert_eq!(s.median_ratio.map(|r| r.0), Some(410.0));
    assert_eq!(s.total_stock.0, 15.0);
    assert_eq!(s.reference.map(|r| r.0), Some(410.0));
    assert_eq!(
        s.reference_source.as_deref(),
        Some("median of counted offers")
    );
    assert_eq!(s.label, None);
    let few = summarize_exchange(&arr, None);
    assert_eq!(few.median_ratio, None);
    assert_eq!(few.label.as_deref(), Some("few"));
    let text = format!("{offers:?}{}", serde_json::to_string(&s).unwrap());
    assert!(!text.contains("tester"), "no account names");
    let (_, none) =
        parse_exchange_response(&read("http/exchange_empty.json")).expect("zero offers is normal");
    assert!(none.is_empty());
}

#[test]
fn bx4_browser_link() {
    let q = exchange_link_query("divine", "exalted", "online");
    let v: serde_json::Value = serde_json::from_str(&q).unwrap();
    assert_eq!(
        v,
        json!({"exchange":{"status":{"option":"online"},"have":["exalted"],"want":["divine"]}})
    );
    let l = exchange_link(Realm::Intl, "Standard", &q);
    assert!(
        l.starts_with("https://www.pathofexile.com/trade2/exchange/poe2/Standard?q=%7B"),
        "{l}"
    );
    assert!(exchange_link(Realm::Tw, "標準模式", &q)
        .starts_with("https://pathofexile.tw/trade2/exchange/poe2/%E6%A8%99"));
}

fn o(pay: f64, get: f64, stock: Option<f64>) -> Offer {
    Offer {
        pay_amount: pay,
        pay_currency: "exalted".into(),
        get_amount: get,
        get_currency: "divine".into(),
        stock,
    }
}

#[test]
fn cf3_price_fixing_book_with_and_without_a_reference() {
    let mut book: Vec<Offer> = (0..10).map(|_| o(1.0, 1.0, Some(1_000_000.0))).collect();
    book.extend((0..20).map(|i| o(490.0 + i as f64, 1.0, Some(3.0))));
    for reference in [None, Some(500.0)] {
        let s = summarize_exchange(&book, reference);
        assert_eq!(s.counted, 30);
        assert_eq!(s.outliers, 10, "{reference:?}");
        let m = s.median_ratio.unwrap().0;
        assert!((m - 500.0).abs() <= 10.0, "median {m}");
        assert_eq!(s.lowest_ratio.map(|r| r.0), Some(490.0));
        assert_eq!(
            s.total_stock.0, 60.0,
            "stock of the offers kept; never a weight"
        );
        assert_eq!(
            s.reference_source.as_deref(),
            Some(if reference.is_some() {
                "poe.ninja"
            } else {
                "median of counted offers"
            })
        );
    }
}

#[test]
fn cf3_offers_counted_only_with_positive_amounts_and_enough_stock() {
    let s = summarize_exchange(
        &[
            o(0.0, 1.0, None),
            o(10.0, 2.0, Some(1.0)),
            o(10.0, 1.0, None),
            o(11.0, 1.0, Some(1.0)),
            o(12.0, 1.0, Some(4.0)),
        ],
        None,
    );
    assert_eq!((s.offers, s.counted), (5, 3));
}

/// E2: exchange requests default to `any`; `online` and `onlineleague` stay selectable.
#[test]
fn e2_default_exchange_status_is_any() {
    assert_eq!(DEFAULT_EXCHANGE_STATUS, "any");
    for ok in ["any", "online", "onlineleague"] {
        assert_eq!(parse_exchange_status(ok), Ok(ok.into()));
    }
    for bad in ["securable", "available"] {
        assert!(parse_exchange_status(bad).is_err());
    }
}

/// E3: a thin book is not priced: fewer than 3 left, or more than 80% outliers.
#[test]
fn e3_thin_books_give_no_median() {
    let two: Vec<Offer> = vec![o(500.0, 1.0, None), o(505.0, 1.0, None)];
    let s = summarize_exchange(&two, Some(500.0));
    assert_eq!(s.median_ratio, None);
    assert!(s.label.is_some());
    // 17 junk offers, 3 near the reference: 85% outliers
    let mut book: Vec<Offer> = (0..17).map(|_| o(1.0, 1.0, Some(50.0))).collect();
    book.extend((0..3).map(|i| o(500.0 + i as f64, 1.0, Some(2.0))));
    let s = summarize_exchange(&book, Some(500.0));
    assert_eq!((s.counted, s.outliers), (20, 17));
    assert_eq!(s.median_ratio, None, "too thin to price");
    assert_eq!(s.label.as_deref(), Some("thin"));
    // 16 of 20 (80%) is not more than 80%: priced
    let mut book: Vec<Offer> = (0..16).map(|_| o(1.0, 1.0, Some(50.0))).collect();
    book.extend((0..4).map(|i| o(500.0 + i as f64, 1.0, Some(2.0))));
    let s = summarize_exchange(&book, Some(500.0));
    assert!(s.median_ratio.is_some());
}
