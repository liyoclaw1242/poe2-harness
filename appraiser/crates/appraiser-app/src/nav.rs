//! The navigation lock (UI5): the webview only ever shows the embedded pages.

/// The app's own origins: `tauri://localhost` (macOS, Linux) and `http://tauri.localhost`
/// (Windows, WebView2).
const APP_ORIGINS: [(&str, &str); 2] = [("tauri", "localhost"), ("http", "tauri.localhost")];

/// Whether the webview may navigate to this URL: only the app's own origin, any path.
pub fn navigation_allowed(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    APP_ORIGINS
        .iter()
        .any(|(s, h)| scheme.eq_ignore_ascii_case(s) && authority.eq_ignore_ascii_case(h))
}
