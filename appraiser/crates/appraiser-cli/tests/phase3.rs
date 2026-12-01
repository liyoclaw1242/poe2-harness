//! CF1: key skeletons collapse hash-keyed and wide objects; depth is configurable.

use appraiser_cli::key_skeleton;
use appraiser_net::mock::{MockResponse, MockServer};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

fn http(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/http")
            .join(name),
    )
    .unwrap()
}

#[test]
fn cf1_hash_keyed_and_wide_objects_collapse() {
    let v: Value = serde_json::from_str(&http("exchange_hashkeys.json")).unwrap();
    let s = key_skeleton(&v, 6);
    for k in v["result"].as_object().unwrap().keys() {
        assert!(!s.contains(k.as_str()), "hash printed: {s}");
    }
    assert!(s.contains("<3 keys>"), "{s}");
    assert!(
        s.contains("offers") && s.contains("exchange") && s.contains("stock"),
        "depth 6 reaches the offer fields: {s}"
    );
    // (o) KL, deliberate update (Fable gate edit after LS1): a nine-key object of plain names is
    // listed; only maps that look keyed by data collapse (over 64 keys here)
    let wide: Value = json!({"a":1,"b":1,"c":1,"d":1,"e":1,"f":1,"g":1,"h":1,"i":{"x":1}});
    assert_eq!(key_skeleton(&wide, 3), "{a, b, c, d, e, f, g, h, i: {x}}");
    let very_wide: Value = Value::Object((0..65).map(|i| (format!("k{i}"), json!(1))).collect());
    assert!(key_skeleton(&very_wide, 3).starts_with("{<65 keys>"));
    let narrow: Value = json!({"id": 1, "result": [{"text": "x"}]});
    assert_eq!(key_skeleton(&narrow, 3), "{id, result: [{text}]}");
    assert_eq!(
        key_skeleton(&json!({"a": {"b": {"c": {"d": 1}}}}), 3),
        "{a: {b: {c}}}"
    );
}

#[test]
fn cf1_depth_variable_changes_the_log_depth() {
    let mock = MockServer::start(|_, _| MockResponse::json(200, &http("leagues.json")));
    let cache = Path::new(env!("CARGO_TARGET_TMPDIR")).join("p3-cf1");
    let _ = std::fs::remove_dir_all(&cache);
    let run = |depth: Option<&str>| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_appraiser"));
        c.args(["leagues", "--base-url", &mock.url()])
            .env("APPRAISER_CACHE_DIR", &cache)
            .env("APPRAISER_HTTP_LOG", "2");
        if let Some(d) = depth {
            c.env("APPRAISER_HTTP_LOG_DEPTH", d);
        }
        let o = c.output().unwrap();
        String::from_utf8_lossy(&o.stderr)
            .lines()
            .find(|l| l.contains("keys:"))
            .unwrap_or("")
            .to_string()
    };
    assert!(run(None).contains("result: [{id, realm, text}]"));
    assert!(
        run(Some("1")).ends_with("keys: {result}"),
        "{}",
        run(Some("1"))
    );
    let _ = std::fs::remove_dir_all(&cache);
}
