//! Gates D1–D4 and D7 (data-backed: need vendor/PathOfBuilding-PoE2).

use appraiser_core::pack::Pack;
use appraiser_core::stats::{match_stat, LocalPolicy, MatchOptions, MatchOutcome, ModKind};
use appraiser_core::text::tokenize;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn pob_dir() -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../vendor/PathOfBuilding-PoE2");
    assert!(
        p.join("src/Data/TradeSiteStats.lua").is_file(),
        "vendor/PathOfBuilding-PoE2 is missing; run scripts/setup.sh from the repository root"
    );
    p
}

fn gen_into(name: &str) -> PathBuf {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&out);
    let r = appraiser_datagen::generate(&pob_dir(), &out);
    assert!(r.is_ok(), "datagen failed: {:?}", r.err());
    out
}

fn pack_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| gen_into("pack-a"))
}

fn read_json(file: &str) -> Value {
    let p = pack_dir().join(file);
    assert!(p.is_file(), "{} not written", p.display());
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

#[test]
fn d1_writes_four_files_deterministically_with_meta() {
    let a = pack_dir();
    let b = gen_into("pack-b");
    for f in ["stats.json", "mods.json", "bases.json"] {
        let x = std::fs::read(a.join(f)).expect(f);
        let y = std::fs::read(b.join(f)).expect(f);
        assert!(x == y, "{f} differs between two runs");
    }
    let mut ma = read_json("meta.json");
    let mut mb: Value =
        serde_json::from_str(&std::fs::read_to_string(b.join("meta.json")).unwrap()).unwrap();
    let commit = ma["pob_commit"].as_str().unwrap().to_string();
    assert_eq!(commit.len(), 40, "PoB commit hash recorded");
    assert!(commit.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(ma["schema_version"].as_u64().is_some());
    assert!(ma["generated_at"].as_str().unwrap().len() >= 20);
    ma.as_object_mut().unwrap().remove("generated_at");
    mb.as_object_mut().unwrap().remove("generated_at");
    assert_eq!(ma, mb);
    let _ = std::fs::remove_dir_all(&b);
}

#[test]
fn d2_stats_have_fields_prefixes_unique_ids_and_alt_texts() {
    let v = read_json("stats.json");
    let arr = v.as_array().expect("array");
    let mut ids = HashSet::new();
    let mut prefixes = HashSet::new();
    let mut explicit = 0;
    let mut with_alt = 0;
    for e in arr {
        let id = e["id"].as_str().expect("id");
        assert!(e["text"].is_string() && e["type"].is_string(), "{e}");
        assert!(ids.insert(id.to_string()), "id {id} repeats");
        let prefix = id.split('.').next().unwrap();
        prefixes.insert(prefix.to_string());
        if prefix == "explicit" {
            explicit += 1;
        }
        if e.get("alt_texts").is_some() {
            with_alt += 1;
        }
    }
    for p in [
        "explicit",
        "implicit",
        "rune",
        "enchant",
        "fractured",
        "crafted",
        "desecrated",
        "pseudo",
    ] {
        assert!(prefixes.contains(p), "prefix {p}");
    }
    assert!(explicit >= 2000, "{explicit} explicit entries");
    assert!(with_alt >= 1, "at least one merged id carries alt_texts");
}

#[test]
fn d3_mods_have_fields_and_strength_tiers() {
    let v = read_json("mods.json");
    let arr = v.as_array().expect("array");
    assert!(arr.len() > 1000);
    for e in arr.iter().take(200) {
        for k in [
            "key",
            "source",
            "affix_type",
            "affix_name",
            "group",
            "level",
            "lines",
            "spawn_weights",
            "trade_hashes",
        ] {
            assert!(e.get(k).is_some(), "{k} missing in {e}");
        }
    }
    let sources: HashSet<&str> = arr.iter().map(|e| e["source"].as_str().unwrap()).collect();
    for s in appraiser_datagen::MOD_FILES {
        assert!(sources.contains(s), "no mods from {s}");
    }
    let mut strength: Vec<&Value> = arr
        .iter()
        .filter(|e| e["group"] == "Strength" && e["source"] == "ModItem")
        .collect();
    strength.sort_by_key(|e| e["level"].as_u64().unwrap());
    assert!(strength.len() >= 8, "{} Strength tiers", strength.len());
    let levels: Vec<u64> = strength
        .iter()
        .map(|e| e["level"].as_u64().unwrap())
        .collect();
    assert!(levels.windows(2).all(|w| w[0] < w[1]), "{levels:?}");
    let hashes: HashSet<String> = strength
        .iter()
        .map(|e| e["trade_hashes"].to_string())
        .collect();
    assert_eq!(hashes.len(), 1);
    assert_eq!(strength[0]["trade_hashes"].as_array().unwrap().len(), 1);
    let first = strength[0];
    assert_eq!(first["affix_type"], "Suffix");
    assert!(first["lines"][0]["ranges"].as_array().unwrap().len() == 1);
    assert!(!first["spawn_weights"].as_array().unwrap().is_empty());
}

#[test]
fn d4_bases_have_types_and_iron_ring() {
    let v = read_json("bases.json");
    let arr = v.as_array().expect("array");
    assert!(arr.len() > 500);
    for e in arr {
        assert!(!e["type"].as_str().unwrap_or("").is_empty(), "{e}");
    }
    let ring = arr
        .iter()
        .find(|e| e["name"] == "Iron Ring")
        .expect("Iron Ring");
    assert_eq!(ring["type"], "Ring");
    assert!(ring["tags"].as_array().unwrap().iter().any(|t| t == "ring"));
}

fn kinds_for(source: &str) -> Option<ModKind> {
    match source {
        "ModItem" | "ModJewel" | "ModItemExclusive" => Some(ModKind::Explicit),
        "ModCorrupted" => Some(ModKind::Enchant),
        "ModVeiled" => Some(ModKind::Desecrated),
        _ => None,
    }
}

fn hash_of(id: &str) -> Option<u64> {
    let rest = id.split_once(".stat_")?.1;
    rest.split('|').next()?.parse().ok()
}

#[test]
fn d7_text_matching_agrees_with_pob_trade_hashes() {
    let (pack, _): (Pack, _) = appraiser_data::load_pack(pack_dir()).expect("load generated pack");
    let present: HashSet<u64> = pack.stats().iter().filter_map(|s| hash_of(&s.id)).collect();
    let (mut hit, mut amb, mut wrong, mut none) = (0usize, 0usize, 0usize, 0usize);
    let (mut absent, mut radius) = (0usize, 0usize);
    let mut wrong_cases = Vec::new();
    let mut none_cases = Vec::new();
    for m in pack.mods() {
        let Some(kind) = kinds_for(&m.source) else {
            continue;
        };
        if m.lines.len() != 1 || m.trade_hashes.len() != 1 {
            continue;
        }
        let h = m.trade_hashes[0];
        if !present.contains(&h) {
            absent += 1;
            continue;
        }
        if m.key.contains("Radius") {
            radius += 1;
            continue;
        }
        let t = tokenize(&m.lines[0].text);
        let values: Vec<Option<f64>> = t.tokens.iter().map(|x| x.value).collect();
        let local = if m.key.contains("Local") {
            LocalPolicy::Local
        } else {
            LocalPolicy::Global
        };
        let out = match_stat(
            &pack,
            kind,
            &t.template,
            &values,
            MatchOptions {
                local,
                pob_tie_break: false,
            },
        );
        match out {
            MatchOutcome::Matched(s) if hash_of(&s.id) == Some(h) => hit += 1,
            MatchOutcome::Ambiguous(c) if c.iter().any(|id| hash_of(id) == Some(h)) => amb += 1,
            MatchOutcome::Matched(s) => {
                wrong += 1;
                wrong_cases.push(format!("{} | {} | {h} -> {}", m.key, m.lines[0].text, s.id));
            }
            MatchOutcome::Ambiguous(c) => {
                wrong += 1;
                wrong_cases.push(format!("{} | {} | {h} -> {:?}", m.key, m.lines[0].text, c));
            }
            MatchOutcome::NoMatch => {
                none += 1;
                none_cases.push(format!("{} | {} | {h}", m.key, m.lines[0].text));
            }
        }
    }
    let denom = hit + amb + wrong + none;
    let pct = |n: usize| 100.0 * n as f64 / denom.max(1) as f64;
    println!("D7 denominator {denom}: hit {hit}, ambiguous {amb}, wrong {wrong}, none {none}");
    println!(
        "D7 rates: hit+ambiguous {:.2}%, hit {:.2}%, wrong {:.2}%",
        pct(hit + amb),
        pct(hit),
        pct(wrong)
    );
    println!("D7 excluded: hash absent from stats.json {absent}, radius keys {radius}");
    println!("D7 first 20 wrong:");
    for c in wrong_cases.iter().take(20) {
        println!("  {c}");
    }
    println!("D7 first 20 none:");
    for c in none_cases.iter().take(20) {
        println!("  {c}");
    }
    assert!(denom >= 5000, "denominator {denom} below 5,000");
    assert!(
        pct(hit + amb) >= 95.0,
        "hit+ambiguous {:.2}% < 95%",
        pct(hit + amb)
    );
    assert!(pct(hit) >= 92.0, "hit {:.2}% < 92%", pct(hit));
    assert!(pct(wrong) <= 1.0, "wrong {:.2}% > 1%", pct(wrong));
}

#[test]
fn lua_state_has_only_table_string_math() {
    let lua = appraiser_datagen::new_lua().expect("lua");
    let ok: bool = lua
        .load("return io == nil and os == nil and package == nil and debug == nil and string ~= nil and table ~= nil and math ~= nil")
        .eval()
        .expect("eval");
    assert!(ok, "io, os, package and debug must not be loaded");
}
