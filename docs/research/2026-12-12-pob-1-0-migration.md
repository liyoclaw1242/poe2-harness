# Moving the harness and the appraiser to PoB-PoE2 1.0 data (registered 2026-12-12, before implementation)

Why: owner request 2026-12-12 (「可以把 1.0 修正進去嗎」). The 2026-12-07 hold ("wait for the 1.0 PoB data") is lifted:
upstream PoB-PoE2 shipped "1.0 Export (#2725)" (d6633d642, 2026-12-11), release v0.25.0, then five 1.0 fixes up to
76a451c47 (triggers, shield-type runes, implicit skills, five crashes, Bone Shrapnel/Frozen Spite).

## Facts (measured 2026-12-12)
- Local vendor: 601768bd1 (2026-11-10, 0.5 data), a plain clone (not a submodule, not committed). 107 commits behind
  origin/dev 76a451c47.
- Python suite on a scratch 1.0 checkout: 65 failed + 7 errors of 299 (0.5: 1 failure, the known cargo-offline one in
  `test_appraiser_payload::test_notices_carry_the_engine_texts`). Root causes (independent triage):

| # | Cause | Tests | Kind |
|---|---|---|---|
| 1 | `data.itemBases` is keyed by `Metadata/Items/...` id in 1.0; the display name is `base.name`; name lookups go through `data.itemBasesByName` / `data.getItemBase` (PoB `Modules/Data.lua:1164-1199`). Harness picks bases with `pairs(data.itemBases)` and by name (`rpc.lua:724, 1766, 3173, 3237`): template weapon is an id → item text fails to parse → `AddItem(nil)` crash; every off-hand probe fails → all off-hands "blocked"; Emerald jewel lookup nil; "highest base: Metadata/…" | guide ×8, retro switch row, smoke twister / offhand ×2 | harness |
| 2 | `activeItemSet.useSecondWeaponSet` → `activeItemSet.weaponSet` (1/2/3); the active set follows the main group (`CalcSetup.lua:1090`) | compare_3a weapon_set_label[on], s123 swap, smoke weapon_set_two | harness |
| 3 | 1.0 `tree.lua` carries no `node.recipe` (0_5: 875). PoB's own Anoint dialog filters on it too, so it is empty in PoB 1.0 | anoint ×10 | upstream gap |
| 4 | `TreeData/1_0` has no `tree.json`; node art is `skills.webp` + `spriteCoords` (no `ddsCoords`) | html icons ×3, names table | harness |
| 5 | `SkillType` aliases share values (Damage/Hit = 7, MeleeSingleTarget/Strike = 21); `feelTypeNames` reverses with `pairs` (`rpc.lua:3442`) → names vary run to run | html byte-identical | harness |
| 6 | `LifeLeechRate` → `LifeLeechRateTotal` (and ES) (`CalcOffence.lua:5230-5269`); harness reads the old keys (`checkup.py:484-495`, `rpc.lua:2952`) → no survival statement | survival ×6 | harness |
| 7 | Gems that are no longer gems in 1.0: Skeletal Warrior, Sigil of Power (item skills), Life Remnants, Supporting Fire (tree skills); "Shred" now only Wolf Shred | play_feel ×6, smoke mana, readiness tier0 ×2, survival g2c | test fixture |
| 8 | Thunderstep's base changed (Steeltoe → Studded Boots) | readiness ×2 errors | test fixture |
| 9 | Bows get no Default Attack (`CharacterMeleeSkills.lua:22-25` key "Any", `CalcSetup.lua:1915` never looks it up) | play_feel bow | upstream bug |
| 10 | Snapshots/numbers pinned on the 0.5 "sunder" fixture (smoke known numbers 199K vs 344K, survival, compare j3 4-6 = 67 sockets now, engine_en1, engine_reference, compare_3a, anoint text, play_feel fl6/fl8, cooldown supports, blasphemy ×3: Heightened Curse moved tier 1 → 5) | ~22 | value drift |
| 11 | `test_retro_fixes.py:285` starts the CLI with an env without `POB_SRC` | retro instant buyout | test env |
| 12 | Radius jewels give zero deltas on sunder (0_5 tree, while PoB inits the radius table from the newest tree, `Build.lua:521`) — not confirmed | compare j3 edit9 | open |

- Known from 2026-12-12 play: Living Bomb could not be made main; checkup then reported Fireball's value under its
  name and called its supports dead. **Not** a gem-id prefix problem (review): all 967 0.5 gameIds exist unchanged in
  1.0 and `gemsByGameId` resolves Living Bomb. Likelier: Living Bomb is `fromItem = true` (`act_int.lua:15261`), so
  `FindSkillGem` rejects it by name (`SkillsTab.lua:1266`), the same class as cause 7. To be reproduced first.
- Appraiser pins 601768bd1 in: `tests/test_appraiser_payload.py:16` (+ counts :19-20, TreeData list :63-64),
  `.github/workflows/appraiser.yml:25`, `.github/workflows/appraiser-release.yml:28`,
  `appraiser-app/tests/round_s.rs:414`, `appraiser-cli/tests/round_s.rs:160`; `harness/tests/data/engine_reference.json`.
- Appraiser datagen on 1.0: new `Bases/coin.lua` (`type = "Prospero's Coin"`, 2 bases) is in neither
  `BASE_TYPE_CLASSES` nor `NO_CLASS_TYPES` → `ti1` fails.
