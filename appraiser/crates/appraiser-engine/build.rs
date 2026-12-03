//! lua-utf8 (MIT, starwing/luautf8), the same C source the harness builds, compiled against the
//! headers of the LuaJIT that mlua-sys vendors and links.
//!
//! mlua-sys 0.14 no longer exports its include directory (`DEP_LUA_INCLUDE`), so the headers come
//! from the same `luajit-src` release, pinned to mlua-sys's version in Cargo.toml: it is built here
//! only for its include directory (nothing of that build is linked; mlua-sys links its own).

use std::path::PathBuf;

fn main() {
    // relative to this package (cargo runs build scripts there): the C `assert` macro embeds the
    // path as given, and no build-machine path may reach the shipped exe (release.py check)
    let src = PathBuf::from("../../../vendor/native/luautf8/lutf8lib.c");
    println!("cargo:rerun-if-changed={}", src.display());
    println!("cargo:rerun-if-changed=build.rs");
    if !src.is_file() {
        panic!(
            "{} is missing: clone starwing/luautf8 into vendor/native/luautf8 \
             (scripts/setup.sh, or the CI step that fetches it at its pin)",
            src.display()
        );
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR")).join("luajit-headers");
    let luajit = luajit_src::Build::new().out_dir(&out).build();
    cc::Build::new()
        .file(&src)
        .include(luajit.include_dir())
        .warnings(false)
        .compile("luautf8");
}
