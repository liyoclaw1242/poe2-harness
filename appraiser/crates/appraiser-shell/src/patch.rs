//! Settings patches (RB): `apply_patch` is the only way settings change, whoever asks (the
//! settings window or the localhost page). Unknown fields are errors and nothing is partially
//! applied.

use crate::settings::{self, parse_hotkey, Settings};
use appraiser_core::msg::Msg;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FieldError {
    pub field: String,
    pub message: String,
    pub msg: Msg,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    pub settings: Settings,
    /// Field names that changed, in patch order.
    pub changed: Vec<String>,
    /// Changed fields that take effect after a restart.
    pub restart: Vec<String>,
    /// Accepted values worth a word (B5-3).
    pub warnings: Vec<FieldError>,
}

pub const REALMS: [&str; 2] = ["intl", "tw"];
pub const STATUSES: [&str; 5] = ["securable", "available", "onlineleague", "online", "any"];
pub const EXCHANGE_STATUSES: [&str; 3] = ["any", "online", "onlineleague"];
pub const THEMES: [&str; 4] = ["dark", "light", "slate", "sand"];
pub const PANEL_MODES: [&str; 2] = ["overlay", "window"];
pub const LOG_LEVELS: [&str; 3] = ["errors", "normal", "verbose"];
pub const UI_LANGUAGES: [&str; 3] = ["zh-TW", "en", "auto"];
pub const DISPLAY_CURRENCIES: [&str; 3] = ["chaos", "exalted", "divine"];
/// Item compare phase 3a (edit 8): the engine idle stop, in minutes (0 = never).
pub const ENGINE_IDLE_MINUTES: [u32; 4] = [0, 10, 30, 60];
/// Fields that take effect only after a restart (RB4).
pub const RESTART_FIELDS: [&str; 3] = ["realm", "panel_mode", "localhost"];
/// Fields a patch may name.
pub const FIELDS: [&str; 35] = [
    "realm",
    "leagues",
    "status",
    "exchange_status",
    "tolerance",
    "pseudo",
    "copy_mode",
    "panel_mode",
    "hotkey",
    "locked_hotkey",
    "focus_hotkey",
    "theme",
    "accent",
    "font_size",
    "panel_width",
    "background",
    "background_brightness",
    "panel_opacity",
    "localhost",
    "log_level",
    "panel_pos",
    "menu_pos",
    "ui_language",
    "display_currency",
    "price_currency",
    "auto_search",
    "update_check",
    "update_skip",
    "league_refresh",
    "engine_idle_minutes",
    "spirit_anchor",
    "spirit_motion",
    "spirit_linger_s",
    "reward_hotkey",
    "reward_language",
];

/// The English sentence of a field error (the localhost API and the log); the tray renders
/// `msg` in the interface language.
fn english(m: &Msg) -> String {
    let p = |n: &str| {
        m.params
            .iter()
            .find(|(k, _)| k == n)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    match m.key.as_str() {
        "field.one_of" => format!("must be one of {}", p("choices")),
        "field.range" => format!("must be a whole number from {} to {}", p("lo"), p("hi")),
        "field.bool" => "must be true or false".into(),
        "field.colour" => "must be a colour written #rrggbb".into(),
        "field.position" => "must be [x, y]".into(),
        "field.object" => "must be an object".into(),
        "field.text" => "must be text".into(),
        "field.unknown_realm" => format!("unknown realm {}", p("realm")),
        "field.league_not_stored" => format!(
            "'{}' is not in the stored league list of {}",
            p("league"),
            p("realm")
        ),
        "field.hotkey" => format!("'{}' is not a usable hotkey", p("chord")),
        "field.hotkey_differ" => "must differ from the other hotkeys".into(),
        "field.patch" => "must be an object of fields".into(),
        "field.version" => "must be a version written 1.2.3, or empty".into(),
        "warn.game_key" => format!("{}: this key is often bound in the game", p("key")),
        _ => "unknown field".into(),
    }
}

fn err(field: &str, msg: Msg) -> FieldError {
    FieldError {
        field: field.into(),
        message: english(&msg),
        msg,
    }
}

fn one_of(v: &Value, list: &[&str]) -> Result<String, Msg> {
    match v.as_str() {
        Some(s) if list.contains(&s) => Ok(s.to_string()),
        _ => Err(Msg::new("field.one_of").p("choices", list.join(", "))),
    }
}

fn int_in(v: &Value, lo: i64, hi: i64) -> Result<i64, Msg> {
    match v.as_f64() {
        Some(x) if x.fract() == 0.0 && x >= lo as f64 && x <= hi as f64 => Ok(x as i64),
        _ => Err(Msg::new("field.range").p("lo", lo).p("hi", hi)),
    }
}

/// A whole number from a closed list (item compare phase 3a, edit 8).
fn int_one_of(v: &Value, list: &[u32]) -> Result<u32, Msg> {
    match v.as_u64() {
        Some(x) if list.iter().any(|c| u64::from(*c) == x) => Ok(x as u32),
        _ => Err(Msg::new("field.one_of").p(
            "choices",
            list.iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", "),
        )),
    }
}

