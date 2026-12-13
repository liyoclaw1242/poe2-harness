# Appraiser 0.4.1: zh unique names on the international realm, league list kept fresh

Date: 2026-12-13. Owner reports, against the 0.4.0 draft:

1. "聯盟沒有 1.0 的": the league picker lists no 1.0 league.
2. "為何現在無法用中文傳奇物品查價", on the international realm with the game client in Traditional Chinese.

## Facts (measured 2026-12-13)

**F1. League list.** `/api/trade2/data/leagues` already lists the 1.0 leagues on both realms:
- intl: "Conquerors of Wraeclast" and "HC Conquerors of Wraeclast";
- tw: "瓦爾克拉斯征服者" and "專家模式 瓦爾克拉斯征服者".

The app fetches the list only from UI actions: the settings button 「更新聯盟清單」 (`bridge.rs` RefreshLeagues and "refresh_leagues") and the tray item. Nothing fetches it at start, so the stored list (`hub.store_leagues`, LEAGUES_FILE) is the one from before 1.0.

LG2 then refuses a typed league that is not in that stored list.

**F2. A zh unique on intl is guessed from its modifiers.** `zh_intl::resolve` → `identify_unique`. There is no zh↔en unique-name table anywhere in the appraiser.

Measured with the 1.0 pack (76a451c47) and both realms' lists fetched today, using 貪慾之記 金光戒指 = Andvarius Gold Ring:
- tw realm: searched by name (`name: 貪慾之記, type: 金光戒指`). Correct.
- intl realm: not identified. Five candidates were offered: Andvarius and Thief's Torment at 2 of 2 modifiers, and three more. The user has to pick.

Many 1.0 uniques share stat lines, so the modifier route often ties or fails.

**F3. The official lists cannot build the table.** Both realms' `data/items` list unique names, but they share no id:
- the order differs;
- the counts differ: intl has 842 unique entries (523 distinct names), tw has 1041 entries (812 distinct name|type pairs);
- the gap is mostly armour (479 against 646) and weapons (212 against 246).

**F4. poe2db has the pairs.** The page https://poe2db.tw/tw/Unique_item, fetched today, carries 507 entries. In each, the link slug is the English name and the two spans are the zh name and the zh base:

```html
<a class="UniqueItem" … href="/tw/Andvarius"><span class="uniqueName">貪慾之記</span> <span class="uniqueTypeLine">金光戒指</span></a>
```

Coverage against the slug:

| Set | Matched | Missing |
|---|---|---|
| Pack uniques | 421 of 433 | 12, e.g. Blessed Bonds, Forbidden Gaze, The Wailing Wall, Wylund's Stake (new 1.0 or not yet on that page) |
| intl trade unique names | 505 of 523 | 18 (includes "INCOMPLETE") |

The harness already ships two tables from poe2db.tw/tw under CC BY-NC-SA 3.0, with a NOTICE: `names_zh_tw.json` and `base_names_zh_tw.json`.

**Owner decision (2026-12-13):** the owner plays on intl with the client in Traditional Chinese. This needs the table, so poe2db joins trade2 and poe.ninja as an appraiser data source, for this table only.

## Plan

### Part A: zh unique names (Z1–Z8)

**Z1. The table.** `appraiser/crates/appraiser-core/data/unique_names_zh_tw.json` is built by a script from a saved copy of the page. The script fetches nothing; tests never use the network.
- Each entry is `{zh_name, zh_base, en_name}`.
- `en_name` comes from the slug: URL-decoded, `_` turned into a space.
- An entry whose `en_name` does not match a pack unique name exactly (the normalised match is only used to report misses) is kept but marked for the report. It is harmless at run time: see Z3.
- If two entries share the same `(zh_name, zh_base)` but differ in `en_name`, the script drops both and reports them.
- The file carries `source`, `fetched` and `licence`.
- A NOTICE block, worded like the harness's, sits next to it.
- The table is compiled in with `include_str!`. No new runtime file and no network.

**Z2. Script.** `appraiser/tools/extract_zh_unique_names.py SAVED.html PACK_DIR OUT.json`. It prints the counts and the misses. Same style as `harness/tools/extract_zh_names.py`.

