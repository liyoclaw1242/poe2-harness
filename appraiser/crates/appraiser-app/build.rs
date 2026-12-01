//! Writes the icon drawn by `src/icon.rs` into `icons/` (git-ignored, UI11), then runs
//! `tauri_build` with the app's eleven commands as its manifest (UI6).

#[path = "src/icon.rs"]
mod icon;

use std::path::Path;

fn png_bytes(size: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, size, size);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().expect("png header");
        w.write_image_data(&icon::icon_rgba(size))
            .expect("png data");
    }
    out
}

/// An ICO file holding one PNG image.
fn ico_bytes(size: u32) -> Vec<u8> {
    let png = png_bytes(size);
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
    let dim = if size >= 256 { 0 } else { size as u8 };
    out.extend_from_slice(&[dim, dim, 0, 0]);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&(png.len() as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes());
    out.extend_from_slice(&png);
    out
}

fn write_if_changed(path: &Path, bytes: &[u8]) {
    if std::fs::read(path).ok().as_deref() != Some(bytes) {
        std::fs::write(path, bytes).expect("write icon");
    }
}

fn main() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("icons");
    std::fs::create_dir_all(&dir).expect("icons folder");
    write_if_changed(&dir.join("icon.png"), &png_bytes(64));
    write_if_changed(&dir.join("icon.ico"), &ico_bytes(64));
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_view",
            "act",
            "paste_parse",
            "get_settings",
            "refresh_leagues",
            "set_settings",
            "get_log",
            "menu_action",
            "localhost",
            "get_strings",
            "set_background",
        ]),
    ))
    .expect("tauri build");
}
