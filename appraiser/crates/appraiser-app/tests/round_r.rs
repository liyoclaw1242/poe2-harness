//! Round (r): release profile and windows built when needed.

use appraiser_app::winspec::{window_def, window_defs_for};
use appraiser_shell::overlay::PanelMode;
use std::path::PathBuf;

fn read(rel: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[test]
fn lw1_eager_and_lazy_windows_in_both_modes() {
    for mode in [PanelMode::Overlay, PanelMode::Window] {
        let defs = window_defs_for(mode);
        let eager: Vec<&str> = defs.iter().filter(|d| !d.lazy).map(|d| d.label).collect();
        let lazy: Vec<&str> = defs.iter().filter(|d| d.lazy).map(|d| d.label).collect();
        assert_eq!(eager, ["panel", "menu"], "{mode:?}");
        assert_eq!(lazy, ["paste", "settings", "log"], "{mode:?}");
        for d in &defs {
            assert_eq!(window_def(mode, d.label).as_ref(), Some(d));
        }
        assert!(window_def(mode, "nope").is_none());
    }
}

/// The body of the first function in `main.rs` whose signature starts with `sig`.
fn body<'a>(src: &'a str, sig: &str) -> &'a str {
    let at = src.find(sig).unwrap_or_else(|| panic!("{sig} not found"));
    let rest = &src[at..];
    let end = rest.find("\n}\n").expect("function end");
    &rest[..end]
}

#[test]
fn lw2_no_window_is_built_or_shown_in_an_event_handler() {
    let main = read("src/main.rs");
    let at = main.find(".on_menu_event(").expect("tray menu handler");
    let handler = &main[at..at + main[at..].find(".build(app)").expect("tray build")];
    assert!(
        !handler.contains("show_window"),
        "tray menu queues requests"
    );
    assert!(!handler.contains("build_window"));
    assert!(handler.contains("request_window(WindowRequest::Show("));
    // only the timer reaches show_window, through the window requests
    let calls: Vec<_> = main
        .match_indices("show_window(app, state, mode,")
        .collect();
    assert_eq!(calls.len(), 2, "OpenMenu and Show");
    let setup = body(&main, "fn main(");
    assert!(
        setup.contains("filter(|d| !d.lazy)"),
        "start-up builds the eager windows"
    );
    assert!(
        !setup.contains("show_window("),
        "start-up paste window is queued too (LW5)"
    );
    let show = body(&main, "fn show_window(");
    assert!(show.contains("window_def(mode, label)"));
    assert!(
        show.contains("LogCategory::Error"),
        "a failed build or show is logged"
    );
}

#[test]
fn z6_only_eager_windows_hide_on_close() {
    let main = read("src/main.rs");
    let build = body(&main, "fn build_window(");
    let guard = build
        .find("if !d.lazy")
        .expect("close handler guarded by laziness");
    let prevent = build
        .find("prevent_close")
        .expect("eager windows still hide");
    assert!(guard < prevent);
}

#[test]
fn rs1_release_profile() {
    let ws = read("../../Cargo.toml");
    let at = ws.find("[profile.release]").expect("release profile");
    let prof = &ws[at..];
    for line in ["strip = \"symbols\"", "lto = \"fat\"", "codegen-units = 1"] {
        assert!(prof.contains(line), "{line}");
    }
    assert!(
        !prof.contains("opt-level") && !prof.contains("panic"),
        "RS1: unchanged"
    );
    assert!(
        !ws.contains("[profile.dev]") && !ws.contains("[profile.test]"),
        "RS3"
    );
}

#[test]
fn z7_a_show_that_did_not_take_is_logged_and_retried() {
    let main = read("src/main.rs");
    let show = body(&main, "fn show_window(");
    assert!(
        show.contains("is_visible()"),
        "show() off the main thread can be dropped silently"
    );
    assert!(show.contains("request_window(WindowRequest::Show(label))"));
    assert!(show.contains("MAX_SHOW_RETRIES"), "retries are bounded");
    let guard = show
        .find("if !d.lazy")
        .expect("eager windows are never rebuilt");
    let build = show.find("build_window(").unwrap();
    assert!(guard < build);
}

/// No window is built focused: tauri moves the web view's focus into a `focused` window when it
/// is created, which makes even a hidden one the foreground window. The menu, built hidden at
/// start-up, took the game's foreground that way (the Windows smoke test's decoy-first gate).
/// A window takes focus when shown (`show_window` calls `set_focus`).
#[test]
fn no_window_is_built_focused() {
    use appraiser_shell::spirit::Presenter;
    for mode in [PanelMode::Overlay, PanelMode::Window] {
        for presenter in [Presenter::Panel, Presenter::Spirit] {
            for d in appraiser_app::winspec::window_defs_with(mode, presenter) {
                assert!(
                    !d.focused,
                    "{} is built focused ({mode:?}, lazy {})",
                    d.label, d.lazy
                );
            }
        }
    }
    let main = read("src/main.rs");
    let show = body(&main, "fn show_window(");
    assert!(show.contains("set_focus()"), "a shown window takes focus");
}
