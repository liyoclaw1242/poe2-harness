//! Loop round 4: KD1/KD2/KD4/KD5 through the production fetch decoder, and IX (`inexact`).
use appraiser_net::decode::{decode_fetch, decode_fetch_capped, decode_search};
use serde_json::json;

fn fixture() -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/http/fetch_detail.json"),
    )
    .unwrap()
}

#[test]
fn kd1_the_kept_detail_from_named_fields() {
    let (l, skipped) = decode_fetch(&fixture()).unwrap();
    assert_eq!(
        (l.len(), skipped),
        (4, 0),
        "a listing with a malformed item keeps its price row"
    );
    let d = l[0].detail.as_ref().expect("detail");
    assert_eq!(d.name.as_deref(), Some("Synthetic Loop 1"));
    assert_eq!(d.base_type.as_deref(), Some("Sapphire Ring"));
    assert_eq!(d.rarity.as_deref(), Some("Rare"));
    assert_eq!(d.item_level, Some(80));
    assert!(d.identified && !d.corrupted && !d.mirrored);
    assert_eq!(d.properties[0].name, "Quality", "markup reduced");
    assert_eq!(d.properties[0].value, "+20%");
    let kinds: Vec<&str> = d.mods.iter().map(|m| m.kind.as_str()).collect();
    assert_eq!(kinds, vec!["implicit", "explicit", "explicit", "explicit"]);
    let life = &d.mods[1];
    assert_eq!(life.text, "+52 to maximum Life");
    assert_eq!((life.tier.as_deref(), life.level), (Some("P2"), Some(54)));
    assert_eq!(life.stat.as_deref(), Some("explicit.stat_3299347043"));
    assert_eq!(
        d.mods[3].text, "+11 to [Strength",
        "unbalanced markup left as is"
    );
    let c = l[1].detail.as_ref().unwrap();
    assert!(c.corrupted);
    assert_eq!(c.sockets, Some(2));
    let kinds: Vec<&str> = c.mods.iter().map(|m| m.kind.as_str()).collect();
    assert_eq!(
        kinds,
        vec![
            "implicit",
            "rune",
            "fractured",
            "explicit",
            "explicit",
            "explicit"
        ]
    );
    assert_eq!(
        c.mods[1].text, "+10% to Lightning Resistance",
        "a plain-text line"
    );
    assert!(l[2].detail.is_none(), "KD5: no detail, the price row stays");
    assert_eq!(l[2].amount, Some(4.0));
    assert!(!l[3].detail.as_ref().unwrap().identified);
}

#[test]
fn kd2_nothing_off_the_allow_list_is_kept() {
    let (l, _) = decode_fetch(&fixture()).unwrap();
    let kept = format!("{:?}", l);
    for no in [
        "synthetic_account",
        "synthetic stash",
        "item-id-",
        "listing-",
        "~b/o",
        "example.invalid",
        "psapi",
        "Standard",
        "poe2",
    ] {
        assert!(!kept.contains(no), "{no} kept: {kept}");
    }
}

#[test]
fn kd4_bounds_sixty_lines_three_hundred_characters() {
    let mods: Vec<_> = (0..80).map(|i| json!({"description": format!("line {i} {}", "y".repeat(400)), "hash": "explicit.stat_1"})).collect();
    let body = json!({"result": [{"id": "x", "item": {"explicitMods": mods}, "listing": {"price": {"amount": 1, "currency": "exalted"}}}]}).to_string();
    let (l, _) = decode_fetch(&body).unwrap();
    let d = l[0].detail.as_ref().unwrap();
    assert_eq!(d.mods.len(), 60);
    assert!(d.cut);
    assert!(d.mods.iter().all(|m| m.text.chars().count() <= 302));
}

#[test]
fn ix_inexact_is_true_only_when_exactly_true() {
    for (v, want) in [
        (json!(true), true),
        (json!("true"), false),
        (json!(1), false),
        (json!(null), false),
    ] {
        let s =
            decode_search(&json!({"id": "Q", "result": [], "total": 0, "inexact": v}).to_string())
                .unwrap();
        assert_eq!(s.inexact, want, "{v}");
    }
    assert!(
        !decode_search(r#"{"id":"Q","result":[],"total":0}"#)
            .unwrap()
            .inexact
    );
}

#[test]
fn kd4_review_a_stat_id_is_kept_only_in_a_sane_shape_and_length() {
    let body = |h: &str| {
        json!({"result": [{"id": "x", "item": {"explicitMods": [{"description": "line", "hash": h}]}, "listing": {}}]}).to_string()
    };
    let stat = |h: &str| {
        decode_fetch(&body(h)).unwrap().0[0]
            .detail
            .as_ref()
            .unwrap()
            .mods[0]
            .stat
            .clone()
    };
    assert_eq!(
        stat("explicit.stat_3299347043").as_deref(),
        Some("explicit.stat_3299347043")
    );
    for bad in [
        "x".repeat(500).as_str(),
        "explicit.stat_1 and more",
        "<script>",
        "explicit.",
        "a.b.c",
    ] {
        assert_eq!(stat(bad), None, "{bad}");
    }
}

#[test]
fn kd4_review_no_more_listings_than_ids_requested() {
    let one = json!({"id": "x", "item": {"name": "n"}, "listing": {"price": {"amount": 1, "currency": "exalted"}}});
    let body = json!({"result": vec![one; 30]}).to_string();
    assert_eq!(decode_fetch_capped(&body, 2).unwrap().0.len(), 2);
    assert_eq!(
        decode_fetch(&body).unwrap().0.len(),
        20,
        "never more than the 20-listing limit"
    );
}

#[test]
fn kd4_review_a_huge_bracket_run_is_bounded_and_fast() {
    let run = "[".repeat(2_000_000);
    let body = json!({"result": [{"id": "x", "item": {"explicitMods": [run.clone()], "name": run}, "listing": {}}]}).to_string();
    let t = std::time::Instant::now();
    let (l, _) = decode_fetch(&body).unwrap();
    assert!(
        t.elapsed() < std::time::Duration::from_secs(2),
        "{:?}",
        t.elapsed()
    );
    let d = l[0].detail.as_ref().unwrap();
    assert!(d.cut && d.mods[0].text.chars().count() <= 302);
}

#[test]
fn kd1_review_the_stat_id_stays_in_memory_and_out_of_json() {
    let (l, _) = decode_fetch(&fixture()).unwrap();
    let d = l[0].detail.as_ref().unwrap();
    assert!(d.mods[1].stat.is_some(), "XR3 needs it in memory");
    let json = serde_json::to_string(&**d).unwrap();
    assert!(
        !json.contains("stat_") && !json.contains("\"stat\""),
        "{json}"
    );
}
