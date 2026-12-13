//! Round (s): version (VR1), the update check in the tray (UP3–UP5), the product wrap-up (PD1,
//! PD3), the checkout fallback compiled out of release builds (RL4), and the release workflow's
//! shape (RL1, RL3, Z2). Every request goes to the loopback mock.

#[path = "f1/mod.rs"]
mod f1_views;

use appraiser_app::update::{read_stamp, ReleaseConfig, DAY_MS, STAMP_FILE, START_DELAY_MS};
use appraiser_app::{bridge, AppConfig, AppState};
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::FakeClock;
use appraiser_shell::fake::FakePlatform;
use appraiser_shell::model::ErrorState;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const NOW: u64 = 1_764_547_200_000;
/// A version newer than any this workspace will carry, so the update tests do not change at a
/// release.
const PAGE_NEWER: &str =
    "https://github.com/liyoclaw1242/poe2-harness/releases/tag/appraiser-v9.0.0";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(rel: &str) -> String {
    let p = crate_dir().join(rel);
    // a Windows checkout may turn line ends into CRLF
    std::fs::read_to_string(&p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        .replace("\r\n", "\n")
}

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("rs-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn workspace_version() -> String {
    let t = std::fs::read_to_string(crate_dir().join("../../Cargo.toml")).unwrap();
    let at = t.find("[workspace.package]").unwrap();
    let line = t[at..].lines().find(|l| l.starts_with("version")).unwrap();
    line.split('"').nth(1).unwrap().to_string()
}

fn releases(versions: &[&str]) -> String {
    let list: Vec<Value> = versions
        .iter()
        .map(|v| {
            json!({
                "tag_name": format!("appraiser-v{v}"),
                "draft": false,
                "prerelease": false,
                "body": format!("Notes for {v}\n<b>not markup</b>"),
                "html_url": "https://evil.example/",
                "assets": [
                    {"name": format!("appraiser-{v}-windows-x64.zip")},
                    {"name": "SHA256SUMS.txt"}
                ]
            })
        })
        .collect();
    Value::Array(list).to_string()
}

fn app(name: &str, base: Option<String>, unattended: bool, clock: FakeClock) -> AppState {
    let settings_dir = tmp(&format!("{name}-settings"));
    let cache = tmp(&format!("{name}-cache"));
    let s = appraiser_shell::settings::Settings {
        ui_language: "en".into(),
        ..Default::default()
    };
    appraiser_shell::settings::save(&settings_dir, &s).unwrap();
    AppState::new(
        AppConfig {
            settings_dir,
            cache_dir: Some(cache),
            data_dir: None,
            transport: f1_views::real_transport(),
            clock: Arc::new(clock),
            trade_base: None,
            ninja_base: None,
            release: ReleaseConfig {
                github_base: base,
                platform: Some("windows-x64".into()),
                unattended,
                release_folder: false,
                auto_leagues: false,
            },
            engine: None,
        },
        Box::new(FakePlatform::default()),
    )
}

fn settle(a: &mut AppState) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        a.tick();
        if a.idle() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    a.tick();
}

fn tray(a: &AppState, id: &str) -> String {
    a.tray_labels()
        .into_iter()
        .find(|(i, _)| i == id)
        .unwrap_or_else(|| panic!("no tray entry {id}"))
        .1
}

// ---------------------------------------------------------------- VR

#[test]
fn vr1_tray_and_cli_print_the_workspace_version() {
    let v = workspace_version();
    assert_eq!(appraiser_core::version::CURRENT, v);
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_appraiser-tray"))
        .arg("--version")
        .env("APPRAISER_NO_NETWORK", "1")
        .output()
        .unwrap();
    assert!(o.status.success());
    assert_eq!(
        String::from_utf8_lossy(&o.stdout).trim(),
        format!("appraiser-tray {v}")
    );
    let a = app("vr1", None, false, FakeClock::new(NOW));
    assert_eq!(tray(&a, "version"), format!("appraiser {v}"));
    assert!(
        bridge::get_settings(&a)["about"]
            .as_str()
            .unwrap()
            .contains(&v),
        "settings footer"
    );
}

