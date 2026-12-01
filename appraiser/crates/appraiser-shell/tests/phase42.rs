//! Phase 4.2 in the shell: B8-3 (an unchanged league is never an error).

use appraiser_shell::patch::apply_patch;
use appraiser_shell::settings::Settings;
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn b8_3_unchanged_league_is_accepted_a_different_one_must_be_stored() {
    let mut s = Settings::default();
    s.leagues.insert("intl".into(), "Forbidden Rites".into());
    let mut stored = BTreeMap::new();
    stored.insert("intl".to_string(), vec!["Standard".to_string()]);
    let a = apply_patch(
        &s,
        &json!({"leagues": {"intl": "Forbidden Rites"}}),
        &stored,
    )
    .expect("the league already configured is accepted");
    assert_eq!(a.settings.leagues["intl"], "Forbidden Rites");
    assert!(apply_patch(&s, &json!({"leagues": {"intl": "Elsewhere"}}), &stored).is_err());
    assert!(apply_patch(&s, &json!({"leagues": {"intl": "Standard"}}), &stored).is_ok());
    // with no stored list at all, only the configured or an empty value passes
    let none = BTreeMap::new();
    assert!(apply_patch(&s, &json!({"leagues": {"intl": "Forbidden Rites"}}), &none).is_ok());
}
