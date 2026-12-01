//! Loop round 2 in the panel model and the report: UC1–UC2, UC4, SC2.

use appraiser_core::item::parse;
use appraiser_core::query::QueryOptions;
use appraiser_data::testpack;
use appraiser_shell::model::*;
use std::path::Path;

const UNKNOWN_RARE: &str = "Item Class: Brand New Things\nRarity: Rare\nOdd Thing\nNovel Base\n--------\nItem Level: 70\n--------\n+11 to Strength\n+52 to maximum Life\n";
const UNKNOWN_NORMAL: &str =
    "Item Class: Brand New Things\nRarity: Normal\nNovel Base\n--------\nItem Level: 33\n";

fn session(text: &str) -> PanelSession {
    let pack = testpack::mini_pack();
    let item = parse(text, &pack).unwrap();
    let tiers = appraiser_core::tiers::infer_tiers(&item, &pack);
    PanelSession::new(
        text.into(),
        item,
        tiers,
        QueryOptions::default(),
        "L".into(),
    )
    .unwrap()
}

#[test]
fn uc1_uc2_unknown_class_and_the_base_tick() {
    let mut s = session(UNKNOWN_RARE);
    let so = s.model().search_options.clone();
    assert_eq!(so.unknown_class.as_deref(), Some("Brand New Things"));
    assert_eq!(so.category, None);
    assert_eq!(so.base, Some(false), "offered, off by default");
    assert!(s.body_json()["query"].get("type").is_none());
    s.apply(&PanelAction::SetBase(true));
    assert_eq!(s.body_json()["query"]["type"], "Novel Base");
    assert_eq!(s.model().search_options.base, Some(true));
    assert_eq!(
        s.model().search_options.base_type.as_deref(),
        Some("Novel Base")
    );
    s.apply(&PanelAction::SetBase(false));
    assert!(s.body_json()["query"].get("type").is_none());
    // a known rare offers it too; a Normal item always sends its base and offers no tick
    let pack_rare = "Item Class: Rings\nRarity: Rare\nGloom Loop\nSapphire Ring\n--------\nItem Level: 79\n--------\n+11 to Strength\n";
    assert_eq!(session(pack_rare).model().search_options.base, Some(false));
    let mut n = session(UNKNOWN_NORMAL);
    assert_eq!(n.model().search_options.base, None);
    let before = n.body();
    n.apply(&PanelAction::SetBase(false));
    assert_eq!(n.body(), before);
}

#[test]
fn uc4_tiers_say_they_are_unknown_for_an_unknown_class() {
    let pack = testpack::mini_pack();
    let s = session(UNKNOWN_RARE);
    let item = parse(UNKNOWN_RARE, &pack).unwrap();
    let tiers = appraiser_core::tiers::infer_tiers(&item, &pack);
    for r in &s.model().rows {
        let found = tiers
            .iter()
            .find(|t| t.index == r.index)
            .is_some_and(|t| !t.candidates.is_empty());
        let key = r.tier_label.as_ref().map(|m| m.key.as_str());
        if found {
            assert_eq!(
                key,
                Some("tier.label"),
                "inferred candidates are kept: {r:?}"
            );
        } else {
            assert_eq!(key, Some("tier.unknown_class"), "{r:?}");
        }
    }
    // and a class-less inference that finds candidates keeps them: the rule, on a known rare
    let known = session("Item Class: Rings\nRarity: Rare\nGloom Loop\nSapphire Ring\n--------\nItem Level: 79\n--------\n+11 to Strength\n");
    assert!(known.model().rows.iter().all(|r| r
        .tier_label
        .as_ref()
        .is_none_or(|m| m.key != "tier.unknown_class")));
}

#[test]
fn sc2_the_report_carries_key_names_and_none_of_the_values() {
    let fixture = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/http/fetch_ring.json"),
    )
    .unwrap();
    // a changed site: `result` renamed
    let mutated = fixture.replacen("\"result\"", "\"results\"", 1);
    let skeleton = match appraiser_net::decode::decode_fetch(&mutated) {
        Err(appraiser_net::ApiError::SiteChanged { skeleton, .. }) => skeleton,
        other => panic!("{other:?}"),
    };
    let s = session(UNKNOWN_RARE);
    let url = appraiser_shell::report::report_url_with_skeleton(
        "0.1.0",
        "intl",
        "en",
        s.item_text(),
        s.body_json(),
        Some(&skeleton),
    );
    let body = percent_decode(url.split("&body=").nth(1).unwrap());
    for k in ["results", "listing", "price", "amount", "currency"] {
        assert!(body.contains(k), "{k} missing:\n{body}");
    }
    for v in [
        "tester_one",
        "TesterOneChar",
        "~b/o",
        "2026-11-30T10:00:00Z",
        "r01",
        "psapi",
    ] {
        assert!(!body.contains(v), "value {v} leaked:\n{body}");
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 3 <= b.len() {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[test]
fn lg2_a_typed_league_cannot_change_the_request_path_or_hide_characters() {
    use appraiser_shell::patch::typed_league;
    for bad in [
        ".",
        "..",
        "...",
        " .. ",
        "a\u{202E}b",
        "zero\u{200B}width",
        "\u{2066}iso",
        "bom\u{FEFF}",
        "x\u{2060}y",
    ] {
        assert!(typed_league(bad).is_err(), "{bad:?} must be refused");
    }
    for ok in [
        "Standard",
        "Dawn of the Hunt 標準",
        "a.b",
        "v0.5",
        "Hardcore Dawn",
    ] {
        assert!(typed_league(ok).is_ok(), "{ok:?}");
    }
}
