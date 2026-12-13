//! Round (s) VR1–VR3, RL4–RL6, PD2, PD4, PD5: the command line's version, the release files and
//! the release script's offline checks (`release/release.py`, Python standard library only).

use std::path::{Path, PathBuf};
use std::process::Command;

fn ws() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    let p = ws().join(rel);
    // a Windows checkout may turn line ends into CRLF
    std::fs::read_to_string(&p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        .replace("\r\n", "\n")
}

fn workspace_version() -> String {
    let t = read("Cargo.toml");
    let at = t.find("[workspace.package]").unwrap();
    let line = t[at..].lines().find(|l| l.starts_with("version")).unwrap();
    line.split('"').nth(1).unwrap().to_string()
}

/// `python3`, or `python` where that is the name (Windows runners).
fn python() -> Command {
    for name in ["python3", "python"] {
        if Command::new(name)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return Command::new(name);
        }
    }
    panic!("round (s) needs Python 3 on PATH for release/release.py");
}

fn script(args: &[&str]) -> std::process::Output {
    python()
        .arg(ws().join("release/release.py"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn vr1_the_cli_prints_the_workspace_version() {
    let o = Command::new(env!("CARGO_BIN_EXE_appraiser"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(o.status.success());
    assert_eq!(
        String::from_utf8_lossy(&o.stdout).trim(),
        format!("appraiser {}", workspace_version())
    );
}

#[test]
fn vr2_the_release_script_refuses_a_tag_of_another_version() {
    let v = workspace_version();
    let ok = script(&["tag-check", "--tag", &format!("appraiser-v{v}")]);
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let ok = script(&["tag-check", "--tag", &format!("refs/tags/appraiser-v{v}")]);
    assert!(ok.status.success());
    for bad in [
        "appraiser-v9.9.9",
        &format!("v{v}"),
        &format!("appraiser-v{v}-rc.1"),
    ] {
        let o = script(&["tag-check", "--tag", bad]);
        assert!(!o.status.success(), "{bad} accepted");
    }
}

#[test]
fn vr3_changelog_entry_chinese_first_and_the_notes_are_that_entry() {
    // version-independent: the current version's entry, whatever its wording
    let v = workspace_version();
    let c = read("CHANGELOG.md");
    let at = c
        .find(&format!("\n## {v}\n"))
        .expect("an entry for the version");
    let body = &c[at + format!("\n## {v}\n").len()..];
    let body = body[..body.find("\n## ").unwrap_or(body.len())].trim();
    let cjk = |p: &str| p.chars().any(|ch| ('\u{4e00}'..='\u{9fff}').contains(&ch));
    let paras: Vec<&str> = body
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    assert!(cjk(paras[0]), "Chinese first: {}", paras[0]);
    let en = paras.iter().position(|p| !cjk(p)).expect("English");
    assert!(en > 0, "Chinese first");
    let o = script(&["notes"]);
    assert!(o.status.success());
    let notes = String::from_utf8_lossy(&o.stdout);
    assert_eq!(notes.trim(), body, "the notes are that entry");
    assert!(!notes.contains(&format!("## {v}")));
}

#[test]
fn pd2_pd4_pd5_readme_and_privacy() {
    let r = read("release/README.txt");
    let zh = r.find("【執行】").unwrap();
    let en = r.find("[Running]").unwrap();
    assert!(zh < en, "Chinese first");
    for s in [
        "SmartScreen",
        "Microsoft Edge WebView2 Runtime",
        "%APPDATA%\\poe2-harness-appraiser",
        "%LOCALAPPDATA%\\poe2-harness-appraiser",
        "www.pathofexile.com",
        "pathofexile.tw",
        "poe.ninja",
        "api.github.com",
        "PRIVACY.md",
        "SHA256SUMS.txt",
        "Uninstalling",
        "解除安裝",
        "Older zips stay on the releases page",
    ] {
        assert!(r.contains(s), "README.txt lacks {s:?}");
    }
    // PD2: only Microsoft's page is named, no link to anything
    assert!(
        !r.contains("http://") && !r.contains("https://"),
        "no links"
    );
    let p = read("PRIVACY.md");
    assert!(p.find("## 繁體中文").unwrap() < p.find("## English").unwrap());
    for s in [
        "api.github.com",
        "poe.ninja",
        "no telemetry",
        "uses no cookies",
        "never sends account data",
        "Check for updates automatically",
    ] {
        assert!(p.contains(s), "PRIVACY.md lacks {s:?}");
    }
}

/// RL4, RL6 offline: a zip assembled from stand-in files lists exactly the allowed set; an extra
/// entry, a build-machine path or a meta file off the pin fails the check.
#[test]
fn rl4_rl6_the_zip_check_on_a_stand_in_zip() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("rs-zip");
    let _ = std::fs::remove_dir_all(&dir);
    let bin = dir.join("bin");
    let data = dir.join("data");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    let pin = "76a451c47424c483ed5efb1e90d8ce1db524119a";
    for e in ["appraiser-tray.exe", "appraiser.exe"] {
        std::fs::write(bin.join(e), b"MZ stand-in").unwrap();
    }
    for f in ["bases.json", "mods.json", "stats.json", "uniques.json"] {
        std::fs::write(data.join(f), "[]").unwrap();
    }
    let meta = |commit: &str| {
        format!(
            r#"{{"generated_at":"x","pob_commit":"{commit}","schema_version":{}}}"#,
            appraiser_core::pack::SCHEMA_VERSION
        )
    };
    std::fs::write(data.join("meta.json"), meta(pin)).unwrap();
    // appraiser engine phase 1: a stand-in payload (the files `check` requires)
    let engine = dir.join("engine");
    for f in [
        "manifest.xml",
        "harness/pob_headless.lua",
        "harness/rpc.lua",
        "src/HeadlessWrapper.lua",
        "src/Launch.lua",
        "src/Modules/Common.lua",
        "runtime/lua/dkjson.lua",
        "runtime/lua/xml.lua",
    ] {
        let p = engine.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "-- stand-in\n").unwrap();
    }
    let notices = dir.join("NOTICES.txt");
    std::fs::write(&notices, "notices\n").unwrap();
    let out = dir.join("dist");
    let assemble = |out: &Path| {
        let o = script(&[
            "assemble",
            "--bin-dir",
            bin.to_str().unwrap(),
            "--exe-suffix",
            ".exe",
            "--platform",
            "windows-x64",
            "--data",
            data.to_str().unwrap(),
            "--engine",
            engine.to_str().unwrap(),
            "--notices",
            notices.to_str().unwrap(),
            "--out-dir",
            out.to_str().unwrap(),
        ]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        PathBuf::from(String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let zip = assemble(&out);
    let check = |zip: &Path| {
        script(&[
            "check",
            "--zip",
            zip.to_str().unwrap(),
            "--exe-suffix",
            ".exe",
            "--pob-commit",
            pin,
        ])
    };
    let o = check(&zip);
    let listing = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success(),
        "{listing}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = workspace_version();
    for e in [
        "appraiser-tray.exe",
        "appraiser.exe",
        "README.txt",
        "CHANGELOG.md",
        "LICENSE",
        "PRIVACY.md",
        "THIRD-PARTY-NOTICES.txt",
        "data/meta.json",
        // 0.4.1 R11: the zh unique name table ships in data/
        "data/unique_names_zh_tw.json",
        "engine/manifest.xml",
        "engine/harness/rpc.lua",
        "engine/runtime/lua/dkjson.lua",
    ] {
        assert!(
            listing.contains(&format!("appraiser-{v}-windows-x64/{e}")),
            "{e} in {listing}"
        );
    }
    // engine entries outside the payload rules fail the check (the LGPL base64.lua, tree art,
    // src/Export), and so does a payload without its required files
    for (extra, why) in [
        ("engine/runtime/lua/base64.lua", "allow-list"),
        ("engine/runtime/lua/socket.lua", "allow-list"),
        ("engine/src/TreeData/0_4/skills.png", "not .lua/.txt/.json"),
        ("engine/src/Export/Main.lua", "src/Export"),
        ("engine/src/TreeData/0_4/tree.json", "tree.json"),
    ] {
        let zip = assemble(&out);
        let name = format!("appraiser-{v}-windows-x64/{extra}");
        let add = std::process::Command::new("python3")
            .args([
                "-I",
                "-c",
                "import sys, zipfile; zipfile.ZipFile(sys.argv[1], 'a').writestr(sys.argv[2], 'x')",
                zip.to_str().unwrap(),
                &name,
            ])
            .status()
            .unwrap();
        assert!(add.success());
        let o = check(&zip);
        assert!(!o.status.success(), "{extra} passed");
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(err.contains(why), "{extra}: {err}");
    }
    std::fs::remove_file(engine.join("runtime/lua/xml.lua")).unwrap();
    let zip = assemble(&out);
    let o = check(&zip);
    assert!(!o.status.success(), "a payload without xml.lua passed");
    assert!(String::from_utf8_lossy(&o.stderr).contains("missing engine entries"));
    std::fs::write(engine.join("runtime/lua/xml.lua"), "-- stand-in\n").unwrap();
    // assemble itself refuses a payload file outside the rules
    std::fs::write(engine.join("runtime/lua/base64.lua"), "x").unwrap();
    let o = script(&[
        "assemble",
        "--bin-dir",
        bin.to_str().unwrap(),
        "--exe-suffix",
        ".exe",
        "--platform",
        "windows-x64",
        "--data",
        data.to_str().unwrap(),
        "--engine",
        engine.to_str().unwrap(),
        "--notices",
        notices.to_str().unwrap(),
        "--out-dir",
        out.to_str().unwrap(),
    ]);
    assert!(!o.status.success(), "assemble took base64.lua");
    std::fs::remove_file(engine.join("runtime/lua/base64.lua")).unwrap();
    // a build-machine path in an exe fails, in UTF-8 and in UTF-16
    let home = format!("{}{}", "C:\\Users", "\\someone\\.cargo");
    let utf16: Vec<u8> = home.encode_utf16().flat_map(u16::to_le_bytes).collect();
    for bytes in [home.as_bytes().to_vec(), utf16] {
        std::fs::write(bin.join("appraiser.exe"), &bytes).unwrap();
        let zip = assemble(&out);
        assert!(!check(&zip).status.success(), "a path in the exe passed");
    }
    // every forbidden prefix fails, not only the user folder
    for prefix in ["D:\\a\\", "/Users/", "/home/"] {
        std::fs::write(bin.join("appraiser.exe"), format!("x{prefix}runner/x")).unwrap();
        let zip = assemble(&out);
        assert!(!check(&zip).status.success(), "{prefix} passed");
    }
    std::fs::write(bin.join("appraiser.exe"), b"MZ stand-in").unwrap();
    // an entry outside the allow-list fails, and so does an unsafe name
    for extra in [
        format!("appraiser-{}-windows-x64/extra.pdb", workspace_version()),
        "../evil.txt".to_string(),
    ] {
        let zip = assemble(&out);
        let add = std::process::Command::new("python3")
            .args([
                "-I",
                "-c",
                "import sys, zipfile; zipfile.ZipFile(sys.argv[1], 'a').writestr(sys.argv[2], 'x')",
                zip.to_str().unwrap(),
                &extra,
            ])
            .status()
            .unwrap();
        assert!(add.success());
        let o = check(&zip);
        assert!(!o.status.success(), "{extra} passed");
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(err.contains("unexpected entries"), "{err}");
    }
    // a meta file off the pin fails
    std::fs::write(data.join("meta.json"), meta(&"0".repeat(40))).unwrap();
    let zip = assemble(&out);
    assert!(!check(&zip).status.success(), "meta off the pin passed");
    std::fs::write(data.join("meta.json"), meta(pin)).unwrap();
    // checksums
    let zip = assemble(&out);
    let o = script(&["sums", "--dir", out.to_str().unwrap()]);
    assert!(o.status.success());
    let sums = std::fs::read_to_string(out.join("SHA256SUMS.txt")).unwrap();
    assert!(sums.ends_with(&format!(
        "  {}\n",
        zip.file_name().unwrap().to_string_lossy()
    )));
}
