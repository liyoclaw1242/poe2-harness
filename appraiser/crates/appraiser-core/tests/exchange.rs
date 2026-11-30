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
    let s = summarize_exchange(&offers);
    assert_eq!(s.count, 3);
    assert_eq!(s.pay_currency.as_deref(), Some("exalted"));
    assert_eq!(s.best_ratio.map(|r| r.0), Some(400.0));
    assert_eq!(s.median_ratio.map(|r| r.0), Some(410.0));
    assert_eq!(s.total_stock.0, 15.0);
    assert_eq!(s.label, None);
    let few = summarize_exchange(&arr);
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
