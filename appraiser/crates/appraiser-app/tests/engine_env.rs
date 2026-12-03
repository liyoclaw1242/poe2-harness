//! EN7: the engine never inherits `REGENERATE_MOD_CACHE`. This binary holds this one test, so
//! setting the variable in this process races with no other test or spawn.

#[path = "../../appraiser-engine/tests/common/mod.rs"]
mod common;

use appraiser_engine::{EngineClient, EngineConfig};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A stand-in engine (Python) that answers each request with the variable as it sees it.
const FAKE: &str = r#"
import json, os, sys
def send(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()
send({"id": 0, "ok": True, "result": {"ready": True}})
for line in sys.stdin:
    req = json.loads(line)
    send({"id": req["id"], "ok": True, "result": {"regen": os.environ.get("REGENERATE_MOD_CACHE")}})
"#;

#[test]
fn en7_engine_does_not_inherit_regenerate_mod_cache() {
    std::env::set_var("REGENERATE_MOD_CACHE", "1");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("engine-fake-env");
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("fake_engine.py");
    std::fs::write(&script, FAKE).unwrap();
    let mut cfg = EngineConfig::new(PathBuf::from(common::python().get_program()), &dir);
    cfg.args = vec!["-I".into(), script.into_os_string()];
    cfg.ready_timeout = Duration::from_secs(30);
    let mut c = EngineClient::new(cfg);
    let r = c
        .call("ping", Value::Null, Duration::from_secs(30))
        .unwrap();
    assert_eq!(r["regen"], Value::Null, "REGENERATE_MOD_CACHE removed");
    c.shutdown();
}
