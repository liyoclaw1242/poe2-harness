//! Gates RL1, RL3, DR3: realms in links and requests.

mod common;

use appraiser_core::link::*;
use appraiser_core::query::*;
use appraiser_data::testpack;
use common::*;
use std::collections::HashSet;
use std::sync::Arc;

fn zh(name: &str) -> String {
    read(&format!("items/zh/{name}.txt"))
}

#[test]
fn rl1_links_use_the_realm_host_and_utf8_league() {
    assert_eq!(site_for(Realm::Intl), "https://www.pathofexile.com");
    assert_eq!(site_for(Realm::Tw), "https://pathofexile.tw");
    let l = search_link_realm(Realm::Tw, "標準模式", "Q1");
    assert_eq!(
        l,
        "https://pathofexile.tw/trade2/search/poe2/%E6%A8%99%E6%BA%96%E6%A8%A1%E5%BC%8F/Q1"
    );
    let q = query_link_realm(Realm::Tw, "標準模式", "{}");
    assert!(
        q.starts_with(
            "https://pathofexile.tw/trade2/search/poe2/%E6%A8%99%E6%BA%96%E6%A8%A1%E5%BC%8F?q="
        ),
        "{q}"
    );
    assert_eq!(
        query_link_realm(Realm::Intl, "Standard", "{}"),
        query_link("Standard", "{}")
    );
    assert_eq!(parse_realm("tw"), Ok(Realm::Tw), "DR1: tw is accepted now");
}

fn opts(realm: Realm) -> QueryOptions {
    QueryOptions {
        realm,
        ..Default::default()
    }
}

#[test]
fn rl3_supported_combinations_and_refusals() {
    let pack = testpack::mini_pack_zh();
    // intl + English: everything
    assert!(build_query(&fixture("unique_amulet", &pack), &opts(Realm::Intl)).is_ok());
    // tw + zh: everything (names in Chinese)
    let u =
        build_query(&parse_ok(&zh("unique_amulet"), &pack), &opts(Realm::Tw)).expect("tw unique");
    assert_eq!(u.body["query"]["name"], "空洞聖歌");
    assert_eq!(u.body["query"]["type"], "日耀項鍊");
    let c = build_query(&parse_ok(&zh("currency_stack"), &pack), &opts(Realm::Tw))
        .expect("tw currency");
    assert_eq!(c.body["query"]["type"], "崇高石");
    // intl + zh: rare and magic equipment only
    let ring = parse_ok(&zh("rare_ring"), &pack);
    let r = build_query(&ring, &opts(Realm::Intl)).expect("zh rare on intl through ids");
    assert!(r.body["query"].get("type").is_none() && r.body["query"].get("name").is_none());
    for (name, o) in [
        ("unique_amulet", opts(Realm::Intl)),
        ("currency_stack", opts(Realm::Intl)),
        ("unique_unidentified", opts(Realm::Intl)),
        (
            "rare_ring",
            QueryOptions {
                include_base: true,
                ..opts(Realm::Intl)
            },
        ),
    ] {
        let e = build_query(&parse_ok(&zh(name), &pack), &o).err();
        assert!(
            matches!(e, Some(QueryError::NeedsEnglishName(_))),
            "{name}: {e:?}"
        );
    }
    // tw + English: refused
    assert_eq!(
        build_query(&fixture("rare_ring", &pack), &opts(Realm::Tw)).err(),
        Some(QueryError::EnglishOnTw)
    );
}

#[test]
fn dr3_ids_the_realm_lacks_are_off_and_reported() {
    let pack = testpack::mini_pack();
    let ring = fixture("rare_ring", &pack);
    let mut ids: HashSet<String> = pack.stat_ids();
    ids.remove("explicit.stat_3299347043");
    let o = QueryOptions {
        realm_ids: Some(Arc::new(ids)),
        mods: ModSelection::All,
        ..Default::default()
    };
    let q = build_query(&ring, &o).unwrap();
    assert!(!q.to_compact().contains("3299347043"), "never sent");
    assert!(
        q.notes
            .iter()
            .any(|n| n.contains("[4]") && n.contains("not searchable on this realm")),
        "{:?}",
        q.notes
    );
}
