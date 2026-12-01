//! The command bridge (UI6, UI7): the only functions the page can call, as plain functions over
//! the application state. The binary's command wrappers only lock the state and forward here.
//! The page is untrusted: actions are one closed set of tags, indices are range-checked, numbers
//! must be finite, and no command takes a URL, path, host, header, or a league outside the
//! stored list (UI7, C4-4).

use crate::{AppState, WindowRequest};
use appraiser_shell::focus::FocusState;
use appraiser_shell::log::LogCategory;
use appraiser_shell::model::{ErrorState, PanelAction, PanelModel, PriceKind, RateState};
use appraiser_shell::overlay::PanelMode;
use serde::Deserialize;
use serde_json::{json, Value};

/// The five commands, and nothing else.
pub const COMMANDS: [&str; 9] = [
    "get_view",
    "act",
    "paste_parse",
    "get_settings",
    "refresh_leagues",
    "set_settings",
    "get_log",
    "menu_action",
    "localhost",
];

/// Longest log text filter (C4-4).
pub const MAX_FILTER: usize = 200;

/// Largest text `paste_parse` accepts.
pub const MAX_PASTE: usize = 64 * 1024;

/// What the page may ask for.
#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum UiAction {
    Toggle {
        index: usize,
    },
    SetBound {
        index: usize,
        min: Option<f64>,
        max: Option<f64>,
    },
    Search,
    Trade,
    Report,
    Close,
    /// LK2.
    Pin,
    /// FT2: give focus back to the game.
    FocusGame,
    /// LK4: drag by the header; Rust clamps to a visible work area.
    DragTo {
        x: f64,
        y: f64,
    },
    /// B1-3: a league from the stored list of the current realm.
    SetLeague {
        league: String,
    },
    /// B1-3: "Get the league list" from the panel (one request, only when pressed).
    RefreshLeagues,
    /// B2-3: "Download them now": the three data lists of a realm.
    RefreshData {
        realm: String,
    },
}

/// Checks that an object has an allowed tag and only that tag's fields.
fn closed_set(v: &Value, tag: &str, fields: &[(&str, &[&str])]) -> Result<(), String> {
    let obj = v.as_object().ok_or("must be an object")?;
    let name = obj
        .get(tag)
        .and_then(Value::as_str)
        .ok_or("unknown action")?;
    let (_, allowed) = fields
        .iter()
        .find(|(n, _)| *n == name)
        .ok_or("unknown action")?;
    if let Some(k) = obj
        .keys()
        .find(|k| *k != tag && !allowed.contains(&k.as_str()))
    {
        return Err(format!("unexpected field {k}"));
    }
    Ok(())
}