// ---------------------------------------------------------------- UP

#[test]
fn up3_a_newer_release_is_offered_and_opens_only_its_page() {
    let m = MockServer::start(|_, _| {
        MockResponse::json(200, &releases(&["0.1.0", "9.0.0"])).with_header("ETag", "\"e1\"")
    });
    let mut a = app("up3", Some(m.url()), false, FakeClock::new(NOW));
    assert_eq!(tray(&a, "update"), "Check for updates");
    assert!(a.check_updates_now());
    settle(&mut a);
    assert_eq!(m.requests().len(), 1);
    assert_eq!(tray(&a, "update"), "Version 9.0.0 is available");
    let v = bridge::get_view(&a);
    assert_eq!(v["update"]["text"], "Version 9.0.0 is available");
    assert_eq!(v["update"]["notes"], "Notes for 9.0.0\n<b>not markup</b>");
    let s = bridge::get_settings(&a);
    assert_eq!(s["update"], v["update"]);
    // a check from the tray that finds one opens the settings window, where the choice is
    assert!(a
        .take_window_requests()
        .contains(&appraiser_app::WindowRequest::Show("settings")));
    // the panel's button opens the page built from the parsed version; nothing is downloaded
    bridge::act(&mut a, json!({"action": "update_open"})).unwrap();
    assert_eq!(a.opened_urls(), vec![PAGE_NEWER.to_string()]);
    assert_eq!(m.requests().len(), 1, "opening the page sends nothing");
    // the closed set takes no URL
    assert!(bridge::act(
        &mut a,
        json!({"action": "update_open", "url": "https://evil.example/"})
    )
    .is_err());
    assert!(bridge::menu_action(&mut a, json!({"action": "update_open", "url": "x"})).is_err());
    // later: hidden until the next check
    bridge::act(&mut a, json!({"action": "update_later"})).unwrap();
    assert!(bridge::get_view(&a)["update"].is_null());
    assert_eq!(tray(&a, "update"), "Check for updates");
    assert!(bridge::act(&mut a, json!({"action": "update_open"})).is_err());
    // the tray entry is limited to once a minute
    assert!(!a.check_updates_now());
    assert_eq!(m.requests().len(), 1);
}

#[test]
fn up3_skip_is_stored_and_the_304_reads_the_kept_list() {
    let m = MockServer::start(|r, _| {
        if r.header("if-none-match") == Some("\"e1\"") {
            MockResponse::json(304, "")
        } else {
            MockResponse::json(200, &releases(&["9.0.0"])).with_header("ETag", "\"e1\"")
        }
    });
    let clock = FakeClock::new(NOW);
    let mut a = app("up3s", Some(m.url()), true, clock.clone());
    clock.advance(START_DELAY_MS);
    settle(&mut a);
    assert_eq!(m.requests().len(), 1, "the start-up check");
    assert_eq!(tray(&a, "update"), "Version 9.0.0 is available");
    // an unattended check does not open any window (W8)
    assert!(!a
        .take_window_requests()
        .contains(&appraiser_app::WindowRequest::Show("settings")));
    bridge::menu_action(&mut a, json!({"action": "update_skip"})).unwrap();
    assert_eq!(a.settings().update_skip, "9.0.0");
    assert!(bridge::get_view(&a)["update"].is_null());
    // a day later: 304, the kept list, the skipped version is not offered
    clock.advance(DAY_MS);
    settle(&mut a);
    let reqs = m.requests();
    assert_eq!(reqs.len(), 2);
    assert_eq!(reqs[1].header("if-none-match"), Some("\"e1\""));
    assert!(bridge::get_view(&a)["update"].is_null());
    // the tray entry still shows it (the user asked)
    clock.advance(2 * 60_000);
    assert!(a.check_updates_now());
    settle(&mut a);
    assert_eq!(tray(&a, "update"), "Version 9.0.0 is available");
}