- Shields: trade2 (intl and tw, fetched 2026-12-12) still has only `armour.shield` 盾 / `armour.buckler` 輕盾 /
  `armour.focus` 法器. PoB 1.0 keeps `type = "Shield"` and names the kind by subType (`Item.lua`, #2748): Armour =
  tower shield, Armour/Evasion = targe, Armour/Energy Shield = crest shield, Evasion = buckler. **Pre-existing bug:**
  bucklers have been `type = "Shield", subType = "Evasion"` since 0.5, so `class_for_base` classes them as Shields and
  the Buckler row of `BASE_TYPE_CLASSES` never matches (the in-game clipboard class line is unaffected; only paths that
  go from a base to a class are).

## Plan (three rounds, each its own review → implement → red-on-old → code review → commit)

### Round 1 — harness on 1.0 (this spec)
1. **Vendor**: `git -C vendor/PathOfBuilding-PoE2 checkout 76a451c47` (fetch only; no edits inside vendor). The
   clone is not committed, so the pin lives in the repo's existing pin sites, all moved in round 1:
   `tests/test_appraiser_payload.py:16` (+ its counts and TreeData list), both workflows' `POB_COMMIT`, and the two
   Rust `round_s.rs` asserts (text-only changes; the appraiser code change stays in round 2).
2. **Bases (cause 1)**: "base by name" is `data.getItemBase(name)` alone (it already takes the first
   `itemBasesByName` entry, `Data.lua:1195-1198`). "Iterate bases" goes through one helper that yields each display
   name **once**, with the base `getItemBase` returns for it (34 names map to several ids, e.g. Studded Boots =
   `FourBootsDex4` / `FourBootsDex4Cruel`; hidden unique-only bases are skipped as today), so name-keyed maps and
   "highest base" are not silently overwritten. Every site goes through it: `rpc.lua:522, 527, 567, 724, 1766, 3173,
   3214, 3237` and any other `itemBases` use found by grep. Display text always shows `base.name`, never an id.
   `commands.add_item` raises a clear error when the item text did not parse (no more `AddItem(nil)`).
3. **Weapon sets (cause 2)**: slots carry `slot.weaponSet` (set 3 slots are named "Weapon 1 Set 3",
   `Common.lua:603`), so every `match("Swap")`-style test becomes a `weaponSet` comparison: `rpc.lua:1868, 1944, 2139,
   2918-2920, 4035-4055, 4126`, `trade.py:20`, `report_html.py:662`. "Active" = `build.itemsTab.activeItemSet.weaponSet`
   as resolved for the main group (`CalcSetup.lua:1090`, `env.weaponSet` when present); "inactive" = any other set.
   The RPC field `useSecondWeaponSet` is replaced by `weaponSet` (1/2/3); Python readers updated in the same commit.
   Labels name set 1/2/3. New test: a set-3 case (flag `AdditionalWeaponSet`, `ItemsTab.lua:1610`).
4. **Anoint (cause 3)**: when the loaded tree has no node with `recipe`, `anoint_candidates` returns a refusal
   (`reason: "no-recipes"`), the checkup section prints one line (EN/zh) "PoB 1.0 data has no anoint recipes yet; anoint
   advice is off" and the HTML section the same; no empty table, no crash. We do **not** build our own recipe table.
   Tests: 0_5 keeps 875 recipes, 1_0 has none. The synthetic anoint builds (12 of 19 tests fail today because they
   default to the 1_0 tree) are pinned to `treeVersion="0_5"` so the measuring path stays covered; new tests on a 1_0
   build cover the refusal (checkup text, HTML, RPC).
5. **Tree data (cause 4)**: all tree lookups (`icons.py:251`, `extract_zh_names.py:39`, `test_html.py:334`) are
   keyed by **the build's** tree version, not the latest (a 0_5 build such as sunder keeps `tree.json` + DDS; a 1_0
   build gets `tree.lua` + `skills.webp`; both paths coexist). Read `tree.lua` through the engine (a small luajit dump in `harness/tools`, same loader PoB
   uses) when `tree.json` is absent. Names table (`extract_zh_names.py`) uses it; `names_zh_tw.json` regenerated
   against 1.0 names. Node icons: emit the one `skills.webp` sheet once per HTML report and crop with CSS from
   `spriteCoords` (sheet → icon path → `{x,y,w,h}`; no image decoding in Python, no new dependency; ~530 KB per report,
   only when a 1_0 node icon is shown); when the sheet or a coord is missing the node has no icon (today's fallback;
   53 of 713 1_0 node icons, the masteries, have none). Gem icons unchanged.
6. **Deterministic type names (cause 5)**: build the reverse map sorted by name and take the first name per value.
7. **Leech keys (cause 6)**: read `*LeechRateTotal`, fall back to the old key.
8. **Unresolved gems**: first reproduce the Living Bomb case on 1.0 with a synthetic group (no private build). Whatever
   the cause, a socket group whose active gem did not resolve is reported as such in checkup ("gem not found in PoB
   data") and is never measured or labelled as another skill; its supports are not called dead. No gem-id rewriting.
9. **Fixtures (7, 8, 10, 11)**: swap the removed gems for 1.0 gems that keep each test's intent (a minion, a
   persistent buff, a cooldown skill, a tree-granted skill stays covered via its new form); Thunderstep with its 1.0
   base; pass `POB_SRC` through in retro. The sunder fixture stays a 0.5 export (it is our "old build on new data"
   case and the compare/refusal tests need its `targetVersion="0_1"`); its pinned numbers and the committed snapshots
   (`engine_reference.json`, `engine_en1_snapshot.json`, `play_feel_reference.json`, `anoint_reference.json`) are
   regenerated once on 76a451c47 with their own `--write` paths, **in a separate commit after items 2-8 are green**.
   That commit adds a "Rebaseline" note to this doc classifying each moved key by cause (data change in the 1.0 notes /
   recomputed quantity such as `*LeechRateTotal` / renamed base, checked against `RenamedBases_1_0.lua`, which reuses
   some old names for different bases); a move with no cause is a finding, not a rebaseline.
   **Plus a 1_0 fixture**: a synthetic build made through the engine on the 1_0 tree (no private build) that carries
   smoke known numbers, HTML icons (sprite path), byte-identical determinism, the anoint refusal and id-keyed bases.
10. **Bow default attack (9)**: upstream bug; mark that test `xfail(strict=True)` with the PoB line cited, so it turns
    red when upstream fixes it. **Radius jewel (12)**: investigate in this round; fix if harness, xfail-with-cite if PoB.
