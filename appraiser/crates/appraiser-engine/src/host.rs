//! The LuaJIT host: a Lua state with the libraries and native modules PoB needs, then the shared
//! harness Lua (`pob_headless.lua` + `rpc.lua`) run under `POB_HOST`.
//!
//! - Libraries: base, package, table, io, os, string, math, bit, jit and debug; never ffi.
//! - Modules only through `package.preload`: `lua-utf8` (lutf8lib.c, compiled by build.rs) and an
//!   MIT `base64` (crate::base64). `package.cpath` is empty, `package.loadlib` is nil and the C
//!   loaders are removed, so no shared library is ever searched for or loaded.
//! - `Inflate` / `Deflate` from flate2 (crate::zlib); pob_headless.lua keeps them under `POB_HOST`.
//! - Paths: the working directory is `<payload>/src` and every path Lua opens is relative and ASCII
//!   (`../harness/rpc.lua`, `../runtime/lua/...`, `../manifest.xml`).

use mlua::{Lua, LuaOptions, StdLib, Table, Value};
use std::path::{Path, PathBuf};

/// The value of the `POB_HOST` global the harness Lua checks.
pub const POB_HOST: &str = "appraiser-engine";
/// rpc.lua's chunk name: relative to `<payload>/src`, so its `HARNESS_DIR` is `../harness/`.
pub const RPC_CHUNK: &str = "@../harness/rpc.lua";

extern "C-unwind" {
    // vendor/native/luautf8/lutf8lib.c
    fn luaopen_utf8(state: *mut mlua::ffi::lua_State) -> std::os::raw::c_int;
}

/// The libraries the host opens (edit 1 of the gate review): base is always opened.
pub fn libraries() -> StdLib {
    StdLib::PACKAGE
        | StdLib::TABLE
        | StdLib::IO
        | StdLib::OS
        | StdLib::STRING
        | StdLib::MATH
        | StdLib::BIT
        | StdLib::JIT
        | StdLib::DEBUG
}

/// The payload layout: `<payload>/{src,runtime/lua,harness,manifest.xml}`.
pub fn src_dir(payload: &Path) -> PathBuf {
    payload.join("src")
}

/// A Lua state set up as the engine runs PoB, before any PoB file is loaded.
pub fn new_state() -> mlua::Result<Lua> {
    // SAFETY: `debug` needs the unsafe constructor; ffi is not opened and no C module can be
    // loaded (cpath empty, C loaders removed below).
    let lua = unsafe { Lua::unsafe_new_with(libraries(), LuaOptions::default()) };
    let g = lua.globals();
    let package: Table = g.get("package")?;
    package.set("cpath", "")?;
    package.set("path", "")?;
    // no C library can be opened by path either
    package.set("loadlib", Value::Nil)?;
    // LuaJIT's loaders: preload, Lua files, C libraries, C root; keep the first two
    let loaders: Table = package.get("loaders")?;
    while loaders.raw_len() > 2 {
        let n = loaders.raw_len() as i64;
        loaders.raw_set(n, Value::Nil)?;
    }
    let preload: Table = package.get("preload")?;
    // SAFETY: luaopen_utf8 is a lua_CFunction built against this LuaJIT's headers.
    let utf8 = unsafe { lua.create_c_function(luaopen_utf8)? };
    preload.set("lua-utf8", utf8)?;
    preload.set(
        "base64",
        lua.create_function(|lua, ()| {
            let m = lua.create_table()?;
            m.set(
                "encode",
                lua.create_function(|lua, s: mlua::LuaString| {
                    lua.create_string(crate::base64::encode(&s.as_bytes()))
                })?,
            )?;
            m.set(
                "decode",
                lua.create_function(|lua, s: mlua::LuaString| {
                    lua.create_string(crate::base64::decode(&s.as_bytes()))
                })?,
            )?;
            Ok(m)
        })?,
    )?;
    g.set(
        "Inflate",
        lua.create_function(|lua, data: mlua::LuaString| {
            crate::zlib::inflate(&data.as_bytes())
                .map(|v| lua.create_string(v))
                .transpose()
        })?,
    )?;
    g.set(
        "Deflate",
        lua.create_function(|lua, (data, gzip): (mlua::LuaString, Option<bool>)| {
            crate::zlib::deflate(&data.as_bytes(), gzip.unwrap_or(false))
                .map(|v| lua.create_string(v))
                .transpose()
        })?,
    )?;
    g.set("POB_HOST", POB_HOST)?;
    // the standalone interpreter's script arguments, none given (PoB's Main.lua reads arg[1])
    let arg = lua.create_table()?;
    arg.raw_set(0, &RPC_CHUNK[1..])?;
    g.set("arg", arg)?;
    Ok(lua)
}

/// Sets the working directory to `<payload>/src` (the wide-character API on Windows, through
/// std), so PoB's relative paths work under a non-ASCII user folder.
pub fn enter(payload: &Path) -> std::io::Result<()> {
    std::env::set_current_dir(src_dir(payload))
}

fn read(path: &str) -> mlua::Result<Vec<u8>> {
    std::fs::read(path).map_err(|e| mlua::Error::runtime(format!("{path}: {e}")))
}

/// Boots PoB in `lua` (cwd must be `<payload>/src`) without serving: runs pob_headless.lua, which
/// leaves PoB's `build` global, and returns its module table. Used by in-process tests.
pub fn boot(lua: &Lua) -> mlua::Result<Table> {
    lua.load(read("../harness/pob_headless.lua")?)
        .set_name("@../harness/pob_headless.lua")
        .eval()
}

/// Runs rpc.lua (cwd must be `<payload>/src`): it boots PoB and serves JSON lines on stdin/stdout
/// until stdin closes.
pub fn serve(lua: &Lua) -> mlua::Result<()> {
    lua.load(read("../harness/rpc.lua")?)
        .set_name(RPC_CHUNK)
        .exec()
}

#[cfg(windows)]
fn binary_stdio() {
    extern "C" {
        fn _setmode(fd: i32, mode: i32) -> i32;
    }
    const O_BINARY: i32 = 0x8000;
    // SAFETY: CRT call on the process's own standard handles; LuaJIT's io library uses the same
    // CRT streams. Binary mode: "\n" stays "\n" on the JSON channel both ways.
    unsafe {
        _setmode(0, O_BINARY);
        _setmode(1, O_BINARY);
    }
}

#[cfg(not(windows))]
fn binary_stdio() {}

/// `appraiser-tray --engine <payload>`: the whole engine process. Returns the exit code.
pub fn run(payload: &Path) -> i32 {
    binary_stdio();
    if let Err(e) = enter(payload) {
        eprintln!("engine: cannot enter {}: {e}", src_dir(payload).display());
        return 2;
    }
    let lua = match new_state() {
        Ok(l) => l,
        Err(e) => {
            eprintln!("engine: Lua state: {e}");
            return 2;
        }
    };
    match serve(&lua) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("engine: {e}");
            2
        }
    }
}
