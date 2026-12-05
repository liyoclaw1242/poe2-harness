//! The Remnant pricing spec, pure parts: RP1 (rows from read lines), RP2 (names on the static
//! lists), RP3 (prices, the highest total).

use appraiser_core::exchange::StaticEntry;
use appraiser_core::ninja::parse_exchange_overview;
use appraiser_core::reward::*;
use appraiser_data::testpack;

fn line(text: &str, left: f64, top: f64) -> OcrLine {
    OcrLine {
        text: text.into(),
        left,
        top,
        width: 120.0,
        height: 20.0,
    }
}

#[test]
fn rp1_rows_from_read_lines_in_both_languages() {
    let lines = vec![
        line("符形組合", 300.0, 180.0),
        line("3x 點金石", 560.0, 290.0),
        line("1x 氣旋合金", 560.0, 230.0),
        line("3× 玻 璃 彈 珠", 560.0, 350.0),
        line("２ｘ 崇高石", 560.0, 590.0),
        line("lx 延展合金", 560.0, 410.0),
        line("遊戲已暫停", 1200.0, 220.0),
        line("3x 混沌石", 1500.0, 500.0),
        line("12 34", 560.0, 700.0),
    ];
    let rows = parse_rows(&lines, 1024.0);
    let got: Vec<(u32, &str)> = rows.iter().map(|r| (r.qty, r.name.as_str())).collect();
    assert_eq!(
        got,
        vec![
            (1, "氣旋合金"),
            (3, "點金石"),
            (3, "玻璃彈珠"),
            (1, "延展合金"),
            (2, "崇高石"),
        ],
        "top to bottom; full-width, ×, spaces between CJK, l for 1; a line right of the limit and \
         noise ignored"
    );
    assert_eq!(
        rows[2].raw, "3× 玻 璃 彈 珠",
        "the raw line kept for Details"
    );
    let en = parse_rows(
        &[
            line("3x Chaos Orb", 10.0, 10.0),
            line("2 X  Glassblower’s   Bauble", 10.0, 40.0),
            line("I x Exalted Orb", 10.0, 70.0),
            line("1000x Chaos Orb", 10.0, 100.0),
            line("0x Chaos Orb", 10.0, 130.0),
            line("Ivory Tower", 10.0, 160.0),
            line("Ox Orb", 10.0, 190.0),
        ],
        500.0,
    );
    let got: Vec<(u32, &str)> = en.iter().map(|r| (r.qty, r.name.as_str())).collect();
    assert_eq!(
        got,
        vec![
            (3, "Chaos Orb"),
            (2, "Glassblower's Bauble"),
            (1, "Exalted Orb")
        ]
    );
}

#[test]
fn rp1_names_match_exactly_or_through_the_table_never_guessed() {
    let tw = testpack::static_entries("tw");
    assert_eq!(
        match_name("氣旋台金", &tw).map(|e| e.id.as_str()),
        Some("cyclonic-alloy")
    );
    assert_eq!(match_name("氣旋合", &tw), None, "no fuzzy match");
    let intl = testpack::static_entries("intl");
    assert_eq!(
        match_name("chaos orb", &intl).map(|e| e.id.as_str()),
        Some("chaos")
    );
    assert_eq!(
        match_name("Chaos 0rb", &intl).map(|e| e.id.as_str()),
        Some("chaos")
    );
    assert_eq!(match_name("Chaos Or", &intl), None);
}

#[test]
fn rp2_the_owner_panels_names_resolve_on_both_lists() {
    let tw = testpack::static_entries("tw");
    let intl = testpack::static_entries("intl");
    let english = |id: &str| intl.iter().find(|e| e.id == id).map(|e| e.text.clone());
    for (zh, id, group, en) in [
        ("氣旋合金", "cyclonic-alloy", "Verisium", "Cyclonic Alloy"),
        ("點金石", "alch", "Currency", "Orb of Alchemy"),
        ("玻璃彈珠", "bauble", "Currency", "Glassblower's Bauble"),
        ("延展合金", "expansive-alloy", "Verisium", "Expansive Alloy"),
        ("富豪石", "regal", "Currency", "Regal Orb"),
        ("崇高石", "exalted", "Currency", "Exalted Orb"),
    ] {
        let e: &StaticEntry = match_name(zh, &tw).unwrap_or_else(|| panic!("{zh}"));
        assert_eq!((e.id.as_str(), e.group.as_str()), (id, group), "{zh}");
        assert_eq!(english(id).as_deref(), Some(en), "{zh}");
        assert_eq!(match_name(en, &intl).map(|e| e.id.as_str()), Some(id));
        assert!(
            exchange_type(group).is_some(),
            "{group} is a poe.ninja type"
        );
    }
    assert_eq!(exchange_type("Unknown"), None, "no Currency fallback");
    assert!(testpack::STATIC.len() <= 40);
}