fn boolean(v: &Value) -> Result<bool, Msg> {
    v.as_bool().ok_or_else(|| Msg::new("field.bool"))
}

fn accent(v: &Value) -> Result<String, Msg> {
    match v.as_str() {
        Some(s)
            if s.len() == 7
                && s.starts_with('#')
                && s[1..].chars().all(|c| c.is_ascii_hexdigit()) =>
        {
            Ok(s.to_ascii_lowercase())
        }
        _ => Err(Msg::new("field.colour")),
    }
}

fn position(v: &Value) -> Result<(i32, i32), Msg> {
    let a = v
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or_else(|| Msg::new("field.position"))?;
    let n = |x: &Value| int_in(x, -100_000, 100_000).map(|x| x as i32);
    Ok((n(&a[0])?, n(&a[1])?))
}

/// UP3: a skipped version is `MAJOR.MINOR.PATCH` or empty.
fn version_or_empty(v: &Value) -> Result<String, Msg> {
    match v.as_str() {
        Some("") => Ok(String::new()),
        Some(s) if appraiser_core::version::Version::parse(s).is_some() => Ok(s.to_string()),
        _ => Err(Msg::new("field.version")),
    }
}

/// Applies a patch to the current settings, or returns every field error.
pub fn apply_patch(
    current: &Settings,
    patch: &Value,
    leagues: &BTreeMap<String, Vec<String>>,
) -> Result<Applied, Vec<FieldError>> {
    apply_patch_typed(current, patch, leagues, &[])
}

/// LG2: a typed league (1 to 64 characters, no control characters, trimmed); empty clears it.
pub fn typed_league(l: &str) -> Result<String, Msg> {
    let t = l.trim();
    // a league of dots only would be a dot segment of the request path (URL parsing removes
    // `.`/`..` even percent-encoded); format characters (bidi overrides, zero-width) hide text
    let format = |c: char| {
        matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}' | '\u{FEFF}' | '\u{00AD}' | '\u{061C}' | '\u{180E}')
    };
    if t.chars().count() > 64
        || t.chars().any(|c| c.is_control() || format(c))
        || (!t.is_empty() && t.chars().all(|c| c == '.'))
    {
        return Err(Msg::new("field.league_text"));
    }
    Ok(t.to_string())
}

