//! Gates P1–P6: item-text parser.

mod common;

use appraiser_core::item::{parse, ParseError};
use appraiser_core::pack::Pack;
use appraiser_data::testpack;
use common::*;

#[test]
fn p1_every_fixture_equals_its_expected_file() {
    let pack = testpack::mini_pack();
    let mut failures = Vec::new();
    for name in FIXTURES {
        match parse(&item_text(name), &pack) {
            Ok(item) => {
                let got = to_value(&item);
                let want = expected(name);
                if got != want {
                    failures.push(format!(
                        "{name}:\n  got  {}\n  want {}",
                        serde_json::to_string(&got).unwrap(),
                        serde_json::to_string(&want).unwrap()
                    ));
                }
            }
            Err(e) => failures.push(format!("{name}: parse error {e:?}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn p2_advanced_copy_carries_affix_tier_tags_and_ranges() {
    let pack = testpack::mini_pack();
    let item = fixture("advanced_rare", &pack);
    assert_eq!(item.modifiers.len(), 8);
    let hybrid_a = &item.modifiers[1];
    let hybrid_b = &item.modifiers[2];
    let affix = hybrid_a.affix.as_ref().expect("affix on advanced modifier");
    assert_eq!(affix.affix_type, "Prefix");
    assert_eq!(affix.name.as_deref(), Some("Honed"));
    assert_eq!(affix.tier, Some(4));
    assert_eq!(affix.tags, vec!["Damage", "Physical", "Attack"]);
    assert_eq!(
        hybrid_b.affix, hybrid_a.affix,
        "both lines of a hybrid share the header"
    );
    // the value is the rolled number, not the range
    let values: Vec<f64> = hybrid_b.values.iter().map(|v| v.0).collect();
    assert_eq!(values, vec![3.0, 7.0]);
    let ranges: Vec<[f64; 2]> = hybrid_b.ranges.iter().map(|r| [r[0].0, r[1].0]).collect();
    assert_eq!(ranges, vec![[2.0, 4.0], [6.0, 8.0]]);
    assert_eq!(
        item.modifiers[0].affix.as_ref().unwrap().affix_type,
        "Implicit"
    );
}

#[test]
fn p3_magic_base_is_the_longest_contained_base_name() {
    let pack = testpack::mini_pack();
    // the pack has both "Sapphire" (a jewel) and "Sapphire Ring"
    assert!(pack.base("Sapphire").is_some() && pack.base("Sapphire Ring").is_some());
    let text = "Item Class: Rings\nRarity: Magic\nChilling Sapphire Ring of the Fox\n--------\nItem Level: 20\n";
    let item = parse_ok(text, &pack);
    assert_eq!(item.base_type.as_deref(), Some("Sapphire Ring"));
    assert_eq!(item.name, None);
    assert_eq!(
        fixture("magic_wand", &pack).base_type.as_deref(),
        Some("Withered Wand")
    );
}

#[test]
fn p3_magic_base_unknown_when_pack_lacks_it() {
    let full = testpack::mini_pack();
    let no_bases = Pack::new(full.stats().to_vec(), full.mods().to_vec(), Vec::new());
    let item = parse_ok(&item_text("magic_wand"), &no_bases);
    assert_eq!(item.base_type, None, "base reported unknown");
    assert_eq!(item.modifiers.len(), 2, "parsing still succeeds");
}

#[test]
fn p4_flavour_text_is_unmatched_and_no_modifier_is_lost() {
    let pack = testpack::mini_pack();
    let item = fixture("unique_amulet", &pack);
    let unmatched: Vec<(usize, &str)> = item
        .unmatched
        .iter()
        .map(|u| (u.section, u.text.as_str()))
        .collect();
    assert_eq!(
        unmatched,
        vec![
            (5, "The choir sings on"),
            (5, "long after the singers are gone.")
        ]
    );
    assert_eq!(item.modifiers.len(), 5);
    assert!(item.modifiers.iter().all(|m| m.stat.is_some()));
    let currency = fixture("currency_stack", &pack);
    assert!(currency.modifiers.is_empty());
    assert_eq!(currency.unmatched.len(), 3);
}

#[test]
fn p5_empty_and_rarity_less_texts_are_typed_errors() {
    let pack = testpack::mini_pack();
    assert_eq!(parse("", &pack), Err(ParseError::Empty));
    assert_eq!(parse(" \n\r\n\t", &pack), Err(ParseError::Empty));
    assert_eq!(
        parse(
            "Item Class: Rings\nGloom Loop\n--------\n+5 to Strength",
            &pack
        ),
        Err(ParseError::MissingRarity)
    );
}

#[test]
fn p5_text_cut_after_header_is_a_partial_item() {
    let pack = testpack::mini_pack();
    let item = parse_ok(
        "Item Class: Rings\nRarity: Rare\nGloom Loop\nSapphire Ring",
        &pack,
    );
    assert_eq!(item.base_type.as_deref(), Some("Sapphire Ring"));
    assert_eq!(item.name.as_deref(), Some("Gloom Loop"));
    assert!(item.modifiers.is_empty());
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() as usize) % n
        }
    }
}

#[test]
fn p5_random_bytes_do_not_panic() {
    let pack = testpack::mini_pack();
    let mut rng = Lcg(0x5eed);
    let bytes: Vec<u8> = (0..65536).map(|_| rng.next() as u8).collect();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| parse(&text, &pack)));
    assert!(r.is_ok(), "parser panicked on random bytes");
    let r = r.unwrap();
    assert!(
        matches!(
            r,
            Ok(_) | Err(ParseError::MissingRarity) | Err(ParseError::Empty)
        ),
        "unexpected result {r:?}"
    );
}

#[test]
fn p5_two_thousand_seeded_mutations_do_not_panic() {
    let pack = testpack::mini_pack();
    let texts: Vec<String> = FIXTURES.iter().map(|n| item_text(n)).collect();
    let mut rng = Lcg(42);
    let mut ok = 0;
    for _ in 0..2000 {
        let base = &texts[rng.below(texts.len())];
        let mut lines: Vec<String> = base.lines().map(str::to_string).collect();
        for _ in 0..(1 + rng.below(3)) {
            let n = lines.len();
            match rng.below(4) {
                0 if n > 0 => {
                    lines.remove(rng.below(n));
                }
                1 if n > 0 => {
                    let i = rng.below(n);
                    let l = lines[i].clone();
                    lines.insert(i, l);
                }
                2 if n > 0 => lines.truncate(rng.below(n)),
                _ if n > 0 => {
                    let i = rng.below(n);
                    let cut: String = lines[i]
                        .chars()
                        .take(rng.below(lines[i].len() + 1))
                        .collect();
                    lines[i] = cut;
                }
                _ => {}
            }
        }
        let text = lines.join("\n");
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| parse(&text, &pack)));
        assert!(r.is_ok(), "parser panicked on:\n{text}");
        if matches!(r, Ok(Ok(_))) {
            ok += 1;
        }
    }
    assert!(ok > 500, "most mutated fixtures still parse (got {ok})");
}

#[test]
fn p6_same_input_and_pack_give_byte_identical_output() {
    let pack = testpack::mini_pack();
    for name in FIXTURES {
        let a = fixture(name, &pack).to_json();
        let b = fixture(name, &pack).to_json();
        assert!(!a.is_empty());
        assert_eq!(a, b, "{name}");
    }
}
