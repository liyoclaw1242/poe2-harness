//! The only URLs the app asks the system to open (RP5).

pub const OPENABLE_HOSTS: [&str; 3] = ["www.pathofexile.com", "pathofexile.tw", "poe.ninja"];
pub const GITHUB_HOST: &str = "github.com";
pub const GITHUB_ISSUE_PATH: &str = "/liyoclaw1242/poe2-harness/issues/new";

pub fn url_openable(url: &str) -> bool {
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
    authority == GITHUB_HOST && path == GITHUB_ISSUE_PATH
}