/// The same, where `typed_realms` may take a league typed by hand (LG2: no stored list, or the
/// last fetch failed).
pub fn apply_patch_typed(
    current: &Settings,
    patch: &Value,
    leagues: &BTreeMap<String, Vec<String>>,
    typed_realms: &[&str],
) -> Result<Applied, Vec<FieldError>> {
    let Some(obj) = patch.as_object() else {
        return Err(vec![err("patch", Msg::new("field.patch"))]);
    };
    let mut s = current.clone();
    let mut errors = Vec::new();
    let mut changed = Vec::new();
    for (k, v) in obj {
        let r: Result<(), Msg> = (|| {
            match k.as_str() {
                "realm" => s.realm = one_of(v, &REALMS)?,
                "leagues" => {
                    let m: &Map<String, Value> =
                        v.as_object().ok_or_else(|| Msg::new("field.object"))?;
                    for (realm, l) in m {
                        if !REALMS.contains(&realm.as_str()) {
                            return Err(Msg::new("field.unknown_realm").p("realm", realm));
                        }
                        let l = l.as_str().ok_or_else(|| Msg::new("field.text"))?;
                        let typed = typed_realms.contains(&realm.as_str());
                        let owned = if typed {
                            typed_league(l)?
                        } else {
                            l.to_string()
                        };
                        let l = owned.as_str();
                        let known = leagues
                            .get(realm)
                            .is_some_and(|ls| ls.iter().any(|x| x == l));
                        // B8-3: the league already configured is never an error
                        let unchanged = current.leagues.get(realm).is_some_and(|x| x == l);
                        if !typed && !l.is_empty() && !known && !unchanged {
                            return Err(Msg::new("field.league_not_stored")
                                .p("league", l)
                                .p("realm", realm));
                        }
                        if l.is_empty() {
                            s.leagues.remove(realm);
                        } else {
                            s.leagues.insert(realm.clone(), l.to_string());
                        }
                    }
                }
                "status" => s.status = one_of(v, &STATUSES)?,
                "exchange_status" => s.exchange_status = one_of(v, &EXCHANGE_STATUSES)?,
                "tolerance" => s.tolerance = int_in(v, 0, 100)? as u32,
                "pseudo" => s.pseudo = boolean(v)?,
                "copy_mode" => {
                    s.copy_mode = serde_json::from_value(v.clone())
                        .map_err(|_| Msg::new("field.one_of").p("choices", "plain, advanced"))?
                }
                "panel_mode" => s.panel_mode = one_of(v, &PANEL_MODES)?,
                "hotkey" | "locked_hotkey" | "focus_hotkey" | "reward_hotkey" => {
                    let t = v.as_str().ok_or_else(|| Msg::new("field.text"))?;
                    let text =
                        if t.trim().is_empty() && (k == "focus_hotkey" || k == "reward_hotkey") {
                            String::new()
                        } else {
                            parse_hotkey(t)
                                .map_err(|_| Msg::new("field.hotkey").p("chord", t))?
                                .to_string()
                        };
                    match k.as_str() {
                        "hotkey" => s.hotkey = text,
                        "locked_hotkey" => s.locked_hotkey = text,
                        "reward_hotkey" => s.reward_hotkey = text,
                        _ => s.focus_hotkey = text,
                    }
                }
                "theme" => s.theme = one_of(v, &THEMES)?,
                "accent" => s.accent = accent(v)?,
                "font_size" => s.font_size = int_in(v, 10, 24)? as f32,
                "panel_width" => s.panel_width = int_in(v, 320, 720)? as f32,
                "background" => s.background = boolean(v)?,
                "background_brightness" => s.background_brightness = int_in(v, 20, 100)? as u32,
                "panel_opacity" => s.panel_opacity = int_in(v, 40, 100)? as u32,
                "localhost" => s.localhost = boolean(v)?,
                "log_level" => s.log_level = one_of(v, &LOG_LEVELS)?,
                "ui_language" => s.ui_language = one_of(v, &UI_LANGUAGES)?,
                "display_currency" => s.display_currency = one_of(v, &DISPLAY_CURRENCIES)?,
                "auto_search" => s.auto_search = boolean(v)?,
                "update_check" => s.update_check = boolean(v)?,
                "league_refresh" => s.league_refresh = boolean(v)?,
                "update_skip" => s.update_skip = version_or_empty(v)?,
                "engine_idle_minutes" => {
                    s.engine_idle_minutes = int_one_of(v, &ENGINE_IDLE_MINUTES)?
                }
                "spirit_anchor" => s.spirit_anchor = one_of(v, &crate::spirit::ANCHORS)?,
                "spirit_motion" => s.spirit_motion = one_of(v, &crate::spirit::MOTIONS)?,
                "reward_language" => s.reward_language = one_of(v, &settings::REWARD_LANGUAGES)?,
                "spirit_linger_s" => {
                    s.spirit_linger_s = int_in(v, 0, i64::from(crate::spirit::LINGER_MAX_S))? as u32
                }
                "price_currency" => {
                    s.price_currency = one_of(v, &appraiser_core::query::PRICE_CURRENCIES)?
                }
                "panel_pos" => {
                    let m = v.as_object().ok_or_else(|| Msg::new("field.object"))?;
                    for (mode, p) in m {
                        if !PANEL_MODES.contains(&mode.as_str()) {
                            return Err(
                                Msg::new("field.one_of").p("choices", PANEL_MODES.join(", "))
                            );
                        }
                        s.panel_pos.insert(mode.clone(), position(p)?);
                    }
                }
                "menu_pos" => {
                    let p = position(v)?;
                    s.extra
                        .insert("menu_pos".into(), serde_json::json!([p.0, p.1]));
                }
                _ => return Err(Msg::new("field.unknown")),
            }
            Ok(())
        })();
        match r {
            Ok(()) => changed.push(k.clone()),
            Err(m) => errors.push(err(k, m)),
        }
    }
    // the three hotkeys differ (RB2)
    if errors.is_empty() {
        let price = s.hotkey.to_ascii_lowercase();
        let locked = s.locked_hotkey.to_ascii_lowercase();
        let focus = s.focus_hotkey.to_ascii_lowercase();
        if locked == price {
            errors.push(err(
                if changed.iter().any(|c| c == "locked_hotkey") {
                    "locked_hotkey"
                } else {
                    "hotkey"
                },
                Msg::new("field.hotkey_differ"),
            ));
        }
        if !focus.is_empty() && (focus == price || focus == locked) {
            errors.push(err(
                if changed.iter().any(|c| c == "focus_hotkey") {
                    "focus_hotkey"
                } else {
                    "hotkey"
                },
                Msg::new("field.hotkey_differ"),
            ));
        }
        let reward = s.reward_hotkey.to_ascii_lowercase();
        if !reward.is_empty() && (reward == price || reward == locked || reward == focus) {
            errors.push(err(
                if changed.iter().any(|c| c == "reward_hotkey") {
                    "reward_hotkey"
                } else {
                    "hotkey"
                },
                Msg::new("field.hotkey_differ"),
            ));
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let warnings = ["hotkey", "locked_hotkey", "focus_hotkey", "reward_hotkey"]
        .iter()
        .filter(|f| changed.iter().any(|c| c == *f))
        .filter_map(|f| {
            let v = match *f {
                "hotkey" => &s.hotkey,
                "locked_hotkey" => &s.locked_hotkey,
                "reward_hotkey" => &s.reward_hotkey,
                _ => &s.focus_hotkey,
            };
            settings::hotkey_warning_msg(v).map(|m| err(f, m))
        })
        .collect();
    let restart = changed
        .iter()
        .filter(|c| RESTART_FIELDS.contains(&c.as_str()))
        .cloned()
        .collect();
    Ok(Applied {
        settings: s,
        changed,
        restart,
        warnings,
    })
}

/// Writes the new settings, then adopts them; a failed write changes nothing (RB5).
pub fn commit(dir: &Path, current: &mut Settings, applied: Applied) -> Result<(), String> {
    settings::save(dir, &applied.settings).map_err(|e| format!("settings not saved: {e}"))?;
    *current = applied.settings;
    Ok(())
}
