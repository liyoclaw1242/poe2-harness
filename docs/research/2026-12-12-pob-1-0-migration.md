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
