//! The command bridge (UI6, UI7): the only functions the page can call, as plain functions over
//! the application state. The binary's command wrappers only lock the state and forward here.
//! The page is untrusted: actions are one closed set of tags, indices are range-checked, numbers
//! must be finite, and no command takes a URL, path, host, header or league.

use crate::AppState;
use appraiser_shell::model::{PanelAction, PanelModel, PriceKind, RateState};
use serde::Deserialize;
use serde_json::{json, Value};

/// The five commands, and nothing else.
pub const COMMANDS: [&str; 5] = [
    "get_view",
    "act",
    "paste_parse",
    "get_settings",
    "refresh_leagues",
];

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
    view_json(app.panel(), app.notes(), app.now_ms())
}

/// Parses and checks one action from the page.
pub fn parse_action(app: &AppState, action: Value) -> Result<PanelAction, String> {
    // only the fields of the named action; serde's check does not cover unit variants
    let allowed: &[&str] = match action.get("action").and_then(Value::as_str) {
        Some("toggle") => &["action", "index"],
        Some("set_bound") => &["action", "index", "min", "max"],
        Some("search" | "trade" | "report" | "close") => &["action"],
        _ => return Err("unknown action".into()),
    };
    let obj = action.as_object().ok_or("bad action")?;
    if let Some(k) = obj.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(format!("unexpected field {k}"));
    }
    let a: UiAction = serde_json::from_value(action).map_err(|e| format!("bad action: {e}"))?;
    let has_row = |i: usize| {
        app.panel()
            .is_some_and(|m| m.rows.iter().any(|r| r.index == i))
    };
    Ok(match a {
        UiAction::Toggle { index } => {
            if !has_row(index) {
                return Err(format!("no modifier {index}"));
            }
            PanelAction::Toggle(index)
        }
        UiAction::SetBound { index, min, max } => {
            if !has_row(index) {
                return Err(format!("no modifier {index}"));
            }
            if min.is_some_and(|x| !x.is_finite() || x.abs() > 1e9)
                || max.is_some_and(|x| !x.is_finite() || x.abs() > 1e9)
            {
                return Err("bounds must be finite numbers".into());
            }
            PanelAction::SetBound { index, min, max }
        }
        UiAction::Search => PanelAction::Search,
        UiAction::Trade => PanelAction::Trade,
        UiAction::Report => PanelAction::Report,
        UiAction::Close => PanelAction::Close,
    })
}

pub fn act(app: &mut AppState, action: Value) -> Result<Value, String> {
    let a = parse_action(app, action)?;
    if app.panel().is_none() {
        return Err("no panel is open".into());
    }
    app.act(a);
    Ok(get_view(app))
}

pub fn paste_parse(app: &mut AppState, text: String) -> Result<Value, String> {
    if text.len() > MAX_PASTE {
        return Err(format!("the text is longer than {} KB", MAX_PASTE / 1024));
    }
    app.open_text(&text).map_err(|e| e.text())?;
    Ok(get_view(app))
}

/// Current settings, the file's path, the fetched leagues and notes; read only (UI12).
pub fn get_settings(app: &AppState) -> Value {
    json!({
        "path": app.settings_dir().join("settings.json").display().to_string(),
        "values": serde_json::to_value(app.settings()).unwrap_or(Value::Null),
        "leagues": app.leagues(),
        "notes": app.notes(),
    })
}

pub fn refresh_leagues(app: &mut AppState) -> Result<(), String> {
    app.refresh_leagues();
    Ok(())
}
