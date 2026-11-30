# Notices

The appraiser is part of this repository and is licensed under the MIT licence (see `../LICENSE`).

## Path of Building Community (PoE2)

Path of Building Community, `vendor/PathOfBuilding-PoE2` (MIT licence), was consulted and is read
by the development tool `appraiser-datagen`; it is never modified, copied into this tree or shipped.
Files consulted:

- `src/Classes/TradeQueryRateLimiter.lua`: the rate limiter's model (policy, rule and state headers,
  request history, a margin for the user's browser) was re-implemented in Rust.
- `src/Classes/TradeHelpers.lua`, `src/Classes/TradeQuery.lua`, `src/Classes/TradeQueryRequests.lua`,
  `src/Classes/TradeQueryGenerator.lua`: request shape and item-type to category pairs.
- `src/Data/TradeSiteStats.lua`, `src/Data/ModItem.lua`, `src/Data/ModJewel.lua`,
  `src/Data/ModCorrupted.lua`, `src/Data/ModRunes.lua`, `src/Data/ModVeiled.lua`,
  `src/Data/ModItemExclusive.lua`, `src/Data/Bases/*.lua`: read by `appraiser-datagen` to build the
  local data pack.

## Game data

Path of Exile item, modifier and stat data is (c) Grinding Gear Games. The repository commits none
of it beyond the hand-written test mini pack in `crates/appraiser-data/src/testpack.rs`. This project
is not affiliated with or endorsed by Grinding Gear Games.

## Direct dependencies

| Crate | Used by | Licence |
|---|---|---|
| `serde` | all crates | MIT OR Apache-2.0 |
| `serde_json` | all crates | MIT OR Apache-2.0 |
| `reqwest` (features `blocking`, `gzip`, `rustls-tls-native-roots`; no `cookies`) | appraiser-net | MIT OR Apache-2.0 |
| `clap` | appraiser-cli | MIT OR Apache-2.0 |
| `mlua` (features `lua54`, `vendored`; Lua 5.4 is MIT) | appraiser-datagen only, never shipped | MIT |

Every transitive dependency's licence is on the allow-list in `deny.toml`.
