//! Gates X1–X6, K4, R9 (fresh process), C5/C9 at the CLI, P7, Q4/Q9 at the CLI, S3.

use appraiser_cli::{run, Env};
use appraiser_core::pack::{Meta, SCHEMA_VERSION};
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::{Clock, ReqwestTransport, SystemClock, Transport};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

fn item(name: &str) -> String {
    fixtures()
        .join("items")
        .join(format!("{name}.txt"))
        .to_string_lossy()
        .into_owned()
}

fn http(name: &str) -> String {
    std::fs::read_to_string(fixtures().join("http").join(name)).unwrap()
}

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn data_dir() -> String {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        let d = tmp("cli-pack");
        appraiser_data::write_pack(
            &d,
            &appraiser_data::testpack::stats(),
            &appraiser_data::testpack::mods(),
            &appraiser_data::testpack::bases(),
            &Meta {
                schema_version: SCHEMA_VERSION,
                pob_commit: "0".repeat(40),
                generated_at: "2026-12-01T00:00:00Z".into(),
            },
        )
        .unwrap();
        d
    })
    .to_string_lossy()
    .into_owned()
}

struct Out {
    code: i32,
    out: String,
    err: String,
}

/// Runs in-process with a transport factory that records whether it was touched.
fn run_guarded(args: &[&str], stdin: &str, cache: &Path) -> (Out, bool) {
    let touched = Arc::new(AtomicBool::new(false));
    let t = touched.clone();
    let mut vars = HashMap::new();
    vars.insert(
        "APPRAISER_CACHE_DIR".to_string(),
        cache.to_string_lossy().into_owned(),
    );
    let env = Env {
        vars,
        transport: Box::new(move || {
            t.store(true, Ordering::SeqCst);
            Err("network is forbidden in this test".into())
        }),
        clock: Arc::new(SystemClock),
    };
    (run_env(args, stdin, &env), touched.load(Ordering::SeqCst))
}

fn run_net(args: &[&str], cache: &Path) -> Out {
    let mut vars = HashMap::new();
    vars.insert(
        "APPRAISER_CACHE_DIR".to_string(),
        cache.to_string_lossy().into_owned(),
    );
    let env = Env {
        vars,
        transport: Box::new(|| {
            ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10))
                .map(|t| Box::new(t) as Box<dyn Transport>)
                .map_err(|e| e.to_string())
        }),
        clock: Arc::new(SystemClock),
    };
    run_env(args, "", &env)
}

fn run_env(args: &[&str], stdin: &str, env: &Env) -> Out {
    let mut argv = vec!["appraiser".to_string()];
    argv.extend(args.iter().map(|s| s.to_string()));
    let mut input = stdin.as_bytes();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run(&argv, &mut input, &mut out, &mut err, env);
    Out {
        code,
        out: String::from_utf8_lossy(&out).into_owned(),
        err: String::from_utf8_lossy(&err).into_owned(),
    }
}

fn bin(args: &[&str], cache: &Path) -> Out {
    let o = Command::new(env!("CARGO_BIN_EXE_appraiser"))
        .args(args)
        .env("APPRAISER_CACHE_DIR", cache)
        .output()
        .expect("run binary");
    Out {
        code: o.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
        err: String::from_utf8_lossy(&o.stderr).into_owned(),
    }
}

fn ring_market() -> MockServer {
    MockServer::start(|r, n| {
        let hs = |m: MockResponse| {
            m.with_header("X-Rate-Limit-Policy", "trade-search-request-limit")
                .with_header("X-Rate-Limit-Rules", "Ip")
                .with_header("X-Rate-Limit-Ip", "8:10:60")
                .with_header("X-Rate-Limit-Ip-State", &format!("{}:10:0", n + 1))
        };
        if r.method == "POST" {
            hs(MockResponse::json(200, &http("search_ring.json")))
        } else if r.path.contains("/fetch/") {
            hs(MockResponse::json(200, &http("fetch_ring.json")))
        } else {
            hs(MockResponse::json(200, &http("leagues.json")))
        }
    })
}

