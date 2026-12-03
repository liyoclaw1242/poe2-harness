//! Engine host gates that need no booted PoB: EN3 (zlib), EN4 (base64 against PoB's LGPL file as a
//! black-box oracle) and edit 1 (libraries; no C module, ffi, socket, lzip or lcurl).

mod common;

use appraiser_engine::host;
use common::Rng;
use mlua::{Function, Lua, Table, Value};
use sha2::{Digest, Sha256};
use std::io::Write;

fn state() -> Lua {
    host::new_state().expect("host state")
}

fn bytes(v: Value) -> Option<Vec<u8>> {
    match v {
        Value::String(s) => Some(s.as_bytes().to_vec()),
        Value::Nil => None,
        other => panic!("expected a string or nil, got {other:?}"),
    }
}

fn inflate(lua: &Lua, data: &[u8]) -> Option<Vec<u8>> {
    let f: Function = lua.globals().get("Inflate").unwrap();
    bytes(f.call(lua.create_string(data).unwrap()).unwrap())
}

fn deflate(lua: &Lua, data: &[u8], gzip: bool) -> Vec<u8> {
    let f: Function = lua.globals().get("Deflate").unwrap();
    let s = lua.create_string(data).unwrap();
    let v = if gzip { f.call((s, true)) } else { f.call(s) };
    bytes(v.unwrap()).expect("Deflate returned nil")
}

// ---------------------------------------------------------------- EN3

#[test]
fn en3_inflate_of_deflate_is_the_data_zlib_and_gzip() {
    let lua = state();
    let mut rng = Rng(0x5eed_0003);
    for i in 0..200 {
        let len = match i {
            0 => 0,
            1 => 1,
            2 => 300_000,
            _ => rng.below(20_000) as usize,
        };
        // half random bytes, half repetitive text (compressible, as PoB's XML is)
        let x = if i % 2 == 0 {
            rng.bytes(len)
        } else {
            b"<Build level=\"95\"/>"
                .iter()
                .cycle()
                .take(len)
                .copied()
                .collect()
        };
        let z = deflate(&lua, &x, false);
        assert_eq!(z[0], 0x78, "zlib header");
        assert_eq!(
            inflate(&lua, &z).as_deref(),
            Some(&x[..]),
            "zlib, {len} bytes"
        );
        let g = deflate(&lua, &x, true);
        assert_eq!(&g[..2], &[0x1f, 0x8b], "gzip magic");
        assert_eq!(
            inflate(&lua, &g).as_deref(),
            Some(&x[..]),
            "gzip, {len} bytes"
        );
    }
}

/// The sunder example's share code: base64 (the engine's MIT module) then Inflate gives the XML
/// that Python's `zlib.decompress(data, 47)` gives (its SHA-256, committed here).
#[test]
fn en3_the_sunder_code_inflates_as_python_zlib_47() {
    const SUNDER_XML_SHA256: &str =
        "ae04dc7e59de5b84f9796ddad2122c0a87f6962643b0333df158355d3d6d3b8f";
    let code = std::fs::read_to_string(
        common::repo().join("examples/builds/sunder_gemling_pobbin_cbIdNpC1nKDX.code"),
    )
    .unwrap();
    let lua = state();
    let xml: mlua::LuaString = lua
        .load(
            r#"local code = ...
            code = code:gsub("%s", ""):gsub("-", "+"):gsub("_", "/")
            return Inflate(require("base64").decode(code))"#,
        )
        .call(code)
        .unwrap();
    let xml = xml.as_bytes().to_vec();
    assert_eq!(xml.len(), 34600);
    let hex: String = Sha256::digest(&xml)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(hex, SUNDER_XML_SHA256);
}

#[test]
fn en3_failures_return_nil_as_the_ffi_binding() {
    let lua = state();
    let x: Vec<u8> = b"PoB share code "
        .iter()
        .cycle()
        .take(5000)
        .copied()
        .collect();
    let z = deflate(&lua, &x, false);
    let g = deflate(&lua, &x, true);
    let mut raw = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::new(9));
    raw.write_all(&x).unwrap();
    let raw = raw.finish().unwrap();
    let mut bad_sum = z.clone();
    *bad_sum.last_mut().unwrap() ^= 1;
    let mut rng = Rng(0xbad);
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", vec![]),
        ("truncated", z[..z.len() - 5].to_vec()),
        ("truncated half", z[..z.len() / 2].to_vec()),
        ("header only", z[..2].to_vec()),
        ("truncated gzip", g[..g.len() - 3].to_vec()),
        ("raw deflate", raw),
        (
            "raw deflate cut from the zlib stream",
            z[2..z.len() - 4].to_vec(),
        ),
        ("bad adler32", bad_sum),
        (
            "garbage text",
            b"this is not compressed data at all".to_vec(),
        ),
        ("garbage bytes", rng.bytes(4096)),
    ];
    for (name, data) in cases {
        assert_eq!(inflate(&lua, &data), None, "{name}");
    }
    // a gzip stream from another writer is detected by its magic bytes
    let mut ge = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    ge.write_all(&x).unwrap();
    assert_eq!(inflate(&lua, &ge.finish().unwrap()), Some(x.clone()));
    // the empty stream inflates to the empty string, not nil
    assert_eq!(inflate(&lua, &deflate(&lua, b"", false)), Some(vec![]));
}

