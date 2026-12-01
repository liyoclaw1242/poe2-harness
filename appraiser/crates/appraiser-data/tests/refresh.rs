//! Gates DR1 (storage), DR2, DR4 and G2-1.

use appraiser_core::pack::{Meta, SCHEMA_VERSION};
use appraiser_data::refresh::*;
use appraiser_data::*;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("refresh-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn http(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/http")
            .join(name),
    )
    .unwrap()
}

const NOW: u64 = 1_764_547_200_000;
const DAY: u64 = 24 * 60 * 60 * 1000;

#[test]
fn dr1_saves_under_cache_data_realm_with_fetch_time() {
    let cache = tmp("save");
    for (kind, file) in [
        ("stats", "data_stats.json"),
        ("items", "data_items.json"),
        ("static", "data_static.json"),
    ] {
        let p = save(&cache, "tw", kind, &http(file), NOW).expect("saved");
        assert_eq!(
            p,
            cache.join("data").join("tw").join(format!("{kind}.json"))
        );
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v["fetched_at"], NOW);
    }
    let names: Vec<String> = std::fs::read_dir(cache.join("data").join("tw"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 3, "no temporary files left: {names:?}");
    assert!(save(&cache, "tw", "stats", "<html>not json</html>", NOW).is_err());
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn dr2_merge_duplicates_age_and_loaders() {
    let stats = stats_from_response(&http("data_stats.json")).expect("stats");
    let dup: Vec<_> = stats
        .iter()
        .filter(|s| s.id == "explicit.stat_9000000002")
        .collect();
    assert_eq!(dup.len(), 1);
    assert_eq!(dup[0].text, "#% increased Test Quantity in Area");
    assert_eq!(dup[0].alt_texts, vec!["#% increased Test Quantity in Map"]);
    let cache = tmp("load");
    save(
        &cache,
        "intl",
        "stats",
        &http("data_stats.json"),
        NOW - 8 * DAY,
    )
    .unwrap();
    save(&cache, "intl", "static", &http("data_static.json"), NOW).unwrap();
    save(&cache, "intl", "items", &http("data_items.json"), NOW).unwrap();
    let (s, warn) = load_stats(&cache, "intl", NOW);
    assert!(warn.is_empty());
    let s = s.expect("loaded");
    assert_eq!(s.age_ms, 8 * DAY);
    assert_eq!(s.value.len(), stats.len());
    let note = age_note("stats", "intl", s.age_ms).expect("older than 7 days");
    assert!(
        note.contains("8 days") && note.contains("data refresh --realm intl"),
        "{note}"
    );
    assert_eq!(age_note("stats", "intl", 6 * DAY), None);
    let (st, _) = load_static(&cache, "intl", NOW);
    assert!(st.unwrap().value.iter().any(|e| e.id == "exalted"));
    let (it, _) = load_items(&cache, "intl", NOW);
    assert_eq!(it.unwrap().value.len(), 3);
    assert_eq!(
        load_stats(&cache, "tw", NOW).0,
        None,
        "nothing refreshed for tw"
    );
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn dr4_unreadable_file_ignored_with_warning() {
    let cache = tmp("bad");
    let dir = realm_dir(&cache, "intl");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("stats.json"),
        "{\"fetched_at\": 1, \"response\": {\"result\": [",
    )
    .unwrap();
    let (s, warn) = load_stats(&cache, "intl", NOW);
    assert!(s.is_none());
    assert_eq!(warn.len(), 1, "{warn:?}");
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn g2_1_schema_one_pack_is_refused() {
    let d = tmp("schema1");
    write_pack(
        &d,
        &testpack::stats(),
        &testpack::mods(),
        &testpack::bases(),
        &Meta {
            schema_version: 1,
            pob_commit: "0".repeat(40),
            generated_at: "x".into(),
        },
    )
    .unwrap();
    // CF2, then phase 4.3 U1 (deliberate updates): schema 4, uniques carry their lines
    assert_eq!(SCHEMA_VERSION, 4);
    let e = load_pack(&d).expect_err("schema 1 refused");
    assert!(matches!(
        e,
        LoadError::SchemaMismatch {
            found: 1,
            expected: 4
        }
    ));
    assert!(e.to_string().contains(DATAGEN_COMMAND));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn cf2_schema_two_pack_is_refused() {
    let d = tmp("schema2");
    write_pack(
        &d,
        &testpack::stats(),
        &testpack::mods(),
        &testpack::bases(),
        &Meta {
            schema_version: 2,
            pob_commit: "0".repeat(40),
            generated_at: "x".into(),
        },
    )
    .unwrap();
    let e = load_pack(&d).expect_err("schema 2 refused");
    assert!(matches!(
        e,
        LoadError::SchemaMismatch {
            found: 2,
            expected: 4
        }
    ));
    assert!(e.to_string().contains(DATAGEN_COMMAND));
    let _ = std::fs::remove_dir_all(&d);
}
