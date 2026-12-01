//! The tray and window icon, drawn in code (UI11): a gold disc with a dark letter A. No image
//! file is committed; `build.rs` includes this file to write `icons/` before `tauri_build` runs.

/// RGBA pixels of a `size` × `size` icon on a transparent ground.
pub fn icon_rgba(size: u32) -> Vec<u8> {
    let n = size as f64;
    let mut px = vec![0u8; (size * size * 4) as usize];
    // the letter: two legs and a bar, in units of the icon size
    let strokes = [
        ((0.50, 0.20), (0.29, 0.80)),
        ((0.50, 0.20), (0.71, 0.80)),
        ((0.37, 0.58), (0.63, 0.58)),
    ];
    let width = 0.075;
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = ((x as f64 + 0.5) / n, (y as f64 + 0.5) / n);
            let d = ((fx - 0.5).powi(2) + (fy - 0.5).powi(2)).sqrt();
            if d > 0.47 {
                continue;
            }
            let on_letter = strokes
                .iter()
                .any(|&(a, b)| segment_distance((fx, fy), a, b) < width);
            let rgb = if on_letter {
                [38, 28, 18]
            } else if d > 0.42 {
                [150, 112, 40]
            } else {
                [214, 170, 70]
            };
            let i = ((y * size + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    px
}

fn segment_distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0);
    let (cx, cy) = (a.0 + t * dx, a.1 + t * dy);
    ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()
}