/// The harness's zlib probe (FFI zlib, in the committed reference) gives the same answers here.
#[test]
fn en3_the_reference_zlib_probe_agrees() {
    let reference = common::reference();
    let probe = &reference["probes"]["zlib"];
    let lua = state();
    let dkjson = std::fs::read_to_string(common::pob_dir().join("runtime/lua/dkjson.lua")).unwrap();
    let json: Table = lua.load(dkjson).set_name("@dkjson.lua").eval().unwrap();
    let encode: Function = json.get("encode").unwrap();
    let res: Value = lua
        .load(probe["code"].as_str().unwrap())
        .set_name("=zlib probe")
        .eval()
        .unwrap();
    let text: String = encode.call(res).unwrap();
    let got: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(common::diff("zlib", &got, &probe["result"]), None);
}

// ---------------------------------------------------------------- EN4

/// PoB's LGPL base64.lua, loaded from vendor/ in a plain state as a black-box oracle (never shipped).
fn oracle() -> (Lua, Table) {
    let lua = Lua::new();
    let src = std::fs::read(common::pob_dir().join("runtime/lua/base64.lua")).unwrap();
    let m = match lua
        .load(src)
        .set_name("@base64.lua")
        .eval::<Value>()
        .unwrap()
    {
        Value::Table(t) => t,
        _ => lua.globals().get("base64").unwrap(),
    };
    (lua, m)
}

fn call(lua: &Lua, m: &Table, f: &str, data: &[u8]) -> Vec<u8> {
    let f: Function = m.get(f).unwrap();
    bytes(f.call(lua.create_string(data).unwrap()).unwrap()).expect("string")
}

#[test]
fn en4_encode_and_decode_equal_the_lgpl_file() {
    let (olua, om) = oracle();
    let lua = state();
    let mine: Table = lua.load(r#"return require("base64")"#).eval().unwrap();
    let mut rng = Rng(0x0b64);
    let mut inputs = vec![vec![]];
    for _ in 0..1000 {
        let len = rng.below(301) as usize;
        inputs.push(rng.bytes(len));
    }
    for x in &inputs {
        let a = call(&lua, &mine, "encode", x);
        let b = call(&olua, &om, "encode", x);
        assert_eq!(a, b, "encode of {} bytes", x.len());
        assert_eq!(call(&lua, &mine, "decode", &a), *x);
        assert_eq!(call(&olua, &om, "decode", &b), *x);
    }
}

/// Edit 7: decode of arbitrary text (bytes outside the alphabet, whitespace, missing or extra `=`,
/// `=` in the middle, lengths not a multiple of 4) equals the LGPL file's output.
#[test]
fn en4_decode_of_arbitrary_strings_equals_the_lgpl_file() {
    let (olua, om) = oracle();
    let lua = state();
    let mine: Table = lua.load(r#"return require("base64")"#).eval().unwrap();
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let noise = b"= \t\r\n-_.*~\x00\x7f\xff\xc3\xa4";
    let mut rng = Rng(0xdec0de);
    let mut cases: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        b"=".to_vec(),
        b"====".to_vec(),
        b"Zg".to_vec(),
        b"Zg=".to_vec(),
        b"Zg===".to_vec(),
        b"Zm=9v".to_vec(),
        b"Zg==Zg==".to_vec(),
        b"Zm9v\r\nYmFy".to_vec(),
        b"Z".to_vec(),
        b"-_-_".to_vec(),
    ];
    for i in 0..1000 {
        let len = rng.below(120) as usize;
        let s: Vec<u8> = (0..len)
            .map(|_| match (i % 4, rng.below(10)) {
                // fully arbitrary bytes
                (0, _) => rng.next() as u8,
                // mostly alphabet with some noise
                (_, 0..=1) => noise[rng.below(noise.len() as u64) as usize],
                _ => alphabet[rng.below(64) as usize],
            })
            .collect();
        cases.push(s);
    }
    for s in &cases {
        assert_eq!(
            call(&lua, &mine, "decode", s),
            call(&olua, &om, "decode", s),
            "decode of {s:?}"
        );
    }
}

// ---------------------------------------------------------------- edit 1

#[test]
fn edit1_libraries_and_no_c_modules() {
    let lua = state();
    let r: Table = lua
        .load(
            r#"local out = { cpath = package.cpath, path = package.path, loaders = #package.loaders,
              loadlib = type(package.loadlib),
              ffi_global = type(ffi), jit = type(jit), bit = type(bit), debug = type(debug), io = type(io),
              os = type(os), host = POB_HOST }
            for _, name in ipairs({ "ffi", "socket", "lzip", "lcurl.safe", "lcurl", "lua-utf8.so" }) do
              local ok, err = pcall(require, name)
              out[name] = ok and "loaded" or tostring(err)
            end
            out.utf8 = type(require("lua-utf8").len)
            out.base64 = type(require("base64").decode)
            return out"#,
        )
        .eval()
        .unwrap();
    assert_eq!(r.get::<String>("cpath").unwrap(), "");
    assert_eq!(r.get::<String>("path").unwrap(), "");
    assert_eq!(
        r.get::<i64>("loaders").unwrap(),
        2,
        "preload and Lua files only"
    );
    assert_eq!(r.get::<String>("loadlib").unwrap(), "nil");
    assert_eq!(r.get::<String>("ffi_global").unwrap(), "nil");
    for lib in ["jit", "bit", "debug", "io", "os"] {
        assert_eq!(r.get::<String>(lib).unwrap(), "table", "{lib}");
    }
    assert_eq!(r.get::<String>("host").unwrap(), host::POB_HOST);
    for m in [
        "ffi",
        "socket",
        "lzip",
        "lcurl.safe",
        "lcurl",
        "lua-utf8.so",
    ] {
        let e = r.get::<String>(m).unwrap();
        assert!(e.contains("not found"), "require({m}) must fail: {e}");
    }
    assert_eq!(r.get::<String>("utf8").unwrap(), "function");
    assert_eq!(r.get::<String>("base64").unwrap(), "function");
}