11. Memory follow-ups: 1.0 findings already noted (Price of Power wording, Pyromantic Pact, Covenant of Ghorr, two
    stat sets on ED/Fireball) are **not** in scope.

### Round 2 — appraiser on 1.0 (separate addendum before implementation)
Datagen reads the base **name** (`appraiser-datagen/src/lib.rs:304-306` takes the table key, which is a `Metadata/`
id in 1.0) with a rule for the 34 duplicate names (one entry per name, the `getItemBase` default); `Prospero's Coin` →
no class (one shared name; trade2 has no coin category); `class_for_base` uses PoB's `buckler` tag (all 51 Evasion
shields carry it, no other shield does; PoB uses it at `CalcSetup.lua:710`) → Bucklers, other shields → Shields
(fixes the pre-existing buckler bug; trade categories unchanged because trade2 has no split), pack
regenerated, smoke, version 0.4.0, CHANGELOG. Draft release only.
Added by the round 1 code review: the item compare reads the RPC's `weaponSet` (1/2/3) instead of `useSecondWeaponSet`
(`appraiser-app/src/compare.rs:437`; the harness keeps the old field, true iff set 2, until then), and
`weapon_set_number` (`compare.rs:602`) handles PoB 1.0's labels "All", "Set 3" and "Sets 1, 2" (`SkillsTab.lua:1447-1465`),
with a set-3 case in its tests.

### Round 3 — patchdiff past skill gates (separate spec, later)

## Not in scope
Editing vendor files; fixing PoB bugs upstream (we cite them); a hand-made anoint recipe table; new 1.0 mechanics the
harness does not read today (Decay, Guard, Prospero's coins).

## Acceptance (round 1)
- Full Python suite green on 76a451c47 (xfails listed above only, each with a PoB file:line).
- Red-on-old: each code fix (items 2-8) has a test that fails on the pre-change harness against 1.0 data.
- Determinism: `checkup --html` twice → byte-identical.
- No private build, path or name in fixtures, snapshots or docs.

## Fable review (2026-12-12): approve with required edits — all applied above
1. Gem-id prefix retry dropped: every 0.5 gameId exists in 1.0; Living Bomb is `fromItem` (cause-7 class); reproduce
   first, keep only "unresolved is reported, not mis-measured".
2. Bases: `getItemBase` alone; one entry per display name (34 duplicates); missed sites `rpc.lua:522, 527, 567, 3214`.
3. Weapon sets: compare `slot.weaponSet`, not slot names ("Weapon 1 Set 3"); define active; replace the
   `useSecondWeaponSet` RPC field; add a set-3 test.
4. Anoint: 12 of 19 tests fail because synthetic builds default to 1_0; pin them to 0_5, add refusal tests on 1_0.
5. Tree data keyed by the build's tree version; both paths coexist; 53 mastery icons have no sprite coord.
6. Add a 1_0-tree synthetic fixture.
7. Rebaseline in its own commit with a per-key cause note.
8. The payload pin test asserts vendor HEAD: move the pin sites in round 1.
9. Round 2: datagen keys bases by `name`, not the table key; rule for duplicate names.
Optional, taken: buckler via the `buckler` tag. Noted: `*LeechRateTotal` is recomputed, so leech numbers are value drift.

## Implementation notes (round 1, 2026-12-13)
What each item became, and every place the code did not take the plan's exact shape.
- **1. Vendor**: `vendor/PathOfBuilding-PoE2` detached at 76a451c47. Pin sites moved in their own commit.
- **2. Bases**: `rpc.lua` has one name lookup (`baseByName` = `data.getItemBase`) and one iterator (`eachBaseByName`: every
  display name once, sorted, with the base `getItemBase` returns); both fall back to name-keyed `data.itemBases` when
  the PoB copy has no `getItemBase` (a 0.5 checkout given to patchdiff). Every `itemBases` use in `rpc.lua` goes
  through them. `add_item` raises `item text did not parse (no known base): ...` instead of `AddItem(nil)`.
- **3. Weapon sets**: helpers `activeWeaponSet` (env.weaponSet, else the item set's `weaponSet`, else 0.5's
  `useSecondWeaponSet`), `inWeaponSet(slot)` (`slot.weaponSet`), `setSlotName`/`baseSlotName` (PoB's
  `weaponSetSlotName`/`baseWeaponSlotName`). Requirement keys of every weapon set are base slot names
  (`CalcSetup.lua:1300-1301`), so the "Swap" special cases became set-generic. `items` and `checkup_groups` return
  `weaponSet` (1/2/3); `useSecondWeaponSet` is gone; `trade.active_slots` maps to set 2 and 3 slot names. PoB labels a
  group on all three sets "All" (`SkillsTab.lua:1450`), not "Both". Set-3 tests: `checkup_groups`, the unmet
  requirement row, trade-query's blocked off-hand, readiness items.
- **4. Anoint**: `anoint_candidates` returns `{refused = true, reason = "no-recipes", treeVersion}` when no node of the
  loaded tree has a recipe; text, `anoint` command and HTML print the one line. The synthetic anoint builds are
  converted to 0_5 with PoB's own `TreeTab:ConvertToVersion` before the class is chosen.
- **5. Tree data**: `harness/tools/tree_dump.lua` loads `tree.lua` with `loadstring` as `PassiveTree.lua:70-98` does
  and prints the fields the harness reads; `icons.load_tree(src, version)` uses `tree.json` when present, else the
  dump (cached per process). **Deviation (transport):** the HTML writer needs the build's tree version, so the
  check-up JSON gains one key, `tree_version` (placed after `level`). Sprite icons: the sheet is one CSS class with
  the file's bytes as a WebP data URI, each icon a class with percentage `background-size`/`-position` (sheet size
  read from the WebP header, no decoding). **Deviation (names tables):** no saved poe2db pages existed, so the six
  list pages were fetched again (2026-12-13) for `extract_zh_names.py`; poe2db's zh Notable list does not yet list the
  new 1.0 Duelist notables, and Gems.lua now also names item- and tree-granted skills its gem pages do not list, so
  coverage on 1.0 names is 93% of notables and 92% of gem names; both names-table gates moved from 95% to 90% (owner:
  re-fetch when poe2db lists them). `base_names_zh_tw.json` (not in the plan) was re-extracted the
  same way from poe2db's base category pages (plus the three shield-kind pages): 1.0 renamed 43 bases and added
  daggers/swords, which broke the guide's per-type coverage gate; 11 names now carry another zh name because 1.0
  reuses old names for other bases (`RenamedBases_1_0.lua`).
