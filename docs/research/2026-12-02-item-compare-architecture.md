# Item compare in the appraiser: architecture evaluation (2026-12-02)

Feature: copy an item in game (Ctrl+C) and see what swapping it into **my** build changes: DPS, EHP, life/ES, each
resistance with overcap, attributes, unmet requirements. The build comes from a PoB export code pasted once (no
account login). Comparable to PoE2 MultiTool's paid "Compare Item Overlay". Read-only evaluation; nothing built yet.

## Recommendation: our own engine process (option B)

A third exe built from source, `appraiser-engine.exe`: a small Rust binary embedding stock LuaJIT through `mlua`
(`luajit` + `vendored`), luautf8 compiled in with `cc`, Inflate/Deflate from Rust (`flate2`). It speaks the **same
JSON-lines protocol** as `harness/lua/rpc.lua`. The tray starts it lazily, keeps it running, and can kill and restart
it. Next to the exes: a trimmed copy of PoB's Lua sources from the pinned SHA the release already clones. No Python,
no third-party exe or DLL, nothing installed.

Fallbacks: a CI-built stock `luajit.exe` + `lua-utf8.dll` running `rpc.lua` unchanged (works, but ships unsigned
foreign binaries); in-process mlua inside the tray (rejected as default: ~300 MB resident and any Lua hang inside the
tray).

### Rejected
- **A. Spawn the Python harness.** Python is only a client; the engine is the Lua daemon (`harness/pob_agent/engine.py`
  starts `luajit rpc.lua`). Windows users would need Python 3, LuaJIT (no official Windows binaries), a C compiler for
  lua-utf8, and a PoB checkout. Same speed as B, much worse install.
- **C. Compute a subset in Rust.** DPS and EHP need PoB's ModParser, Calc modules, skill data and tree: a port that
  drifts every patch, and a Rust-only resistance check would contradict PoB on conversions and "per X" mods.

## Measurements (Apple M4 as a proxy; Sunder example build, PoB 0.23.1, pinned SHA)

| Measure | Result |
|---|---|
| Engine start to ready | 1.66–1.74 s |
| `load` of the build code | 0.34–0.39 s |
| `try_items`, one ring | 3–6 ms |
| `try_items`, one game-copied amulet | 7–10 ms |
| Full recalc | 31–66 ms |
| Memory, full checkout | 364–371 MB |
| Memory, trimmed payload | 267–294 MB |

Windows is expected 1.5–3× slower on a cold first start (Defender scanning ~1,000 Lua files). The tray itself is
35 MB idle.

Trimmed payload (verified to give identical results): every `.lua`/`.txt`/`.json` under `src/` minus `Export/`, all
tree art (366 png, 173 dds.zst) and old trees, plus `runtime/lua`: 1,007 files, 35 MB unpacked, **4.8 MB zipped**.
Old trees 0_1–0_4 add 1.9 MB zipped (keep them, or old codes fail). Missing art only logs (`PassiveTree.lua:616-626`).
A file-open trace during start, load and compare showed zero writes, so a read-only folder works. Release zip grows
~6–8 MB.

The game's copy text goes straight into PoB: a real in-game Ctrl+C amulet and an advanced copy (Ctrl+Alt+C) both
parse and give identical results. A **zh-TW** copy fails (`CalcSetup.lua:1229`, nil base): PoB is English-only.

## What the host must provide
- PoB's Lua dialect (`+=`, leading `#@`): `harness/lua/pob_headless.lua` rewrites loaded files; works on stock LuaJIT.
- zlib: currently `ffi.load("z")`; replace with host `Inflate`/`Deflate` or decode the share code in Rust
  (`commands.load` already accepts `xml`).
- Windows paths in our own boot files (`HARNESS_DIR`, native module path); relative paths only, cwd set with the wide
  API (non-ASCII user folders).
- No curl, no zstd (curl is stubbed by `HeadlessWrapper.lua`; zstd is only for art).
- Native modules `base64` and `lua-utf8` (`Common.lua:28-30`).
- Spawn with `CREATE_NO_WINDOW`; strip `\r`. Every command is wrapped in `xpcall`, so a bad item returns `ok:false`.

