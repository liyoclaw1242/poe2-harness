//! Gates L1, L4, L5, L6, C1 (single User-Agent definition) and C13 (no cookie store).

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let rel = p
            .strip_prefix(root())
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if rel == "target"
            || rel == "data/generated"
            || rel == "local"
            // UI11: the icon build.rs draws; git-ignored, checked in l6 below
            || rel == "crates/appraiser-app/icons"
            || rel.starts_with(".git") && rel != ".gitattributes"
        {
            continue;
        }
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn files() -> Vec<PathBuf> {
    let mut v = Vec::new();
    walk(&root(), &mut v);
    v
}

fn rel(p: &Path) -> String {
    p.strip_prefix(root())
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_default()
}

fn looks_like_email(s: &str) -> Option<String> {
    let b = s.as_bytes();
    for (i, &c) in b.iter().enumerate() {
        if c != b'@' || i == 0 {
            continue;
        }
        let ok = |c: u8| c.is_ascii_alphanumeric() || b"._%+-".contains(&c);
        let mut s0 = i;
        while s0 > 0 && ok(b[s0 - 1]) {
            s0 -= 1;
        }
        let mut e = i + 1;
        while e < b.len() && (b[e].is_ascii_alphanumeric() || b[e] == b'.' || b[e] == b'-') {
            e += 1;
        }
        let domain = &s[i + 1..e];
        if s0 < i
            && domain.contains('.')
            && domain
                .rsplit('.')
                .next()
                .is_some_and(|t| t.len() >= 2 && t.chars().all(|c| c.is_ascii_alphabetic()))
        {
            return Some(s[s0..e].to_string());
        }
    }
    None
}

#[test]
fn l6_no_images_fonts_session_ids_or_emails() {
    let banned_ext = [
        "png", "jpg", "jpeg", "gif", "bmp", "ico", "webp", "svg", "tif", "tiff", "ttf", "otf",
        "woff", "woff2", "eot",
    ];
    let session = format!("{}{}", "POESE", "SSID");
    let cookie_hdr = format!("{}{}", "Cookie", ": ");
    let all = files();
    assert!(all.len() > 30);
    // UI11: the generated icon folder is ignored and nothing in it is committed
    let ignore = std::fs::read_to_string(root().join("../.gitignore")).unwrap_or_default();
    assert!(
        ignore
            .lines()
            .any(|l| l.trim() == "appraiser/crates/appraiser-app/icons/"),
        "icons folder not in .gitignore"
    );
    let listed = std::process::Command::new("git")
        .args(["ls-files", "crates/appraiser-app/icons"])
        .current_dir(root())
        .output()
        .unwrap();
    assert!(
        listed.status.success() && listed.stdout.is_empty(),
        "committed icons: {}",
        String::from_utf8_lossy(&listed.stdout)
    );
    for p in &all {
        let r = rel(p);
        let ext = p
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        assert!(
            !banned_ext.contains(&ext.as_str()),
            "image or font file {r}"
        );
        let text = String::from_utf8_lossy(&std::fs::read(p).unwrap()).into_owned();
        if text.contains(&session) {
            assert!(
                r == "crates/appraiser-cli/tests/hygiene.rs" || r == "README.md",
                "{session} in {r}"
            );
        }
        assert!(
            !text.contains(&cookie_hdr) || r.ends_with("hygiene.rs"),
            "Cookie header value in {r}"
        );
        assert!(
            looks_like_email(&text).is_none(),
            "e-mail address {:?} in {r}",
            looks_like_email(&text)
        );
    }
    let readme = read("README.md");
    let sentence = readme.lines().filter(|l| l.contains(&session)).count();
    assert_eq!(
        sentence, 1,
        "the README says once that {session} is not used"
    );
    assert!(
        readme.contains(&format!("never uses {session}"))
            || readme.contains(&format!("does not use {session}"))
    );
}

#[test]
fn l1_workspace_layout_and_gitignore() {
    let cargo = read("Cargo.toml");
    for c in [
        "appraiser-core",
        "appraiser-data",
        "appraiser-net",
        "appraiser-cli",
        "appraiser-datagen",
    ] {
        assert!(cargo.contains(&format!("crates/{c}")), "{c} in workspace");
        assert!(root().join("crates").join(c).join("Cargo.toml").is_file());
    }
    assert!(cargo.contains("rust-version") && cargo.contains("edition = \"2021\""));
    assert!(root().join("Cargo.lock").is_file());
    let gi = std::fs::read_to_string(root().join("../.gitignore")).unwrap();
    for l in [
        "appraiser/target/",
        "appraiser/data/generated/",
        "appraiser/local/",
    ] {
        assert!(
            gi.lines().any(|x| x.trim() == l),
            "root .gitignore lacks {l}"
        );
    }
}

