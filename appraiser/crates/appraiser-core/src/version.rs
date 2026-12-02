//! Round (s) VR/UP2: the app's version, release tags and release asset names. One version
//! source: `[workspace.package] version`, which every crate inherits.

use std::cmp::Ordering;
use std::fmt;

/// The version this build was made from (the workspace version).
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Release tags are `appraiser-v{version}` (the prefix keeps the harness free to tag its own).
pub const TAG_PREFIX: &str = "appraiser-v";

/// The repository the releases live in.
pub const REPO_PATH: &str = "/liyoclaw1242/poe2-harness";

/// The checksum file published beside every zip (RL5).
pub const SUMS_ASSET: &str = "SHA256SUMS.txt";

/// The release platform names this tool builds for.
pub const PLATFORM_WINDOWS_X64: &str = "windows-x64";

/// A release version: `MAJOR.MINOR.PATCH`, digits only, no leading zeros. A pre-release or
/// build suffix is not accepted (GitHub's prerelease flag is how a release is withdrawn, PD5),
/// so a version can be put into a URL as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

fn number(s: &str) -> Option<u64> {
    let ok = !s.is_empty()
        && s.len() <= 9
        && s.bytes().all(|b| b.is_ascii_digit())
        && (s == "0" || !s.starts_with('0'));
    if ok {
        s.parse().ok()
    } else {
        None
    }
}

impl Version {
    /// Parses `1.2.3`; anything else (a `v`, a suffix, spaces, leading zeros) is `None`.
    pub fn parse(s: &str) -> Option<Version> {
        let mut it = s.split('.');
        let (a, b, c) = (it.next()?, it.next()?, it.next()?);
        if it.next().is_some() {
            return None;
        }
        Some(Version {
            major: number(a)?,
            minor: number(b)?,
            patch: number(c)?,
        })
    }

    /// The running build's version.
    pub fn current() -> Version {
        Version::parse(CURRENT).expect("the workspace version is MAJOR.MINOR.PATCH")
    }

    /// `appraiser-v1.2.3` → 1.2.3; any other tag is `None`.
    pub fn from_tag(tag: &str) -> Option<Version> {
        Version::parse(tag.strip_prefix(TAG_PREFIX)?)
    }

    /// The release tag of this version.
    pub fn tag(&self) -> String {
        format!("{TAG_PREFIX}{self}")
    }

    /// The zip of this version for a platform (RL4).
    pub fn zip_name(&self, platform: &str) -> String {
        format!("appraiser-{self}-{platform}.zip")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl Ord for Version {
    fn cmp(&self, o: &Self) -> Ordering {
        (self.major, self.minor, self.patch).cmp(&(o.major, o.minor, o.patch))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// The release platform of this build, when releases are made for it.
pub fn release_platform() -> Option<&'static str> {
    if cfg!(all(windows, target_arch = "x86_64")) {
        Some(PLATFORM_WINDOWS_X64)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_strictly() {
        assert_eq!(
            Version::parse("0.1.0"),
            Some(Version {
                major: 0,
                minor: 1,
                patch: 0
            })
        );
        assert_eq!(Version::parse("10.20.30").unwrap().to_string(), "10.20.30");
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "v1.2.3",
            "01.2.3",
            "1.02.3",
            "1.2.3-rc.1",
            "1.2.3+b",
            " 1.2.3",
            "1.2.x",
            "1..3",
            "1.2.-3",
            "1234567890.0.0",
            "１.2.3",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn orders_numerically() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert!(v("0.1.1") > v("0.1.0"));
        assert_eq!(v("0.1.0").cmp(&v("0.1.0")), Ordering::Equal);
    }

    #[test]
    fn tags_and_names() {
        let v = Version::from_tag("appraiser-v0.2.0").unwrap();
        assert_eq!(v.tag(), "appraiser-v0.2.0");
        assert_eq!(
            v.zip_name(PLATFORM_WINDOWS_X64),
            "appraiser-0.2.0-windows-x64.zip"
        );
        for bad in [
            "v0.2.0",
            "appraiser-0.2.0",
            "harness-v0.2.0",
            "appraiser-v0.2",
        ] {
            assert_eq!(Version::from_tag(bad), None, "{bad}");
        }
        assert_eq!(Version::current().to_string(), CURRENT);
    }
}
