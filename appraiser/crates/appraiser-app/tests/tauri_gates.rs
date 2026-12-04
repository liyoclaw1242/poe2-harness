//! The Tauri front end and bridge: UI2–UI9, UI11, UI13, and the limiter state shared with the
//! command line (gate edit 2026-12-01).

use appraiser_app::bridge;
use appraiser_app::{AppConfig, AppState, TransportFactory};
use appraiser_core::pack::{Meta, SCHEMA_VERSION};
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::{Clock, ReqwestTransport, SystemClock, Transport};
use appraiser_shell::fake::FakePlatform;
use appraiser_shell::settings::{self, Settings};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const L: &str = "Test League";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
fn ui_dir() -> PathBuf {
    crate_dir().join("ui")
}
fn fixtures() -> PathBuf {
    crate_dir().join("../../tests/fixtures")
}
fn item_text(name: &str) -> String {
    std::fs::read_to_string(fixtures().join("items").join(format!("{name}.txt"))).unwrap()
}
fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("tg-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn data_dir() -> PathBuf {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        let d = tmp("pack");
        appraiser_data::write_pack_full(
            &d,
            &appraiser_data::testpack::stats(),
            &appraiser_data::testpack::mods(),
            &appraiser_data::testpack::bases(),
            &[],
            &Meta {
                schema_version: SCHEMA_VERSION,
                pob_commit: "0".repeat(40),
                generated_at: "x".into(),
            },
        )
        .unwrap();
        d
    })
    .clone()
}

fn real_transport() -> TransportFactory {
    // loopback only: a test never reaches a real site, whatever base it was given
    struct LoopbackOnly(ReqwestTransport);
    impl Transport for LoopbackOnly {
        fn send(
            &self,
            req: &appraiser_net::transport::HttpRequest,
        ) -> Result<appraiser_net::transport::HttpResponse, appraiser_net::transport::TransportError>
        {
            if req.url.starts_with("http://127.0.0.1:") || req.url.starts_with("http://localhost:")
            {
                self.0.send(req)
            } else {
                Err(appraiser_net::transport::TransportError::Connect(format!(
                    "a test refused a request off loopback: {}",
                    req.url
                )))
            }
        }
    }
    Arc::new(|| {
        ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10))
            .map(|t| Box::new(LoopbackOnly(t)) as Box<dyn Transport>)
            .map_err(|e| e.to_string())
    })
}

fn app_in(name: &str, cache: &Path, trade: Option<String>, platform: FakePlatform) -> AppState {
    let settings_dir = tmp(&format!("{name}-settings"));
    let mut s = Settings::default();
    s.leagues.insert("intl".into(), L.into());
    settings::save(&settings_dir, &s).unwrap();
    AppState::new(
        AppConfig {
            settings_dir,
            cache_dir: Some(cache.to_path_buf()),
            data_dir: Some(data_dir()),
            transport: real_transport(),
            clock: Arc::new(SystemClock),
            trade_base: trade,
            ninja_base: None,
            release: Default::default(),
            engine: None,
        },
        Box::new(platform),
    )
}

fn app(name: &str) -> AppState {
    let cache = tmp(&format!("{name}-cache"));
    app_in(name, &cache, None, FakePlatform::default())
}

