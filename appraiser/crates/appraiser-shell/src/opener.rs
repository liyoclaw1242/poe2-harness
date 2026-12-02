//! The only URLs and the only folder the app asks the system to open (RP5, LH10, W4-2).

use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

/// The running localhost settings page: (port, token). Only its URL is ever opened over http.
static LOCAL_PAGE: Mutex<Option<(u16, String)>> = Mutex::new(None);

pub const OPENABLE_HOSTS: [&str; 3] = ["www.pathofexile.com", "pathofexile.tw", "poe.ninja"];
pub const GITHUB_HOST: &str = "github.com";
pub const GITHUB_ISSUE_PATH: &str = "/liyoclaw1242/poe2-harness/issues/new";
/// SC5: the project's releases page; round (s) UP6/PD1 opens it.
pub const RELEASES_URL: &str = "https://github.com/liyoclaw1242/poe2-harness/releases";
/// UP6: the releases page path, and the prefix of one release's page.
pub const GITHUB_RELEASES_PATH: &str = "/liyoclaw1242/poe2-harness/releases";
pub const GITHUB_RELEASE_TAG_PREFIX: &str = "/liyoclaw1242/poe2-harness/releases/tag/";

/// UP6: the github.com paths the app may open: the new-issue page, the releases page, and
/// `/releases/tag/appraiser-v{MAJOR.MINOR.PATCH}`; nothing else on github.com.
pub fn github_path_openable(path: &str) -> bool {
    if path == GITHUB_ISSUE_PATH || path == GITHUB_RELEASES_PATH {
        return true;
    }
    path.strip_prefix(GITHUB_RELEASE_TAG_PREFIX)
        .and_then(appraiser_core::version::Version::from_tag)
        .is_some()
}

pub fn url_openable(url: &str) -> bool {
    if is_local_page_url(url) {
        return true;
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    if authority.is_empty() || authority.contains('@') || authority.contains(':') {
        return false;
    }
    if OPENABLE_HOSTS.contains(&authority) {
        return true;
    }
    let path = tail.split(['?', '#']).next().unwrap_or("");
    authority == GITHUB_HOST && github_path_openable(path)
}

/// Records the running localhost page, or that none runs (LH10).
pub fn set_local_page(page: Option<(u16, String)>) {
    *LOCAL_PAGE.lock().unwrap_or_else(|e| e.into_inner()) = page;
}

/// The running page's URL, built from what is registered (LH10); handed only to the browser.
pub fn local_page_url() -> Option<String> {
    let guard = LOCAL_PAGE.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .as_ref()
        .map(|(port, token)| format!("http://127.0.0.1:{port}/{token}/"))
}

/// `http://127.0.0.1:<port>/<token>/…` of the running page, nothing else.
fn is_local_page_url(url: &str) -> bool {
    let guard = LOCAL_PAGE.lock().unwrap_or_else(|e| e.into_inner());
    let Some((port, token)) = guard.as_ref() else {
        return false;
    };
    let prefix = format!("http://127.0.0.1:{port}/{token}/");
    url.starts_with(&prefix) || url == prefix.trim_end_matches('/')
}

/// Lexical normalisation: `.` and `..` resolved, trailing separators dropped.
fn normalise(p: &Path) -> Option<PathBuf> {
    if !p.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

/// The settings folder, and no other path (W4-2).
pub fn folder_openable(path: &Path, settings_dir: &Path) -> bool {
    match (normalise(path), normalise(settings_dir)) {
        (Some(a), Some(b)) => {
            if cfg!(windows) {
                a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
            } else {
                a == b
            }
        }
        _ => false,
    }
}
