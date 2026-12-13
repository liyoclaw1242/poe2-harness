//! Reads and writes a pack directory (`stats.json`, `mods.json`, `bases.json`, `meta.json`).

use appraiser_core::pack::{
    BaseEntry, Meta, ModEntry, Pack, StatEntry, UniqueEntry, SCHEMA_VERSION,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The command that generates a pack, run from `appraiser/`.
pub const DATAGEN_COMMAND: &str =
    "cargo run -p appraiser-datagen -- --pob ../vendor/PathOfBuilding-PoE2 --out data/generated";

/// Files of a pack directory.
pub const PACK_FILES: [&str; 5] = [
    "stats.json",
    "mods.json",
    "bases.json",
    "uniques.json",
    "meta.json",
];

#[derive(Debug)]
pub enum LoadError {
    /// No pack directory or a file missing in it.
    Missing { path: PathBuf },
    /// `meta.json` names another schema version.
    SchemaMismatch { found: u32, expected: u32 },
    /// A file could not be read or decoded.
    Invalid { path: PathBuf, message: String },
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Missing { path } => write!(
                f,
                "data pack not found at {}; generate it from appraiser/ with: {DATAGEN_COMMAND}",
                path.display()
            ),
            LoadError::SchemaMismatch { found, expected } => write!(
                f,
                "data pack schema {found} does not match this build ({expected}); regenerate it from appraiser/ with: {DATAGEN_COMMAND}"
            ),
            LoadError::Invalid { path, message } => write!(
                f,
                "data pack file {} is invalid ({message}); regenerate it from appraiser/ with: {DATAGEN_COMMAND}",
                path.display()
            ),
        }
    }
}

impl std::error::Error for LoadError {}

impl LoadError {
    /// Round (s) PD3: the same problem in a release folder, where the fix is the zip.
    pub fn release_text(&self) -> String {
        match self {
            LoadError::SchemaMismatch { found, expected } => format!(
                "data pack schema {found} does not match this program ({expected}); download the zip again and extract the whole folder"
            ),
            _ => "the data pack beside the program is missing or damaged; download the zip again and extract the whole folder".to_string(),
        }
    }
}

/// `data/generated` of this checkout, when the binary was built from one. Round (s) RL4: a
/// release build has no checkout fallback, so the build machine's path is not in the binary.
#[cfg(debug_assertions)]
pub fn checkout_default_dir() -> Option<PathBuf> {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if workspace.join("Cargo.toml").is_file() {
        Some(workspace.join("data").join("generated"))
    } else {
        None
    }
}

/// Round (s) RL4: a release build has no checkout fallback.
#[cfg(not(debug_assertions))]
pub fn checkout_default_dir() -> Option<PathBuf> {
    None
}

/// Round (s): `data` beside the running executable, when that folder exists (the release zip's
/// layout).
pub fn exe_data_dir() -> Option<PathBuf> {
    let d = std::env::current_exe().ok()?.parent()?.join("data");
    d.is_dir().then_some(d)
}

/// Round (s) PD3: whether the program runs from an unpacked release folder: a release build, or
/// an executable with the zip's `README.txt` beside it. There the fix for a pack problem is to
/// download the zip again, not a `cargo` command.
pub fn release_folder(exe_dir: Option<&Path>) -> bool {
    !cfg!(debug_assertions) || exe_dir.is_some_and(|d| d.join("README.txt").is_file())
}

/// D5 order: `--data-dir`, else `APPRAISER_DATA_DIR`, else the checkout default.
pub fn resolve_data_dir(
    cli: Option<&Path>,
    env: Option<&OsStr>,
    checkout: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(p) = cli {
        return Some(p.to_path_buf());
    }
    if let Some(e) = env.filter(|e| !e.is_empty()) {
        return Some(PathBuf::from(e));
    }
    checkout.map(Path::to_path_buf)
}

