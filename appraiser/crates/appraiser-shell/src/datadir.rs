//! Where the tray application looks for the data pack (UI5).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// `--data-dir`, then `data` beside the executable, then `APPRAISER_DATA_DIR`, then the checkout.
pub fn resolve(
    cli: Option<&Path>,
    exe_dir: Option<&Path>,
    env: Option<&OsStr>,
    checkout: Option<&Path>,
    exists: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(c) = cli {
        return Some(c.to_path_buf());
    }
    if let Some(d) = exe_dir.map(|e| e.join("data")).filter(|d| exists(d)) {
        return Some(d);
    }
    if let Some(e) = env.filter(|e| !e.is_empty()) {
        return Some(PathBuf::from(e));
    }
    checkout.map(Path::to_path_buf)
}
