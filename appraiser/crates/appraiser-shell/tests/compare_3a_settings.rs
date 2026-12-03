//! Item compare phase 3a (docs/research/2026-12-04-appraiser-compare-phase3a.md, edit 8): a
//! hand-edited `engine_idle_minutes` outside {0, 10, 30, 60} falls back to 0 (never) with a note,
//! as `price_currency` and `status` do.

#[test]
fn edit8_a_hand_edited_idle_minutes_value_falls_back_to_never_with_a_note() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("p3a-idle-fallback");
    for (value, want, notes) in [(7, 0, 1), (1000, 0, 1), (30, 30, 0), (0, 0, 0)] {
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("settings.json"),
            format!(r#"{{"engine_idle_minutes":{value},"tolerance":12}}"#),
        )
        .unwrap();
        let l = appraiser_shell::settings::load(&dir);
        assert_eq!(l.settings.engine_idle_minutes, want, "{value}");
        assert_eq!(l.settings.tolerance, 12, "the rest is kept");
        let fallbacks: Vec<_> = l
            .messages
            .iter()
            .filter(|m| m.key == "warn.setting_fallback")
            .collect();
        assert_eq!(fallbacks.len(), notes, "{value}");
        if notes > 0 {
            assert!(fallbacks[0]
                .params
                .iter()
                .any(|(k, v)| k == "field" && v == "engine_idle_minutes"));
        }
    }
}
