# Notices

The appraiser is part of this repository and is licensed under the MIT licence (see `../LICENSE`).

## Path of Building Community (PoE2)

Path of Building Community, `vendor/PathOfBuilding-PoE2` (MIT licence), was consulted and is read
by the development tool `appraiser-datagen`; it is never modified or copied into this tree. Its Lua
sources ship unmodified in the release zip's `engine/` folder (see "Appraiser engine" below).
Files consulted:

- `src/Classes/TradeQueryRateLimiter.lua`: the rate limiter's model (policy, rule and state headers,
  request history, a margin for the user's browser) was re-implemented in Rust.
- `src/Classes/TradeHelpers.lua`, `src/Classes/TradeQuery.lua`, `src/Classes/TradeQueryRequests.lua`,
  `src/Classes/TradeQueryGenerator.lua`: request shape and item-type to category pairs.
- `src/Data/Uniques/*.lua` (and the same-shaped files of `Special/`): read by `appraiser-datagen`
  for `uniques.json` (name, base, `League:` and `Source:` lines).
- `src/Data/TradeSiteStats.lua`, `src/Data/ModItem.lua`, `src/Data/ModJewel.lua`,
  `src/Data/ModCorrupted.lua`, `src/Data/ModRunes.lua`, `src/Data/ModVeiled.lua`,
  `src/Data/ModItemExclusive.lua`, `src/Data/Bases/*.lua`: read by `appraiser-datagen` to build the
  local data pack.

## Appraiser engine (phase 1)

`appraiser-tray --engine <payload>` runs Path of Building inside LuaJIT (MIT; through `mlua`,
vendored by `luajit-src`) with the repository's `harness/lua/pob_headless.lua` and `rpc.lua`. The
payload (`release.py payload`, the zip's `engine/` folder) holds PoB's `src/` Lua, text and JSON
files (no `Export/`, no tree art), PoB's `manifest.xml`, and from `runtime/lua` only the MIT files
`dkjson.lua`, `sha1/`, `sha2.lua` and `xml.lua`. PoB's LGPL `runtime/lua/base64.lua` is not shipped:
`crates/appraiser-engine/src/base64.rs` is an MIT implementation written from RFC 4648 (a test reads
the LGPL file from vendor/ as a black-box oracle only). lua-utf8 (starwing/luautf8, MIT) is compiled
in from `vendor/native/luautf8/lutf8lib.c`; zlib is `flate2`. Their notices are in
THIRD-PARTY-NOTICES.txt.

## Traditional Chinese client strings (Exiled Exchange 2)

The Traditional Chinese client strings the parser reads (the `Item Class:` and `Rarity:` keys, the
rarity words, the corrupted/unidentified/mirrored flags, the note key, the requirement words, the
property keys, the advanced-copy header words and tier labels, and (round 5) the two lines of an
unrevealed desecrated prefix and suffix, `VEILED_PREFIX` and `VEILED_SUFFIX`; 51 strings) were taken from
Exiled Exchange 2's `renderer/public/data/cmn-Hant/client_strings.js` (MIT, (c) Kvan7 and
contributors, commit cca30662bf31eaf38bd711e2ec1a6b899a06c40e) and written into our own table with
our own keys (`crates/appraiser-core/src/lang.rs`). Nothing else was taken from it. The
increased/reduced and more/less words and the "to" of two-value lines were read off the TW trade
site's own stat list, and the Traditional Chinese item-class names off the TW site's
`data/filters` category labels (matched by category id); both are official endpoints.

## Game data

Path of Exile item, modifier and stat data is (c) Grinding Gear Games. The repository commits none
of it beyond the hand-written test mini pack in `crates/appraiser-data/src/testpack.rs` and one data
table, `data/unique_names_zh_tw.json` (see "Traditional Chinese unique names" below). This project
is not affiliated with or endorsed by Grinding Gear Games.

## Traditional Chinese unique names (poe2db.tw)

`data/unique_names_zh_tw.json` pairs the Traditional Chinese name and base of each unique with its
English name. Source: https://poe2db.tw/tw/Unique_item, fetched 2026-12-13; licence CC BY-NC-SA 3.0
(https://creativecommons.org/licenses/by-nc-sa/3.0/), not the repository's MIT licence;
non-commercial use only. The names are Grinding Gear Games' in-game text, collected by poe2db. The
table is built by `tools/extract_zh_unique_names.py` from a saved copy of the page (it fetches
nothing), ships in the release zip's `data/` folder beside the pack, and is read at run time; it is
not compiled into the programs. Its notice is `data/NOTICE`, and the release's
THIRD-PARTY-NOTICES.txt carries it.

## Direct dependencies

| Crate | Used by | Licence |
|---|---|---|
| `serde` | all crates | MIT OR Apache-2.0 |
| `serde_json` | all crates | MIT OR Apache-2.0 |
| `reqwest` (features `blocking`, `gzip`, `rustls-tls-native-roots`; no `cookies`) | appraiser-net | MIT OR Apache-2.0 |
| `clap` | appraiser-cli | MIT OR Apache-2.0 |
| `mlua` (features `lua54`, `vendored`; Lua 5.4 is MIT) | appraiser-datagen only, never shipped | MIT |
| `tauri` 2.13 (features `tray-icon`, `image-png`, `image-ico`; no plugin crate) | appraiser-app | Apache-2.0 OR MIT |
| `tauri-build` 2.8 (build dependency) | appraiser-app | Apache-2.0 OR MIT |
| `png` 0.18 (build dependency, writes the generated icon) | appraiser-app | MIT OR Apache-2.0 |
| `windows` 0.62 (Microsoft's bindings; only under `cfg(windows)`) | appraiser-win | MIT OR Apache-2.0 |
| `getrandom` 0.3 (the localhost page's token; phase 4) | appraiser-shell | MIT OR Apache-2.0 |

Every transitive dependency's licence is on the allow-list in `deny.toml`.

## Phase 3 licence strings

Licence strings in `Cargo.lock` that are new since phase 2, for the Windows and macOS targets
(`cargo metadata --filter-platform`): `Apache-2.0 / MIT`, `Apache-2.0 AND MIT`,
`BSD-3-Clause AND MIT`, `BSD-3-Clause OR Apache-2.0`, `BSD-3-Clause/MIT`,
`CC0-1.0 OR MIT-0 OR Apache-2.0`, `MPL-2.0` (cssparser, cssparser-macros, dtoa-short,
selectors; unmodified), `Unlicense/MIT`. Each is satisfied by the allow-list in `deny.toml`.
The tray icon is drawn by our own code at build time; no image or font file is in the repository.
