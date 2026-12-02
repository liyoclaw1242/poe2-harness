//! Round (s) UP3, UP4, UP6: the opener's GitHub paths and the two update settings.

use appraiser_shell::opener::url_openable;
use appraiser_shell::patch::{apply_patch, FIELDS};
use appraiser_shell::settings::Settings;
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn up6_the_opener_allows_exactly_the_release_pages() {
    for ok in [
        "https://github.com/liyoclaw1242/poe2-harness/releases",
        "https://github.com/liyoclaw1242/poe2-harness/releases/tag/appraiser-v0.1.0",
        "https://github.com/liyoclaw1242/poe2-harness/releases/tag/appraiser-v12.0.3",
        "https://github.com/liyoclaw1242/poe2-harness/issues/new",
    ] {
        assert!(url_openable(ok), "{ok}");
    }
    for bad in [
        "https://github.com/liyoclaw1242/poe2-harness",
        "https://github.com/liyoclaw1242/poe2-harness/releases/",
        "https://github.com/liyoclaw1242/poe2-harness/releases/latest",
        "https://github.com/liyoclaw1242/poe2-harness/releases/tag/v0.1.0",
        "https://github.com/liyoclaw1242/poe2-harness/releases/tag/appraiser-v0.1",
        "https://github.com/liyoclaw1242/poe2-harness/releases/tag/appraiser-v0.1.0-rc.1",
        "https://github.com/liyoclaw1242/poe2-harness/releases/tag/appraiser-v0.1.0/../../x",
        "https://github.com/liyoclaw1242/poe2-harness/releases/download/appraiser-v0.1.0/a.zip",
        "https://github.com/liyoclaw1242/poe2-harness/archive/main.zip",
        "https://github.com/someone/else/releases",
        "https://github.com/liyoclaw1242/other/releases",
        "http://github.com/liyoclaw1242/poe2-harness/releases",
        "https://api.github.com/repos/liyoclaw1242/poe2-harness/releases",
        "https://objects.githubusercontent.com/x",
    ] {
        assert!(!url_openable(bad), "{bad}");
    }
}

#[test]
fn up4_update_check_and_skip_are_settings() {
    let d = Settings::default();
    assert!(d.update_check, "on by default");
    assert_eq!(d.update_skip, "");
    assert!(FIELDS.contains(&"update_check") && FIELDS.contains(&"update_skip"));
    let leagues = BTreeMap::new();
    let a = apply_patch(
        &d,
        &json!({"update_check": false, "update_skip": "0.2.0"}),
        &leagues,
    )
    .unwrap();
    assert!(!a.settings.update_check);
    assert_eq!(a.settings.update_skip, "0.2.0");
    assert!(a.restart.is_empty(), "takes effect at once");
    let a = apply_patch(&a.settings, &json!({"update_skip": ""}), &leagues).unwrap();
    assert_eq!(a.settings.update_skip, "");
    for bad in [
        json!({"update_check": "yes"}),
        json!({"update_skip": "v0.2.0"}),
        json!({"update_skip": "0.2"}),
        json!({"update_skip": 2}),
    ] {
        let e = apply_patch(&d, &bad, &leagues).unwrap_err();
        assert_eq!(e.len(), 1, "{bad}");
    }
}
