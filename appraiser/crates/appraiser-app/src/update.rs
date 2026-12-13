//! Round (s) UP3–UP5: when the update check runs, what it remembers, and what it shows, as small
//! pure functions over plain data. The request itself is `appraiser_net::update`, sent by the
//! worker; nothing here downloads anything (Z4).

use appraiser_net::update::Offer;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// UP5: the stamp of the last attempt, with the ETag and the list it belongs to, in the cache
/// folder.
pub const STAMP_FILE: &str = "update-check.json";
/// UP5: an unattended check runs at most once a day…
pub const DAY_MS: u64 = 24 * 60 * 60 * 1000;
/// …and not before this long after start, off the hotkey path.
pub const START_DELAY_MS: u64 = 30 * 1000;
/// UP5: the tray entry runs at most once a minute.
pub const MANUAL_GAP_MS: u64 = 60 * 1000;

/// Where the release list comes from and where releases are made for (tests replace both).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReleaseConfig {
    /// `None`: `https://api.github.com`; tests pass a loopback URL.
    pub github_base: Option<String>,
    /// The release platform of this build (`windows-x64`), `None` where no zip is made.
    pub platform: Option<String>,
    /// Whether the start-up and daily checks run at all (the binary turns them on; tests do
    /// not, so a slow test never sends one).
    pub unattended: bool,
    /// PD3: running from an unpacked release folder.
    pub release_folder: bool,
    /// 0.4.1 R9: the league list is fetched once at start (the binary turns it on beside
    /// `unattended`; tests and smoke do not, so they send nothing at start).
    pub auto_leagues: bool,
}

/// UP5: what is kept between runs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stamp {
    /// Written on every attempt, success or failure.
    pub last_attempt_ms: u64,
    /// The ETag of `body`, sent as `If-None-Match`.
    pub etag: Option<String>,
    /// The last release list received (public data, at most 1 MB), read again on a 304.
    pub body: Option<String>,
}

pub fn read_stamp(cache: &Path) -> Stamp {
    std::fs::read_to_string(cache.join(STAMP_FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn write_stamp(cache: &Path, s: &Stamp) -> std::io::Result<()> {
    std::fs::create_dir_all(cache)?;
    let tmp = cache.join(format!("{STAMP_FILE}.tmp"));
    std::fs::write(
        &tmp,
        serde_json::to_string(s).map_err(std::io::Error::other)?,
    )?;
    std::fs::rename(tmp, cache.join(STAMP_FILE))
}

/// UP5: whether an unattended check is due: switched on, 30 s after start, and a day after the
/// last attempt (a stamp in the future, from a clock set back, counts as due).
pub fn unattended_due(enabled: bool, now_ms: u64, started_ms: u64, last_attempt_ms: u64) -> bool {
    enabled
        && now_ms >= started_ms + START_DELAY_MS
        && (now_ms >= last_attempt_ms + DAY_MS || last_attempt_ms > now_ms + DAY_MS)
}

/// UP5: whether the tray entry may run a check now.
pub fn manual_allowed(now_ms: u64, last_manual_ms: Option<u64>) -> bool {
    last_manual_ms.is_none_or(|t| now_ms >= t + MANUAL_GAP_MS || t > now_ms)
}

/// UP3: whether an offer is shown after a check: a skipped version is not offered unattended;
/// asking from the tray shows it anyway (the user asked).
pub fn offered(offer: Option<Offer>, skip: &str, manual: bool) -> Option<Offer> {
    offer.filter(|o| manual || o.version.to_string() != skip)
}

/// The update state the tray, panel and settings show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracker {
    pub started_ms: u64,
    pub last_manual_ms: Option<u64>,
    pub checking: bool,
    pub offer: Option<Offer>,
    /// "Later": hidden until the next check.
    pub hidden: bool,
    /// A check from the tray found nothing newer (the tray says so).
    pub up_to_date: bool,
}

impl Tracker {
    /// The offer on show, if any.
    pub fn visible(&self) -> Option<&Offer> {
        self.offer.as_ref().filter(|_| !self.hidden)
    }

    /// UP4: the key of the tray entry's label.
    pub fn tray_key(&self) -> &'static str {
        if self.visible().is_some() {
            "tray.update_available"
        } else if self.checking {
            "tray.update_checking"
        } else if self.up_to_date {
            "tray.up_to_date"
        } else {
            "tray.check_updates"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use appraiser_core::version::Version;

    #[test]
    fn schedule() {
        let s = 3 * DAY_MS;
        assert!(!unattended_due(true, s + START_DELAY_MS - 1, s, 0));
        assert!(unattended_due(true, s + START_DELAY_MS, s, 0));
        assert!(!unattended_due(false, s + START_DELAY_MS, s, 0));
        let now = 10 * DAY_MS;
        assert!(!unattended_due(true, now, 0, now - DAY_MS + 1));
        assert!(unattended_due(true, now, 0, now - DAY_MS));
        assert!(
            unattended_due(true, now, 0, now + 2 * DAY_MS),
            "clock set back"
        );
        assert!(manual_allowed(5, None));
        assert!(!manual_allowed(MANUAL_GAP_MS + 4, Some(5)));
        assert!(manual_allowed(MANUAL_GAP_MS + 5, Some(5)));
    }

    #[test]
    fn skip_and_tray_label() {
        let o = Offer {
            version: Version::parse("0.2.0").unwrap(),
            notes: String::new(),
        };
        assert_eq!(offered(Some(o.clone()), "0.2.0", false), None);
        assert_eq!(offered(Some(o.clone()), "0.2.0", true), Some(o.clone()));
        assert_eq!(offered(Some(o.clone()), "0.1.9", false), Some(o.clone()));
        let mut t = Tracker::default();
        assert_eq!(t.tray_key(), "tray.check_updates");
        t.checking = true;
        assert_eq!(t.tray_key(), "tray.update_checking");
        t.offer = Some(o);
        assert_eq!(t.tray_key(), "tray.update_available");
        t.hidden = true;
        assert!(t.visible().is_none());
    }
}
