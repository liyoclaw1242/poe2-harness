#![allow(dead_code)]
//! Shared helpers for the core integration tests.

use appraiser_core::item::{parse, Item, Modifier};
use appraiser_core::pack::Pack;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const FIXTURES: [&str; 15] = [
    "rare_ring",
    "rare_body_armour",
    "rare_weapon",
    "magic_wand",
    "normal_base",
    "unique_amulet",
    "unique_unidentified",
    "rare_desecrated",
    "jewel",
    "currency_stack",
    "gem",
    "waystone",
    "advanced_rare",
    "advanced_unique",
    "crlf_and_note",
];

pub fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

pub fn read(rel: &str) -> String {
    let p = fixtures_dir().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("cannot read {}: {e}", p.display()))
}

pub fn item_text(name: &str) -> String {
    read(&format!("items/{name}.txt"))
}

pub fn expected(name: &str) -> Value {
    serde_json::from_str(&read(&format!("items/{name}.expected.json"))).expect("expected JSON")
}

pub fn parse_ok(text: &str, pack: &Pack) -> Item {
    let r = parse(text, pack);
    assert!(r.is_ok(), "parse failed: {:?}", r.as_ref().err());
    r.unwrap()
}

pub fn fixture(name: &str, pack: &Pack) -> Item {
    parse_ok(&item_text(name), pack)
}

pub fn to_value<T: serde::Serialize>(t: &T) -> Value {
    serde_json::from_str(&serde_json::to_string(t).unwrap()).unwrap()
}

/// A rare item of the given class with the given modifier lines.
pub fn rare_with(class: &str, lines: &[&str]) -> String {
    format!(
        "Item Class: {class}\nRarity: Rare\nTest Name\nTest Base\n--------\nItem Level: 80\n--------\n{}\n",
        lines.join("\n")
    )
}

pub fn mods_of(class: &str, lines: &[&str], pack: &Pack) -> Vec<Modifier> {
    parse_ok(&rare_with(class, lines), pack).modifiers
}

pub fn stat_id(m: &Modifier) -> Option<&str> {
    m.stat.as_ref().map(|s| s.id.as_str())
}

pub fn ids_values(item: &Item) -> Vec<(String, f64)> {
    item.modifiers
        .iter()
        .filter_map(|m| {
            m.stat
                .as_ref()
                .map(|s| (s.id.clone(), s.value.map(|v| v.0).unwrap_or(f64::NAN)))
        })
        .collect()
}
