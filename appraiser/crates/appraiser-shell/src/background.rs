//! The custom background (RA3): a file the user puts into the settings folder. It is checked
//! by size and signature only, never decoded, and handed to the page as a `data:` URL.

use std::path::Path;

pub const MAX_BACKGROUND_BYTES: usize = 2 * 1024 * 1024;

/// File names looked for, in order, with their type and signature check.
const FILES: [(&str, &str); 3] = [
    ("background.png", "image/png"),
    ("background.jpg", "image/jpeg"),
    ("background.webp", "image/webp"),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Background {
    /// No file: the theme's plain colour.
    None,
    /// A `data:` URL.
    Image(String),
    /// A file that failed the checks, with the note to show.
    Rejected(String),
}

fn signature_ok(mime: &str, b: &[u8]) -> bool {
    match mime {
        "image/png" => b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
        "image/jpeg" => b.starts_with(&[0xFF, 0xD8, 0xFF]),
        "image/webp" => b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP",
        _ => false,
    }
}

/// Standard base64 with padding.
pub fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// The first background file in the folder, checked.
pub fn load_background(dir: &Path) -> Background {
    for (name, mime) in FILES {
        let p = dir.join(name);
        let Ok(meta) = std::fs::metadata(&p) else {
            continue;
        };
        if meta.len() as usize > MAX_BACKGROUND_BYTES {
            return Background::Rejected(format!(
                "{name} is larger than 2 MB; no background is shown"
            ));
        }
        let Ok(bytes) = std::fs::read(&p) else {
            return Background::Rejected(format!(
                "{name} could not be read; no background is shown"
            ));
        };
        if bytes.len() > MAX_BACKGROUND_BYTES {
            return Background::Rejected(format!(
                "{name} is larger than 2 MB; no background is shown"
            ));
        }
        if !signature_ok(mime, &bytes) {
            return Background::Rejected(format!(
                "{name} is not a {} file; no background is shown",
                &mime[6..]
            ));
        }
        return Background::Image(format!("data:{mime};base64,{}", base64(&bytes)));
    }
    Background::None
}

/// Standard base64 (with or without padding); `None` on any other character.
pub fn decode_base64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        })
    };
    let s = s.trim().trim_end_matches('=');
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        acc = (acc << 6) | val(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// Why an uploaded background was refused (a key of the tray's tables).
pub type RefusalKey = &'static str;

/// Stores an uploaded background chosen in the settings window: at most 2 MB, a PNG, JPEG or
/// WebP signature; written as `background.<ext>` through a temporary name and a rename, other
/// `background.*` files removed. The caller never names a path.
pub fn store_background(dir: &Path, bytes: &[u8]) -> Result<(), RefusalKey> {
    if bytes.len() > MAX_BACKGROUND_BYTES {
        return Err("err.background_too_large");
    }
    let (name, _) = FILES
        .iter()
        .find(|(_, mime)| signature_ok(mime, bytes))
        .ok_or("err.background_format")?;
    std::fs::create_dir_all(dir).map_err(|_| "err.background_not_saved")?;
    let tmp = dir.join(".background.tmp");
    std::fs::write(&tmp, bytes).map_err(|_| "err.background_not_saved")?;
    for (other, _) in FILES {
        if other != *name {
            let _ = std::fs::remove_file(dir.join(other));
        }
    }
    std::fs::rename(&tmp, dir.join(name)).map_err(|_| "err.background_not_saved")
}

/// Removes every `background.*` file this tool reads.
pub fn remove_background(dir: &Path) {
    for (name, _) in FILES {
        let _ = std::fs::remove_file(dir.join(name));
    }
}