#[test]
fn up5_unattended_schedule_stamp_and_switch() {
    let m = MockServer::start(|_, _| MockResponse::json(200, &releases(&["0.0.9"])));
    let clock = FakeClock::new(NOW);
    let mut a = app("up5", Some(m.url()), true, clock.clone());
    clock.advance(START_DELAY_MS - 1);
    settle(&mut a);
    assert_eq!(m.requests().len(), 0, "not in the first 30 s");
    clock.advance(1);
    settle(&mut a);
    assert_eq!(m.requests().len(), 1);
    let cache = f1_views_cache("up5");
    assert_eq!(read_stamp(&cache).last_attempt_ms, NOW + START_DELAY_MS);
    assert!(bridge::get_view(&a)["update"].is_null(), "0.0.9 is older");
    clock.advance(DAY_MS - 1);
    settle(&mut a);
    assert_eq!(m.requests().len(), 1, "at most once a day");
    // switched off: no unattended check, the tray entry still works
    bridge::set_settings(&mut a, json!({"update_check": false})).unwrap();
    clock.advance(10 * DAY_MS);
    settle(&mut a);
    assert_eq!(m.requests().len(), 1);
    assert!(a.check_updates_now());
    settle(&mut a);
    assert_eq!(m.requests().len(), 2);
    assert_eq!(tray(&a, "update"), "Up to date (check again)");
    assert_eq!(
        bridge::get_settings(&a)["update_status"],
        "You have the latest version."
    );
}

fn f1_views_cache(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("rs-{name}-cache"))
}

#[test]
fn up5_a_failed_check_writes_the_stamp_and_is_shown_nowhere() {
    let m =
        MockServer::start(|_, _| MockResponse::json(429, "{}").with_header("Retry-After", "3600"));
    let clock = FakeClock::new(NOW);
    let mut a = app("up5f", Some(m.url()), true, clock.clone());
    clock.advance(START_DELAY_MS);
    settle(&mut a);
    assert_eq!(m.requests().len(), 1);
    assert!(f1_views_cache("up5f").join(STAMP_FILE).is_file());
    assert!(bridge::get_view(&a)["update"].is_null());
    assert!(bridge::get_view(&a)["message"].is_null());
    assert_eq!(tray(&a, "update"), "Check for updates");
    assert!(a
        .log_lines(None, "update check failed")
        .iter()
        .any(|l| l.contains("rate limited")));
    // the tray entry a minute later sends nothing while blocked
    clock.advance(2 * 60_000);
    a.check_updates_now();
    settle(&mut a);
    assert_eq!(m.requests().len(), 1, "blocked until Retry-After");
}

#[test]
fn up_tests_and_the_default_config_never_check_unattended() {
    assert!(!ReleaseConfig::default().unattended);
    let main = read("src/main.rs");
    assert!(main.contains("unattended: true"), "the binary turns it on");
}

// ---------------------------------------------------------------- PD

#[test]
fn pd1_footer_and_project_pages() {
    let mut a = app("pd1", None, false, FakeClock::new(NOW));
    bridge::menu_action(&mut a, json!({"action": "open_releases"})).unwrap();
    bridge::menu_action(&mut a, json!({"action": "open_issues"})).unwrap();
    assert_eq!(
        a.opened_urls(),
        vec![
            "https://github.com/liyoclaw1242/poe2-harness/releases".to_string(),
            "https://github.com/liyoclaw1242/poe2-harness/issues/new".to_string(),
        ]
    );
    let s = bridge::get_settings(&a);
    assert!(s["about"].as_str().unwrap().contains("PoB"));
    // the settings window may call menu_action now (deliberate update), nothing else new
    let cap = read("capabilities/settings.json");
    assert!(cap.contains("allow-menu-action"));
}

