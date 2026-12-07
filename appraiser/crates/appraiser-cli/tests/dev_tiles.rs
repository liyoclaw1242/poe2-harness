//! Holdings round 2, the evaluation's dev command: `appraiser dev tiles <png> <words.json>
//! <out-mosaic.png> <out-rects.json>` runs the core name stage and tile builder on a saved
//! screenshot and word boxes; no screen, no network, writes only the two given paths. Feature
//! `dev-tools` only (`cargo test -p appraiser-cli --features dev-tools --test dev_tiles`).
#![cfg(feature = "dev-tools")]

use appraiser_cli::{run, Env};
use appraiser_net::{FakeClock, Transport};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn files(d: &Path) -> HashSet<PathBuf> {
    let mut out = HashSet::new();
    let mut stack = vec![d.to_path_buf()];
    while let Some(x) = stack.pop() {
        for e in std::fs::read_dir(&x).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(p);
            }
        }
    }
    out
}

/// A 400×200 RGB screenshot: a dark icon with two white digit bars left of a name at (200, 100),
/// name boxes 20 px high.
fn screenshot(path: &Path) {
    let (w, h) = (400u32, 200u32);
    let mut px = vec![0u8; (w * h * 3) as usize];
    let mut set = |x0: u32, y0: u32, x1: u32, y1: u32, c: [u8; 3]| {
        for y in y0..y1 {
            for x in x0..x1 {
                let i = ((y * w + x) * 3) as usize;
                px[i..i + 3].copy_from_slice(&c);
            }
        }
    };
    set(0, 0, w, h, [0x20, 0x60, 0xA0]);
    set(140, 80, 196, 130, [0x40, 0x30, 0x80]);
    set(152, 89, 157, 104, [0xF2, 0xF6, 0xF4]);
    set(161, 89, 166, 104, [0xF2, 0xF6, 0xF4]);
    let f = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&px).unwrap();
}

#[test]
fn dev_tiles_writes_the_mosaic_and_the_rects_and_nothing_else() {
    let dir = tmp("dev-tiles");
    let cache = dir.join("cache");
    // the TW static list as the site publishes it (the test pack's)
    let mut groups: HashMap<String, Vec<Value>> = HashMap::new();
    for e in appraiser_data::testpack::static_entries("tw") {
        groups
            .entry(e.group.clone())
            .or_default()
            .push(json!({"id": e.id, "text": e.text}));
    }
    let result: Vec<Value> = groups
        .into_iter()
        .map(|(g, es)| json!({"id": g, "entries": es}))
        .collect();
    appraiser_data::refresh::save(
        &cache,
        "tw",
        "static",
        &json!({ "result": result }).to_string(),
        1_000_000,
    )
    .unwrap();
    let png_in = dir.join("shot.png");
    screenshot(&png_in);
    // the word boxes (one line each, as an engine's line observations; `line` optional)
    let words = json!([
        {"text": "混沌石", "left": 200, "top": 100, "width": 60, "height": 20},
        {"text": "通貨", "left": 240, "top": 20, "width": 40, "height": 20}
    ]);
    let words_in = dir.join("words.json");
    std::fs::write(&words_in, words.to_string()).unwrap();
    let out_png = dir.join("out").join("mosaic.png");
    let out_json = dir.join("out").join("rects.json");
    std::fs::create_dir_all(dir.join("out")).unwrap();
    let before = files(&dir);
    let mut vars = HashMap::new();
    vars.insert(
        "APPRAISER_CACHE_DIR".to_string(),
        cache.to_string_lossy().into_owned(),
    );
    let env = Env {
        vars,
        transport: Box::new(|| Err::<Box<dyn Transport>, String>("no network".into())),
        clock: Arc::new(FakeClock::new(1_000_000)),
    };
    let args: Vec<String> = [
        "appraiser",
        "dev",
        "tiles",
        png_in.to_str().unwrap(),
        words_in.to_str().unwrap(),
        out_png.to_str().unwrap(),
        out_json.to_str().unwrap(),
        "--realm",
        "tw",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, &mut std::io::empty(), &mut out, &mut err, &env);
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    let after = files(&dir);
    let new: HashSet<&PathBuf> = after.difference(&before).collect();
    assert_eq!(
        new,
        [&out_png, &out_json].into_iter().collect(),
        "only the given paths"
    );
    let rects: Value = serde_json::from_str(&std::fs::read_to_string(&out_json).unwrap()).unwrap();
    assert_eq!(rects["h"], 20.0);
    let tiles = rects["tiles"].as_array().unwrap();
    assert_eq!(tiles.len(), 1, "the matched name only: {tiles:?}");
    let t = &tiles[0];
    assert_eq!(t["name"], "混沌石");
    assert_eq!(t["id"], "chaos");
    assert_eq!(t["rect"], json!([148, 85, 196, 109]));
    assert_eq!(t["mask_ok"], true);
    assert_eq!(t["edge"], false);
    assert!(t["slot"].is_array());
    // the mosaic decodes: black digits on white
    let dec = png::Decoder::new(std::io::BufReader::new(
        std::fs::File::open(&out_png).unwrap(),
    ));
    let r = dec.read_info().unwrap();
    assert_eq!(
        r.info().width,
        rects["mosaic"]["width"].as_u64().unwrap() as u32
    );
    // a missing list: an error naming the refresh command, nothing written
    std::fs::remove_file(&out_png).unwrap();
    std::fs::remove_file(&out_json).unwrap();
    let mut args2 = args.clone();
    args2[8] = "intl".into();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args2, &mut std::io::empty(), &mut out, &mut err, &env);
    assert_ne!(code, 0);
    assert!(String::from_utf8_lossy(&err).contains("appraiser data refresh --realm intl"));
    assert!(!out_png.exists() && !out_json.exists());
}
