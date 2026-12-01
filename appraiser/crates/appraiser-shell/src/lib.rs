//! Platform-neutral part of the tray application (phase 3): platform traits, game detection,
//! hotkey guard, key plan, capture flow, overlay lifecycle, panel view-model, report link, URL
//! opener rules, settings. No UI framework, no Windows API, no network; the only file it touches is the
//! settings file.

pub mod capture;
pub mod datadir;
pub mod fake;
pub mod game;
pub mod hotkeys;
pub mod keyplan;
pub mod model;
pub mod opener;
pub mod overlay;
pub mod platform;
pub mod report;
pub mod settings;
