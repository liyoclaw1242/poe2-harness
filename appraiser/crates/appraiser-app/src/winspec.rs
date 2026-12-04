//! Window definitions as data (UI9, LK5). The binary builds every window from this list.

use appraiser_shell::overlay::PanelMode;
use appraiser_shell::spirit::{Presenter, SPIRIT_H, SPIRIT_W};

#[derive(Clone, Debug, PartialEq)]
pub struct WindowDef {
    pub label: &'static str,
    /// An app-asset path under `ui/`.
    pub url: &'static str,
    pub title: &'static str,
    pub width: f64,
    pub height: f64,
    pub decorations: bool,
    pub always_on_top: bool,
    pub skip_taskbar: bool,
    pub visible: bool,
    pub focused: bool,
    pub focusable: bool,
    /// Built when first shown and destroyed when closed (round (r) LW1); eager windows are built at
    /// start-up and hidden when closed.
    pub lazy: bool,
    /// A transparent window and page background (the spirit, S-A); false for every other window.
    pub transparent: bool,
    /// Sizable by the user. Every window but the spirit: a fixed-size window has no minimum
    /// track size, and the spirit is narrower than the system's minimum for a sizable one.
    pub resizable: bool,
}

/// The windows in overlay mode (the default).
pub fn window_defs() -> Vec<WindowDef> {
    window_defs_for(PanelMode::Overlay)
}

/// The panel (overlay: borderless, on top, never focused, created hidden; window mode: an
/// ordinary window), the ordinary paste, settings and log windows, and the menu (a small
/// borderless top-most window that takes focus when shown).
///
/// No window is built `focused`: tauri then moves the web view's focus into it on creation,
/// which makes even a hidden window the foreground one; the menu, built hidden at start-up, took
/// the game's foreground that way (found by the Windows smoke test). A window takes focus when
/// it is shown (`show_window` calls `set_focus` after `show`).
pub fn window_defs_for(mode: PanelMode) -> Vec<WindowDef> {
    let ordinary = |label, url, title, width, height| WindowDef {
        label,
        url,
        title,
        width,
        height,
        decorations: true,
        always_on_top: false,
        skip_taskbar: false,
        visible: false,
        focused: false,
        focusable: true,
        lazy: true,
        transparent: false,
        resizable: true,
    };
    let panel = match mode {
        PanelMode::Overlay => WindowDef {
            label: "panel",
            url: "panel.html",
            title: "appraiser",
            width: 420.0,
            height: crate::PANEL_HEIGHT as f64,
            decorations: false,
            always_on_top: true,
            skip_taskbar: true,
            visible: false,
            focused: false,
            focusable: false,
            lazy: false,
            transparent: false,
            resizable: true,
        },
        PanelMode::Window => WindowDef {
            lazy: false,
            ..ordinary("panel", "panel.html", "appraiser", 440.0, 600.0)
        },
    };
    vec![
        panel,
        ordinary(
            "paste",
            "paste.html",
            "appraiser: paste an item",
            520.0,
            460.0,
        ),
        ordinary(
            "settings",
            "settings.html",
            "appraiser: settings",
            640.0,
            720.0,
        ),
        ordinary("log", "log.html", "appraiser: log", 720.0, 560.0),
        WindowDef {
            label: "menu",
            url: "menu.html",
            title: "appraiser: menu",
            width: 280.0,
            height: 300.0,
            decorations: false,
            always_on_top: true,
            skip_taskbar: true,
            visible: false,
            focused: false,
            focusable: true,
            lazy: false,
            transparent: false,
            resizable: true,
        },
    ]
}

/// The spirit window (S-A): borderless, transparent, on top, never focused, out of the taskbar,
/// built hidden at the spirit's own size; shown with the game.
pub fn spirit_def() -> WindowDef {
    WindowDef {
        label: "spirit",
        url: "spirit.html",
        title: "appraiser",
        width: f64::from(SPIRIT_W),
        height: f64::from(SPIRIT_H),
        decorations: false,
        always_on_top: true,
        skip_taskbar: true,
        visible: false,
        focused: false,
        focusable: false,
        lazy: false,
        transparent: true,
        resizable: false,
    }
}

/// The windows for a presenter (S-F): where the spirit presents, it takes the panel's place;
/// otherwise the list is `window_defs_for(mode)` unchanged.
pub fn window_defs_with(mode: PanelMode, presenter: Presenter) -> Vec<WindowDef> {
    let mut defs = window_defs_for(mode);
    if presenter == Presenter::Spirit {
        if let Some(d) = defs.iter_mut().find(|d| d.label == "panel") {
            *d = spirit_def();
        }
    }
    defs
}

/// The definition of one window by label, for building a lazy window when it is first shown.
pub fn window_def(mode: PanelMode, label: &str) -> Option<WindowDef> {
    window_defs_for(mode).into_iter().find(|d| d.label == label)
}