#[test]
fn l4_notice_credits_pob_ggg_and_lists_dependencies() {
    let n = read("NOTICE.md");
    for s in [
        "Path of Building Community",
        "MIT",
        "TradeQueryRateLimiter.lua",
        "TradeSiteStats.lua",
        "Grinding Gear Games",
        "not affiliated",
    ] {
        assert!(n.contains(s), "NOTICE.md lacks {s:?}");
    }
    for dep in ["serde", "serde_json", "reqwest", "clap", "mlua"] {
        assert!(
            n.contains(&format!("`{dep}`")),
            "NOTICE.md lacks dependency {dep}"
        );
    }
    let d = read("deny.toml");
    for lic in [
        "MIT",
        "Apache-2.0",
        "BSD-2-Clause",
        "BSD-3-Clause",
        "ISC",
        "Zlib",
        "Unicode-3.0",
        "MPL-2.0",
    ] {
        assert!(d.contains(&format!("\"{lic}\"")), "deny.toml lacks {lic}");
    }
}

#[test]
fn l5_readme_states_scope_commands_network_and_non_affiliation() {
    let r = read("README.md");
    for s in [
        "Phase 1",
        "appraiser parse",
        "appraiser query",
        "appraiser link",
        "appraiser price",
        "appraiser leagues",
        "www.pathofexile.com",
        "anonymous",
        appraiser_net::USER_AGENT,
        "X-Rate-Limit",
        "Cloudflare",
        "not affiliated",
        "APPRAISER_HTTP_LOG",
    ] {
        assert!(r.contains(s), "README.md lacks {s:?}");
    }
}

#[test]
fn c1_user_agent_is_defined_once() {
    let needle = format!("{}{}", "poe2-harness", "-appraiser/");
    let mut hits = Vec::new();
    for p in files() {
        if p.extension().is_some_and(|e| e == "rs") {
            let t = std::fs::read_to_string(&p).unwrap();
            for _ in t.matches(&needle) {
                hits.push(rel(&p));
            }
        }
    }
    assert_eq!(
        hits,
        vec!["crates/appraiser-net/src/lib.rs"],
        "User-Agent defined once"
    );
    assert!(read("README.md").contains(appraiser_net::USER_AGENT));
}

#[test]
fn c13_no_cookie_store_anywhere() {
    let manifest = read("crates/appraiser-net/Cargo.toml");
    assert!(
        manifest.contains("reqwest") && !manifest.contains("cookies"),
        "reqwest without the cookies feature"
    );
    for p in files() {
        let r = rel(&p);
        if r.contains("/src/") && r.ends_with(".rs") {
            let t = std::fs::read_to_string(&p).unwrap().to_ascii_lowercase();
            assert!(
                !t.contains("set-cookie") && !t.contains("cookie_store"),
                "{r} touches cookies"
            );
        }
    }
    assert!(read("README.md").contains("no cookies"));
}

#[test]
fn z2_1_zh_tables_within_limits_and_cited() {
    use appraiser_core::lang::{ZH_CLASSES, ZH_TW};
    let s = &ZH_TW;
    let count = 2
        + s.rarities.len()
        + 3
        + 1
        + s.req_words.len()
        + s.data_keys.len()
        + s.header_words.len()
        + s.tier_labels.len()
        + s.unrevealed.len();
    // round 5 UD1: the two unrevealed-modifier lines bring the total to 51 of at most 60
    assert_eq!(count, 51, "client strings from Exiled Exchange 2");
    assert!(count <= 60, "{count} client strings from Exiled Exchange 2");
    assert!(ZH_CLASSES.len() <= 45);
    let n = read("NOTICE.md");
    assert!(
        n.contains("Exiled Exchange 2") && n.contains("cmn-Hant"),
        "NOTICE cites the zh source"
    );
    assert!(
        n.contains("data/filters"),
        "NOTICE names the class-name source"
    );
}

