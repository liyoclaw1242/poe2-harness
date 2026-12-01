//! Settings (ST1–ST4): one JSON file in the user configuration folder.

use crate::keyplan::CopyMode;
use crate::platform::Hotkey;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub const APP_DIR: &str = "poe2-harness-appraiser";
pub const SETTINGS_FILE: &str = "settings.json";
pub const DEFAULT_HOTKEY: &str = "Ctrl+D";
/// Chords a hotkey may not be (ST4); a chord of modifiers only is refused too.
pub const RESERVED: [&str; 9] = [
    "Ctrl+C",
    "Ctrl+V",
    "Ctrl+X",
    "Ctrl+A",
    "Ctrl+F",
    "Ctrl+Alt+C",
    "Alt+F4",
    "Alt+Tab",
    "Ctrl+Enter",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub realm: String,
    /// League per realm.
    pub leagues: BTreeMap<String, String>,
    pub status: String,
    pub tolerance: u32,
    pub pseudo: bool,
    pub copy_mode: CopyMode,
    pub hotkey: String,
    pub panel_width: f32,
    pub font_size: f32,
    /// Keys this version does not know, kept on rewrite.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            realm: "intl".into(),
            leagues: BTreeMap::new(),
            status: "securable".into(),
            tolerance: 10,
            pseudo: true,
            copy_mode: CopyMode::Plain,
            hotkey: DEFAULT_HOTKEY.into(),
            panel_width: 420.0,
            font_size: 14.0,
            extra: Map::new(),
        }
    }
}

/// Settings as loaded, with the hotkey in force and the warnings to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub settings: Settings,
    pub hotkey: Hotkey,
    pub warnings: Vec<String>,
}

/// `%APPDATA%\poe2-harness-appraiser` (Windows); the platform equivalent elsewhere.
pub fn config_dir(vars: &HashMap<String, String>) -> Option<PathBuf> {
    let v = |k: &str| vars.get(k).filter(|s| !s.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        v("APPDATA")
    } else if cfg!(target_os = "macos") {
        v("HOME").map(|h| h.join("Library").join("Application Support"))
    } else {
        v("XDG_CONFIG_HOME").or_else(|| v("HOME").map(|h| h.join(".config")))
    };
    base.map(|b| b.join(APP_DIR))
}

pub fn parse_hotkey(s: &str) -> Result<Hotkey, String> {
    let mut hk = Hotkey {
        ctrl: false,
        alt: false,
        shift: false,
        key: String::new(),
    };
    for part in s.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => hk.ctrl = true,
            "alt" => hk.alt = true,
            "shift" => hk.shift = true,
            "" => return Err(format!("'{s}' is not a hotkey")),
            _ if !hk.key.is_empty() => {
                return Err(format!("'{s}' has more than one non-modifier key"))
            }
            other => {
                hk.key = if other.chars().count() == 1 {
                    other.to_ascii_uppercase()
                } else {
                    let mut c = other.chars();
                    c.next()
                        .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                        .unwrap_or_default()
                }
            }
        }
    }
    if hk.key.is_empty() {
        return Err(format!("'{s}' has no key besides modifiers"));
    }
    if !(hk.ctrl || hk.alt || hk.shift) {
        return Err(format!("'{s}' needs Ctrl, Alt or Shift"));
    }
    let canonical = hk.to_string();
    if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(&canonical)) {
        return Err(format!(
            "'{canonical}' is reserved for the game or the system"
        ));
    }
    Ok(hk)
}

fn default_hotkey() -> Hotkey {
    Hotkey {
        ctrl: true,
        alt: false,
        shift: false,
        key: "D".into(),
    }
}

pub fn load(dir: &Path) -> Loaded {
    let path = dir.join(SETTINGS_FILE);
    let mut warnings = Vec::new();
    let settings = match std::fs::read_to_string(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
        Err(e) => {
            warnings.push(format!(
                "settings could not be read ({e}); defaults are used"
            ));
            Settings::default()
        }
        Ok(text) => match serde_json::from_str::<Settings>(&text) {
            Ok(s) => s,
            Err(e) => {
                let mut n = 1;
                let mut aside = dir.join(format!("{SETTINGS_FILE}.bad"));
                while aside.exists() {
                    n += 1;
                    aside = dir.join(format!("{SETTINGS_FILE}.bad{n}"));
                }
                let _ = std::fs::rename(&path, &aside);
                warnings.push(format!(
                    "settings were unreadable ({e}); defaults are used and the file was kept as {}",
                    aside.display()
                ));
                Settings::default()
            }
        },
    };
    let hotkey = match parse_hotkey(&settings.hotkey) {
        Ok(h) => h,
        Err(e) => {
            warnings.push(format!(
                "hotkey {}: {e}; using {DEFAULT_HOTKEY}",
                settings.hotkey
            ));
            default_hotkey()
        }
    };
    Loaded {
        settings,
        hotkey,
        warnings,
    }
}

/// Writes through a temporary name and a rename.
pub fn save(dir: &Path, s: &Settings) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{SETTINGS_FILE}.tmp"));
    let text = serde_json::to_string_pretty(s).map_err(std::io::Error::other)?;
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, dir.join(SETTINGS_FILE))
}
