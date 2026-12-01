//! The navigation lock (UI5): the webview only ever shows the embedded pages.

/// The app's own origins: `tauri://localhost` (macOS, Linux) and `http://tauri.localhost`
/// (Windows, WebView2).
const APP_ORIGINS: [(&str, &str); 2] = [("tauri", "localhost"), ("http", "tauri.localhost")];

/// Whether the webview may navigate to this URL: the app's own origin, any path, and exactly
/// `about:blank`, which some webviews visit while a window is created (N4-1).
pub fn navigation_allowed(url: &str) -> bool {
    if url == "about:blank" {
        return true;
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    APP_ORIGINS
        .iter()
        .any(|(s, h)| scheme.eq_ignore_ascii_case(s) && authority.eq_ignore_ascii_case(h))
}
