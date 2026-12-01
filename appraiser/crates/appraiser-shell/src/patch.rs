//! Settings patches (RB): `apply_patch` is the only way settings change, whoever asks (the
//! settings window or the localhost page). Unknown fields are errors and nothing is partially
//! applied.

use crate::settings::{self, parse_hotkey, Settings};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FieldError {
    pub field: String,
    pub message: String,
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
/// Fields that take effect only after a restart (RB4).
pub const RESTART_FIELDS: [&str; 3] = ["realm", "panel_mode", "localhost"];
/// Fields a patch may name.
pub const FIELDS: [&str; 22] = [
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
];

fn err(field: &str, message: impl Into<String>) -> FieldError {
    FieldError {
        field: field.into(),
        message: message.into(),
    }
}

fn one_of(v: &Value, list: &[&str]) -> Result<String, String> {
    match v.as_str() {
        Some(s) if list.contains(&s) => Ok(s.to_string()),
        _ => Err(format!("must be one of {}", list.join(", "))),
    }
}

fn int_in(v: &Value, lo: i64, hi: i64) -> Result<i64, String> {
    match v.as_f64() {
        Some(x) if x.fract() == 0.0 && x >= lo as f64 && x <= hi as f64 => Ok(x as i64),
        _ => Err(format!("must be a whole number from {lo} to {hi}")),
    }
}

fn boolean(v: &Value) -> Result<bool, String> {
    v.as_bool()
        .ok_or_else(|| "must be true or false".to_string())
}

fn accent(v: &Value) -> Result<String, String> {
    match v.as_str() {
        Some(s)
            if s.len() == 7
                && s.starts_with('#')
                && s[1..].chars().all(|c| c.is_ascii_hexdigit()) =>
        {
            Ok(s.to_ascii_lowercase())
        }
        _ => Err("must be a colour written #rrggbb".into()),
    }
}

fn position(v: &Value) -> Result<(i32, i32), String> {
    let a = v
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or("must be [x, y]")?;
    let n = |x: &Value| int_in(x, -100_000, 100_000).map(|x| x as i32);
    Ok((n(&a[0])?, n(&a[1])?))
}

/// Applies a patch to the current settings, or returns every field error.
pub fn apply_patch(
    current: &Settings,
    patch: &Value,
    leagues: &BTreeMap<String, Vec<String>>,
) -> Result<Applied, Vec<FieldError>> {
    let Some(obj) = patch.as_object() else {
        return Err(vec![err("patch", "must be an object of fields")]);
    };
    let mut s = current.clone();
    let mut errors = Vec::new();
    let mut changed = Vec::new();
    for (k, v) in obj {
        let r: Result<(), String> = (|| {
            match k.as_str() {
                "realm" => s.realm = one_of(v, &REALMS)?,
                "leagues" => {
                    let m: &Map<String, Value> = v.as_object().ok_or("must be an object")?;
                    for (realm, l) in m {
                        if !REALMS.contains(&realm.as_str()) {
                            return Err(format!("unknown realm {realm}"));
                        }
                        let l = l.as_str().ok_or("a league is text")?;
                        let known = leagues
                            .get(realm)
                            .is_some_and(|ls| ls.iter().any(|x| x == l));
                        if !l.is_empty() && !known {
                            return Err(format!(
                                "'{l}' is not in the stored league list of {realm}"
                            ));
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
                        .map_err(|_| "must be plain or advanced".to_string())?
                }
                "panel_mode" => s.panel_mode = one_of(v, &PANEL_MODES)?,
                "hotkey" | "locked_hotkey" | "focus_hotkey" => {
                    let t = v.as_str().ok_or("a hotkey is text, such as Ctrl+Alt+D")?;
                    let text = if t.trim().is_empty() && k == "focus_hotkey" {
                        String::new()
                    } else {
                        parse_hotkey(t)?.to_string()
                    };
                    match k.as_str() {
                        "hotkey" => s.hotkey = text,
                        "locked_hotkey" => s.locked_hotkey = text,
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
                "panel_pos" => {
                    let m = v.as_object().ok_or("must be an object")?;
                    for (mode, p) in m {
                        if !PANEL_MODES.contains(&mode.as_str()) {
                            return Err(format!("unknown mode {mode}"));
                        }
                        s.panel_pos.insert(mode.clone(), position(p)?);
                    }
                }
                "menu_pos" => {
                    let p = position(v)?;
                    s.extra
                        .insert("menu_pos".into(), serde_json::json!([p.0, p.1]));
                }
                _ => return Err("unknown field".into()),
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
                "must differ from the other hotkeys",
            ));
        }
        if !focus.is_empty() && (focus == price || focus == locked) {
            errors.push(err(
                if changed.iter().any(|c| c == "focus_hotkey") {
                    "focus_hotkey"
                } else {
                    "hotkey"
                },
                "must differ from the other hotkeys",
            ));
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let warnings = ["hotkey", "locked_hotkey", "focus_hotkey"]
        .iter()
        .filter(|f| changed.iter().any(|c| c == *f))
        .filter_map(|f| {
            let v = match *f {
                "hotkey" => &s.hotkey,
                "locked_hotkey" => &s.locked_hotkey,
                _ => &s.focus_hotkey,
            };
            settings::hotkey_warning(v).map(|m| err(f, m))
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
