//! The settings in force and the stored league lists, shared by the app state and the localhost
//! page's server thread. Every change goes through `apply_patch` and `commit` (RB).

use appraiser_core::msg::Msg;
use appraiser_shell::localhost::{ServedFile, SettingsApi};
use appraiser_shell::patch::{apply_patch_typed, commit, FieldError, RESTART_FIELDS, THEMES};
use appraiser_shell::settings::Settings;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

/// Largest patch accepted from a page (C4-4).
pub const MAX_PATCH: usize = 16 * 1024;
const LEAGUES_FILE: &str = "leagues.json";

pub struct Hub {
    pub dir: PathBuf,
    pub cache: Option<PathBuf>,
    pub settings: Settings,
    /// Stored league list per realm (from Refresh leagues).
    pub leagues: BTreeMap<String, Vec<String>>,
    /// Changes waiting for a restart.
    pub restart_pending: BTreeSet<String>,
    /// Field names changed since the app last looked, for its log and its rebinds.
    pub changed: Vec<String>,
    pub generation: u64,
    /// LG1: why the last league fetch failed (a reason key), until one succeeds.
    pub leagues_error: Option<&'static str>,
    /// 0.4.1 L2/R14: the saved league, when a fresh non-empty list lacks it (until a list has
    /// it or another league is saved).
    pub league_saved_missing: Option<String>,
    /// Item compare phase 3a, edit 10: the saved build's line and facts for the localhost page
    /// (set by the tray state; never the code, never the main-skill picker).
    pub web_build: Value,
}

#[derive(Clone)]
pub struct SharedHub(pub Arc<Mutex<Hub>>);

impl SharedHub {
    pub fn new(dir: PathBuf, cache: Option<PathBuf>, settings: Settings) -> SharedHub {
        let leagues = cache
            .as_ref()
            .and_then(|c| std::fs::read_to_string(c.join(LEAGUES_FILE)).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        SharedHub(Arc::new(Mutex::new(Hub {
            dir,
            cache,
            settings,
            leagues,
            restart_pending: BTreeSet::new(),
            leagues_error: None,
            league_saved_missing: None,
            web_build: Value::Null,
            changed: Vec::new(),
            generation: 0,
        })))
    }

    pub fn lock(&self) -> MutexGuard<'_, Hub> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Applies a patch and writes the file; nothing changes on any error.
    pub fn apply(&self, patch: &Value) -> Result<Vec<String>, Vec<FieldError>> {
        if patch.to_string().len() > MAX_PATCH {
            return Err(vec![FieldError {
                field: "patch".into(),
                message: "larger than 16 KB".into(),
                msg: Msg::new("field.too_large"),
            }]);
        }
        let mut h = self.lock();
        let mut leagues = h.leagues.clone();
        // the league in force counts as stored, so an unchanged value is never refused
        for (realm, l) in &h.settings.leagues {
            let list = leagues.entry(realm.clone()).or_default();
            if !list.contains(l) {
                list.push(l.clone());
            }
        }
        // LG2: a realm with no stored list, or after a failed fetch, takes a typed league
        let typed: Vec<&str> = ["intl", "tw"]
            .into_iter()
            .filter(|r| h.leagues.get(*r).is_none_or(Vec::is_empty) || h.leagues_error.is_some())
            .collect();
        let applied = apply_patch_typed(&h.settings, patch, &leagues, &typed)?;
        let (changed, restart) = (applied.changed.clone(), applied.restart.clone());
        let dir = h.dir.clone();
        commit(&dir, &mut h.settings, applied).map_err(|m| {
            vec![FieldError {
                field: "file".into(),
                message: m,
                msg: Msg::new("field.not_saved"),
            }]
        })?;
        h.restart_pending.extend(restart.iter().cloned());
        h.changed.extend(changed);
        h.generation += 1;
        Ok(restart)
    }

    /// Stores a fetched league list for a realm.
    /// LG1: records (or clears) why the last league fetch failed.
    pub fn set_leagues_error(&self, reason: Option<&'static str>) {
        let mut h = self.lock();
        h.leagues_error = reason;
        h.generation += 1;
    }

    pub fn store_leagues(&self, realm: &str, list: Vec<String>) {
        let mut h = self.lock();
        h.leagues.insert(realm.to_string(), list);
        if let Some(c) = &h.cache {
            let _ = std::fs::create_dir_all(c);
            let _ = std::fs::write(c.join(LEAGUES_FILE), json!(h.leagues).to_string());
        }
        h.generation += 1;
    }

    /// 0.4.1 L2: records (or clears) the saved league a fresh list lacks.
    pub fn set_league_saved_missing(&self, name: Option<String>) {
        let mut h = self.lock();
        h.league_saved_missing = name;
        h.generation += 1;
    }

    /// The settings view for the settings window and the localhost page.
    /// The interface language in force (F1-1).
    pub fn language(&self) -> &'static str {
        let h = self.lock();
        crate::i18n::resolve(&h.settings.ui_language, &h.settings.detected_language)
    }

