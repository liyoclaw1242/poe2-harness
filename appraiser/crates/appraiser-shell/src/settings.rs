//! Settings (ST1–ST4): one JSON file in the user configuration folder.

use crate::keyplan::CopyMode;
use crate::platform::Hotkey;
use appraiser_core::msg::Msg;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub const APP_DIR: &str = "poe2-harness-appraiser";
pub const SETTINGS_FILE: &str = "settings.json";
/// Defaults that keep Ctrl (the transient panel closes on Ctrl release) on keys that are
/// neither movement nor skill keys (B5-1).
pub const DEFAULT_HOTKEY: &str = "Ctrl+F2";
pub const DEFAULT_LOCKED_HOTKEY: &str = "Ctrl+F3";
pub const DEFAULT_FOCUS_HOTKEY: &str = "Ctrl+F1";
/// The Remnant pricing spec (D1): the reward-scan key, next to the others.
pub const DEFAULT_REWARD_HOTKEY: &str = "Ctrl+F4";
/// The language the reward scan reads: `auto` follows the last copied item's language.
pub const REWARD_LANGUAGES: [&str; 3] = ["auto", "en", "zh-TW"];
/// Chords a hotkey may not be (ST4, RB2); a chord of modifiers only is refused too. The
/// `Ctrl+Scroll` names are kept for later phases.
pub const RESERVED: [&str; 11] = [
    "Ctrl+C",
    "Ctrl+V",
    "Ctrl+X",
    "Ctrl+A",
    "Ctrl+F",
    "Ctrl+Alt+C",
    "Alt+F4",
    "Alt+Tab",
    "Ctrl+Enter",
    "Ctrl+ScrollUp",
    "Ctrl+ScrollDown",
];

/// Named keys besides letters, digits and F1–F24 (RB2); `ui/keys.js` maps the page's key codes
/// to exactly these names.
pub const NAMED_KEYS: [&str; 15] = [
    "Space",
    "Insert",
    "Delete",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Up",
    "Down",
    "Left",
    "Right",
    "Backquote",
    "Minus",
    "Equal",
    "Backslash",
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
    pub exchange_status: String,
    pub panel_mode: String,
    pub locked_hotkey: String,
    /// Empty: disabled.
    pub focus_hotkey: String,
    pub theme: String,
    pub accent: String,
    pub background: bool,
    pub background_brightness: u32,
    pub panel_opacity: u32,
    pub localhost: bool,
    pub log_level: String,
    /// F1-1: `zh-TW` (the default, owner's decision), `en` or `auto`.
    pub ui_language: String,
    /// F1-1: the language of the most recently parsed item text, for `auto`.
    pub detected_language: String,
    /// The unit converted prices are shown in: `chaos`, `exalted` (default) or `divine`.
    pub display_currency: String,
    /// PC1: buyout currency of item searches: `any` (default, no filter), `exalted_divine`,
    /// `exalted`, `divine` or `chaos`.
    pub price_currency: String,
    /// B13 S3: search rare and magic items at once on open (off by default).
    pub auto_search: bool,
    /// Remembered panel position per mode (LK4).
    pub panel_pos: BTreeMap<String, (i32, i32)>,
    /// Round (s) UP4: look for a newer release at start-up and once a day (on by default).
    pub update_check: bool,
    /// 0.4.1 R9: fetch the league list once at start (on by default; only with a league saved).
    pub league_refresh: bool,
    /// UP3: the version the user chose to skip (`MAJOR.MINOR.PATCH`), or empty.
    pub update_skip: String,
    /// Item compare phase 3a (edit 8): stop the PoB engine after this many minutes without a
    /// load or compare; 0 (the default) never stops it while a build is saved.
    pub engine_idle_minutes: u32,
    /// The spirit (S-E): its anchor, `tl` `tr` `bl` `br` or `rm` (the default, owner D2).
    pub spirit_anchor: String,
    /// The spirit's motion: `calm` (the default) or `off`.
    pub spirit_motion: String,
    /// Seconds an unlocked bubble stays after Ctrl is released with the cursor outside; 0 keeps
    /// it until closed (default 6, owner D3).
    pub spirit_linger_s: u32,
    /// The Remnant pricing spec: the reward-scan key; empty disables it.
    pub reward_hotkey: String,
    /// The language the reward scan reads (`auto`, `en`, `zh-TW`; review edit 4).
    pub reward_language: String,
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
            exchange_status: "any".into(),
            panel_mode: "overlay".into(),
            locked_hotkey: DEFAULT_LOCKED_HOTKEY.into(),
            focus_hotkey: DEFAULT_FOCUS_HOTKEY.into(),
            theme: "dark".into(),
            accent: "#d6aa46".into(),
            background: false,
            background_brightness: 60,
            panel_opacity: 100,
            localhost: false,
            log_level: "normal".into(),
            ui_language: "zh-TW".into(),
            detected_language: "en".into(),
            display_currency: "exalted".into(),
            price_currency: "any".into(),
            auto_search: false,
            panel_pos: BTreeMap::new(),
            update_check: true,
            league_refresh: true,
            update_skip: String::new(),
            engine_idle_minutes: 0,
            spirit_anchor: crate::spirit::DEFAULT_ANCHOR.into(),
            spirit_motion: crate::spirit::DEFAULT_MOTION.into(),
            spirit_linger_s: crate::spirit::LINGER_DEFAULT_S,
            reward_hotkey: DEFAULT_REWARD_HOTKEY.into(),
            reward_language: "auto".into(),
            extra: Map::new(),
        }
    }
}

