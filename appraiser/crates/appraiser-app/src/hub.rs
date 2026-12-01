//! The settings in force and the stored league lists, shared by the app state and the localhost
//! page's server thread. Every change goes through `apply_patch` and `commit` (RB).

use appraiser_shell::localhost::{ServedFile, SettingsApi};
use appraiser_shell::patch::{apply_patch, commit, FieldError, RESTART_FIELDS, THEMES};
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
        let applied = apply_patch(&h.settings, patch, &leagues)?;
        let (changed, restart) = (applied.changed.clone(), applied.restart.clone());
        let dir = h.dir.clone();
        commit(&dir, &mut h.settings, applied).map_err(|m| {
            vec![FieldError {
                field: "file".into(),
                message: m,
            }]
        })?;
        h.restart_pending.extend(restart.iter().cloned());
        h.changed.extend(changed);
        h.generation += 1;
        Ok(restart)
    }

    /// Stores a fetched league list for a realm.
    pub fn store_leagues(&self, realm: &str, list: Vec<String>) {
        let mut h = self.lock();
        h.leagues.insert(realm.to_string(), list);
        if let Some(c) = &h.cache {
            let _ = std::fs::create_dir_all(c);
            let _ = std::fs::write(c.join(LEAGUES_FILE), json!(h.leagues).to_string());
        }
        h.generation += 1;
    }

    /// The settings view for the settings window and the localhost page.
    pub fn view(&self, notes: &[String]) -> Value {
        let h = self.lock();
        // B5-3: a word next to a hotkey on a key the game often binds
        let mut warnings = serde_json::Map::new();
        for (f, v) in [
            ("hotkey", &h.settings.hotkey),
            ("locked_hotkey", &h.settings.locked_hotkey),
            ("focus_hotkey", &h.settings.focus_hotkey),
        ] {
            if let Some(w) = appraiser_shell::settings::hotkey_warning(v) {
                warnings.insert(f.to_string(), json!(w));
            }
        }
        json!({
            "warnings": warnings,
            "path": h.dir.join("settings.json").display().to_string(),
            "values": serde_json::to_value(&h.settings).unwrap_or(Value::Null),
            "leagues": h.leagues.get(&h.settings.realm).cloned().unwrap_or_default(),
            "leagues_by_realm": h.leagues,
            "restart_fields": RESTART_FIELDS,
            "restart_pending": h.restart_pending,
            "themes": THEMES,
            "notes": notes,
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
            Err(e) => Err(json!({ "errors": e })),
        }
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
            "bridge.js".into(),
            JS,
            include_bytes!("../web/web-bridge.js").to_vec(),
        ),
    ]
}