const K1: &str = "https://www.pathofexile.com/trade2/search/poe2/Test%20League?q=";

#[test]
fn k4_link_and_query_make_no_network_call() {
    let cache = tmp("k4");
    let dd = data_dir();
    let (o, touched) = run_guarded(
        &[
            "link",
            &item("rare_ring"),
            "--league",
            "Test League",
            "--data-dir",
            &dd,
        ],
        "",
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(!touched, "link touched the HTTP layer");
    let link = o.out.trim();
    assert!(link.starts_with(K1), "{link}");
    let q = appraiser_core::link::percent_decode(&link[K1.len()..]).unwrap();
    let golden: Value = serde_json::from_str(
        &std::fs::read_to_string(fixtures().join("queries/rare_ring.default.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(serde_json::from_str::<Value>(&q).unwrap(), golden);

    let (o, touched) = run_guarded(
        &[
            "query",
            &item("rare_ring"),
            "--league",
            "Test League",
            "--data-dir",
            &dd,
            "--json",
        ],
        "",
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(!touched, "query touched the HTTP layer");
    let v: Value = serde_json::from_str(&o.out).expect("one JSON document");
    assert_eq!(v["body"], golden);
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn x1_help_documents_each_command_and_exit_codes() {
    let cache = tmp("x1");
    let (top, _) = run_guarded(&["--help"], "", &cache);
    assert_eq!(top.code, 0);
    for c in ["parse", "query", "link", "price", "leagues"] {
        assert!(top.out.contains(c), "top-level help lists {c}");
        let (h, _) = run_guarded(&[c, "--help"], "", &cache);
        assert_eq!(h.code, 0, "{c} --help");
        assert!(h.out.len() > 40, "{c} help text");
    }
    let (o, _) = run_guarded(&["frobnicate"], "", &cache);
    assert_eq!(o.code, 2, "usage error");
    let (o, _) = run_guarded(
        &[
            "query",
            "-",
            "--league",
            "L",
            "--status",
            "offline",
            "--data-dir",
            &data_dir(),
        ],
        "x",
        &cache,
    );
    assert_eq!(o.code, 2, "bad status is a usage error: {}", o.err);
    let (o, _) = run_guarded(
        &["parse", "-", "--data-dir", &data_dir()],
        "Item Class: Rings\nGloom Loop\n",
        &cache,
    );
    assert_eq!(o.code, 3, "parse error: {}", o.err);
    let (o, _) = run_guarded(
        &[
            "parse",
            "-",
            "--data-dir",
            &tmp("x1-nopack").to_string_lossy(),
        ],
        "x",
        &cache,
    );
    assert_ne!(o.code, 0);
    assert!(
        o.err.contains("appraiser-datagen"),
        "missing pack names datagen: {}",
        o.err
    );
    let o = run_net(&["leagues", "--base-url", "http://127.0.0.1:1"], &cache);
    assert_eq!(o.code, 4, "network error: {}", o.err);
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn x2_dry_run_prints_request_and_link_without_network() {
    let cache = tmp("x2");
    let (o, touched) = run_guarded(
        &[
            "price",
            &item("rare_ring"),
            "--league",
            "Test League",
            "--data-dir",
            &data_dir(),
            "--dry-run",
        ],
        "",
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(!touched, "dry run touched the HTTP layer");
    assert!(o.out.contains("\"query\""), "{}", o.out);
    assert!(o.out.contains(K1), "{}", o.out);
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn x3_price_prints_sections_in_order_and_no_account_names() {
    let mock = ring_market();
    let cache = tmp("x3");
    let o = run_net(
        &[
            "price",
            &item("rare_ring"),
            "--league",
            "Test League",
            "--data-dir",
            &data_dir(),
            "--base-url",
            &mock.url(),
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let s = &o.out;
    let pos = |needle: &str| {
        s.find(needle)
            .unwrap_or_else(|| panic!("missing {needle:?} in:\n{s}"))
    };
    let order = [
        pos("Gloom Loop"),
        pos("Filters"),
        pos("explicit.stat_3299347043"),
        pos("Unmatched"),
        pos("Summary"),
        pos("exalted"),
        pos("Link: https://www.pathofexile.com/trade2/search/poe2/Test%20League/Qtest01"),
    ];
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}\n{s}");
    // B11 (deliberate update): 52 at 10% is 47
    assert!(s.contains("min 47"), "filter ranges shown");
    assert!(s.contains("per listing currency"));
    assert!(
        !s.contains("tester_") && !o.err.contains("tester_"),
        "no account names"
    );
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn x4_json_output_is_one_document_on_stdout() {
    let mock = ring_market();
    let cache = tmp("x4");
    let dd = data_dir();
    let ring = item("rare_ring");
    let runs: Vec<Vec<&str>> = vec![
        vec!["parse", &ring, "--data-dir", &dd, "--json"],
        vec![
            "query",
            &ring,
            "--league",
            "Test League",
            "--data-dir",
            &dd,
            "--json",
        ],
        vec![
            "link",
            &ring,
            "--league",
            "Test League",
            "--data-dir",
            &dd,
            "--json",
        ],
        vec![
            "price",
            &ring,
            "--league",
            "Test League",
            "--data-dir",
            &dd,
            "--json",
            "--dry-run",
        ],
    ];
    for args in runs {
        let (o, _) = run_guarded(&args, "", &cache);
        assert_eq!(o.code, 0, "{args:?}: {}", o.err);
        let v: Result<Value, _> = serde_json::from_str(&o.out);
        assert!(v.is_ok(), "{args:?} printed:\n{}", o.out);
    }
    let base = mock.url();
    let o = run_net(
        &[
            "price",
            &ring,
            "--league",
            "Test League",
            "--data-dir",
            &dd,
            "--json",
            "--base-url",
            &base,
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let v: Value = serde_json::from_str(&o.out).expect("price --json");
    assert_eq!(v["search_id"], "Qtest01");
    assert_eq!(v["summary"]["currencies"][0]["currency"], "exalted");
    assert!(!o.out.contains("tester_"));
    let o = run_net(&["leagues", "--json", "--base-url", &base], &cache);
    let v: Value = serde_json::from_str(&o.out).expect("leagues --json");
    assert_eq!(v["leagues"][0]["id"], "Test League");
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn x5_end_to_end_binary_against_mock_and_challenge() {
    let mock = ring_market();
    let cache = tmp("x5");
    let dd = data_dir();
    let ring = item("rare_ring");
    let o = bin(
        &[
            "price",
            &ring,
            "--league",
            "Test League",
            "--data-dir",
            &dd,
            "--base-url",
            &mock.url(),
        ],
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(
        o.out.contains("exalted: 4 listings, lowest 3, median 4.5"),
        "{}",
        o.out
    );
    assert!(
        o.out.contains("divine: 1 listing, lowest 1, few"),
        "{}",
        o.out
    );
    assert!(o.out.contains("without price: 1"), "{}", o.out);

    let challenge = MockServer::start(|_, _| {
        MockResponse::html(403, "<html>challenge</html>").with_header("cf-mitigated", "challenge")
    });
    let o = bin(
        &[
            "price",
            &ring,
            "--league",
            "Test League",
            "--data-dir",
            &dd,
            "--base-url",
            &challenge.url(),
        ],
        &cache,
    );
    assert_eq!(o.code, 5, "{}\n{}", o.out, o.err);
    let all = format!("{}{}", o.out, o.err);
    assert!(all.contains("open the trade site in your browser"), "{all}");
    assert!(all.contains(K1), "prints the K1 link: {all}");
    assert_eq!(challenge.requests().len(), 1);
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn x6_limiter_state_file_lives_in_the_cache_dir() {
    let mock = ring_market();
    let cache = tmp("x6");
    let o = bin(&["leagues", "--base-url", &mock.url()], &cache);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.out.contains("Test League"));
    let state = std::fs::read_to_string(cache.join("limiter.json")).expect("state file written");
    assert!(state.contains("leagues"), "{state}");
    std::fs::remove_dir_all(&cache).unwrap();
    assert!(!cache.exists());
}

#[test]
fn r9_fresh_process_waits_as_the_first_would() {
    let mock = MockServer::start(|_, n| {
        MockResponse::json(200, &http("leagues.json"))
            .with_header("X-Rate-Limit-Policy", "leagues-limit")
            .with_header("X-Rate-Limit-Rules", "Ip")
            .with_header("X-Rate-Limit-Ip", "2:3:60")
            .with_header("X-Rate-Limit-Ip-State", &format!("{}:3:0", n + 1))
    });
    let cache = tmp("r9");
    let a = bin(&["leagues", "--base-url", &mock.url()], &cache);
    assert_eq!(a.code, 0, "{}", a.err);
    let b = bin(&["leagues", "--base-url", &mock.url()], &cache);
    assert_eq!(b.code, 0, "{}", b.err);
    assert!(
        b.err.contains("waiting"),
        "the second process prints its wait: {}",
        b.err
    );
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 2);
    let gap = reqs[1].at.duration_since(reqs[0].at);
    assert!(gap >= Duration::from_millis(3_900), "gap {gap:?}");
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn c9_base_url_override_must_be_loopback() {
    let cache = tmp("c9");
    for bad in [
        "http://example.com",
        "https://www.pathofexile.com",
        "http://10.1.2.3:80",
        "http://localhost:9000",
    ] {
        let (o, touched) = run_guarded(&["leagues", "--base-url", bad], "", &cache);
        assert_eq!(o.code, 2, "{bad}: {}", o.err);
        assert!(o.err.contains("loopback"), "{}", o.err);
        assert!(!touched);
    }
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn p7_check_dir_counts_matched_and_unmatched() {
    let cache = tmp("p7");
    let dir = tmp("p7-items");
    std::fs::copy(item("unique_amulet"), dir.join("a.txt")).unwrap();
    std::fs::copy(item("rare_ring"), dir.join("b.txt")).unwrap();
    std::fs::write(dir.join("c.txt"), "not an item").unwrap();
    let (o, touched) = run_guarded(
        &[
            "parse",
            "--check-dir",
            &dir.to_string_lossy(),
            "--data-dir",
            &data_dir(),
        ],
        "",
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(!touched);
    let lines: Vec<&str> = o.out.lines().collect();
    assert_eq!(lines.len(), 3, "{}", o.out);
    assert!(
        lines[0].contains("a.txt")
            && lines[0].contains("matched 6")
            && lines[0].contains("unmatched 2"),
        "{}",
        lines[0]
    );
    assert!(
        lines[1].contains("b.txt")
            && lines[1].contains("matched 8")
            && lines[1].contains("unmatched 0"),
        "{}",
        lines[1]
    );
    assert!(lines[2].contains("c.txt"));
    let _ = std::fs::remove_dir_all(&cache);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn q4_q9_cli_says_basic_and_refuses_tw() {
    let cache = tmp("q4q9");
    let (o, _) = run_guarded(
        &[
            "query",
            &item("currency_stack"),
            "--league",
            "Standard",
            "--data-dir",
            &data_dir(),
        ],
        "",
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(
        format!("{}{}", o.out, o.err).contains("basic query"),
        "{}",
        o.out
    );
    // DR1 (deliberate update): tw is accepted now; English text on tw is refused (RL3)
    let (o, _) = run_guarded(
        &[
            "query",
            &item("rare_ring"),
            "--league",
            "Standard",
            "--realm",
            "tw",
            "--data-dir",
            &data_dir(),
        ],
        "",
        &cache,
    );
    assert_eq!(o.code, 2);
    assert!(o.err.contains("TW realm"), "{}", o.err);
    let _ = std::fs::remove_dir_all(&cache);
}

/// A clock whose `sleep_ms` records what the limiter state file holds at that moment.
struct DiskCheckClock {
    now: Mutex<u64>,
    state: PathBuf,
    seen: Mutex<Vec<String>>,
}

impl Clock for DiskCheckClock {
    fn now_ms(&self) -> u64 {
        *self.now.lock().unwrap()
    }
    fn sleep_ms(&self, ms: u64) {
        let on_disk = std::fs::read_to_string(&self.state).unwrap_or_else(|_| "<missing>".into());
        self.seen.lock().unwrap().push(on_disk);
        *self.now.lock().unwrap() += ms;
    }
}

#[test]
fn state_on_disk_holds_the_block_when_a_wait_begins() {
    let mock = MockServer::start(|_, _| {
        MockResponse::json(
            429,
            r#"{"error":{"code":3,"message":"Rate limit exceeded"}}"#,
        )
        .with_header("Retry-After", "30")
    });
    let cache = tmp("disk-block");
    let start = SystemClock.now_ms();
    let clock = Arc::new(DiskCheckClock {
        now: Mutex::new(start),
        state: cache.join("limiter.json"),
        seen: Mutex::new(Vec::new()),
    });
    let mut vars = HashMap::new();
    vars.insert(
        "APPRAISER_CACHE_DIR".to_string(),
        cache.to_string_lossy().into_owned(),
    );
    let env = Env {
        vars,
        transport: Box::new(|| {
            ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10))
                .map(|t| Box::new(t) as Box<dyn Transport>)
                .map_err(|e| e.to_string())
        }),
        clock: clock.clone(),
    };
    let o = run_env(
        &[
            "price",
            &item("rare_ring"),
            "--league",
            "Standard",
            "--data-dir",
            &data_dir(),
            "--base-url",
            &mock.url(),
        ],
        "",
        &env,
    );
    assert_eq!(o.code, 4, "{}", o.err);
    let seen = clock.seen.lock().unwrap().clone();
    assert!(!seen.is_empty(), "the client waited for Retry-After");
    let v: Value = serde_json::from_str(&seen[0]).unwrap_or_else(|_| {
        panic!(
            "state file must exist when the wait begins, found {:?}",
            seen[0]
        )
    });
    let key = format!("{}|search", mock.url().trim_start_matches("http://"));
    let blocked = v["policies"][&key]["blocked_until"].as_u64();
    assert_eq!(
        blocked,
        Some(start + 30_000),
        "block on disk before sleeping: {v}"
    );
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn invalid_request_stop_holds_across_runs() {
    let mock = MockServer::start(|_, n| {
        MockResponse::json(400, &http("error_400.json"))
            .with_header("X-Rate-Limit-Policy", "trade-search-request-limit")
            .with_header("X-Rate-Limit-Rules", "Ip")
            .with_header("X-Rate-Limit-Ip", "8:10:60")
            .with_header("X-Rate-Limit-Ip-State", &format!("{}:10:0", n + 1))
    });
    let cache = tmp("invalid-runs");
    let args = [
        "price",
        &item("rare_ring"),
        "--league",
        "Standard",
        "--data-dir",
        &data_dir(),
        "--base-url",
        &mock.url(),
    ]
    .map(String::from);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    for _ in 0..3 {
        let o = run_net(&args, &cache);
        assert_eq!(o.code, 4, "{}", o.err);
    }
    let o = run_net(&args, &cache);
    assert_eq!(o.code, 4);
    assert!(o.err.contains("invalid"), "{}", o.err);
    assert_eq!(
        mock.requests().len(),
        3,
        "the fourth run is refused before sending"
    );
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn requested_modifier_without_a_filter_gets_a_note() {
    let cache = tmp("mods-note");
    let text = "Item Class: Rings\nRarity: Rare\nTest Name\nSapphire Ring\n--------\nItem Level: 80\n--------\n+30 to Spirit\n+52 to maximum Life\n";
    let (o, _) = run_guarded(
        &[
            "query",
            "-",
            "--league",
            "Standard",
            "--mods",
            "1,2",
            "--data-dir",
            &data_dir(),
        ],
        text,
        &cache,
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.err.contains("note") && o.err.contains("[1]"), "{}", o.err);
    let _ = std::fs::remove_dir_all(&cache);
}