/// Settings as loaded, with the hotkeys in force and the warnings to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub settings: Settings,
    pub hotkey: Hotkey,
    /// `None` when it would equal the price-check hotkey.
    pub locked_hotkey: Option<Hotkey>,
    /// `None`: the focus toggle is disabled.
    pub focus_hotkey: Option<Hotkey>,
    /// `None`: the reward scan is disabled (empty, unusable, or equal to another hotkey).
    pub reward_hotkey: Option<Hotkey>,
    pub warnings: Vec<String>,
    /// The same warnings as messages for the tray (F1-4).
    pub messages: Vec<appraiser_core::msg::Msg>,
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
                hk.key = key_names()
                    .into_iter()
                    .find(|k| k.eq_ignore_ascii_case(other))
                    .ok_or_else(|| format!("'{s}' uses a key this tool does not know"))?;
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
    parse_hotkey(DEFAULT_HOTKEY).expect("valid default")
}

/// A file that is valid JSON but holds a value of the wrong type (a hand-edited `-1` for a count,
/// a word for a number): each such key falls back to its default with a note, and the rest is
/// kept (2026-12-04 audit: one bad value used to reset every setting). `None` when the text is
/// not a JSON object, or still unreadable without the bad keys.
fn lenient(text: &str, warnings: &mut Vec<String>, messages: &mut Vec<Msg>) -> Option<Settings> {
    let serde_json::Value::Object(mut map) =
        serde_json::from_str::<serde_json::Value>(text).ok()?
    else {
        return None;
    };
    let defaults = serde_json::to_value(Settings::default()).ok()?;
    let bad: Vec<String> = map
        .iter()
        .filter(|(k, v)| {
            let mut one = serde_json::Map::new();
            one.insert((*k).clone(), (*v).clone());
            serde_json::from_value::<Settings>(serde_json::Value::Object(one)).is_err()
        })
        .map(|(k, _)| k.clone())
        .collect();
    if bad.is_empty() {
        return None;
    }
    let mut w = Vec::new();
    let mut m = Vec::new();
    for k in &bad {
        let value = map.remove(k).map(|v| v.to_string()).unwrap_or_default();
        let fallback = defaults.get(k).map(|v| v.to_string()).unwrap_or_default();
        w.push(format!("{k} '{value}' is not usable; using {fallback}"));
        m.push(
            Msg::new("warn.setting_fallback")
                .p("field", k)
                .p("value", &value)
                .p("fallback", &fallback),
        );
    }
    let s = serde_json::from_value::<Settings>(serde_json::Value::Object(map)).ok()?;
    warnings.extend(w);
    messages.extend(m);
    Some(s)
}

