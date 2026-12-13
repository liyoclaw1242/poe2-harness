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