## Licences
PoB, LuaJIT, luautf8, dkjson, sha2: MIT (notices step already emits PoB's). **Flag:** PoB's `runtime/lua/base64.lua` is
LGPL2 while `appraiser/deny.toml` allows no LGPL; mitigation: register an MIT `base64` through `package.preload` from
the host and do not ship that file.

## Engine work
A `compare_item` command mirroring PoB's own tooltip compare (`ItemsTab.lua:4428-4441`): try every valid slot
(`IsItemValidForSlot`; both rings, active weapon set) via `calcFunc{repSlotName, repItem}`; return DPS, EHP, life/ES,
each resistance with overcap and max hit, the item's requirements against the character's attributes. Ship `rpc.lua`
without `eval`, or a slim `compare.lua` sharing the boot code.

## zh-TW items
Mod lines can be rebuilt in English from the appraiser's zh → stat id → English text data with the copied numbers.
The gap is base type names (no official zh↔en base table; design doc open item 7). So zh is a later phase, with a
refusal message until then.

## Patch sync, privacy, failure modes
- The engine payload comes from the same pinned commit as the price data pack; an update is a SHA bump plus a
  release, announced by the existing update check. Show PoB version and commit; warn when the build code is newer.
- All local; the build code is stored in the app data folder; the engine opens no connection.
- Stale build (show export date, one-click re-paste); wrong main skill (picker via existing `skills`/`set_main`);
  slow first start (pre-start when a build exists); ~300 MB background (idle shutdown setting); unparseable item
  (say so, list unsupported lines); crash or hang (per-call timeout, restart, reload ~2 s).

## Phase plan
1. Spike on Mac, no UI: `compare_item` in Lua; `appraiser-engine` (mlua LuaJIT + luautf8 + flate2) running the shared
   boot code; same probes, numbers equal to the harness; payload trimming in `release.py` with a file-list test.
2. First shippable slice (English, Windows): paste the build code once; Ctrl+C an item shows per valid slot the change
   in DPS, EHP, life/ES, resistances (with overcap), attributes and unmet requirements; lazy engine; PoB version
   shown; notices; Windows CI self-test comparing one item on a fixture build.
3. Polish: main-skill and weapon-set picker, idle shutdown, newer-build warning, jewels/flasks/charms views.
4. zh-TW: English text from stat ids plus a base-name table.

## Risks
~300 MB background memory; Windows cold start unmeasured; mlua vendored LuaJIT on MSVC needs a CI check; the LGPL
file; PoB internals (`GetMiscCalculator`, slot validation) change between commits (pin + CI golden test); results lag
the game until PoB catches up.

## Questions for the owner
1. A third exe (`release.py` `EXES` lists two), or a hidden mode of `appraiser-tray`?
2. Zip ~7 MB bigger, ~35 MB more unpacked: acceptable?
3. ~300 MB background memory acceptable; start the engine at tray launch or on first compare?
4. Replace the LGPL `base64.lua` with an MIT preload (recommended), or ship it with its notice?
5. Accept pobb.in / poe.ninja build links (a new allowed host), or codes only?
6. zh-TW compare: wait for a base-name table; where should it come from?
7. Headline DPS: the main skill's combined DPS, or PoB's Full DPS?

## Owner decisions (2026-12-03)
1. Hidden mode of `appraiser-tray` (the tray starts a second copy of itself as the engine); no third exe in `EXES`.
2. Zip ~7 MB bigger: accepted.
3. ~300 MB background: accepted for now (optimisation later). Start time not specified; default chosen: pre-start at
   tray launch when a build code is saved, otherwise on the first compare.
4. LGPL `base64.lua`: replaced by an MIT `base64` registered through `package.preload`; the LGPL file is not shipped.
5. Build input: PoB export codes only; no pobb.in / poe.ninja links, no new allowed host.
6. zh-TW compare: the base-name table must agree with PoeCharm, the Chinese PoB listed at https://poe2db.tw/tw/PoeCharm
   (how to take its names, and its licence, checked before phase 4).
7. Headline DPS: the main skill's value (the check-up's main group); Full DPS secondary.