- **6. Type names**: as planned.
- **7. Leech**: `checkup.survival` reads `*LeechRateTotal`, falling back to the old key; the coverage statements use
  the same value. **Finding:** PoB 1.0 parses "Life Recharges" (`ModParser.lua:2469`, `EnergyShieldRechargeAppliesToLife`),
  so it was removed from the unmodelled-recovery registry (its test instance went with it).
- **8. Unresolved gems**: reproduced on a synthetic Witch: "Living Bomb" pasted by name stays unresolved
  (`Unrecognised gem name`, `fromItem`, `SkillsTab.lua:1266`); the same group with the game's `gemId` resolves and is
  measured. Rule: an enabled gem with no gem data before any resolved active gem marks the group unresolved; it is not
  measured or named, `checkup_groups` lists it under `unresolved` (names, resolved supports), the check-up JSON under
  `unresolved_groups`, and the Skills section prints `Group N: <name>: gem not found in PoB data; not measured; its
  supports (...) are not judged.` (zh in the HTML). Not covered: an unresolved gem after the resolved active gem (it
  may be a removed support) is not flagged.
- **9. Fixtures**: Skeletal Warrior -> Skeletal Brute (persistent minion), Sigil of Power -> Whispers of the Damned
  (duration 8.0 s >= cooldown 6.0 s on the FL2 Witch, so still "keep up"), Life Remnants -> the Blood Mage notable
  Sanguimancy, Supporting Fire -> the Tactician notable Unleash Hell! (its tree-granted group made main), Shred
  (readiness tier 0) -> Rend, Thunderstep -> Studded Boots, the Blasphemy sweeps' support tier 4 -> 5 (Heightened
  Curse is tier 5), `POB_SRC`/`POB_LUAJIT` passed through in retro. New 1_0 fixture:
  `examples/builds/synthetic_witch_1_0.xml` (made by `tests/fixture_1_0.py --write`), carried by `tests/test_pob_1_0.py`.
- **10. Bow default attack**: `xfail(strict)` citing `CharacterMeleeSkills.lua:22-25` / `CalcSetup.lua:1915-1916`.
  **Radius jewel (12), cause found, PoB side:** 1.0 sets `PassiveTreeJewelDistanceMultiplier` to 0.84 (0.5: 1.2,
  `Data/Misc.lua:38`) and `setJewelRadiiGlobally` applies it to every tree version (`Modules/Data.lua:670-671`), so on
  sunder's 0_5 tree the radii reach 0.7x as far and no small passive is left in the jewels' radius. The harness equals
  PoB's tooltip; the "equals PoB, repeats" test stays, the "reaches small passives" part is `xfail(strict)`.
- **Owner/upstream findings, not fixed here:** with Withering Presence the enemy is Withered (PoB 1.0: increased damage
  over time taken, `CalcPerform.lua:914-917`) and Contagion's DPS follows the stack count, but Essence Drain's does not
  (FL5 now measures the state on Contagion); Brutality II reads x1.00 on Sunder in 1.0 (its new stat,
  `non_skill_base_all_damage_%_to_gain_as_physical`, gives a pure physical skill nothing in PoB).

## Rebaseline (round 1, on 76a451c47; recorded at cf4774a, after items 2-8 and the fixtures)
Regenerated with their own paths: `harness/tests/data/engine_reference.json` (`test_engine_reference.py --write`, three
runs equal). **Deviation:** EN1, AN8 and FL8 compare this tree with a commit before their feature, whose harness cannot
run on 1.0 data (it is what items 2-8 fix); they were re-recorded from this tree at cf4774a, stripped exactly as each
test strips them (EN1: the additive keys and new calls; AN8: the anoint section; FL8: play feel and anoint), so from
here on they pin "no served number moves" against 1.0 data. Every moved key, by cause:

