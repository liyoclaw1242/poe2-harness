//! CR1 (dependency rules), CR2 (unsafe only in appraiser-win), SH6 (no clipboard logging),
//! WN3 (forbidden APIs), CI1 (workflow file).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

fn crate_sources(name: &str) -> Vec<(PathBuf, String)> {
    let mut v = Vec::new();
    rs_files(&root().join("crates").join(name).join("src"), &mut v);
    v.into_iter()
        .map(|p| {
            let t = std::fs::read_to_string(&p).unwrap();
            (p, t)
        })
        .collect()
}

/// Normal-dependency closure of a workspace crate on every target, from `cargo tree` (offline).
fn closure(name: &str) -> HashSet<String> {
    let out = std::process::Command::new(env!("CARGO"))
        .args([
            "tree",
            "-p",
            name,
            "-e",
            "normal",
            "--target",
            "all",
            "--offline",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])
        .current_dir(root())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .skip(1)
        .filter_map(|l| l.split_whitespace().next().map(str::to_string))
        .collect()
}

#[test]
fn cr1_dependency_rules() {
    let shell = closure("appraiser-shell");
    for bad in ["tauri", "wry", "windows", "reqwest", "egui", "eframe"] {
        assert!(!shell.contains(bad), "appraiser-shell depends on {bad}");
    }
    let win = closure("appraiser-win");
    for bad in ["tauri", "reqwest"] {
        assert!(!win.contains(bad), "appraiser-win depends on {bad}");
    }
    assert!(
        !root().join("crates/appraiser-ui").exists(),
        "the crate appraiser-ui no longer exists"
    );
    assert!(closure("appraiser-app").contains("tauri"));
    let core = closure("appraiser-core");
    for bad in ["reqwest", "tokio", "mlua", "ureq", "hyper", "egui"] {
        assert!(!core.contains(bad), "appraiser-core depends on {bad}");
    }
    let cli = closure("appraiser-cli");
    for bad in ["appraiser-shell", "appraiser-win", "appraiser-app"] {
        assert!(!cli.contains(bad), "the CLI depends on {bad}");
    }
    assert!(
        closure("appraiser-win").contains("windows"),
        "the Windows crate uses the windows bindings"
    );
}

#[test]
fn cr2_unsafe_only_in_appraiser_win_each_with_a_contract_comment() {
    for name in [
        "appraiser-core",
        "appraiser-data",
        "appraiser-net",
        "appraiser-cli",
        "appraiser-datagen",
        "appraiser-shell",
        "appraiser-app",
    ] {
        for (p, t) in crate_sources(name) {
            assert!(!t.contains("unsafe"), "unsafe in {}", p.display());
        }
    }
    let win = crate_sources("appraiser-win");
    assert!(
        win.iter().any(|(_, t)| t.contains("unsafe")),
        "the Windows crate has its unsafe calls"
    );
    for (p, t) in win {
        let lines: Vec<&str> = t.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if l.contains("unsafe {") {
                let above = &lines[i.saturating_sub(3)..i];
                assert!(
                    above
                        .iter()
                        .any(|a| a.trim_start().starts_with("// SAFETY:")),
                    "{}:{} has no SAFETY comment",
                    p.display(),
                    i + 1
                );
            }
        }
    }
}

#[test]
fn sh6_clipboard_text_is_never_logged() {
    let capture =
        std::fs::read_to_string(root().join("crates/appraiser-shell/src/capture.rs")).unwrap();
    assert!(
        capture.contains("write_clipboard_text(") && capture.contains("remember_clipboard("),
        "the capture remembers and puts back the text"
    );
    for name in ["appraiser-shell", "appraiser-app", "appraiser-win"] {
        for (p, t) in crate_sources(name) {
            for (i, l) in t.lines().enumerate() {
                let log = ["println!", "eprintln!", "log::", "write!", "writeln!"]
                    .iter()
                    .any(|m| l.contains(m));
                let clip = ["clipboard", "remembered", "previous_text", "copied"]
                    .iter()
                    .any(|w| l.to_ascii_lowercase().contains(w));
                assert!(
                    !(log && clip),
                    "{}:{} logs clipboard content: {l}",
                    p.display(),
                    i + 1
                );
            }
        }
    }
}

#[test]
fn wn3_no_game_memory_screen_or_file_access() {
    let banned = [
        "ReadProcessMemory",
        "WriteProcessMemory",
        "VirtualAllocEx",
        "CreateRemoteThread",
        "SetWindowsHookEx",
        "NtQuery",
        "DebugActiveProcess",
        "PROCESS_ALL_ACCESS",
        "PROCESS_VM_",
        "BitBlt",
        "PrintWindow",
        "Windows.Graphics.Capture",
        "Graphics_Capture",
        "Grinding Gear Games",
        "Content.ggpk",
        "Bundles2",
    ];
    let win = crate_sources("appraiser-win");
    let all: String = win.iter().map(|(_, t)| t.as_str()).collect();
    for api in [
        "SendInput",
        "GetClipboardSequenceNumber",
        "RegisterHotKey",
        "QueryFullProcessImageNameW",
        "PROCESS_QUERY_LIMITED_INFORMATION",
        "ShellExecuteW",
    ] {
        assert!(all.contains(api), "WN2 API {api} implemented");
    }
    // the Remnant pricing spec (review edit 7): the screen is copied in exactly one module,
    // `screen.rs` (BitBlt of the screen DC, once per press of the reward key); every other ban
    // holds there too, and BitBlt nowhere else
    let mut capture_modules = Vec::new();
    for (p, t) in win {
        let screen = p.file_name().is_some_and(|f| f == "screen.rs");
        if t.contains("BitBlt") {
            capture_modules.push(p.clone());
        }
        for b in banned {
            if screen && b == "BitBlt" {
                continue;
            }
            assert!(!t.contains(b), "{} uses {b}", p.display());
        }
        assert!(
            !t.contains("PathOfExile"),
            "{}: game names only through the shell constants",
            p.display()
        );
    }
    assert_eq!(
        capture_modules.len(),
        1,
        "one capture module: {capture_modules:?}"
    );
    assert!(capture_modules[0].ends_with("src/screen.rs"));
}

#[test]
fn ci1_workflow_permissions_no_secrets_pinned_actions() {
    let p = root().join("../.github/workflows/appraiser.yml");
    let t = std::fs::read_to_string(&p).expect("workflow file");
    assert!(t.contains("permissions:") && t.contains("contents: read"));
    assert!(!t.contains("secrets."), "no secrets");
    assert!(t.contains("appraiser/**"));
    assert!(t.contains("windows-latest") && t.contains("macos-latest"));
    assert!(t.contains("--self-test"));
    assert!(!t.contains("upload-artifact") && !t.contains("actions/cache"));
    let uses: Vec<&str> = t
        .lines()
        .filter_map(|l| {
            l.trim()
                .strip_prefix("- uses:")
                .or_else(|| l.trim().strip_prefix("uses:"))
        })
        .collect();
    assert!(!uses.is_empty());
    for u in uses {
        let at = u
            .trim()
            .split('@')
            .nth(1)
            .unwrap_or("")
            .split_whitespace()
            .next()
            .unwrap_or("");
        assert!(
            at.len() == 40 && at.chars().all(|c| c.is_ascii_hexdigit()),
            "not pinned to a commit: {u}"
        );
    }
}