fn settle(a: &mut AppState) {
    let start = Instant::now();
    loop {
        a.tick();
        if a.idle() || start.elapsed() > Duration::from_secs(15) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    a.tick();
}

const HOSTILE: [&str; 2] = [
    "<script>alert(1)</script>",
    "\"><img src=x onerror=alert(1)>",
];

fn hostile_item(name: &str) -> String {
    appraiser_app::SELF_TEST_ITEM.replace("Self Test Loop", name)
}

#[path = "cp/mod.rs"]
mod cp_views;
#[path = "f1/mod.rs"]
mod f1_views;
#[path = "r2/mod.rs"]
mod r2_views;
#[path = "r3/mod.rs"]
mod r3_views;
#[path = "r4/mod.rs"]
mod r4_views;
#[path = "r5/mod.rs"]
mod r5_views;
#[path = "r6/mod.rs"]
mod r6_views;

/// Every fixture view the JavaScript tests read (F1: plus every flow in both languages).
fn export_views(dir: &Path) -> usize {
    let mut n = f1_views::export(dir)
        + r2_views::export(dir)
        + r3_views::export(dir)
        + r4_views::export(dir)
        + r5_views::export(dir)
        + r6_views::export(dir)
        + cp_views::export(dir);
    let mut write = |name: &str, v: Value| {
        std::fs::write(dir.join(format!("{name}.json")), v.to_string()).unwrap();
        n += 1;
    };
    for f in ["rare_ring", "magic_wand", "rare_body_armour", "jewel"] {
        let mut a = app(&format!("view-{f}"));
        if a.open_text(&item_text(f)).is_ok() {
            write(f, bridge::get_view(&a));
        }
    }
    let mut a = app("view-self");
    a.open_text(appraiser_app::SELF_TEST_ITEM).unwrap();
    write("self_test", bridge::get_view(&a));
    // the spirit spec (SP7, SP9): the spirit's view collapsed and as Details, both languages
    for lang in ["en", "zh-TW"] {
        for expanded in [false, true] {
            let name = format!(
                "spirit.{lang}.{}",
                if expanded { "details" } else { "bubble" }
            );
            let cache = tmp(&format!("{name}-cache"));
            let mut p = FakePlatform::with_game(appraiser_app::SELF_TEST_ITEM);
            p.spirit = true;
            let mut a = app_in(&name, &cache, None, p);
            bridge::set_settings(&mut a, json!({ "ui_language": lang })).unwrap();
            a.tick();
            a.hotkey_pressed();
            if expanded {
                bridge::act(&mut a, json!({"action": "spirit_details", "open": true})).unwrap();
            }
            write(&name, bridge::get_view(&a));
        }
    }
    for (i, h) in HOSTILE.iter().enumerate() {
        let mut a = app(&format!("view-hostile{i}"));
        a.open_text(&hostile_item(h)).unwrap();
        let mut v = bridge::get_view(&a);
        v["hostile"] = json!(h);
        write(&format!("hostile{i}"), v);
    }
    n
}

#[test]
fn ui2_node_tests_render_and_mount() {
    let dir = tmp("views");
    let n = export_views(&dir);
    assert!(n >= 5, "{n} views exported");
    // the tests live outside ui/ so frontendDist does not embed them
    let tests = crate_dir().join("ui-tests");
    assert!(!ui_dir().join("tests").exists(), "no tests inside ui/");
    assert!(tests.is_dir(), "missing {}", tests.display());
    // B9-1 (deliberate update): the files are listed here, sorted, and each is passed as its
    // own argument; no pattern is handed to Node (Node 20 has no glob support in --test)
    let mut files: Vec<PathBuf> = std::fs::read_dir(&tests)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".test.js"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no ui-tests/*.test.js found");
    let expected: usize = files
        .iter()
        .map(|f| read(f).matches("\ntest(").count())
        .sum();
    let o = std::process::Command::new("node")
        .arg("--test")
        .args(&files)
        .env("APPRAISER_UI_VIEWS", &dir)
        .current_dir(crate_dir())
        .output()
        .unwrap_or_else(|e| panic!("UI2 needs Node 20 or later on PATH (`node`): {e}"));
    assert!(
        o.status.success(),
        "node --test failed:\n{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("fail 0"), "{out}");
    let reported: usize = out
        .lines()
        .find_map(|l| {
            let l = l.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
            l.strip_prefix("tests ").and_then(|n| n.trim().parse().ok())
        })
        .unwrap_or(0);
    assert_eq!(reported, expected, "every listed file's tests ran:\n{out}");
}

fn ui_files() -> Vec<PathBuf> {
    let mut v = Vec::new();
    let mut stack = vec![ui_dir()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap_or_else(|e| panic!("{}: {e}", d.display())) {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                v.push(p);
            }
        }
    }
    v
}

#[test]
fn ui3_no_html_injection_forms_in_the_front_end() {
    let files = ui_files();
    for want in [
        "panel.html",
        "paste.html",
        "settings.html",
        "style.css",
        "render.js",
        "mount.js",
        "bridge.js",
    ] {
        assert!(ui_dir().join(want).is_file(), "missing ui/{want}");
    }
    let attr = regex_lite_on_attr();
    for p in files.iter() {
        let t = read(p);
        for bad in [
            "innerHTML",
            "outerHTML",
            "insertAdjacentHTML",
            "document.write",
            "eval(",
            "new Function",
        ] {
            assert!(!t.contains(bad), "{bad} in {}", p.display());
        }
        // setTimeout / setInterval with a string first argument
        for f in ["setTimeout(", "setInterval("] {
            for (i, _) in t.match_indices(f) {
                let rest = t[i + f.len()..].trim_start();
                assert!(
                    !rest.starts_with('"') && !rest.starts_with('\'') && !rest.starts_with('`'),
                    "{f} with a string in {}",
                    p.display()
                );
            }
        }
        if p.extension().is_some_and(|x| x == "html") {
            assert!(!attr(&t), "inline on…= attribute in {}", p.display());
        }
    }
    let mount = read(&ui_dir().join("mount.js"));
    assert!(mount.contains("createTextNode") || mount.contains("textContent"));
}

/// True when an HTML text has an inline event-handler attribute (` on<letters>=`).
fn regex_lite_on_attr() -> impl Fn(&str) -> bool {
    |t: &str| {
        let lower = t.to_ascii_lowercase();
        let b = lower.as_bytes();
        (0..b.len().saturating_sub(3)).any(|i| {
            b[i].is_ascii_whitespace() && b[i + 1] == b'o' && b[i + 2] == b'n' && {
                let mut j = i + 3;
                while j < b.len() && b[j].is_ascii_alphabetic() {
                    j += 1;
                }
                j > i + 3 && j < b.len() && b[j] == b'='
            }
        })
    }
}

fn conf() -> Value {
    serde_json::from_str(&read(&crate_dir().join("tauri.conf.json"))).unwrap()
}

#[test]
fn ui4_strict_content_security_policy() {
    let text = read(&crate_dir().join("tauri.conf.json"));
    let c = conf();
    assert_eq!(c["build"]["frontendDist"], "ui");
    assert!(c["build"].get("devUrl").is_none(), "no dev server");
    assert_eq!(c["app"]["withGlobalTauri"], true);
    assert!(!text.contains("dangerousDisableAssetCspModification"));
    for bad in ["unsafe-inline", "unsafe-eval", "https://"] {
        assert!(!text.contains(bad), "{bad} in tauri.conf.json");
    }
    let csp = c["app"]["security"]["csp"].as_str().expect("csp string");
    let dirs: HashMap<&str, Vec<&str>> = csp
        .split(';')
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(|d| {
            let mut it = d.split_whitespace();
            (it.next().unwrap(), it.collect())
        })
        .collect();
    let want: [(&str, &[&str]); 10] = [
        ("default-src", &["'none'"]),
        ("script-src", &["'self'"]),
        ("style-src", &["'self'"]),
        ("img-src", &["'self'", "data:"]),
        ("font-src", &["'none'"]),
        ("connect-src", &["ipc:", "http://ipc.localhost"]),
        ("object-src", &["'none'"]),
        ("base-uri", &["'none'"]),
        ("form-action", &["'none'"]),
        ("frame-src", &["'none'"]),
    ];
    for (k, v) in want {
        assert_eq!(dirs.get(k).map(Vec::as_slice), Some(v), "{k} in {csp}");
    }
    assert_eq!(dirs.len(), 10, "{csp}");
    for p in ui_files()
        .iter()
        .filter(|p| p.extension().is_some_and(|x| x == "html"))
    {
        let t = read(p).to_ascii_lowercase();
        assert!(!t.contains("<style"), "inline style in {}", p.display());
        assert!(!t.contains(" style="), "style attribute in {}", p.display());
        for (i, _) in t.match_indices("<script") {
            let tag = &t[i..i + t[i..].find('>').unwrap()];
            assert!(tag.contains(" src=\""), "inline script in {}", p.display());
            assert!(t[i..].contains("</script>"));
        }
        for attr in [" src=\"", " href=\""] {
            for (i, _) in t.match_indices(attr) {
                let v = &t[i + attr.len()..];
                let v = &v[..v.find('"').unwrap()];
                assert!(
                    !v.contains(':') && !v.starts_with('/') && !v.contains(".."),
                    "non-relative reference {v} in {}",
                    p.display()
                );
                assert!(ui_dir().join(v).is_file(), "{v} is not a file of ui/");
            }
        }
    }
}

#[test]
fn ui5_navigation_lock() {
    use appraiser_app::nav::navigation_allowed as ok;
    assert!(ok("tauri://localhost/panel.html"));
    assert!(ok("http://tauri.localhost/panel.html"));
    for bad in [
        "https://www.pathofexile.com/",
        "https://example.com/",
        "file:///C:/Windows/win.ini",
        "javascript:alert(1)",
        "http://tauri.localhost.example.com/",
        "tauri://localhost.evil/x",
        "http://ipc.localhost/",
        "data:text/html,x",
        // N4-1 (deliberate update): about:blank exactly, nothing else of about:, data: or blob:
        "about:blank#x",
        "about:blank?x",
        "about:srcdoc",
        "about:blank/x",
        "blob:tauri://localhost/1234",
        "data:,",
    ] {
        assert!(!ok(bad), "{bad} allowed");
    }
    assert!(ok("about:blank"), "N4-1");
    let main = read(&crate_dir().join("src/main.rs"));
    assert!(main.contains("on_navigation"), "navigation handler set");
    assert!(main.contains("on_new_window"), "new windows refused");
}

fn rs_sources() -> String {
    let mut s = String::new();
    for f in ["src/main.rs", "src/lib.rs", "src/bridge.rs"] {
        s.push_str(&read(&crate_dir().join(f)));
    }
    s
}

/// UI6, with C4-1 (deliberate update): exactly the nine commands of phase 4, and capabilities
/// that grant only app commands and event listening (C4-3 checks each window's list).
#[test]
fn ui6_exactly_the_commands_and_narrow_capabilities() {
    let names = [
        "get_view",
        "act",
        "paste_parse",
        "get_settings",
        "refresh_leagues",
        "set_settings",
        "get_log",
        "menu_action",
        "localhost",
        // F1-3 and the owner's background upload (deliberate update)
        "get_strings",
        "set_background",
    ];
    assert_eq!(bridge::COMMANDS[..], names[..]);
    let src = rs_sources();
    // item compare edit 1 (deliberate update): `paste_parse` is `#[tauri::command(async)]`, the
    // only command with an attribute argument
    let n = src.matches("#[tauri::command").count();
    assert_eq!(n, names.len(), "#[tauri::command count");
    assert_eq!(src.matches("#[tauri::command(async)]").count(), 1);
    let at = src.find("#[tauri::command(async)]").unwrap() + "#[tauri::command(async)]".len();
    // review item 6: an async fn whose wait runs on a blocking thread
    assert!(src[at..].trim_start().starts_with("async fn paste_parse("));
    assert!(
        src.contains("tauri::async_runtime::spawn_blocking(move || bridge::paste_parse_shared(")
    );
    let mut found = Vec::new();
    for (i, _) in src.match_indices("#[tauri::command") {
        let after = &src[i..];
        let f = after.find("fn ").unwrap();
        let name: String = after[f + 3..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        found.push(name);
    }
    found.sort();
    let mut want: Vec<String> = names.iter().map(|s| s.to_string()).collect();
    want.sort();
    assert_eq!(found, want);
    let h = src.find("generate_handler![").expect("handler list");
    let list = &src[h + 18..h + src[h..].find(']').unwrap()];
    let mut listed: Vec<String> = list
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    listed.sort();
    assert_eq!(listed, want);
    // bridge.js invokes only these, and is the only file touching the Tauri API
    let js = read(&ui_dir().join("bridge.js"));
    let mut invoked = Vec::new();
    for (i, _) in js.match_indices("invoke(\"") {
        let rest = &js[i + 8..];
        invoked.push(rest[..rest.find('"').unwrap()].to_string());
    }
    assert!(!invoked.is_empty());
    for c in &invoked {
        assert!(names.contains(&c.as_str()), "bridge.js invokes {c}");
    }
    for p in ui_files() {
        if p.file_name().unwrap() != "bridge.js" {
            assert!(
                !read(&p).contains("__TAURI__"),
                "{} uses Tauri",
                p.display()
            );
        }
    }
    let mut granted = std::collections::HashSet::new();
    for e in std::fs::read_dir(crate_dir().join("capabilities")).unwrap() {
        let text = read(&e.unwrap().path());
        let cap: Value = serde_json::from_str(&text).unwrap();
        assert!(cap.get("remote").is_none(), "no remote IPC access");
        for p in cap["permissions"].as_array().unwrap() {
            let p = p.as_str().unwrap();
            let app_cmd = p
                .strip_prefix("allow-")
                .is_some_and(|c| names.contains(&c.replace('-', "_").as_str()));
            assert!(
                app_cmd || p.starts_with("core:event:"),
                "permission {p} is neither an app command nor event listening"
            );
            granted.insert(p.to_string());
        }
        for bad in [
            "shell",
            "fs:",
            "http",
            "dialog",
            "opener",
            "clipboard",
            "global-shortcut",
            "process",
        ] {
            assert!(!text.contains(bad), "{bad} in capability");
        }
    }
    for c in names {
        let id = format!("allow-{}", c.replace('_', "-"));
        assert!(granted.contains(&id), "{id} granted somewhere");
    }
    let build = read(&crate_dir().join("build.rs"));
    for c in names {
        assert!(
            build.contains(&format!("\"{c}\"")),
            "build.rs app manifest lists {c}"
        );
    }
}

#[test]
fn ui7_commands_treat_the_page_as_untrusted() {
    let p = FakePlatform::default();
    let cache = tmp("ui7-cache");
    let mut a = app_in("ui7", &cache, Some("http://127.0.0.1:9".into()), p);
    bridge::paste_parse(&mut a, item_text("rare_ring")).unwrap();
    let v = bridge::get_view(&a);
    let rows = v["rows"].as_array().unwrap().clone();
    assert!(!rows.is_empty());
    let last = rows
        .iter()
        .map(|r| r["index"].as_u64().unwrap())
        .max()
        .unwrap();
    for bad in [
        json!({"action": "toggle", "index": last + 1}),
        json!({"action": "toggle", "index": 0}),
        json!({"action": "toggle"}),
        json!({"action": "set_bound", "index": last + 5, "min": 1.0, "max": null}),
        json!({"action": "set_bound", "index": 1, "min": "1", "max": null}),
        json!({"action": "open", "url": "https://example.com/"}),
        json!({"action": "trade", "url": "https://example.com/"}),
        json!({"action": "search", "league": "Other"}),
        json!({"action": "report", "body": "x"}),
        json!({"toggle": {"index": 1}}),
        json!("search"),
        json!(null),
    ] {
        assert!(bridge::act(&mut a, bad.clone()).is_err(), "{bad} accepted");
    }
    // a number that is not finite never reaches the model
    let huge: Value =
        serde_json::from_str(r#"{"action":"set_bound","index":1,"min":1e308,"max":null}"#).unwrap();
    let _ = bridge::act(&mut a, huge);
    let first = rows[0]["index"].as_u64().unwrap();
    let before = rows[0]["checked"].as_bool().unwrap();
    let v = bridge::act(&mut a, json!({"action": "toggle", "index": first})).unwrap();
    let row = v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["index"].as_u64() == Some(first))
        .unwrap()
        .clone();
    assert_eq!(
        row["checked"].as_bool().unwrap(),
        !before,
        "UI8: the view follows"
    );
    let v = bridge::act(
        &mut a,
        json!({"action": "set_bound", "index": first, "min": 3.0, "max": null}),
    )
    .unwrap();
    let row = v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["index"].as_u64() == Some(first))
        .unwrap()
        .clone();
    assert_eq!(row["min"], json!(3.0));
    // paste size limit
    let big = "x".repeat(bridge::MAX_PASTE + 1);
    assert!(bridge::paste_parse(&mut a, big).is_err());
    assert!(bridge::paste_parse(&mut a, "not an item".into()).is_err());
    // no request from any of this
    assert_eq!(a.requests_sent(), 0);
    // settings view: values and the path, nothing private
    let s = bridge::get_settings(&a);
    assert!(
        s["path"].as_str().unwrap().ends_with("settings.json"),
        "{s}"
    );
    assert_eq!(s["values"]["realm"], "intl");
}

#[test]
fn ui7_trade_and_report_urls_are_built_in_rust() {
    let cache = tmp("ui7b-cache");
    let mut a = app_in("ui7b", &cache, None, FakePlatform::default());
    bridge::paste_parse(&mut a, item_text("rare_ring")).unwrap();
    let link = bridge::get_view(&a)["trade_link"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(link.starts_with("https://www.pathofexile.com/trade2/search/poe2/"));
    bridge::act(&mut a, json!({"action": "trade"})).unwrap();
    bridge::act(&mut a, json!({"action": "report"})).unwrap();
    let opened = a.opened_urls();
    assert_eq!(opened.len(), 2, "{opened:?}");
    assert_eq!(opened[0], link);
    assert!(opened[1].starts_with("https://github.com/liyoclaw1242/poe2-harness/issues/new?"));
    let v = bridge::act(&mut a, json!({"action": "close"})).unwrap();
    assert_eq!(v["open"], false);
}

#[test]
fn ui9_window_definitions() {
    use appraiser_app::winspec::window_defs;
    let defs = window_defs();
    let labels: Vec<&str> = defs.iter().map(|d| d.label).collect();
    // phase 4 adds the menu and the log window; their flags are checked in phase4_app.rs
    assert_eq!(labels, ["panel", "paste", "settings", "log", "menu"]);
    let defs = &defs[..4];
    let panel = &defs[0];
    assert_eq!(panel.url, "panel.html");
    assert!(!panel.decorations && panel.always_on_top && panel.skip_taskbar);
    assert!(!panel.visible && !panel.focused && !panel.focusable);
    for d in &defs[1..] {
        assert!(d.decorations && d.focusable && !d.always_on_top, "{d:?}");
        assert_eq!(d.url, format!("{}.html", d.label));
        assert!(ui_dir().join(d.url).is_file());
    }
    let main = read(&crate_dir().join("src/main.rs"));
    assert!(
        main.contains("window_defs()"),
        "windows are built from the data"
    );
    assert!(
        main.contains("make_panel_window"),
        "WS_EX_NOACTIVATE on Windows"
    );
}

#[test]
fn ui11_icon_drawn_in_code_and_never_committed() {
    let px = appraiser_app::icon::icon_rgba(32);
    assert_eq!(px.len(), 32 * 32 * 4);
    let opaque = px.chunks(4).filter(|p| p[3] > 0).count();
    assert!(opaque > 200 && opaque < 1024, "{opaque} opaque pixels");
    let build = read(&crate_dir().join("build.rs"));
    assert!(
        build.contains("src/icon.rs"),
        "build.rs shares the drawing file"
    );
    assert!(build.contains("icon.png") && build.contains("icon.ico"));
    let icons = crate_dir().join("icons");
    assert!(icons.join("icon.png").is_file() && icons.join("icon.ico").is_file());
    let root = crate_dir().join("../../..");
    let ignore = read(&root.join(".gitignore"));
    assert!(
        ignore
            .lines()
            .any(|l| l.trim() == "appraiser/crates/appraiser-app/icons/"),
        "icons folder ignored"
    );
    let o = std::process::Command::new("git")
        .args(["ls-files", "appraiser/crates/appraiser-app/icons"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(o.status.success());
    assert!(
        o.stdout.is_empty(),
        "committed icons: {}",
        String::from_utf8_lossy(&o.stdout)
    );
}

#[test]
fn ui13_self_test_runs_the_commands_without_a_window() {
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_appraiser-tray"))
        .arg("--self-test")
        // X2: self-test.txt goes to a temporary settings folder, never the real one
        .env("HOME", x2_home("ui13"))
        .env("APPDATA", x2_home("ui13"))
        .env("XDG_CONFIG_HOME", x2_home("ui13"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("self-test ok"), "{out}");
    assert!(out.contains("get_view") && out.contains("act"), "{out}");
    assert!(!out.contains("frames"), "no egui frames any more: {out}");
}

#[test]
fn tc1_lock_file_has_no_egui() {
    let lock = read(&crate_dir().join("../../Cargo.lock"));
    for bad in ["name = \"egui\"", "name = \"eframe\"", "name = \"epaint\""] {
        assert!(!lock.contains(bad), "{bad} in Cargo.lock");
    }
    assert!(lock.contains("name = \"tauri\""));
    assert!(!lock.contains("name = \"tauri-plugin-"), "no Tauri plugin");
    assert!(
        !crate_dir().join("../appraiser-ui").exists(),
        "appraiser-ui removed"
    );
    assert!(!crate_dir().join("package.json").exists());
    assert!(!ui_dir().join("package.json").exists());
    assert!(!ui_dir().join("node_modules").exists());
}

/// A rate-limit block set by the command line is seen by the tray, and the other way round.
#[test]
fn shared_limiter_state_between_cli_and_tray() {
    let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let h = hits.clone();
    let blocked = MockServer::start(move |_, _| {
        h.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        MockResponse::json(429, "{}").with_header("Retry-After", "600")
    });
    // 1. the command line hits a 429 with a ten-minute Retry-After
    let cache = tmp("shared-cache");
    let mut vars = HashMap::new();
    vars.insert(
        "APPRAISER_CACHE_DIR".to_string(),
        cache.to_string_lossy().into_owned(),
    );
    let env = appraiser_cli::Env {
        vars,
        transport: Box::new(|| {
            ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10))
                .map(|t| Box::new(t) as Box<dyn Transport>)
                .map_err(|e| e.to_string())
        }),
        clock: Arc::new(SystemClock),
    };
    let argv: Vec<String> = [
        "appraiser",
        "price",
        "-",
        "--league",
        L,
        "--data-dir",
        &data_dir().to_string_lossy(),
        "--source",
        "trade",
        "--base-url",
        &blocked.url(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let text = item_text("rare_ring");
    let _ = appraiser_cli::run(&argv, &mut text.as_bytes(), &mut out, &mut err, &env);
    let after_cli = hits.load(std::sync::atomic::Ordering::SeqCst);
    assert!(after_cli >= 1, "{}", String::from_utf8_lossy(&err));
    // 2. the tray, same cache folder, same host: sends nothing
    let mut a = app_in(
        "shared",
        &cache,
        Some(blocked.url()),
        FakePlatform::default(),
    );
    a.open_text(&text).unwrap();
    let _ = bridge::act(&mut a, json!({"action": "search"}));
    settle(&mut a);
    assert_eq!(
        hits.load(std::sync::atomic::Ordering::SeqCst),
        after_cli,
        "the tray sent a request during the command line's block"
    );
    // 3. the other way: a block the tray records is on disk where the command line reads it
    let blocked2 =
        MockServer::start(|_, _| MockResponse::json(429, "{}").with_header("Retry-After", "600"));
    let cache2 = tmp("shared-cache2");
    let mut b = app_in(
        "shared2",
        &cache2,
        Some(blocked2.url()),
        FakePlatform::default(),
    );
    b.open_text(&text).unwrap();
    let _ = bridge::act(&mut b, json!({"action": "search"}));
    settle(&mut b);
    assert_eq!(blocked2.requests().len(), 1);
    let state: Value =
        serde_json::from_str(&read(&cache2.join("limiter.json"))).expect("shared limiter.json");
    let now = SystemClock.now_ms();
    let host = blocked2.url().trim_start_matches("http://").to_string();
    let blocked_here =
        state["policies"].as_object().unwrap().iter().any(|(k, p)| {
            k.starts_with(&host) && p["blocked_until"].as_u64().is_some_and(|b| b > now)
        });
    assert!(blocked_here, "tray block not in the shared file: {state}");
}

/// X2: a fresh temporary home for a `--self-test` run.
fn x2_home(name: &str) -> std::path::PathBuf {
    let d = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("x2-{name}"));
    let _ = std::fs::create_dir_all(&d);
    d
}
