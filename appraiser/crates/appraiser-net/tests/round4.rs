//! Loop round 4 (section (o), Fable gate edit after LS1): KL, the key skeleton lists the names of
//! a wide object and collapses only maps that look keyed by data.

use appraiser_net::decode::key_skeleton;
use serde_json::{json, Map, Value};

#[test]
fn kl_a_21_key_object_lists_every_name() {
    let mut m = Map::new();
    for i in 0..21 {
        m.insert(format!("field{i:02}"), json!(9990 + i));
    }
    let s = key_skeleton(&json!({ "item": Value::Object(m) }), 8);
    for i in 0..21 {
        assert!(s.contains(&format!("field{i:02}")), "{s}");
    }
    assert!(!s.contains("keys>"), "not collapsed: {s}");
    assert!(!s.contains("999"), "names only, no values: {s}");
}

#[test]
fn kl_a_hash_keyed_map_and_a_very_wide_map_stay_collapsed() {
    let s = key_skeleton(
        &json!({ "result": { "0123456789abcdef0123": { "a": 1 }, "fedcba9876543210fedc": { "a": 2 } } }),
        8,
    );
    assert!(s.contains("<2 keys>"), "{s}");
    assert!(!s.contains("0123456789abcdef"), "{s}");
    let mut wide = Map::new();
    for i in 0..65 {
        wide.insert(format!("k{i}"), json!(1));
    }
    assert!(key_skeleton(&Value::Object(wide), 8).contains("<65 keys>"));
}

#[test]
fn kl_a_key_that_looks_like_typed_text_collapses_the_map() {
    for key in ["hello there", "a@b", "x".repeat(41).as_str(), "名稱"] {
        let s = key_skeleton(&json!({ "notes": { key: 1, "plain": 2 } }), 8);
        assert!(s.contains("<2 keys>"), "{key}: {s}");
        assert!(!s.contains(key), "{key}: {s}");
    }
}