#[test]
fn g2_5_no_environment_variable_redirects_a_client() {
    let src = read("crates/appraiser-cli/src/lib.rs");
    assert!(
        src.contains("ninja_url") && src.contains("fn loopback_url"),
        "the hidden --ninja-url option follows the loopback rule"
    );
    let allowed = [
        "APPRAISER_HTTP_LOG_DEPTH",
        "APPRAISER_CACHE_DIR",
        "APPRAISER_DATA_DIR",
        "APPRAISER_HTTP_LOG",
        "LOCALAPPDATA",
        "HOME",
        "XDG_CACHE_HOME",
    ];
    for part in src.split("vars.get(\"").skip(1) {
        let key = part.split('"').next().unwrap();
        assert!(
            allowed.contains(&key),
            "unexpected environment variable {key}"
        );
    }
    for p in files() {
        let r = rel(&p);
        if r.contains("/src/") && r.ends_with(".rs") && !r.ends_with("main.rs") {
            // the one exception: the network kill switch, which can only refuse requests, never
            // redirect them (read once, by name, in the transport)
            let src = std::fs::read_to_string(&p).unwrap();
            let reads = src.matches("std::env::var").count();
            let kill = if r.ends_with("appraiser-net/src/transport.rs") {
                src.matches("std::env::var(NO_NETWORK_ENV)").count()
            } else {
                0
            };
            assert!(reads == kill && kill <= 1, "{r} reads the environment");
        }
    }
}

#[test]
fn ps2_pf2_readme_notes() {
    let r = read("README.md");
    assert!(
        r.contains("lower bound"),
        "PS2: pseudo totals are a lower bound"
    );
    assert!(r.contains("quality is not normalised"), "PF2");
    assert!(r.contains("poe.ninja"));
}

/// D4: the datagen program has no build script, no network dependency, and builds paths only
/// from its `--pob` and `--out` arguments.
#[test]
fn d4_datagen_has_no_build_script_network_or_outside_paths() {
    let dir = root().join("crates/appraiser-datagen");
    assert!(!dir.join("build.rs").exists(), "datagen has a build script");
    let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    for bad in [
        "reqwest",
        "ureq",
        "hyper",
        "appraiser-net",
        "tokio",
        "build =",
    ] {
        assert!(!manifest.contains(bad), "datagen manifest mentions {bad}");
    }
    let main = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
    let lib = std::fs::read_to_string(dir.join("src/lib.rs")).unwrap();
    for (name, src) in [("main.rs", &main), ("lib.rs", &lib)] {
        for bad in [
            "env::var",
            "home_dir",
            "temp_dir",
            "current_dir",
            "Command::new",
            "TcpStream",
            "UdpSocket",
        ] {
            assert!(!src.contains(bad), "{bad} in datagen {name}");
        }
    }
    // paths are made from the two arguments only
    assert_eq!(
        lib.matches("Path::new(").count() + lib.matches("PathBuf::from(").count(),
        0
    );
    let roots: Vec<&str> = main
        .lines()
        .filter(|l| l.contains("PathBuf::from") || l.contains("Path::new("))
        .collect();
    assert_eq!(roots.len(), 2, "{roots:?}");
    assert!(
        roots.iter().any(|l| l.contains("\"--pob\""))
            && roots.iter().any(|l| l.contains("\"--out\""))
    );
}

/// D6: LF on every checkout except the CRLF fixture; no tracked text file has a carriage return.
#[test]
fn d6_gitattributes_and_no_carriage_returns() {
    let attrs = std::fs::read_to_string(root().join(".gitattributes")).unwrap();
    let rules: Vec<&str> = attrs
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    assert_eq!(
        rules,
        [
            "* text=auto eol=lf",
            "tests/fixtures/items/crlf_and_note.txt -text"
        ]
    );
    // N1-1 (deliberate update): judge what is committed, the index side of `git ls-files --eol`
    let o = std::process::Command::new("git")
        .args(["ls-files", "--eol"])
        .current_dir(root())
        .output();
    match o {
        Ok(o) if o.status.success() && !o.stdout.is_empty() => {
            let text = String::from_utf8_lossy(&o.stdout);
            for l in text.lines() {
                // "i/lf    w/lf    attr/text=auto eol=lf \tpath"
                let (meta, file) = l.split_once('\t').unwrap_or((l, ""));
                if file == "tests/fixtures/items/crlf_and_note.txt" {
                    continue;
                }
                let index = meta.split_whitespace().next().unwrap_or("");
                assert!(
                    index == "i/lf" || index == "i/-text" || index == "i/none" || index == "i/",
                    "{file} is committed with {index}"
                );
            }
        }
        _ => {
            eprintln!("git or the repository is unavailable; scanning the files instead");
            let mut stack = vec![root()];
            while let Some(d) = stack.pop() {
                for e in std::fs::read_dir(&d).unwrap() {
                    let p = e.unwrap().path();
                    let r = rel(&p);
                    if r == "target" || r.starts_with(".git") || r == "data/generated" {
                        continue;
                    }
                    if p.is_dir() {
                        stack.push(p);
                    } else if r != "tests/fixtures/items/crlf_and_note.txt" {
                        let bytes = std::fs::read(&p).unwrap_or_default();
                        if !bytes.contains(&0) {
                            assert!(!bytes.contains(&b'\r'), "carriage return in {r}");
                        }
                    }
                }
            }
        }
    }
}