const CURRENCY: &str = r#"{"core":{"primary":"divine","rates":{"exalted":400,"chaos":20},"items":[]},
 "lines":[{"id":"alch","primaryValue":0.0005},{"id":"exalted","primaryValue":0.0025},
 {"id":"regal","primaryValue":0.001},{"id":"bauble","primaryValue":0.004}]}"#;
const VERISIUM: &str = r#"{"core":{"primary":"divine","rates":{"exalted":400,"chaos":20},
 "items":[{"id":"cyclonic-alloy","name":"Cyclonic Alloy"}]},
 "lines":[{"id":"cyclonic-alloy","primaryValue":1.43}]}"#;

#[test]
fn rp3_quantity_times_unit_in_the_display_unit_and_the_highest_total() {
    let cur = parse_exchange_overview(CURRENCY).unwrap();
    let ver = parse_exchange_overview(VERISIUM).unwrap();
    let p = price_row(&cur, "alch", Some("Orb of Alchemy"), 3, "exalted").unwrap();
    assert_eq!((p.unit, p.total), (0.2, 0.6));
    let p = price_row(&cur, "exalted", None, 2, "exalted").unwrap();
    assert_eq!((p.unit, p.total), (1.0, 2.0));
    let p = price_row(&ver, "cyclonic-alloy", Some("Cyclonic Alloy"), 1, "divine").unwrap();
    assert_eq!((p.unit, p.total), (1.43, 1.43));
    let p = price_row(&ver, "unknown-id", Some("Cyclonic Alloy"), 2, "exalted").unwrap();
    assert_eq!(
        p.total, 1144.0,
        "by the English name when the id is not on poe.ninja"
    );
    assert_eq!(price_row(&cur, "nothing", None, 1, "exalted"), None);
    assert_eq!(
        best_index(&[Some(1.0), None, Some(3.0), Some(3.0)]),
        Some(2),
        "tie: first"
    );
    assert_eq!(best_index(&[None, None]), None);
}

#[test]
fn rp3_at_most_three_types_in_first_seen_order() {
    let t = types_to_request(["Currency", "Verisium", "Currency", "Runes", "Essences", "X"]);
    assert_eq!(t, vec!["Currency", "Verisium", "Runes"]);
}

#[test]
fn images_blank_prepare_and_uniform() {
    let mut img = Image {
        width: 10,
        height: 4,
        bgra: (0..160).map(|i| (i % 7) as u8).collect(),
    };
    assert!(!img.is_uniform());
    img.blank(8, -5, 20, 2);
    assert_eq!(
        &img.bgra[(9 * 4) as usize..(9 * 4 + 3) as usize],
        &[0, 0, 0]
    );
    let p = img.prepare(0.4, 100, 2600);
    assert_eq!(
        (p.width, p.height),
        (8, 8),
        "left 40%, doubled under the small height"
    );
    let big = img.prepare(0.4, 100, 6);
    assert_eq!(
        (big.width, big.height),
        (6, 6),
        "doubling stops at the engine's limit"
    );
    // a window taller than the engine takes is scaled down whole, never cropped
    let tall = Image {
        width: 10,
        height: 40,
        bgra: (0..1600).map(|i| (i % 5) as u8).collect(),
    };
    let t = tall.prepare(0.4, 10, 20);
    assert_eq!(
        (t.width, t.height),
        (2, 20),
        "scaled to fit, the whole height kept"
    );
    let one = Image {
        width: 2,
        height: 1,
        bgra: vec![1, 2, 3, 255, 1, 2, 3, 255],
    };
    assert!(one.is_uniform());
}