    /// F1-1: remembers the language of the last parsed item for `auto` (not a user change).
    pub fn set_detected(&self, lang: &str) {
        let mut h = self.lock();
        if h.settings.detected_language == lang {
            return;
        }
        h.settings.detected_language = lang.to_string();
        let (dir, s) = (h.dir.clone(), h.settings.clone());
        let _ = appraiser_shell::settings::save(&dir, &s);
        h.generation += 1;
    }

    /// Field errors rendered in the interface language, for a page.
    pub fn errors_json(&self, errors: &[FieldError]) -> Value {
        let lang = self.language();
        let list: Vec<Value> = errors
            .iter()
            .map(|e| json!({"field": e.field, "message": crate::i18n::text(lang, &e.msg).0}))
            .collect();
        json!({ "errors": list })
    }

    pub fn view(&self, notes: &[Msg]) -> Value {
        let lang = self.language();
        let h = self.lock();
        // B5-3: a word next to a hotkey on a key the game often binds
        let mut warnings = serde_json::Map::new();
        for (f, v) in [
            ("hotkey", &h.settings.hotkey),
            ("locked_hotkey", &h.settings.locked_hotkey),
            ("focus_hotkey", &h.settings.focus_hotkey),
        ] {
            if let Some(w) = appraiser_shell::settings::hotkey_warning_msg(v) {
                warnings.insert(f.to_string(), json!(crate::i18n::text(lang, &w).0));
            }
        }
        let notes: Vec<String> = notes.iter().map(|n| crate::i18n::text(lang, n).0).collect();
        // B8-1: the chooser's options per realm, the configured league kept and marked
        let mut options = serde_json::Map::new();
        for realm in ["intl", "tw"] {
            let stored = h.leagues.get(realm).cloned().unwrap_or_default();
            options.insert(
                realm.to_string(),
                crate::bridge::league_options(&stored, h.settings.leagues.get(realm)),
            );
        }
        json!({
            "language": lang,
            "league_options": options,
            "warnings": warnings,
            "path": h.dir.join("settings.json").display().to_string(),
            "values": serde_json::to_value(&h.settings).unwrap_or(Value::Null),
            "leagues": h.leagues.get(&h.settings.realm).cloned().unwrap_or_default(),
            "leagues_by_realm": h.leagues,
            "restart_fields": RESTART_FIELDS,
            "restart_pending": h.restart_pending,
            "themes": THEMES,
            "notes": notes,
            // LG1, LG2: why the list could not be fetched; the typed field while none is stored
            "leagues_error": h.leagues_error.map(|k| crate::i18n::text(
                lang,
                &Msg::new("lg.fetch_failed").k("reason", k),
            ).0),
            "league_typed": h.leagues.get(&h.settings.realm).is_none_or(Vec::is_empty)
                || h.leagues_error.is_some(),
            // 0.4.1 L2/R14: the saved league is not in the latest list
            "league_saved_missing": h.league_saved_missing.as_ref().map(|name| crate::i18n::text(
                lang,
                &Msg::new("lg.saved_missing").p("name", name),
            ).0),
            "build": h.web_build.clone(),
        })
    }
}

/// The localhost page's access to settings: read, and patch through `apply_patch` (LH8).
pub struct HubApi(pub SharedHub);

impl SettingsApi for HubApi {
    fn get(&self) -> Value {
        self.0.view(&[])
    }
    fn post(&self, patch: Value) -> Result<Value, Value> {
        match self.0.apply(&patch) {
            Ok(restart) => {
                let mut v = self.0.view(&[]);
                v["restart"] = json!(restart);
                Ok(v)
            }
            Err(e) => Err(self.0.errors_json(&e)),
        }
    }
    fn strings(&self) -> Value {
        let lang = self.0.language();
        json!({ "language": lang, "strings": crate::i18n::table(lang) })
    }
}

/// The files the localhost page serves: the settings page and its scripts, with `bridge.js`
/// answered by the fetch-based `web-bridge.js` (LH1, UI4x-1).
pub fn local_page_files() -> Vec<ServedFile> {
    const HTML: &str = "text/html; charset=utf-8";
    const CSS: &str = "text/css; charset=utf-8";
    const JS: &str = "text/javascript; charset=utf-8";
    vec![
        (
            "".into(),
            HTML,
            include_bytes!("../ui/settings.html").to_vec(),
        ),
        (
            "style.css".into(),
            CSS,
            include_bytes!("../ui/style.css").to_vec(),
        ),
        (
            "settings.js".into(),
            JS,
            include_bytes!("../ui/settings.js").to_vec(),
        ),
        (
            "render.js".into(),
            JS,
            include_bytes!("../ui/render.js").to_vec(),
        ),
        (
            "mount.js".into(),
            JS,
            include_bytes!("../ui/mount.js").to_vec(),
        ),
        (
            "keys.js".into(),
            JS,
            include_bytes!("../ui/keys.js").to_vec(),
        ),
        (
            "strings.js".into(),
            JS,
            include_bytes!("../ui/strings.js").to_vec(),
        ),
        (
            "bridge.js".into(),
            JS,
            include_bytes!("../web/web-bridge.js").to_vec(),
        ),
    ]
}