pub fn load(dir: &Path) -> Loaded {
    let path = dir.join(SETTINGS_FILE);
    let mut warnings = Vec::new();
    let mut messages: Vec<Msg> = Vec::new();
    let settings = match std::fs::read_to_string(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
        Err(e) => {
            warnings.push(format!(
                "settings could not be read ({e}); defaults are used"
            ));
            messages.push(Msg::new("warn.settings_unreadable").p("path", path.display()));
            Settings::default()
        }
        Ok(text) => match serde_json::from_str::<Settings>(&text)
            .or_else(|e| lenient(&text, &mut warnings, &mut messages).ok_or(e))
        {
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
                messages.push(Msg::new("warn.settings_kept").p("path", aside.display()));
                Settings::default()
            }
        },
    };
    // (l) PC1, LT1: a hand-edited value the panel cannot use falls back with a note instead of
    // making every check unsupported
    let mut settings = settings;
    for (field, value, allowed, fallback) in [
        (
            "price_currency",
            &mut settings.price_currency,
            &appraiser_core::query::PRICE_CURRENCIES[..],
            "any",
        ),
        (
            "status",
            &mut settings.status,
            &appraiser_core::query::STATUS_OPTIONS[..],
            "securable",
        ),
        // the spirit spec (SP11): a hand-edited anchor or motion falls back with a note
        (
            "spirit_anchor",
            &mut settings.spirit_anchor,
            &crate::spirit::ANCHORS[..],
            crate::spirit::DEFAULT_ANCHOR,
        ),
        (
            "spirit_motion",
            &mut settings.spirit_motion,
            &crate::spirit::MOTIONS[..],
            crate::spirit::DEFAULT_MOTION,
        ),
        (
            "reward_language",
            &mut settings.reward_language,
            &REWARD_LANGUAGES[..],
            "auto",
        ),
    ] {
        if !allowed.contains(&value.as_str()) {
            warnings.push(format!("{field} '{value}' is unknown; using {fallback}"));
            messages.push(
                Msg::new("warn.setting_fallback")
                    .p("field", field)
                    .p("value", &*value)
                    .p("fallback", fallback),
            );
            *value = fallback.to_string();
        }
    }
    // item compare phase 3a (edit 8): only the offered idle-stop minutes; 0 (never) otherwise
    if !crate::patch::ENGINE_IDLE_MINUTES.contains(&settings.engine_idle_minutes) {
        let value = settings.engine_idle_minutes;
        warnings.push(format!("engine_idle_minutes '{value}' is unknown; using 0"));
        messages.push(
            Msg::new("warn.setting_fallback")
                .p("field", "engine_idle_minutes")
                .p("value", value)
                .p("fallback", 0),
        );
        settings.engine_idle_minutes = 0;
    }
    if settings.spirit_linger_s > crate::spirit::LINGER_MAX_S {
        let value = settings.spirit_linger_s;
        let fallback = crate::spirit::LINGER_DEFAULT_S;
        warnings.push(format!(
            "spirit_linger_s '{value}' is out of range; using {fallback}"
        ));
        messages.push(
            Msg::new("warn.setting_fallback")
                .p("field", "spirit_linger_s")
                .p("value", value)
                .p("fallback", fallback),
        );
        settings.spirit_linger_s = fallback;
    }
    let hotkey = match parse_hotkey(&settings.hotkey) {
        Ok(h) => h,
        Err(e) => {
            warnings.push(format!(
                "hotkey {}: {e}; using {DEFAULT_HOTKEY}",
                settings.hotkey
            ));
            messages.push(
                Msg::new("warn.hotkey_fallback")
                    .p("chord", &settings.hotkey)
                    .p("fallback", DEFAULT_HOTKEY),
            );
            default_hotkey()
        }
    };
    let locked = match parse_hotkey(&settings.locked_hotkey) {
        Ok(h) => h,
        Err(e) => {
            warnings.push(format!(
                "locked hotkey {}: {e}; using {DEFAULT_LOCKED_HOTKEY}",
                settings.locked_hotkey
            ));
            messages.push(
                Msg::new("warn.hotkey_fallback")
                    .p("chord", &settings.locked_hotkey)
                    .p("fallback", DEFAULT_LOCKED_HOTKEY),
            );
            parse_hotkey(DEFAULT_LOCKED_HOTKEY).expect("valid default")
        }
    };
    let locked_hotkey = if locked == hotkey {
        warnings.push("the locked hotkey equals the price-check hotkey; it is disabled".into());
        messages.push(Msg::new("warn.hotkey_same").p("chord", &settings.locked_hotkey));
        None
    } else {
        Some(locked)
    };
    let focus_hotkey = if settings.focus_hotkey.trim().is_empty() {
        None
    } else {
        match parse_hotkey(&settings.focus_hotkey) {
            Ok(h) if h != hotkey && Some(&h) != locked_hotkey.as_ref() => Some(h),
            Ok(_) => {
                warnings.push("the focus hotkey equals another hotkey; it is disabled".into());
                messages.push(Msg::new("warn.hotkey_same").p("chord", &settings.focus_hotkey));
                None
            }
            Err(e) => {
                warnings.push(format!(
                    "focus hotkey {}: {e}; it is disabled",
                    settings.focus_hotkey
                ));
                messages.push(Msg::new("warn.hotkey_off").p("chord", &settings.focus_hotkey));
                None
            }
        }
    };
    let reward_hotkey = if settings.reward_hotkey.trim().is_empty() {
        None
    } else {
        match parse_hotkey(&settings.reward_hotkey) {
            Ok(h)
                if h != hotkey
                    && Some(&h) != locked_hotkey.as_ref()
                    && Some(&h) != focus_hotkey.as_ref() =>
            {
                Some(h)
            }
            Ok(_) => {
                warnings.push("the reward hotkey equals another hotkey; it is disabled".into());
                messages.push(Msg::new("warn.hotkey_same").p("chord", &settings.reward_hotkey));
                None
            }
            Err(e) => {
                warnings.push(format!(
                    "reward hotkey {}: {e}; it is disabled",
                    settings.reward_hotkey
                ));
                messages.push(Msg::new("warn.hotkey_off").p("chord", &settings.reward_hotkey));
                None
            }
        }
    };
    Loaded {
        settings,
        hotkey,
        locked_hotkey,
        focus_hotkey,
        reward_hotkey,
        warnings,
        messages,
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

/// Keys the game often binds (movement, skills, flasks); a chord on them is allowed with a
/// warning (B5-3).
pub const GAME_KEYS: [&str; 11] = ["W", "A", "S", "D", "Q", "E", "R", "F", "T", "Space", "0"];

/// B5-3 as a message for the tray's tables.
pub fn hotkey_warning_msg(chord: &str) -> Option<appraiser_core::msg::Msg> {
    hotkey_warning(chord)?;
    let key = chord.rsplit('+').next()?.trim();
    Some(appraiser_core::msg::Msg::new("warn.game_key").p("key", key))
}

/// B5-3: a warning for a chord whose key is often bound in the game.
pub fn hotkey_warning(chord: &str) -> Option<String> {
    let key = chord.rsplit('+').next()?.trim();
    let game = GAME_KEYS.iter().any(|k| k.eq_ignore_ascii_case(key))
        || (key.len() == 1 && key.chars().all(|c| c.is_ascii_digit()));
    game.then(|| format!("{key}: this key is often bound in the game"))
}

/// Key names a chord may use (RB2), shared with the page's key table: A–Z, 0–9, F1–F24 and
/// the named keys.
pub fn key_names() -> Vec<String> {
    let mut v: Vec<String> = ('A'..='Z').chain('0'..='9').map(String::from).collect();
    v.extend((1..=24).map(|n| format!("F{n}")));
    v.extend(NAMED_KEYS.iter().map(|k| k.to_string()));
    v
}
