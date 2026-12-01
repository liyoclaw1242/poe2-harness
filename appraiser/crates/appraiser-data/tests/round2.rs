//! Loop round 2, UL5: a downloaded list is used only if it parses and has at least half as many
//! usable entries as the list it would replace.

use appraiser_data::refresh::{fetched_at, save_guarded, SaveOutcome};
use serde_json::json;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn stats(n: usize) -> String {
    let entries: Vec<_> = (0..n)
        .map(|i| json!({"id": format!("explicit.stat_{i}"), "text": format!("+# to Thing {i}"), "type": "explicit"}))
        .collect();
    json!({"result": [{"id": "explicit", "label": "Explicit", "entries": entries}]}).to_string()
}

#[test]
fn ul5_a_truncated_or_empty_list_is_kept_aside_and_the_old_one_stays() {
    let cache = tmp("ul5");
    assert!(matches!(
        save_guarded(&cache, "intl", "stats", &stats(100), 1000, 0).unwrap(),
        SaveOutcome::Saved(_)
    ));
    // truncated: 30 of 100
    match save_guarded(&cache, "intl", "stats", &stats(30), 2000, 0).unwrap() {
        SaveOutcome::Rejected { path, reason } => {
            assert!(
                path.to_string_lossy().ends_with("stats.json.rejected"),
                "{}",
                path.display()
            );
            assert!(path.is_file());
            assert!(reason.contains("30") && reason.contains("100"), "{reason}");
        }
        o => panic!("{o:?}"),
    }
    assert_eq!(
        fetched_at(&cache, "intl", "stats"),
        Some(1000),
        "the old list stays in use"
    );
    // empty but valid, and unparseable
    for body in [
        json!({"result": []}).to_string(),
        "{\"result\":".to_string(),
    ] {
        assert!(matches!(
            save_guarded(&cache, "intl", "stats", &body, 3000, 0).unwrap(),
            SaveOutcome::Rejected { .. }
        ));
    }
    assert_eq!(fetched_at(&cache, "intl", "stats"), Some(1000));
    // at least half replaces it
    assert!(matches!(
        save_guarded(&cache, "intl", "stats", &stats(50), 4000, 0).unwrap(),
        SaveOutcome::Saved(_)
    ));
    assert_eq!(fetched_at(&cache, "intl", "stats"), Some(4000));
}

#[test]
fn ul5_without_a_previous_refresh_the_pack_count_is_the_measure() {
    let cache = tmp("ul5-pack");
    assert!(matches!(
        save_guarded(&cache, "intl", "stats", &stats(10), 1000, 100).unwrap(),
        SaveOutcome::Rejected { .. }
    ));
    assert_eq!(fetched_at(&cache, "intl", "stats"), None);
    assert!(matches!(
        save_guarded(&cache, "intl", "stats", &stats(60), 1000, 100).unwrap(),
        SaveOutcome::Saved(_)
    ));
}
