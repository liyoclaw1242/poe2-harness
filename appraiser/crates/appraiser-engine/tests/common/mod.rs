//! Shared by the engine's tests: the repository's paths, the payload (built by
//! `release.py payload` from vendor/PathOfBuilding-PoE2 and harness/), the harness reference, and
//! the comparison rule of edit 8 (numbers 1e-9 relative; exact when either side is whole or zero;
//! strings exact).
#![allow(dead_code)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

pub fn pob_dir() -> PathBuf {
    let p = repo().join("vendor/PathOfBuilding-PoE2");
    assert!(
        p.join("src/HeadlessWrapper.lua").is_file(),
        "vendor/PathOfBuilding-PoE2 is missing; run scripts/setup.sh from the repository root"
    );
    p
}

/// `python3`, or `python` where that is the name (Windows runners).
pub fn python() -> Command {
    for name in ["python3", "python"] {
        if Command::new(name)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return Command::new(name);
        }
    }
    panic!("the engine tests need Python 3 on PATH for release/release.py");
}

/// Builds a payload into `dir` with `release.py payload`.
pub fn build_payload(dir: &Path) {
    let o = python()
        .arg(repo().join("appraiser/release/release.py"))
        .args(["payload", "--pob"])
        .arg(pob_dir())
        .arg("--harness")
        .arg(repo().join("harness"))
        .arg("--out")
        .arg(dir)
        .output()
        .expect("python");
    assert!(
        o.status.success(),
        "release.py payload: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
}

/// The payload for this test binary: `APPRAISER_ENGINE_PAYLOAD` when set (CI builds it in a step
/// of its own), else built once into the target's temporary folder under `name`.
pub fn payload(name: &str) -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        if let Some(p) = std::env::var_os("APPRAISER_ENGINE_PAYLOAD").filter(|p| !p.is_empty()) {
            let p = PathBuf::from(p);
            assert!(
                p.join("manifest.xml").is_file(),
                "{} is not a payload",
                p.display()
            );
            return std::path::absolute(p).unwrap();
        }
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        build_payload(&dir);
        std::path::absolute(dir).unwrap()
    })
    .clone()
}

pub fn reference() -> Value {
    let p = repo().join("harness/tests/data/engine_reference.json");
    serde_json::from_str(&std::fs::read_to_string(&p).expect("engine_reference.json")).unwrap()
}

/// Edit 8: numbers |a-b| <= 1e-9*max(|a|,|b|); exact when either side is whole or zero, and
/// strings exact. Returns the
/// first difference as `path: engine vs reference`.
pub fn diff(path: &str, a: &Value, b: &Value) -> Option<String> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            if x.is_f64() || y.is_f64() {
                let (p, q) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                let exact = p == q;
                let int_or_zero = p == 0.0 || q == 0.0 || p.fract() == 0.0 || q.fract() == 0.0;
                if exact || (!int_or_zero && (p - q).abs() <= 1e-9 * p.abs().max(q.abs())) {
                    None
                } else {
                    Some(format!("{path}: {p} vs {q}"))
                }
            } else if x == y {
                None
            } else {
                Some(format!("{path}: {x} vs {y}"))
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Some(format!("{path}: {} items vs {}", x.len(), y.len()));
            }
            x.iter()
                .zip(y)
                .enumerate()
                .find_map(|(i, (p, q))| diff(&format!("{path}[{i}]"), p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
            keys.sort();
            keys.dedup();
            keys.into_iter().find_map(|k| match (x.get(k), y.get(k)) {
                (Some(p), Some(q)) => diff(&format!("{path}.{k}"), p, q),
                (p, q) => Some(format!("{path}.{k}: {p:?} vs {q:?}")),
            })
        }
        _ if a == b => None,
        _ => Some(format!("{path}: {a} vs {b}")),
    }
}

/// A small deterministic generator (xorshift64*), so random tests repeat.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    pub fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }
}