fn fmt(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

fn rate_text(rate: RateState, now_ms: u64) -> Option<String> {
    let s = rate.countdown_s(now_ms)?;
    Some(match rate {
        RateState::Waiting { .. } => format!("Rate limit: waiting {s} s…"),
        RateState::Blocked { .. } if s > 0 => {
            format!("Rate limit: blocked for {s} s; press Search after that.")
        }
        _ => return None,
    })
}

fn price_title(k: PriceKind) -> (&'static str, &'static str) {
    match k {
        PriceKind::Ninja => ("ninja", "poe.ninja"),
        PriceKind::Listings => ("listings", "Trade listings"),
        PriceKind::Converted => ("converted", "Converted estimate"),
        PriceKind::Exchange => ("exchange", "Bulk exchange"),
    }
}

/// The view-model as the page sees it: presentation strings computed here, not in the page.
pub fn view_json(m: Option<&PanelModel>, notes: &[String], now_ms: u64) -> Value {
    let Some(m) = m else {
        return json!({ "open": false, "notes": notes, "rows": [], "pseudo": [], "prices": [] });
    };
    panel_json(m, now_ms)
}

fn panel_json(m: &PanelModel, now_ms: u64) -> Value {
    let rows: Vec<Value> = m
        .rows
        .iter()
        .map(|r| {
            let integer = r.value.is_none_or(|v| v.fract() == 0.0);
            json!({
                "index": r.index,
                "checked": r.checked,
                "text": r.text,
                "stat_id": r.stat_id,
                "value": r.value,
                "min": r.min,
                "max": r.max,
                "step": if integer { 1.0 } else { 0.01 },
                "tier": r.tier,
            })
        })
        .collect();
    let pseudo: Vec<Value> = m
        .pseudo
        .iter()
        .map(|p| {
            let mut t = format!("{}  sum {}", p.id, fmt(p.sum));
            if let Some(x) = p.min {
                t.push_str(&format!("  min {}", fmt(x)));
            }
            if let Some(x) = p.max {
                t.push_str(&format!("  max {}", fmt(x)));
            }
            json!({ "id": p.id, "text": t })
        })
        .collect();
    let prices: Vec<Value> = m
        .prices
        .iter()
        .map(|b| {
            let (kind, title) = price_title(b.kind);
            json!({ "kind": kind, "title": title, "lines": b.lines })
        })
        .collect();
    json!({
        "open": true,
        "header": m.header,
        "language": m.language,
        "realm": m.realm,
        "basic": m.basic,
        "error": m.error.as_ref().map(|e| e.text()),
        "rate": rate_text(m.rate, now_ms),
        "pseudo": pseudo,
        "rows": rows,
        "absorbed": m.absorbed,
        "unmatched": m.unmatched,
        "prices": prices,
        "notes": m.notes,
        "trade_link": m.trade_link,
        "search_id": m.search_id,
    })
}

pub fn get_view(app: &AppState) -> Value {
    let now = app.now_ms();
    let mut v = view_json(app.panel(), app.notes(), now);
    let s = app.settings();
    v["locked"] = json!(app.panel_locked());
    v["message"] = json!(app.message());
    // B1-2, B1-3: the league step, with the stored list for the chooser
    if app.panel().and_then(|m| m.error.as_ref()) == Some(&ErrorState::NeedLeague) {
        v["need_league"] = json!({ "leagues": app.stored_leagues(&app.settings().realm) });
        v["trade_link"] = json!("");
    }
    // B2-2: the Traditional Chinese lists are missing
    if matches!(
        app.panel().and_then(|m| m.error.as_ref()),
        Some(ErrorState::NeedZhData(_))
    ) {
        v["need_zh_data"] = json!(true);
    }
    v["focused"] = json!(app.focus_state() == FocusState::Panel);
    v["mode"] = json!(match app.panel_mode() {
        PanelMode::Overlay => "overlay",
        PanelMode::Window => "window",
    });
    // RA2: validated values only; the page applies them through setProperty
    v["appearance"] = json!({
        "theme": s.theme,
        "accent": s.accent,
        "font_size": s.font_size,
        "panel_width": s.panel_width,
        "background_brightness": s.background_brightness,
        "panel_opacity": s.panel_opacity,
        "background": app.background(),
    });
    let realm = s.realm.clone();
    let rate = app
        .panel()
        .and_then(|m| rate_text(m.rate, now))
        .unwrap_or_else(|| "Rate limit: idle".to_string());
    v["menu"] = json!({
        "open": app.menu_is_open(),
        "realm": realm,
        "league": s.leagues.get(&realm).cloned().unwrap_or_default(),
        "leagues": app.stored_leagues(&realm),
        "rate_state": rate,
        "rate": app.cached_divine_rate().unwrap_or_else(|| {
            "The divine rate appears after the first price check.".to_string()
        }),
    });
    v
}

/// Parses and checks one action from the page.
pub fn parse_action(app: &AppState, action: Value) -> Result<UiAction, String> {
    closed_set(
        &action,
        "action",
        &[
            ("toggle", &["index"]),
            ("set_bound", &["index", "min", "max"]),
            ("search", &[]),
            ("trade", &[]),
            ("report", &[]),
            ("close", &[]),
            ("pin", &[]),
            ("focus_game", &[]),
            ("drag_to", &["x", "y"]),
            ("set_league", &["league"]),
            ("refresh_leagues", &[]),
            ("refresh_data", &["realm"]),
        ],
    )?;
    let a: UiAction = serde_json::from_value(action).map_err(|e| format!("bad action: {e}"))?;
    let has_row = |i: usize| {
        app.panel()
            .is_some_and(|m| m.rows.iter().any(|r| r.index == i))
    };
    let bad = |x: f64| !x.is_finite() || x.abs() > 1e9;
    match &a {
        UiAction::Toggle { index } | UiAction::SetBound { index, .. } if !has_row(*index) => {
            return Err(format!("no modifier {index}"));
        }
        UiAction::SetBound { min, max, .. } if min.is_some_and(bad) || max.is_some_and(bad) => {
            return Err("bounds must be finite numbers".into());
        }
        UiAction::DragTo { x, y } if bad(*x) || bad(*y) || x.abs() > 1e6 || y.abs() > 1e6 => {
            return Err("a position must be finite".into());
        }
        _ => {}
    }
    Ok(a)
}

pub fn act(app: &mut AppState, action: Value) -> Result<Value, String> {
    let a = parse_action(app, action)?;
    if app.panel().is_none() {
        return Err("no panel is open".into());
    }
    match a {
        UiAction::Toggle { index } => app.act(PanelAction::Toggle(index)),
        UiAction::SetBound { index, min, max } => {
            app.act(PanelAction::SetBound { index, min, max })
        }
        UiAction::Search => app.act(PanelAction::Search),
        UiAction::Trade => app.act(PanelAction::Trade),
        UiAction::Report => app.act(PanelAction::Report),
        UiAction::Close => app.act(PanelAction::Close),
        UiAction::Pin => app.pin(),
        UiAction::FocusGame => app.focus_game(),
        UiAction::DragTo { x, y } => {
            app.drag_to(x, y);
        }
        UiAction::SetLeague { league } => app.choose_league(&league)?,
        UiAction::RefreshLeagues => app.refresh_leagues(),
        UiAction::RefreshData { realm } => app.refresh_data(&realm)?,
    }
    Ok(get_view(app))
}

pub fn paste_parse(app: &mut AppState, text: String) -> Result<Value, String> {
    if text.len() > MAX_PASTE {
        return Err(format!("the text is longer than {} KB", MAX_PASTE / 1024));
    }
    app.open_text(&text).map_err(|e| e.text())?;
    Ok(get_view(app))
}

/// Current settings, the file's path, the stored leagues, restart notes (UI12, RB).
pub fn get_settings(app: &AppState) -> Value {
    app.settings_view()
}

pub fn refresh_leagues(app: &mut AppState) -> Result<(), String> {
    app.refresh_leagues();
    Ok(())
}

/// A patch for `apply_patch` (C4-1): the new settings view and the fields that wait for a
/// restart, or the field errors.
pub fn set_settings(app: &mut AppState, patch: Value) -> Result<Value, Value> {
    if patch.to_string().len() > crate::hub::MAX_PATCH {
        return Err(json!({"errors": [{"field": "patch", "message": "larger than 16 KB"}]}));
    }
    match app.set_settings(&patch) {
        Ok(restart) => {
            let mut v = app.settings_view();
            v["restart"] = json!(restart);
            Ok(v)
        }
        Err(e) => Err(json!({ "errors": e })),
    }
}

/// Log lines by category and text (LG3).
pub fn get_log(app: &AppState, filter: Value) -> Result<Value, String> {
    let obj = filter.as_object().ok_or("must be an object")?;
    if let Some(k) = obj.keys().find(|k| *k != "category" && *k != "text") {
        return Err(format!("unexpected field {k}"));
    }
    let cat = match obj.get("category") {
        None | Some(Value::Null) => None,
        Some(Value::String(c)) => {
            Some(LogCategory::parse(c).ok_or_else(|| format!("unknown category {c}"))?)
        }
        _ => return Err("category must be text".into()),
    };
    let text = match obj.get("text") {
        None | Some(Value::Null) => "",
        Some(Value::String(t)) if t.chars().count() <= MAX_FILTER => t.as_str(),
        Some(Value::String(_)) => return Err("the filter is longer than 200 characters".into()),
        _ => return Err("text must be text".into()),
    };
    Ok(json!({ "lines": app.log_lines(cat, text) }))
}

/// The floating menu's entries (FM, C4-1).
pub fn menu_action(app: &mut AppState, action: Value) -> Result<Value, String> {
    closed_set(
        &action,
        "action",
        &[
            ("open_paste", &[]),
            ("open_settings", &[]),
            ("open_log", &[]),
            ("set_league", &["league"]),
            ("refresh_leagues", &[]),
            ("refresh_data", &["realm"]),
            ("close", &[]),
        ],
    )?;
    match action["action"].as_str().unwrap_or("") {
        "open_paste" => app.request_window(WindowRequest::Show("paste")),
        "open_settings" => app.request_window(WindowRequest::Show("settings")),
        "open_log" => app.request_window(WindowRequest::Show("log")),
        "refresh_leagues" => app.refresh_leagues(),
        "refresh_data" => {
            let realm = action["realm"].as_str().ok_or("realm must be text")?;
            app.refresh_data(realm)?;
        }
        "close" => app.menu_closed(),
        "set_league" => {
            let league = action["league"].as_str().ok_or("league must be text")?;
            let realm = app.settings().realm.clone();
            // FM4: through apply_patch, so only a stored league is accepted
            app.set_settings(&json!({"leagues": {realm: league}}))
                .map_err(|e| {
                    e.iter()
                        .map(|f| f.message.clone())
                        .collect::<Vec<_>>()
                        .join("; ")
                })?;
        }
        _ => return Err("unknown action".into()),
    }
    Ok(get_view(app))
}

/// The localhost page (C4-1): start (opens the browser itself), stop, status. The token and the
/// URL never come back to the page.
pub fn localhost(app: &mut AppState, action: Value) -> Result<Value, String> {
    closed_set(
        &action,
        "action",
        &[("start", &[]), ("stop", &[]), ("status", &[])],
    )?;
    match action["action"].as_str().unwrap_or("") {
        "start" => {
            app.localhost_start()?;
        }
        "stop" => app.localhost_stop(),
        _ => {}
    }
    Ok(json!({ "running": app.localhost_running() }))
}
