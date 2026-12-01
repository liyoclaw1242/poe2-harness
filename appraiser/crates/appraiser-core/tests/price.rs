//! Gates S1–S3: listing summary.

use appraiser_core::price::*;

fn l(amount: Option<f64>, currency: &str, indexed: &str) -> Listing {
    Listing {
        amount,
        currency: if currency.is_empty() {
            None
        } else {
            Some(currency.into())
        },
        indexed: Some(indexed.into()),
        detail: None,
    }
}

#[test]
fn s1_per_currency_count_lowest_median_and_few() {
    let t = "2026-11-30T10:00:00Z";
    let listings = vec![
        l(Some(5.0), "exalted", t),
        l(Some(3.0), "exalted", t),
        l(Some(4.0), "exalted", t),
        l(Some(6.0), "exalted", t),
        l(Some(1.0), "divine", t),
    ];
    let s = summarize(&listings, parse_iso8601(t).unwrap());
    assert_eq!(s.currencies.len(), 2);
    let ex = &s.currencies[0];
    assert_eq!(
        (ex.currency.as_str(), ex.count, ex.lowest.0),
        ("exalted", 4, 3.0)
    );
    assert_eq!(ex.median.map(|m| m.0), Some(4.5));
    assert_eq!(ex.label, None);
    let dv = &s.currencies[1];
    assert_eq!(
        (dv.currency.as_str(), dv.count, dv.lowest.0),
        ("divine", 1, 1.0)
    );
    assert_eq!(dv.median, None);
    assert_eq!(dv.label.as_deref(), Some("few"));
    assert_eq!(s.note, PER_CURRENCY_NOTE);
    let odd = summarize(
        &[
            l(Some(10.0), "chaos", t),
            l(Some(1.0), "chaos", t),
            l(Some(2.0), "chaos", t),
        ],
        0,
    );
    assert_eq!(odd.currencies[0].median.map(|m| m.0), Some(2.0));
}

#[test]
fn s2_unpriced_listings_counted_and_excluded() {
    let t = "2026-11-30T10:00:00Z";
    let s = summarize(
        &[
            l(Some(2.0), "exalted", t),
            l(None, "", t),
            l(None, "exalted", t),
        ],
        0,
    );
    assert_eq!(s.unpriced, 2);
    assert_eq!(s.currencies.len(), 1);
    assert_eq!(s.currencies[0].count, 1);
    assert_eq!(s.listings.len(), 1);
}

#[test]
fn s3_output_carries_price_currency_and_age_only() {
    let now = parse_iso8601("2026-11-30T12:00:00Z").unwrap();
    assert_eq!(parse_iso8601("2026-11-30T10:00:00Z"), Some(now - 7200));
    assert_eq!(parse_iso8601("2026-11-30T13:00:00.123+01:00"), Some(now));
    let s = summarize(&[l(Some(2.0), "exalted", "2026-11-30T10:00:00Z")], now);
    assert_eq!(s.listings[0].age_seconds, Some(7200));
    let v = serde_json::to_value(&s).unwrap();
    let keys: Vec<&String> = v["listings"][0].as_object().unwrap().keys().collect();
    assert_eq!(keys, vec!["age_seconds", "amount", "currency"]);
    let text = v.to_string();
    assert!(!text.contains("account"), "{text}");
}
