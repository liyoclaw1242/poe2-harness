//! EN5 and edit 1 inside a booted PoB, in this process: the host state, the payload's
//! `pob_headless.lua` under POB_HOST, then the harness reference's probes (PoB's formatNumSep and
//! lua-utf8 on non-ASCII text, run by the harness through `eval`) give the same results here.
//! One test function: booting changes this process's working directory.

mod common;

use appraiser_engine::host;
use mlua::{Function, Table, Value};

#[test]
fn en5_edit1_probes_in_a_booted_pob_equal_the_harness() {
    let payload = common::payload("engine-payload-pob");
    let reference = common::reference();
    host::enter(&payload).expect("enter <payload>/src");
    let lua = host::new_state().unwrap();
    let module: Table = host::boot(&lua).expect("PoB boots under POB_HOST");
    assert!(
        matches!(
            lua.globals().get::<Value>("build").unwrap(),
            Value::Table(_)
        ),
        "PoB's build global"
    );
    // the host's Inflate is the one PoB sees (pob_headless keeps it over the _SimpleGraphic stub)
    let inflate: Function = lua.globals().get("Inflate").unwrap();
    let host_inflate: Function = module.get("inflate").unwrap();
    assert_eq!(inflate, host_inflate);
    let version: String = lua.load("return jit.version").eval().unwrap();
    println!(
        "engine LuaJIT: {version}; harness reference LuaJIT: {}",
        reference["luajit"]
    );

    let encode: Function = lua
        .load(r#"return require("dkjson").encode"#)
        .eval()
        .unwrap();
    for name in ["format_num_sep", "utf8", "zlib"] {
        let probe = &reference["probes"][name];
        let res: Value = lua
            .load(probe["code"].as_str().unwrap())
            .set_name(format!("={name} probe"))
            .eval()
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let text: String = encode.call(res).unwrap();
        let got: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(common::diff(name, &got, &probe["result"]), None, "{name}");
    }
    let utf8 = &reference["probes"]["utf8"]["result"];
    assert_eq!(utf8["len"], 10, "utf8.len(\"Härjäsilta\") == 10");

    // edit 1, after PoB's boot: no ffi, socket or lzip; lcurl.safe is PoB's own headless stub (nil)
    let r: Table = lua
        .load(
            r#"local out = { cpath = package.cpath, ffi_global = type(ffi) }
            for _, name in ipairs({ "ffi", "socket", "lzip" }) do
              local ok, err = pcall(require, name)
              out[name] = ok and "loaded" or tostring(err)
            end
            out.lcurl = type((require("lcurl.safe")))
            return out"#,
        )
        .eval()
        .unwrap();
    assert_eq!(r.get::<String>("cpath").unwrap(), "");
    assert_eq!(r.get::<String>("ffi_global").unwrap(), "nil");
    for m in ["ffi", "socket", "lzip"] {
        let e = r.get::<String>(m).unwrap();
        assert!(e.contains("not found"), "require({m}) must fail: {e}");
    }
    assert_eq!(r.get::<String>("lcurl").unwrap(), "nil");
}
