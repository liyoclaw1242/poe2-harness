//! Gates K1–K3: browser links.

mod common;

use appraiser_core::link::*;
use appraiser_core::query::{build_query, QueryOptions};
use appraiser_data::testpack;
use common::*;
use serde_json::Value;

#[test]
fn k1_query_link_encodes_league_and_whole_body() {
    let pack = testpack::mini_pack();
    let q = build_query(&fixture("rare_ring", &pack), &QueryOptions::default()).expect("query");
    let link = query_link("Test League", &q.to_compact());
    let prefix = "https://www.pathofexile.com/trade2/search/poe2/Test%20League?q=";
    assert!(link.starts_with(prefix), "{link}");
    let encoded = &link[prefix.len()..];
    assert!(!encoded.contains(' ') && !encoded.contains('{') && !encoded.contains('"'));
    let decoded = percent_decode(encoded).expect("decodes");
    let v: Value = serde_json::from_str(&decoded).expect("JSON");
    let golden: Value =
        serde_json::from_str(&read("queries/rare_ring.default.nopseudo.json")).unwrap();
    assert_eq!(v, golden);
}

#[test]
fn k1_percent_encoding_round_trips() {
    let s = "Rise of the Abyssal (HC) 標準 {\"a\":[1,2]}/?&=#%+~._-";
    let e = percent_encode(s);
    assert!(
        e.chars()
            .all(|c| c.is_ascii_alphanumeric() || "%-._~".contains(c)),
        "{e}"
    );
    assert_eq!(percent_decode(&e).as_deref(), Some(s));
    assert_eq!(percent_encode("a b"), "a%20b");
    assert_eq!(percent_decode("%zz"), None);
}

#[test]
fn k2_search_id_link() {
    assert_eq!(
        search_link("Test League", "Qtest01"),
        "https://www.pathofexile.com/trade2/search/poe2/Test%20League/Qtest01"
    );
}

#[test]
fn k3_status_option_changes_only_that_field() {
    let pack = testpack::mini_pack();
    let item = fixture("rare_ring", &pack);
    let d = build_query(&item, &QueryOptions::default()).expect("query");
    let a = build_query(
        &item,
        &QueryOptions {
            status: "available".into(),
            ..Default::default()
        },
    )
    .expect("query");
    let dl = query_link("Standard", &d.to_compact());
    let al = query_link("Standard", &a.to_compact());
    let dv: Value =
        serde_json::from_str(&percent_decode(dl.split("?q=").nth(1).unwrap()).unwrap()).unwrap();
    let mut av: Value =
        serde_json::from_str(&percent_decode(al.split("?q=").nth(1).unwrap()).unwrap()).unwrap();
    assert_eq!(dv["query"]["status"]["option"], "securable");
    assert_eq!(av["query"]["status"]["option"], "available");
    av["query"]["status"]["option"] = "securable".into();
    assert_eq!(av, dv);
}
