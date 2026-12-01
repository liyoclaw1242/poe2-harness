//! Window definitions as data (UI9). The binary builds every window from this list.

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
}

/// The panel (borderless, on top, never focused, created hidden), then the two ordinary windows.
pub fn window_defs() -> Vec<WindowDef> {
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
        focused: true,
        focusable: true,
    };
    vec![
        WindowDef {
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
        },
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
            520.0,
            480.0,
        ),
    ]
}