**Z3. Lookup first.** In `zh_intl::resolve`, for an identified zh unique (rarity Unique, not unidentified):
1. Look up `(item.name, item.base_type)` in the table. If there is no pair hit, look up `item.name` alone, and use it only if that name has exactly one entry.
2. A hit whose `en_name` is a pack unique gives `ZhResolution::Unique(UniqueMatch::Named(c))`:
   - `c.name` is `en_name`;
   - `c.base_type` is the pack unique's base. If the pack holds that name on more than one base, use the one whose zh base the table pairs. If that still does not settle it, treat it as no hit.
   - `agree`, `of` and `own` come from `score` for that unique, so the panel can still show "N of M".
3. No hit, or a hit not in the pack: fall through to the existing modifier route (U2) unchanged.

**Z4. `Named` behaves like `Identified` downstream.**
- `apply` sends it through `english_unique`.
- The app's `zh_view` state is `"named"`.
- The candidate list is still computed, so "choose another" and "none of these" (U4, U5) keep working.
- A new UI string `zh.named` reads 「依名稱對照：{en}」.
- The CLI prints the same line.

**Z5. Disagreement.** If the modifier route would identify a *different* unique with confidence (U2's thresholds), the name wins, but the panel and the CLI also show the other candidate first in the list.
- A log line records both names.
- Reason: the name is the item's own text; the modifiers are a guess.

**Z6. Unidentified uniques (U6).** Unchanged in this round. Lifting U6 needs zh base → en base pairs, and the table here has zh bases for uniques only. Noted as a follow-up.

**Z7. Corrupted or foulborn uniques.**
- The name lookup ignores corruption.
- If the copied name carries a prefix the table lacks, there is no hit, and the item falls back to modifiers.
- This round adds no special parsing.

**Z8. The tw realm is untouched.** `resolve` returns `Untouched` when `!intl`, as now.

### Part B: league list kept fresh (L1–L4)

**L1. One automatic fetch per start, and on realm change.**
- The timer tick, never the hotkey path, submits one `Job::Leagues` for the current realm:
  - once per process, after the first tick;
  - again when the realm setting changes.
- It goes through the same limiter as every other request.
- A failure behaves as today (LG1 reason, nothing emptied, LG3).

**L2. A saved league missing from a fresh, non-empty list.**
- After a successful fetch, if the saved league is not in the list, the settings window shows a notice (key `lg.saved_missing`, with the league name).
- The tray shows the same notice once on the next check: 「已選聯盟「{name}」不在最新清單，查價仍用它；請到設定換聯盟」.
- The saved league is **not** changed automatically. A league ending is the owner's call, and changing it silently would move prices without notice.

**L3. No new request on the hotkey path.** No change to rate rules or limiter constants.

**L4. Manual refresh stays as it is.**

### Part C: release

The version goes to 0.4.1 with a CHANGELOG entry. Tag `appraiser-v0.4.1` makes a draft. Publishing waits for 「可以」.

## Tests (red on 0.4.0 where they test new behaviour)

| Id | What it checks | Red on 0.4.0? |
|---|---|---|
| tz1 | Table load: JSON parses; every entry has the three fields; no duplicate `(zh_name, zh_base)`; at least 400 entries; `source`, `fetched` and `licence` present. Runs on a pack-free path. | — |
| tz2 | The Andvarius fixture above, against the test pack, resolves to `Named(Andvarius, Gold Ring)` on intl. | Red (gives Offered) |
| tz3 | A zh unique whose name is not in the table falls back to `Identified`, `Offered` or `None` as before. | Guard |
| tz4 | A name hit whose `en_name` is not in the pack falls back to modifiers. | — |
| tz5 | The tw realm stays `Untouched`. | Guard |
| tz6 | Z5: the name wins, and the modifier-route winner is listed first in the candidates. | — |
| tz7 | CLI `price --dry-run` on the fixture, realm intl, sends `name: Andvarius, type: Gold Ring`. | Red |
| tl1 | App with a fake worker: after start, the first tick submits exactly one `Job::Leagues`; further ticks submit none; a realm change submits one more. | Red |
| tl2 | A fetched list without the saved league sets `lg.saved_missing`; the saved league is unchanged. | Red |
| tl3 | A failed fetch at start keeps the stored list and the LG1 reason. | Guard |
| tl4 | No `Job::Leagues` is ever submitted from the hotkey/check path. | Guard |

Tests run offline. The test pack and a small fixture table are used. The real table is only loaded by tz1.

## Out of scope

- Unidentified zh uniques (U6).
- zh → en base names for rares on intl (rares search by stat ids, which already works).
- Changing the saved league automatically.
- Any constant.

## Fable spec review (2026-12-14): approve with changes

The review measured the saved page, the 1.0 pack and both trade lists, and found the following. Each item says what was decided.

**R1. Exact slug match loses 91 uniques.** Slugs drop apostrophes, so an exact match finds 330 of 433. F4's 421 is the normalised count. Normalised matching collides with nothing in either the pack or the page.
→ **Z1 revised:** the script matches normalised slugs and stores the pack's spelling as `en_name`. tz1 gains a pack-gated count: at least 400 entries resolve to a pack unique.

**R2. Name plus type sends the wrong type.** `query.rs:743` sends both, but 269 of 523 intl unique names sit on more than one type (Runemastered variants, Pre-0.2.0 variants, Nebuloch).
→ **Z3 revised:** a named unique is searched by **name only**, with no `type`.

**R3. Z3.2's multi-base rule cannot be built.** It needs a zh→en base map, which does not exist.
→ **Dropped.** Name-only search makes it moot.

**R4. No new `UniqueMatch::Named` variant.** Adding one forces silent wildcard traps: `zh_intl.rs:79`, `bridge.rs:672` and `ui-tests/phase43.test.js:65`.
→ Add **`ZhResolution::NamedUnique { c: Candidate, by_mods: UniqueMatch }`**. Every match site handles it explicitly, including the `_ => None` arms at `lib.rs:2756` and `lib.rs:2760`. `bridge.rs` treats the view state `"named"` like `"identified"`. The UI test's state count goes up by one.

**R5. Candidate order and counts.**
→ The panel's candidate list puts the named unique first and the modifier-route winner (if different) second, followed by the rest. When the modifier route gives `of == 0` or `agree == 0`, `zh.named` is shown without "N of M". "Choose another" can always return to the named unique.

**R6. Table injection.**
→ `resolve` gains a parameter `names: Option<&ZhUniqueNames>`. The app and CLI pass the loaded table; tests pass a fixture.

**R7. Tests.**
→ Andvarius, Thief's Torment and a Gold Ring/Emerald Ring are added to `testpack.rs`. Tests that name `NamedUnique` are compile-red on 0.4.0; the CLI test tz7 is behaviour-red. tz6 is red, because 0.4.0 gives the modifier winner.

**R8. "On realm change" has no path.** A realm change waits for a restart, and `trade_base` and `Event::Leagues` both use `realm_at_start`.
→ **L1 revised:** one fetch per process start only. A realm change already means a restart, so the start fetch covers it.

**R9. The start fetch needs a gate.**
→ A new `cfg.auto_leagues` flag is set true only in `main.rs`, next to `release.unattended`. Tests and smoke keep zero start requests.

The fetch is submitted on the first tick at least 5 s after start, from the timer only. It is skipped when:
- the user has turned the new setting `league_refresh` off (default on; a checkbox under the league field, 「啟動時更新聯盟清單」);
- no league is saved yet. First launch stays "nothing is requested" (`lib.rs:440`); the user fetches with the existing button, as today.

**R10. PRIVACY.md:36** is updated to name the start fetch and its setting.

**R11. Licence.** The table is **not** compiled in.
- The file is `appraiser/data/unique_names_zh_tw.json` (CC BY-NC-SA 3.0), with its own NOTICE block.
- `release.py` copies it into the zip's `data/` folder.
- At start the app loads it from the data folder next to the pack. If the file is absent, the modifier route is used, as today.
- Attribution goes into THIRD-PARTY-NOTICES (shipped in the zip) and the README, worded as a "data source".
- `NOTICE.md:50` is corrected: the repository now carries this one data table.

**R14. L2 wording.** `usable_league` (`lib.rs:952`) already refuses a saved league that is missing from the stored list, so checks stop until the user picks. The notice text becomes 「已選聯盟「{name}」已不在最新清單，請到設定選新聯盟」. The saved league is still never changed automatically.

**Nits recorded.**
- 死亡之聲 maps to two uniques, so the name-alone fallback skips it, correctly.
- Two entries are untranslated on poe2db (Vow of Noama, Horns of Bynden). They are kept; they match only if the client text is English, which is harmless.

## Implementation notes (2026-12-14)

**What was built.** The review's revisions were followed where they differ from the plan.
- Table: `appraiser/tools/extract_zh_unique_names.py` reads the saved page and a pack, matches normalised slugs (R1), stores the pack's spelling, and writes `appraiser/data/unique_names_zh_tw.json` (`source`, `fetched` 2026-12-13, `licence`, `entries`). Its notice is `appraiser/data/NOTICE`. The table is not compiled in (R11).
- Core: `ZhUniqueNames` (`from_json`, `lookup`: the pair first, then the name alone only when it has one entry). `resolve` gains `names` (R6). `ZhResolution::NamedUnique { c, by_mods }` (R4). `score_name` gives `agree`/`of`/`own`. `QueryOptions::unique_name_only` drops `type` (R2). `unique_candidates` puts the named unique first, then the modifier winner, then the rest, at most `MAX_OFFERED` (R5).
- Loading: `appraiser_data::load_zh_unique_names` reads the file from the pack's folder (the zip's `data/`), else from its parent (a checkout's `data/` beside `data/generated`). An absent file means the modifier route. A broken file is logged and the modifier route is used.
- Tray: the table is read once at start. The panel state is `named`. The text is 「依名稱對照：{en}」, with "N of M" only when `of > 0 && agree > 0`. Choosing the named candidate again goes back to `named` and its name-only search. Z5 is logged. Every match site is explicit, and `bridge.rs` handles `named`.
- CLI: prints `note: named by its name: …`. On Z5 it also names the other unique. `--unique` can still pick another candidate.
- Leagues: one `Job::Leagues` from `tick` at the first tick 5 s or more after start. It is gated by `cfg.release.auto_leagues` (set only in `main.rs`, beside `unattended`), by the `league_refresh` setting (default on; the checkbox under the league field) and by a saved league. A fresh list without the saved league sets `league_saved_missing` in the settings view and adds a note once on the next check. The league is never changed. The notice clears when another league is chosen or a later list has it.
- Release: `release.py` assembles and checks `data/unique_names_zh_tw.json`, and puts its notice in THIRD-PARTY-NOTICES as section 5. PRIVACY, NOTICE.md (the former line 50), README, release README.txt, the CHANGELOG and the version (0.4.1) are updated.

**Tests.**
| Id | Where |
|---|---|
| tz1–tz6, tz2b | `appraiser-core/tests/zh_names.rs` |
| tz7, tz7b | `appraiser-cli/tests/zh_names.rs` |
| tz8, tz8b (panel), tl1, tl1b, tl2, tl3, tl4 | `appraiser-app/tests/release_041.rs` |
| Settings checkbox and notice render | `ui-tests/release041.test.js` |
| The named view | `r5` (phase43.test.js: 22 views; the U5 count goes from 8 to 10) |

Fixtures: `tests/fixtures/items/zh/unique_ring_andvarius.txt` and `tests/fixtures/zh/unique_names.json`. R7's rings are in `testpack.rs`.

Final run: `cargo fmt --check`, `clippy -D warnings`, `cargo test --workspace`: 116 targets, 799 passed, 0 failed, 3 ignored. The UI tests (node) ran inside `tauri_gates` ui2.

**Red on 0.4.0.** Run in a separate worktree at 5000e11 with only the new test files copied in.

| Test | Result on 0.4.0 | Why |
|---|---|---|
| tz1, tz2, tz2b, tz3–tz6 | red (compile) | `ZhUniqueNames`, `unique_candidates` and `NamedUnique` are missing; `resolve` takes 5 arguments |
| tz7 | red (behaviour) | "this unique was not recognised; searching by its modifiers": no `name` in the query |
| tz7b (guard) | red | old `testpack` has no Andvarius, so the item was not offered (`exit 0`, not 2). With this round's testpack it passes. |
| tz8, tz8b, tl1–tl4 | red (compile) | `ReleaseConfig::auto_leagues` and `Settings::league_refresh` are missing |

Guards tz3/tz5/tl3/tl4 share their file with compile-red tests, so they could not run on 0.4.0 on their own.

**Generator counts** (saved page, 1.0 pack 76a451c47):
- 507 links and 507 entries; no pair was dropped as ambiguous.
- 421 entries name a pack unique.
- Pack coverage is 421 of 433. The 12 missing are Aerisvane's Wings, Blessed Bonds, Forbidden Gaze, Guiding Palm, Infernoclasp, Kingsguard, Merit of Service, The Dancing Mirage, The Deepest Tower, The Road Warrior, The Wailing Wall and Wylund's Stake.
- 86 entries are not in the pack. They keep the slug's spelling and are unused at run time.
- Intl trade unique names: 505 of 523 covered.

**Deviations.**
- The start-fetch flag lives in `cfg.release.auto_leagues` (`ReleaseConfig`, beside `unattended`), not as a new top-level `cfg.auto_leagues`. This avoids touching 22 `AppConfig` literals. The behaviour is the same.
- The table is also found in the pack folder's parent, so a checkout run with `data/generated` uses `appraiser/data/`.
- The panel's choice of the named candidate after another candidate is answered from the search cache, because it is the same name-only body.
- The new constant is `LEAGUES_START_DELAY_MS = 5_000`. No existing constant changed.

## Code review (0.4.1)

Seven findings on 5000e11..db54e2a. Each fix has a test. "Red" means the test failed with only the fix's `src` files stashed, and passed again once they were restored.

| # | Finding | What was done | Test, red before the fix |
|---|---|---|---|
| 1 | A named unique drops `type` from the trade query, but poe.ninja was still asked with the pack's first base. The right line could be missed, or the wrong base's line priced. | `PanelSession::open_plan` asks poe.ninja with no base when the session searches by name only (`unique_name_only`). The app's open and unique-change paths use it. The CLI skips the base filter in the same case (`Prepared::name_only`). | tz9 (`release_041.rs`): red, "poe.ninja has no price for this unique" for a line on another base |
| 2 | The named unique's candidate button read "(0 of 0 modifiers)". | `bridge.rs` shows the bare name on the named candidate's button when no modifier agrees, as `zh.named` does. | tz10: red, `"Andvarius (0 of 0 modifiers)"` |
| 3 | A name-alone table hit (the base is not the table's) named a unique even when the modifiers confidently identified another one. | `ZhUniqueNames::lookup_by` also reports whether the pair matched. A name-alone hit now yields to a modifier route that `Identified` a different unique. A pair hit still wins, as in tz6. | tz12 (`appraiser-core/tests/zh_names.rs`): red, `NamedUnique` "Decoy Choir" instead of `Identified` Hollow Choir |
| 4 | The parent-folder fallback for the table applied to any folder, and `--data-dir data` read the current folder. | The pack folder is made absolute first. The parent is read only when the pack folder is `generated` inside a folder named `data`. | tz11 (`appraiser-data/tests/zh_names_dir.rs`, a binary of its own because it changes the current folder): red on both the other-parent case and the relative `data` case |
| 5 | With `--unique Other` on a named item, the CLI still printed "named by its name: X". | With an override, the CLI prints "its name names X; searched as Y (base) as chosen with --unique", and nothing else. | tz7c (`appraiser-cli/tests/zh_names.rs`): red, "named by its name: Andvarius" |
| 6 | The `lg.saved_missing` notice cleared on any change of league. | The notice now clears only when the new league is in the stored list. Otherwise it names the new league, in the settings view and in the next check's note. | tl2c: red, the notice was null after a typed unlisted league |
| 7 | `help.league` described the 0.4.0 behaviour. | The en and zh-TW texts now cover the start fetch, its setting, and the typed unlisted league: it is kept, but checks stop until a league is chosen from the list. Both languages say the same. | none (text only) |

No vendor files or existing constants changed, and every test is offline. The core test from finding 3 was first named tz7, which clashed with the CLI's tz7, so it was renamed tz12.

Final run: `cargo fmt --check`, `clippy -D warnings`, `cargo test --workspace`: 117 targets, 805 passed, 0 failed, 3 ignored. That is six new tests (tz7c, tz9, tz10, tz11, tz12, tl2c) and one new target. The UI tests ran inside `tauri_gates`.
