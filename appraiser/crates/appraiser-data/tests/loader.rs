//! Gates D5 (loader) and D6 (mini pack).

use appraiser_core::pack::{Meta, SCHEMA_VERSION};
use appraiser_data::*;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("loader-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn meta(schema: u32) -> Meta {
    Meta {
        schema_version: schema,
        pob_commit: "0".repeat(40),
        generated_at: "2026-12-01T00:00:00Z".into(),
    }
}

fn write_mini(dir: &Path, schema: u32) {
    write_pack(
        dir,
        &testpack::stats(),
        &testpack::mods(),
        &testpack::bases(),
        &meta(schema),
    )
    .expect("write pack");
}

#[test]
fn d5_resolution_order_cli_then_env_then_checkout() {
    let cli = Path::new("/cli/pack");
    let env = OsStr::new("/env/pack");
    let co = Path::new("/checkout/data/generated");
    assert_eq!(
        resolve_data_dir(Some(cli), Some(env), Some(co)),
        Some(cli.to_path_buf())
    );
    assert_eq!(
        resolve_data_dir(None, Some(env), Some(co)),
        Some(PathBuf::from("/env/pack"))
    );
    assert_eq!(
        resolve_data_dir(None, Some(OsStr::new("")), Some(co)),
        Some(co.to_path_buf())
    );
    assert_eq!(
        resolve_data_dir(None, None, Some(co)),
        Some(co.to_path_buf())
    );
    assert_eq!(resolve_data_dir(None, None, None), None);
    let d = checkout_default_dir().expect("built from a checkout");
    assert!(d.ends_with("data/generated"), "{}", d.display());
}

#[test]
fn d5_missing_pack_is_an_error_naming_datagen() {
    let d = tmp("missing");
    let e = load_pack(&d).expect_err("missing pack is an error");
    assert!(matches!(e, LoadError::Missing { .. }), "{e:?}");
    assert!(e.to_string().contains(DATAGEN_COMMAND), "{e}");
}

#[test]
fn d5_schema_mismatch_is_an_error_naming_datagen() {
    let d = tmp("schema");
    write_mini(&d, SCHEMA_VERSION + 1);
    let e = load_pack(&d).expect_err("schema mismatch is an error");
    assert!(
        matches!(e, LoadError::SchemaMismatch { found, expected } if found == SCHEMA_VERSION + 1 && expected == SCHEMA_VERSION),
        "{e:?}"
    );
    assert!(e.to_string().contains(DATAGEN_COMMAND));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn d5_written_pack_loads_back() {
    let d = tmp("roundtrip");
    write_mini(&d, SCHEMA_VERSION);
    for f in PACK_FILES {
        assert!(d.join(f).is_file(), "{f} written");
    }
    let (pack, m) = load_pack(&d).expect("loads");
    assert_eq!(m.schema_version, SCHEMA_VERSION);
    assert_eq!(pack.stats(), testpack::stats().as_slice());
    assert_eq!(pack.bases().len(), testpack::bases().len());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn d6_mini_pack_is_small_hand_written_and_covers_the_fixtures() {
    let stats = testpack::stats();
    let mods = testpack::mods();
    assert!(
        !stats.is_empty() && stats.len() <= 60,
        "{} stats",
        stats.len()
    );
    assert!(!mods.is_empty() && mods.len() <= 40, "{} mods", mods.len());
    let src =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testpack.rs"))
            .unwrap();
    assert!(src.contains("NOT a data export"));
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/items");
    let mut wanted = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.to_string_lossy().ends_with(".expected.json") {
            let v: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            for m in v["modifiers"].as_array().cloned().unwrap_or_default() {
                wanted.push(m["stat"]["id"].as_str().unwrap().to_string());
            }
        }
    }
    assert!(!wanted.is_empty());
    for id in wanted {
        assert!(stats.iter().any(|s| s.id == id), "mini pack lacks {id}");
    }
}
