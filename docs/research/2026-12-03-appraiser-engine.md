# Appraiser engine, phase 1: PoB inside `appraiser-tray --engine` (registered 2026-12-03, before implementation)

Why: phase 1 of docs/research/2026-12-02-item-compare-architecture.md with the owner's decisions recorded there
(hidden mode of the tray, MIT base64, PoB export codes only, headline = main skill). No UI in this phase: the tray
gains an engine mode and a Rust client; the numbers must equal the harness's. Mac first; Windows builds in CI.

## Shape
- New library crate `appraiser-engine` (workspace member; no binary of its own): a host that embeds stock LuaJIT
  through `mlua` (`luajit`, `vendored`), registers the native modules PoB requires, runs the shared harness Lua
  (`pob_headless.lua` + `rpc.lua`) unchanged in behaviour, and serves JSON lines on stdin/stdout.
- `appraiser-tray --engine <payload dir>` (checked first in `main`, before Tauri starts) runs that host and nothing
  else: no window, no tray icon, no hotkeys, no network. `EXES` stays `["appraiser-tray", "appraiser"]`.
- A Rust client (`EngineClient`) in the same crate: spawns the current exe with `--engine` (Windows:
  `CREATE_NO_WINDOW`), waits for the ready line, sends requests with ids, per-call timeout, kills and restarts on a
  timeout or exit. Not yet wired to any UI or hotkey.

## Host
- Lua dialect: the host loads `pob_headless.lua`, whose `preprocess` already handles `+=` and `#@`.
- zlib: the host defines global `Inflate`/`Deflate` from `flate2` (zlib and gzip auto-detect as the FFI version:
  window bits 47 for inflate; level 9 for deflate). `pob_headless.lua` uses host-provided functions when the host
  sets `POB_HOST` and keeps `ffi.load("z")` otherwise.
- Native modules through `package.preload`: `lua-utf8` built from `vendor/native/luautf8/lutf8lib.c` with `cc` (MIT,
  the same source the harness uses), and an MIT `base64` written in this repo (encode/decode with the API PoB uses:
  `common.base64.encode`/`decode`, checked against PoB's LGPL file on random data in a test, which reads that file
  from vendor/ but never ships it). No `package.cpath` search under `POB_HOST`.
