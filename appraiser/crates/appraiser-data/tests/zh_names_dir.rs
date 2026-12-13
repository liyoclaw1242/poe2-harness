//! 0.4.1 R11 (code review): where the zh unique name table is read from. One test in its own
//! binary, since it changes the current folder.

use appraiser_data::load_zh_unique_names;
use std::path::{Path, PathBuf};

const FILE: &str = "unique_names_zh_tw.json";

fn table() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zh/unique_names.json"),
    )
    .unwrap()
}

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("zh-names-dir-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn tz11_the_table_is_read_beside_the_pack_or_from_a_checkout_data_folder_only() {
    // the pack's own folder (the release zip's data/)
    let zip = tmp("zip").join("data");
    std::fs::create_dir_all(&zip).unwrap();
    std::fs::write(zip.join(FILE), table()).unwrap();
    let (_, at) = load_zh_unique_names(&zip)
        .unwrap()
        .expect("beside the pack");
    assert_eq!(at, zip.join(FILE));
    // a checkout: the pack in data/generated, the table in data/
    let co = tmp("checkout");
    std::fs::create_dir_all(co.join("data/generated")).unwrap();
    std::fs::write(co.join("data").join(FILE), table()).unwrap();
    let (_, at) = load_zh_unique_names(&co.join("data/generated"))
        .unwrap()
        .expect("the checkout's data folder");
    assert_eq!(at, co.join("data").join(FILE));
    // any other parent is not read
    let other = tmp("other");
    std::fs::create_dir_all(other.join("packs/mine")).unwrap();
    std::fs::write(other.join("packs").join(FILE), table()).unwrap();
    assert!(load_zh_unique_names(&other.join("packs/mine"))
        .unwrap()
        .is_none());
    // a relative `--data-dir data` never reads the current folder
    let cwd = tmp("cwd");
    std::fs::create_dir_all(cwd.join("data")).unwrap();
    std::fs::write(cwd.join(FILE), table()).unwrap();
    std::env::set_current_dir(&cwd).unwrap();
    assert!(load_zh_unique_names(Path::new("data")).unwrap().is_none());
    // a relative checkout path still finds data/ above data/generated
    std::env::set_current_dir(&co).unwrap();
    let (_, at) = load_zh_unique_names(Path::new("data/generated"))
        .unwrap()
        .expect("relative checkout path");
    assert_eq!(at, co.join("data").join(FILE));
}