fn read_json<T: DeserializeOwned>(dir: &Path, file: &str) -> Result<T, LoadError> {
    let path = dir.join(file);
    if !path.is_file() {
        return Err(LoadError::Missing { path });
    }
    let text = std::fs::read_to_string(&path).map_err(|e| LoadError::Invalid {
        path: path.clone(),
        message: e.to_string(),
    })?;
    serde_json::from_str(&text).map_err(|e| LoadError::Invalid {
        path,
        message: e.to_string(),
    })
}

/// Loads and indexes a pack directory.
pub fn load_pack(dir: &Path) -> Result<(Pack, Meta), LoadError> {
    if !dir.is_dir() {
        return Err(LoadError::Missing {
            path: dir.to_path_buf(),
        });
    }
    let meta: Meta = read_json(dir, "meta.json")?;
    if meta.schema_version != SCHEMA_VERSION {
        return Err(LoadError::SchemaMismatch {
            found: meta.schema_version,
            expected: SCHEMA_VERSION,
        });
    }
    let stats: Vec<StatEntry> = read_json(dir, "stats.json")?;
    let mods: Vec<ModEntry> = read_json(dir, "mods.json")?;
    let bases: Vec<BaseEntry> = read_json(dir, "bases.json")?;
    let uniques: Vec<UniqueEntry> = read_json(dir, "uniques.json")?;
    Ok((Pack::new(stats, mods, bases).with_uniques(uniques), meta))
}

/// Pretty JSON with sorted object keys (serde_json's map is ordered by key).
fn write_sorted<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let v = serde_json::to_value(value).map_err(std::io::Error::other)?;
    let mut text = serde_json::to_string_pretty(&v).map_err(std::io::Error::other)?;
    text.push('\n');
    std::fs::write(path, text)
}

/// Writes a pack directory as pretty JSON with sorted keys, in the order given, with an empty
/// `uniques.json`.
pub fn write_pack(
    dir: &Path,
    stats: &[StatEntry],
    mods: &[ModEntry],
    bases: &[BaseEntry],
    meta: &Meta,
) -> std::io::Result<()> {
    write_pack_full(dir, stats, mods, bases, &[], meta)
}

/// Writes every file of a schema-2 pack.
pub fn write_pack_full(
    dir: &Path,
    stats: &[StatEntry],
    mods: &[ModEntry],
    bases: &[BaseEntry],
    uniques: &[UniqueEntry],
    meta: &Meta,
) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    write_sorted(&dir.join("uniques.json"), &uniques)?;
    write_sorted(&dir.join("stats.json"), &stats)?;
    write_sorted(&dir.join("mods.json"), &mods)?;
    write_sorted(&dir.join("bases.json"), &bases)?;
    write_sorted(&dir.join("meta.json"), meta)
}

/// 0.4.1 R11: the zh → English unique name table, read at run time from the data folder: the
/// pack's own folder (the release zip's `data/`), else, in a checkout's layout only (the pack in
/// `data/generated`), the `data/` folder above it. A relative pack folder is made absolute first,
/// so no other folder (such as the current one) is ever read. `Ok(None)` when there is none
/// (the modifier route is used, as in 0.4.0); `Err` when one is there and cannot be used.
pub fn load_zh_unique_names(
    pack_dir: &Path,
) -> Result<Option<(appraiser_core::zh_intl::ZhUniqueNames, PathBuf)>, String> {
    use appraiser_core::zh_intl::{ZhUniqueNames, ZH_UNIQUE_NAMES_FILE};
    let pack_dir =
        std::path::absolute(pack_dir).map_err(|e| format!("{}: {e}", pack_dir.display()))?;
    let checkout_data = Some(pack_dir.as_path())
        .filter(|d| d.file_name().is_some_and(|n| n == "generated"))
        .and_then(Path::parent)
        .filter(|p| p.file_name().is_some_and(|n| n == "data"));
    let candidates = std::iter::once(pack_dir.join(ZH_UNIQUE_NAMES_FILE))
        .chain(checkout_data.map(|p| p.join(ZH_UNIQUE_NAMES_FILE)));
    for path in candidates {
        if !path.is_file() {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        return ZhUniqueNames::from_json(&text)
            .map(|t| Some((t, path.clone())))
            .map_err(|e| format!("{}: {e}", path.display()));
    }
    Ok(None)
}