- Paths: `HARNESS_DIR` in both Lua files accepts `\` as well as `/`; the host sets cwd to `<payload>/src` with the
  wide-character API (non-ASCII user folders).
- Commands: under `POB_HOST`, `rpc.lua` refuses `eval` ("unknown cmd eval"); every other command unchanged.
- One mlua backend in the workspace: `appraiser-datagen` moves from `lua54` to `luajit`, and its data pack is
  byte-identical before and after (test: build the pack both ways in CI once, then the committed golden hashes). If it
  is not identical, stop and report before going further (no constant or output tuning to make it match).

## Payload
- `release.py payload --pob DIR --harness DIR --out DIR`: every `.lua`/`.txt`/`.json` under PoB `src/` except
  `Export/`, no tree art (`*.png`, `*.dds.zst`), old trees kept; `runtime/lua` without `base64.lua`; plus
  `harness/lua/pob_headless.lua`, `harness/lua/rpc.lua`. A file-list test pins the rules (counts by folder, no LGPL
  file, no art, no `Export/`).
- `assemble` puts it at `engine/` in the zip; `check` verifies it; notices cover LuaJIT, luautf8, dkjson, sha1, sha2,
  xml/socket (PoB's MIT), flate2 and mlua through the existing cargo notices step.

## Gates
- EN1. Harness unchanged: the full Python suite passes; `POB_HOST` unset gives the same `ready` line (version,
  pinnedStats) and the same `compare`, `anoint`, `feel` JSON on the sunder example as before the change.
- EN2. Engine parity: on the sunder example (export code from `examples/builds`) and one written ring and one written
  two-handed weapon text, the engine's `load` → `checkup_prepare` → `checkup_groups` → `compare_item` results equal
  the harness's committed `tests/data/engine_reference.json` (numbers 1e-9 relative, strings exact). A Python test
  regenerates that reference from the harness and asserts it equals the committed file.
- EN3. zlib: `Inflate(Deflate(x)) == x` for random data; the host `Inflate` decodes a real PoB share code the same as
  the FFI version; gzip input is accepted.
- EN4. base64: the MIT module equals PoB's LGPL file on encode and decode for 1,000 random strings (0-300 bytes) and
  the empty string; the shipped payload contains no `base64.lua`.
- EN5. lua-utf8: PoB's uses (`utf8.len`, `sub`, `reverse`, `gsub` on the passive tree search, item names) run;
  `utf8.len("Härjäsilta") == 10`.
- EN6. `eval` refused under `POB_HOST`; unknown commands return `ok:false`, a bad item `ok:false` without killing the
  engine; the next request still works.
- EN7. Client: ready within 10 s on Mac (measured and printed, not asserted tighter); a request past its timeout
  kills the engine and the next request restarts it and reloads the last build; an engine that exits is restarted;
  ids match responses; stderr chatter never reaches the JSON channel.
- EN8. `appraiser-tray --engine` opens no window, registers no hotkey, creates no tray icon and makes no network
  connection (the shell's existing no-network test pattern; `APPRAISER_NO_NETWORK=1`); without `--engine` the tray
  is unchanged (existing tests pass).
- EN9. Payload: file-list test as above; total unpacked size and zipped size printed; the zip grows by at most 10 MB.
  Read-only payload folder works (the test runs the engine on a copy with write permission removed).
- EN10. One mlua backend; datagen's pack byte-identical (or the stop-and-report above).
- EN11. Windows CI builds `appraiser-tray` with the engine (MSVC, vendored LuaJIT) and runs one engine compare on the
  sunder example in the existing Windows job; Mac and Linux run EN2.
- EN12. Red on old: the new tests fail on the commit before this feature. No served number moves; tests never send
  network traffic; nothing private committed (examples/ and written item texts only).

## Out of scope (later phases)
UI, hotkey, build-code storage and paste window, engine pre-start policy, idle shutdown, main-skill picker,
zh-TW items.

## Edits from the gate review (Opus, 2026-12-03; binding, they replace the text above where they conflict)
1. Libraries: the host opens base, package, table, io, os, string, math, bit, jit and debug (`unsafe_new_with`), never
   ffi. Under `POB_HOST` pob_headless.lua skips `require("ffi")`, `ffi.cdef` and `ffi.load` entirely; `package.cpath =
   ""` and the C loaders removed; a test shows `require` of `ffi`, `socket`, `lzip`, `lcurl.safe` fails in the engine.
2. Layout `engine/{src,runtime/lua,harness,manifest.xml}`. The host sets cwd to `engine/src` with the wide-character
   API and loads rpc.lua under the chunk name `@../harness/rpc.lua`, so every path Lua opens is relative and ASCII
   (raw `dofile` uses the ANSI code page on Windows). A test runs the engine from a payload under a non-ASCII folder.
   Launch.lua:47 needs `../manifest.xml` (version and devMode).
3. `runtime/lua` is an allow-list: `dkjson.lua`, `sha1/`, `sha2.lua`, `xml.lua` (no socket.lua, no lua-profiler.lua).
   No `TreeData/*/tree.json` (PassiveTree.lua:70 reads `tree.lua`). `release.py notices` appends LuaJIT's COPYRIGHT
   (luajit2/COPYRIGHT in luajit-src), vendor/native/luautf8/LICENSE and the dkjson, sha1, sha2 header notices; a test
   asserts each text is present.
4. EN5 (replaces): `formatNumSep` (Common.lua:816-830) gives the harness's output for a fixed list of numbers
   (negative, fractional, ≥1e6, with and without a separator); `utf8.reverse`, `gsub`, `find`, `sub`, `match`, `next`
   each run on a non-ASCII string. lutf8lib.c compiles against `DEP_LUA_INCLUDE` (appraiser-engine depends on
   `mlua-sys` directly).
5. EN6 (replaces): under `POB_HOST`, `eval` and `load{path}` are refused; an unknown command and bad JSON return
   `ok:false`; a base-less item returns `ok:true, parsed:false`; an item that throws inside the calculator returns
   `ok:false`; after each, the next request works.
6. EN3 (replaces): `Inflate(Deflate(x)) == x` and `Inflate(Deflate(x, true)) == x` for random data; Inflate of the
   sunder code equals Python's `zlib.decompress(..., 47)` (hash committed); truncated input, garbage and raw deflate
   return `nil` as the FFI version; gzip detected by its magic bytes in the host; the `save` code is checked by round
   trip only, never byte for byte.
7. EN4 (add): decode of 1,000 arbitrary strings (bytes outside the alphabet, whitespace, missing or extra `=`, `=` in
   the middle, lengths not a multiple of 4) equals the LGPL file's output. The MIT module is written from RFC 4648; the
   LGPL file is only a black-box oracle read from vendor/ inside the test.
8. EN1/EN2 comparison: `result` only, never `ms`; numbers `|a-b| <= 1e-9*max(|a|,|b|)`; integers, zeros and strings
   exact. The harness reference is regenerated three times and must be identical before any engine comparison
   (LuaJIT string-hash seeds vary per process). Reference at `harness/tests/data/engine_reference.json`; the test
   prints both LuaJIT versions.
9. EN11 (replaces): appraiser.yml (windows-latest, macos-latest) gets the pinned-PoB step from appraiser-release.yml
   (same POB_COMMIT as vendor/), builds the payload and asserts the EN2 comparison against the committed reference on
   both OSes. If Windows differs: stop and report, no tuning. Python regeneration runs locally only.
10. EN10 and the mlua bullet (replace): before the switch, generate the pack locally on the pinned PoB with lua54 and
   commit the SHA-256 of stats, mods, bases, uniques and meta.json without `generated_at`. After the switch a datagen
   test asserts those hashes where PoB is present (locally, release workflow), skipped by name elsewhere. If they
   differ: stop and report; fallback is moving appraiser-datagen (never shipped) to its own workspace and lockfile,
   keeping lua54, called with `--manifest-path`.
11. EN7 (add): the client drains or discards stderr (>1 MB of stderr does not stall); accepts `\r\n` or the host sets
   binary stdio (tested on Windows); a restart replays `load` then `checkup_prepare`; the child starts with
   `REGENERATE_MOD_CACHE` removed from its environment.
12. EN8 (replaces): `cargo tree -p appraiser-engine -e normal` has no appraiser-net, reqwest or tauri; `--engine` is
   dispatched before `tauri::generate_context!` and before the instance lock; the no-module test of edit 1 passes; on
   Windows the child owns no top-level window; without `--engine` the existing tests pass.

Gates approved with these edits by Opus on 2026-12-03 (Fable rate-limited until 2026-12-05; owner allowed Opus).

## Amendments from the code review (Opus, 2026-12-03; binding)
(a) EN10/mlua: appraiser-datagen and appraiser-engine both use mlua 0.12 (`luajit`, `vendored`; mlua-sys 0.14,
luajit-src 210.7.x), because PoB at the pin uses `?.` safe navigation (Modules/ModParser.lua:6164) that luajit-src
210.5.x (mlua 0.10) does not parse. The datagen pack generated with LuaJIT equals the SHA-256 recorded from the
lua54/mlua 0.10 pack on the same pin (test `d10_luajit_pack_equals_the_lua54_hashes`); a PoB pin bump re-records them
from a lua54 run, or stops and reports.
(b) Edit 4, last sentence (replaces): lutf8lib.c compiles against the headers of the LuaJIT mlua-sys links: build.rs
takes `include_dir()` from a `luajit-src` build-dependency pinned with `=` to the one version in Cargo.lock (mlua-sys
0.14 exports no `DEP_LUA_INCLUDE`); nothing of that build is linked; bumping mlua-sys means bumping the pin.
(c) Edit 5 (replaces the "throws" clause): an item whose calculation throws in a slot returns ok:true with that slot's
row carrying `error` (IC1); a command that throws (e.g. `load` of a code that does not decode) returns ok:false; after
each the next request works and the engine is not restarted.
(d) EN9: "the zip grows by at most 10 MB" reads "the engine payload is at most 10 MB zipped".

Code review: passed by Opus on 2026-12-03 (after one FAIL round); Windows behaviour (EN11, binary stdio, no-window) is shown only by the Windows CI job.