| keys | cause |
|---|---|
| `ready.version` 0.23.1 -> 0.25.0; decompose header | PoB release (data change) |
| `load.latestTreeVersion` 0_5 -> 1_0 (both reference sets; `test_load_reports_versions`) | the 1_0 tree (data change) |
| `checkup_groups.useSecondWeaponSet` -> `weaponSet` | item 3 (RPC field replaced) |
| sunder `stats.{TotalDPS, CombinedDPS, AverageDamage, With*DPS, Speed}`; every `value`, `value_before/after`, `mult`, `base`, `bare`, support-set value and the Do-now / Supports rows of sunder (AN8, FL8, smoke 344K -> 543K) | Sunder's skill data in the 1.0 Export (d6633d642), recomputed |
| sunder `Life` 3198 -> 3275 and everything computed from it (`LifeUnreserved`, `LifeRegenRecovery` 95.9 -> 97.6, `TotalEHP` 10.98K -> 11.21K, `*MaximumHitTaken`, compare `life`/`ehp`/`max_hit` before/after/delta, survival rows and shares: flask 34.5% -> 33.7%, ES 15% -> 14%) | Greater Body Rune +60 -> +75 maximum Life (three socketed runes), data change |
| sunder group 1 Mace Strike: `source` Default Attack / `slot` / "Set 1" -> plain "Both" group; its value | PoB 1.0 no longer makes the saved Mace Strike the mace-and-focus Default Attack (cause 9's lookup, `CalcSetup.lua:1915-1916`) |
| Earthshatter, Seismic Cry, Mace Strike values and support multiples | their 1.0 skill / support data (recomputed) |
| "Brutality III" -> "Pure Brutality"; "Lightning Penetration" -> "Elemental Penetration" in support picks; Brutality II x1.30 -> x1.00 on Sunder (now a dead-support line) | support gems renamed / reworked in 1.0 (data change; Brutality II: see findings) |
| empty-weapon affix lists (AN8 synthetic builds, FL8 lich) | 1.0 item mod pool (`# to Level of all ... Skills` affixes), recomputed by PoB's trade generator |
| compare `skipped` gains "Weapon 1 Set 3" (other weapon set) | the third weapon set (#2684) |
| compare jewel socket count 19 -> 67 (`test_j3_edits_4_6`) | PoB makes a socket slot per socket of the newest tree (`ItemsTab.lua:339-349`), 1_0 has 67 |
| FL8 `fl2` / `lich` outputs (values, passive rows, Skeletal Brute rows, Spirit over-reserved by 8, ES +26 -> +13 per notable) | the fixture gems swapped (item 9) and the 1_0 tree's notables (Practiced Signs, Pure Energy, ... 1.0 tree data) |
| `tree_version` in every check-up JSON | item 5 (additive key) |
| `COOLDOWN_SUPPORTS`: Nova Projectiles II -> Burst Nova | support renamed in 1.0 (data change) |
| `switch:shred` Maji Talisman 61-114 -> 62-115 physical | base data change (one Maji Talisman id; read by display name, item 2) |
| `readiness:sunder`, `decompose:sunder` lines (DPS, layer and source multiples, Brutality II row gone, Urgent Totems III "no tier") | the Sunder / support / rune changes above; Urgent Totems III has no tier in 1.0 gem data |

No key moved without a cause found.

## Code review (round 1, 2026-12-13): pass with fixes — each finding and what was done
1. *(medium)* The appraiser's compare still reads `useSecondWeaponSet` from `checkup_groups`, and rpc.lua ships in its
   payload. The RPC returns it again, additive, true iff `weaponSet == 2`, next to `weaponSet`; tests assert both for
   sets 1/2/3 (`test_pob_1_0`, `test_appraiser_compare_3a`); EN1 lists it as additive; `engine_reference.json`
   rewritten (two keys added). The Rust change is in Round 2's scope above.
2. *(medium)* `extract_zh_names.py` read only the newest tree, so the zh table lost the 0_5-only notables (0_5
   coverage 100% -> 93%). It now reads the names of every tree version PoB carries, and `--keep` keeps pairs of an
   earlier table whose name PoB still has and the current pages no longer list (poe2db's pages list 1.0 names only).
   Re-extracted with `--keep` = the 2026-11-29 table: 0_5 notables 1224/1224; Duelist added to the class links. New
   assertion: 0_5 notable coverage >= 95%.
3. *(rule)* Both names-table gates are back at 95%. `tests/data/zh_names_not_upstream.json` lists the names poe2db's zh
   list pages do not carry (97 gem names: item- and tree-granted skills, new 1.0 gems, one tier-guard drop, three linked
   only as passives or with English text; 93 new 1_0 notables), checked against the fetched pages; they are out of the
   denominators, and the test fails when a listed name gains a zh name (remove it from the list) or stops being PoB's.
4. *(low-med)* `unresolvedGroup` treated a skill given by skillId (`grantedEffect`, no `gemData`, e.g.
   BloodbarrierPlayer) as "gem not found". Unresolved now needs no gemData, no grantedEffect and a name. Tests: a
   Bloodbarrier group by skillId is not flagged; the Living Bomb group with its game gemId resolves and is measured.
5. *(low)* The survival skill scan kept a group on sets 1 and 2 while set 3 was active (`both = set1 and set2`). It
   now uses the active set's own flag (`grp["set" .. weaponSet] ~= false`). Test with set 3 active (a non-Spirit
   skill: PoB keeps reserving skills on every set, `forcedBoth`).
6. *(doc)* Known limit: EN1, AN8 and FL8 are recorded from this tree at cf4774a, so they guard later changes, not
   round 1's own edits (those are covered by the red-on-old tests and the Rebaseline table).
7. *(nits)* `load_tree`'s luajit call decodes as UTF-8; the SkillType reverse map is one helper (`skillTypeName`);
   the anoint refusal says the build's tree has no recipes and names PoB 1.0 only for the 1_0 tree (zh likewise).
Not acted on (owner decision): Brutality II reading x1.00 on Sunder.

## Round 2 addendum (registered 2026-12-13, before implementation)
Measured on macOS with vendor at 76a451c47, appraiser at 0566d14 (0.3.4), no code changed.

### Facts
- **CI steps run on macOS:** `cargo fmt --check` green; `cargo clippy --workspace --all-targets -D warnings` green;
  engine payload built (49 MB, TreeData 0_1..1_0 + legion); dev-tools clippy + `dev_tiles` green; `--self-test` green.
  Not run here (Windows only): the windows-latest `check` leg and the `smoke` job (decoy window, faults).
- **`cargo test --workspace` (nothing skipped): 10 failures**, by cause:

| # | Test (file:line) | Cause | Kind |
|---|---|---|---|
| A | `d4_bases_have_types_and_iron_ring` (datagen `tests/pack.rs:157`) | bases.json `name` is the `Metadata/` id: 1910 of 1910 (datagen `lib.rs:304-306` takes the table key) | code |
| B | `ti1_every_base_type_has_a_class_or_is_listed` (`pack.rs:319`) | `Prospero's Coin` type (2 bases, `Bases/coin.lua`) in neither table | code |
| C | `d10_luajit_pack_equals_the_lua54_hashes` (`pack.rs:666`) | SHA-256 of the 601768bd pack; mods.json differs first | pin |
| D | `d7_text_matching_agrees_with_pob_trade_hashes` (`pack.rs:254`, and `:258` behind it) | tally hit 6035 / ambiguous 144 / wrong 61 / none 344 (denominator 6584; 0.5: 5668/120/16/208 of 6012): hit+ambiguous 93.85% < 95% (0.5: 96.27%), hit 91.66% < 92% (0.5: 94.28%); wrong 0.93% (0.5: 0.27%) passes the 1% gate. `Data/TradeSiteStats.lua` is unchanged since before 601768bd (stats.json byte-identical, 8213), while the 1.0 mod texts moved ("inflict" vs "cause Bleeding", "fire an additional Arrow", "Surpassing chance ... Projectile") | upstream gap |
| E | `en2_cp3_compare_rows_equal_the_reference` (app `tests/engine.rs:740`) | literal "Life +37", now "Life +38" (rows equal the regenerated reference; sunder Life 3198 -> 3275, Greater Body Rune) | value drift |
| F | `ui2_node_tests_render_and_mount` (`tests/tauri_gates.rs:233`): `ui-tests/compare.test.js:68` | one skipped line expected, two now: compare skips "Weapon 1 Set 3" too (third set, #2684) | value drift + code (G2) |
| G | same, `ui-tests/compare3a.test.js:85, :103` | literal "PoB 0.23.1"; the engine reports 0.25.0 | value drift |
| H | `en8_engine_crate_has_no_network_or_tauri_dependency` (`engine.rs:459`), `cr1_dependency_rules` (`sources.rs:56`) | `cargo tree --offline` needs every target's crates; CI runs `cargo fetch --locked` first | local env |

  Python `tests/test_appraiser_payload.py`: 3 pass, 1 known cargo-offline failure (as in round 1).
  The release workflow regenerates the pack and runs all of the above, so today it would fail at A-D.
- **Re-measured after regenerating `data/generated/` on 76a451c47 (old code) and `cargo fetch --locked`:** 7 failing
  tests: A, B, C, D, E, F+G (one `ui2` test), and **`u7_in_pack_leave_one_out...` (`appraiser-core/tests/phase43.rs:138`,
  0 uniques: every `pack.base(base_type)` misses on id-named bases, cause A)**. H passes once the crates are fetched.
  `data/generated/` is gitignored (`.gitignore:19`); the release workflow regenerates it (`appraiser-release.yml:104`).
- **Pack on 1.0** (`appraiser-datagen` into scratch): 8213 stats (=), 10753 mods (0.5: 9569), 1910 bases (1769),
  435 uniques (=). Bases: 1842 display names, **34 shared by 102 ids** (all same `type`; 11 differ in level, Shrine
  Sceptre's three Purity variants now share one name, 0.5 had "Shrine Sceptre (Purity of X)"); 301 bases are
  `hidden`. PoB's default per name: not hidden, lowest level, lowest id (`Data.lua:1183-1192`, `getItemBase`).
  vs 0.5: 51 names gone (29 in `RenamedBases_1_0.lua`, 7 more reused there for other bases; the rest are removed
  greatswords, traps, daggers, Shrine variants), 124 new. 5 uniques moved base (Thunderstep, Hyrri's Ire, Vis Mortis,
  Alpha's Howl, Collapsing Horizon); 6 unique base lines unresolved, the same 6 as on 0.5 (variant-prefixed lines).
  No appraiser source, test or fixture names a removed or renamed base.
- **Shields:** 202; the `buckler` tag is on exactly the 51 `subType = "Evasion"` shields and nothing else; 2 shields
  (Golden Flame, Golden Shield) have no subType. Old pack: 49 buckler-tagged, all classed Shields.
- **Weapon sets in the app:** `compare.rs:437` reads `useSecondWeaponSet` (the RPC still returns it, true iff set 2);
  `weapon_set_number` (`:602`) maps "Set 1"/"Set 2"/else, so "All", "Set 3" and "Sets 1, 2"/"Sets 2, 3" (labels from
  `SkillsTab.lua:1447-1465`) fall to set 1 or 2; `weapon_set_msg` (`:775`) shows "All" as "Both (uses set N)";
  `slot_key` (`:871`) has no "Weapon 1/2 Set 3" (falls to `cmp.slot.other`). Used by the compare header
  (`:1240`), the spirit line (`spirit.rs:302`) and the picker (`:804`). A saved choice keyed on "Both" stops matching
  a three-set build's "All" (falls back to automatic; acceptable).
- Not PoB-shaped / unaffected: `lang.rs` holds class tables only (輕盾 = Bucklers already), `ninja.rs` maps classes,
  `query.rs:31` already has `armour.buckler`; `release.py`'s payload list needs no change.

### Plan (each code change red on the old code first)
1. **Base names** (`appraiser-datagen/src/lib.rs` `read_bases`): `name` = the base's `name` field; group by name and
   keep one entry, PoB's default (not hidden < lowest `req.level`, missing = 1 as PoB < lowest id); schema stays 4
   (no id field). Of the 34 shared names, 10 differ in tags, 23 in implicit, 18 in `req` (11 of them in level). No
   differing tag is a spawn-weight key in `Mod*.lua` except Runemastered Aberrant Sledge's `no_*_spell_mods`, a
   hidden unique-only base (uniques roll no affixes), so tiers and ilvl caps are unchanged. The kept entry's level,
   signature and implicit describe one variant: Ascetic Garb keeps the level-45 one, Shrine Sceptre keeps Purity of
   Fire. Tests: `Iron Ring` found (A, u7 turn green), no name starts with `Metadata/`, names unique, `Studded Boots` =
   level 28, `Ascetic Garb` = 45, Shrine Sceptre's implicit = Purity of Fire, Runemastered Torment Club present once.
2. **Coin** (`appraiser-core/src/tiers.rs`): `"Prospero's Coin"` into `NO_CLASS_TYPES` (one shared name, no trade2
   category). Test: B.
3. **Bucklers** (`tiers.rs` `class_for_base`): a `Shield` with the `buckler` tag -> "Bucklers", other shields ->
   "Shields" (cite `CalcSetup.lua:710`); the unused `("Buckler", "Bucklers")` row stays (no constant edits). Tests:
   Leather Buckler -> Bucklers, Golden Shield -> Shields; `ilvl_cap` for class Bucklers finds a cap (None today);
   an identified buckler's trade query uses `armour.buckler`; a unique on a buckler base is identified under class
   Bucklers (the class also feeds `pack.rs:164`, `identify.rs:142`, cli `lib.rs:2227`).
4. **Weapon sets** (`appraiser-app/src/compare.rs`): `BuildFacts.weapon_set: u8` from the RPC's `weaponSet`
   (fallback `useSecondWeaponSet` -> 2/1); `weapon_set_number(label, active)`: "Set N" -> N, "Sets a, b" -> active if
   listed else the first, "Both"/"All" -> active. `weapon_set_msg`: "Set 3" and "Sets ..." shown as such, "All" gets
   `ws.all` (EN/zh). `slot_key`: Set 3 slots get `cmp.slot.weapon1_set3/weapon2_set3`. Tests (`compare_3a_app.rs`):
   set-3 cases for every label including "Sets 1, 3", a three-set build's header says set 3 (PoB's rule,
   `SkillsTab.lua:1425-1436`); ui-tests count one skip line per other set.
5. **Pinned literals** (E, F count, G): `engine.rs:740` keeps its format literal ("Life +{n}") with the number taken
   from `engine_reference.json` (rows are already checked through `row_msgs`, `:706-730`; this is the one independent
   check of the printed format); `compare3a.test.js:85, :102` read the version from the reference file, never from the
   view under test; each change noted with its cause (table above).
6. **d10 (C)**: stays a hash pin, re-recorded for 76a451c47 and renamed `d10_pack_hashes_at_the_pob_pin` (no longer
   lua54 vs luajit); the CI skip list entry is renamed with it.
7. **D7 (D)** — option (a), hardened: thresholds untouched; D7 `#[ignore]` with the reason (PoB's
   `TradeSiteStats.lua` not refreshed for 1.0); an always-run companion asserts the SHA-256 of the vendor's
   `TradeSiteStats.lua` equals the stale file's (an upstream refresh turns it red) **and** the exact D7 tally
   (6035 / 144 / 61 / 344), so matcher regressions cannot hide behind the ignore. CHANGELOG says it plainly: lines from
   1.0's reworded mods may go unpriced until PoB refreshes its trade stat list. Option (b) (a committed trade2 stats
   snapshot as datagen input) stays for later.
   **CI skip list** (`appraiser.yml:97-101`): the new datagen tests (base names, companion) are **not** added: the
   check job already fetches PoB at the pin (for the payload), the pack takes seconds, and the companion is the
   upstream tripwire, so it should run on every push. The listed tests stay as they are (no gate edits).
8. **Pack**: `data/generated/` (gitignored, local) regenerated on 76a451c47 before measuring and again after 1-3; the
   failure list is re-taken on it before acceptance is claimed.
9. **Release**: version 0.4.0 in `Cargo.toml`, the README's User-Agent and the CHANGELOG (zh first, then EN): 1.0 data, bucklers, third weapon set.

### Not in scope
Vendor edits; PoB bugs (cited only); a hand-made stats or base table; Prospero's Coin pricing; new 1.0 item classes
beyond today's unknown-class handling; changing thresholds (D7 95%, D7 hit 92%, wrong 1%) or other constants.

### Acceptance
- macOS: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace`
  green after `cargo fetch --locked` (only D7's ignore, if the owner takes (a)); `test_appraiser_payload.py` green
  but for the known offline case.
- Red-on-old: plan items 1-4 each have a test that fails at 0566d14 against 1.0 data.
- CI `appraiser` green on both legs and the Windows smoke job; the release workflow's datagen tests green.
- Tests offline; no private build, path or name; no game art; no other tools named; trade links stay instant buyout.
- Version 0.4.0 + CHANGELOG; **draft release only** — publishing waits for the owner's explicit 「可以」.

## Fable review (round 2 addendum, 2026-12-13): approve with required edits — all applied above
1. Row D: the 92% hit gate (`pack.rs:258`) fails too (91.66%); record both and the tally 6035/144/61/344.
2. The failure table was taken before regenerating `data/generated/` (meta still 601768bd); regenerate, re-list
   (now also `u7`, `phase43.rs:138`).
3. Item 6: `data/generated/` is gitignored and regenerated by the release workflow, so "generated == committed" is a
   tautology; keep d10 as a hash pin, re-recorded for 76a451c47 and renamed.
4. Item 5: keep the printed-format literal at `engine.rs:740` with the number from the reference; the ui test reads
   the version from the reference file, not from the view under test.
5. Item 1: state the tag/implicit/req differences (10/23/18), that no differing tag weights a mod (checked: one
   exception, a hidden unique-only base), and which variant the kept entry describes; missing level sorts as 1.
6. D7: option (a), hardened with the TradeSiteStats.lua hash and the exact tally in an always-run companion; miss
   rate in the CHANGELOG in plain words.
Also: a unique-buckler identification case (item 3); a "Sets 1, 3" case (item 4); decide the CI skip list (item 7).

## Implementation notes (round 2, 2026-12-13)
Commits 000874a (bucklers, coin), 8cad940 (datagen, d10, D7/U7), c545987 (weapon sets), c564c8a (test literals),
dc96d56 (0.4.0). What each item became, and every place the code did not take the plan's exact shape.
- **1. Base names**: as planned (`read_bases` keys by `name`, falls back to the table key for a 0.5 checkout; PoB's
  order with a missing level sorting as 1). 1842 bases. Test `d4b_bases_are_named_once_by_display_name_as_pob_picks_them`.
- **2-3. Coin, bucklers**: as planned. `tests/buckler.rs` (synthetic): class, coin, a unique on a buckler base
  identified under Bucklers, a buckler of unknown base gets the buckler bases' item-level cap.
- **4. Weapon sets**: `BuildFacts.use_second_weapon_set` became `weapon_set: u8` (`active_weapon_set`: `weaponSet`,
  else `useSecondWeaponSet`, else 1); `weapon_set_number(label, active)` follows `SkillsTab.lua:1425-1436`. New keys
  `ws.set3`, `ws.all`, `ws.sets`, `cmp.slot.weapon1_set3`, `cmp.slot.weapon2_set3` (EN/zh). The skip sentence ("the
  other weapon set") is unchanged. Test `r2_third_weapon_set_labels_numbers_and_header` ("Sets 1, 3" included).
- **5. Literals**: `engine.rs` keeps "Life +{n}" with n from the reference; `compare3a.test.js` reads `ready.version`
  from `engine_reference.json`; `compare.test.js` counts one skip line per skipped slot of the reference and fails on
  an unnamed ("Another slot") line.
- **6. d10**: renamed `d10_pack_hashes_at_the_pob_pin`, re-recorded on 76a451c47 (stats.json unchanged); CI skip
  entry renamed.
- **7. D7**: as planned; companion `d7b_stale_trade_stats_and_the_d7_tally_are_pinned` (file SHA-256 aaa6a77e...,
  tally 6035/144/61/344). Not added to the CI skip list (reason in the plan).
- **Deviation, found after regenerating the pack: U7** (`appraiser-core/tests/phase43.rs`, runs only where a pack is
  present, i.e. locally and in the release workflow) fell to identified-as-itself 93.8% < its 95% gate (0.5 pack on
  the same code: 95.2%). Same upstream cause as D7: 1.0 reworded unique lines ("Rain Skills fire an additional
  Projectile", "Intimidate enemies when they Hit you", "increased maximum Charges", The Taming's wind lines) that
  the stale `TradeSiteStats.lua` does not carry, so Beira's Anguish, Double Vision, Kaom's Heart, Nascent Hope,
  Ngamahu's Chosen and The Taming resolve too few lines and are offered, not identified; none is identified as a
  wrong unique. Treated as D7: gate untouched, U7 `#[ignore]` with the reason, companion
  `u7b_counts_on_the_1_0_pack_are_pinned` (pack of 76a451c47; 419 / 393 / 26 / 0 / 0, 390 shared, no wrong, no
  leave-one-out or short identification). **Owner:** confirm this treatment (no new data source).
- **8. Pack**: `data/generated/` (gitignored) regenerated on 76a451c47 with the new datagen; the 0.5 pack was kept in
  scratch only for the U7 baseline.
- **9. Release**: 0.4.0 in `Cargo.toml` / `Cargo.lock` / the README's User-Agent; CHANGELOG states the ~6% miss rate.
  No tag, no release: the draft is made by the release workflow when the owner tags; publishing waits for 「可以」.
- **Red-on-old** (scratch worktree at e12db3c, new tests only, own target dir; both removed): d4, d4b, ti1, d10 and
  all four `buckler.rs` tests fail; `compare_3a_app` does not compile on the old API, and an old-API probe gives
  "Set 3" -> 1 and "Another slot" for "Weapon 1 Set 3"; the ui test `CP8` fails on the old slot names. d7b passes on
  old code, as a pin should.
- **Final (macOS, after `cargo fetch --locked`):** fmt and clippy -D warnings green (dev-tools too);
  `cargo test --workspace` 781 passed, 0 failed, 3 ignored (cp6 helper, D7, U7); `dev_tiles` and `--self-test` green;
  `python3 -m pytest -q tests` 321 passed, 1 skipped, 2 xfailed (en8/cr1 and the payload notice test pass once the
  crates are fetched). Not run here: the Windows CI leg and the Windows smoke job.

## Code review (round 2, 2026-12-13): pass with fixes — each finding and what was done
1. *(high)* d7b hashed the raw bytes of `TradeSiteStats.lua`; a Windows checkout (`core.autocrlf`, PoB's
   `* text=auto`) is CRLF, so the check and release jobs would go red. d7b now hashes with CRLF read as LF
   (`lf_sha256`; a lone CR stays content); new `d7c_a_crlf_checkout_hashes_as_the_lf_file` checks a CRLF copy of the
   file hashes as the LF file (the raw CRLF hash is 907d3fa2..., not the pinned aaa6a77e...). 389bb69.
2. *(medium)* u7b skipped silently without `data/generated/`, which `appraiser.yml` never made, so it never ran in CI.
   The check job now generates the pack before Test (the release workflow's command); u7b fails instead of skipping
   when `CI` is set and the pack is missing (checked: `CI=1` with no pack fails, without `CI` it skips). With the
   pack present in CI, the other pack-reading tests (U7b, loader and CLI checks that skipped there) run too. fa82989.
3. *(low)* u7b's failure messages now say: run U7 with `--ignored`; if >= 95% as itself, remove its `#[ignore]`, else
   re-record. fa82989.
4. *(nits)* CHANGELOG 0.4.0 now also says a small share of lines (about 0.9%, up from 0.3%) may match a different trade
   stat and six uniques are offered as candidates instead of identified, until PoB refreshes its list (zh keeps the
   unique names in English, not guessed zh names) (4d9696e). New `r2_an_identified_buckler_is_searched_in_the_buckler_category`:
   the query uses `armour.buckler` and keeps the instant-buyout default; it passes on the old code too (the
   category comes from the copied class line), so it is a pin, not a red-on-old fix (bf91f29). The
   `--skip d7_text_matching...` entry is gone from `appraiser.yml` (D7 is ignored in the code). fa82989.
After the fixes (macOS): fmt and clippy -D warnings green; `cargo test --workspace` 783 passed, 0 failed, 3 ignored;
`python3 -m pytest -q tests` 321 passed, 1 skipped, 2 xfailed. The Windows legs (CRLF path, pack step) run on push.