#[test]
fn pd3_pack_problems_name_the_fix_for_where_the_program_runs() {
    use appraiser_app::catalog::pack_error;
    use appraiser_data::LoadError;
    let schema = LoadError::SchemaMismatch {
        found: 3,
        expected: 4,
    };
    let missing = LoadError::Missing {
        path: PathBuf::from("x"),
    };
    assert_eq!(
        pack_error(Some(&missing), true),
        ErrorState::NoDataPackRelease
    );
    assert_eq!(pack_error(None, true), ErrorState::NoDataPackRelease);
    assert!(matches!(
        pack_error(Some(&missing), false),
        ErrorState::NoDataPack(c) if c.contains("cargo")
    ));
    let e = pack_error(Some(&schema), true);
    for lang in ["en", "zh-TW"] {
        let t = appraiser_app::i18n::text(lang, &bridge::error_msg(&e)).0;
        assert!(t.contains('3') && t.contains('4'), "{t}");
        assert!(!t.contains("cargo"), "{t}");
        let t =
            appraiser_app::i18n::text(lang, &bridge::error_msg(&ErrorState::NoDataPackRelease)).0;
        assert!(t.contains("zip") && !t.contains("cargo"), "{t}");
    }
    let t =
        appraiser_app::i18n::text("en", &bridge::error_msg(&pack_error(Some(&schema), false))).0;
    assert!(
        t.contains("schema 3") && t.contains("schema 4") && t.contains("cargo"),
        "{t}"
    );
}

// ---------------------------------------------------------------- RL

/// RL4: the checkout fallback (the build machine's path) is compiled into debug builds only.
#[test]
fn rl4_checkout_fallback_only_in_debug_builds() {
    for (file, src) in [
        ("main.rs", read("src/main.rs")),
        ("loader.rs", read("../appraiser-data/src/loader.rs")),
    ] {
        for (i, _) in src.match_indices("env!(\"CARGO_MANIFEST_DIR\")") {
            let before = &src[..i];
            let fn_at = before
                .rfind("\nfn ")
                .or_else(|| before.rfind("\npub fn "))
                .unwrap();
            let head = &before[..fn_at];
            let attr = head.trim_end().lines().last().unwrap_or("");
            assert_eq!(
                attr.trim(),
                "#[cfg(debug_assertions)]",
                "{file}: CARGO_MANIFEST_DIR outside a debug-only function"
            );
        }
    }
}

/// RL1, Z2: the release workflow's triggers, permissions and actions.
#[test]
fn rl1_z2_release_workflow_shape() {
    let w = read("../../../.github/workflows/appraiser-release.yml");
    assert!(w.contains("tags:\n      - \"appraiser-v*\""));
    assert!(w.contains("workflow_dispatch:"));
    assert!(!w.contains("pull_request"), "no pull request trigger");
    assert!(!w.contains("branches:"), "no branch trigger");
    assert_eq!(
        w.lines().filter(|l| l.trim() == "contents: write").count(),
        1,
        "one job writes"
    );
    let publish = &w[w.find("\n  publish:").unwrap()..];
    assert!(publish.contains("contents: write"));
    assert!(publish.contains(
        "if: github.event_name == 'push' && startsWith(github.ref, 'refs/tags/appraiser-v')"
    ));
    assert!(publish.contains("merge-base --is-ancestor"));
    assert!(publish.contains("--draft"));
    let uses: Vec<&str> = w
        .lines()
        .filter_map(|l| l.trim().strip_prefix("uses: "))
        .collect();
    assert!(!uses.is_empty());
    for u in &uses {
        assert_eq!(
            *u, "actions/checkout@11bd71901bbe5b1630ceea73d27597364c9af683",
            "only the pinned checkout"
        );
    }
    assert!(w.contains("persist-credentials: false"));
    assert!(
        !w.contains("secrets."),
        "no secret besides the built-in token"
    );
    // RL3: the pinned PoB commit, checked after the fetch
    assert!(w.contains("POB_COMMIT: 76a451c47424c483ed5efb1e90d8ce1db524119a"));
    assert!(w.contains("rev-parse HEAD"));
    // RL2: release build, locked, after the CI steps; the datagen tests are not skipped here
    assert!(
        w.contains("cargo build --release --locked -p appraiser-app --features custom-protocol")
    );
    assert!(w.contains("cargo build --release --locked -p appraiser-cli"));
    assert!(!w.contains("--skip"));
    // RL4: remapped paths
    assert!(w.contains("--remap-path-prefix"));
    // signing placeholder guarded by the variable; checksums after it
    let sign = w.find("if: vars.SIGNING_ENABLED == 'true'").unwrap();
    assert!(w.find("release.py sums").unwrap() > sign);
    assert!(w.contains("unsigned build"));
}
