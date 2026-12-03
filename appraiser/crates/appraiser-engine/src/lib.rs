//! Appraiser engine, phase 1 (docs/research/2026-12-03-appraiser-engine.md): Path of Building
//! (PoE2) inside `appraiser-tray --engine <payload>`, and the client the tray will use to talk to
//! it. No UI, no network: the engine reads the payload folder and its stdin only.

pub mod base64;
pub mod buildcode;
pub mod client;
pub mod host;
pub mod zlib;

pub use client::{EngineClient, EngineConfig, EngineError, Ready};

/// The argument that turns `appraiser-tray` into the engine.
pub const ENGINE_ARG: &str = "--engine";

/// `Some(exit code)` when `args` (as from `std::env::args`) ask for the engine; the engine has then
/// run to completion. `None` otherwise: the caller goes on as the tray.
pub fn dispatch(args: &[String]) -> Option<i32> {
    let i = args.iter().position(|a| a == ENGINE_ARG)?;
    let Some(payload) = args.get(i + 1) else {
        eprintln!("usage: appraiser-tray --engine <payload folder>");
        return Some(2);
    };
    Some(host::run(std::path::Path::new(payload)))
}
