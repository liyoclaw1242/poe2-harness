# Item compare, phase 3b: flasks, charms and jewels (registered 2026-12-03, before implementation)

Why: the last part of phase 3 (docs/research/2026-12-04-appraiser-compare-phase3a.md, "Out of scope"). Today
`compare_item` returns `skipped: [{slot: "Flasks"|"Charms"|"Jewel sockets", reason: "not compared yet"}]` for these
(rpc.lua `COMPARE_NOT_YET`, ~3870/3910), in the harness `compare` command and in the appraiser panel. This round
compares them the way PoB's own item tooltip does. Builds on phases 2 and 3a (their binding edits hold).

## PoB facts (vendor/PathOfBuilding-PoE2/src)
- Flask tooltip: `calcFunc({ toggleFlask = item })` against the base output; header "Activating this flask will give
  you:" or "Deactivating…" when `mainEnv.flasks[item]` (ItemsTab.lua:4381-4387). `toggleFlask` adds or removes the
  item in `env.flasks` (CalcSetup.lua:1718-1724). Only Flask 1 (life) and Flask 2 (mana) exist; a flask's effects
  count only when its slot is `active` (CalcSetup.lua:1426-1429).
- Charm tooltip: `calcFunc({ toggleCharm = item })`, same headers (ItemsTab.lua:4416-4423; CalcSetup.lua:1725-1731);
  the counted number is capped by `CharmLimit` (CalcSetup.lua:1009, 1688-1689; CalcPerform.lua:1781, 1840).
- Jewels go through the ordinary slot loop (ItemsTab.lua:4425-4441) after `UpdateSockets()`: tree sockets `Jewel
  <nodeId>` (inactive when the node is not allocated), item sockets `<parent> Jewel Socket i`, validity from
  `IsItemValidForSlot` (unique/sinister/Lich/charm-socket rules, ItemsTab.lua:2646-2695); radius jewels are applied by
  the calculator itself (`env.radiusJewelList`).

## Behaviour
- **Flask / charm.** `compare_item` returns one row with `kind: "toggle"`, `slot: "Flask"|"Charm"`, `action:
  "activate"|"deactivate"` (deactivate when that exact item is the one already counted), measured with `toggleFlask` /
  `toggleCharm` on a fresh misc calculator (the same fields as a slot row: main multiple, Full DPS ratio, EHP, life,
  ES, mana, resistances, attributes, max hits, movement speed, spirit). The row names the equipped item of that type
  for reference, not as the one replaced. Requirement notes as for other items (level, attributes). A flask or charm
  whose effect PoB does not model shows a row with no changes and the line "no change in the values shown".
- **Jewel.** The slot loop runs for jewels exactly as for other items, after `UpdateSockets()`: one row per allocated
  tree socket and valid item socket, in PoB's slot order, each named by PoB's slot label plus the jewel equipped there
  (or "empty"). No sorting by value and no cap in the engine; the panel shows all rows (it scrolls). A jewel valid in
  no allocated socket: `skipped` "no allocated socket".
- **Harness.** `compare` (CLI and `--json`) prints these rows; `COMPARE_NOT_YET` and the "not compared yet" line in the
  notes are removed; IC notes updated. The check-up, anoint, feel and every other command are untouched.
- **Appraiser.** The compare section renders toggle rows with the header "Activating this flask" / "Deactivating this
  charm" etc. (i18n keys, both tables) and jewel rows with a socket label: tree sockets as "Jewel socket N" numbered in
  PoB's slot order (the node id is not shown), item sockets as "<parent slot> socket N" through the closed slot table;
  unknown labels use the generic line (phase 2 edit 9).

## Gates
- J1. Flask: on the sunder build, a written life flask text gives one toggle row whose numbers equal PoB's
  `calcFunc({toggleFlask=item})` vs the base output (fresh misc calculator, edit 8 tolerance of the engine doc), and
  `action` follows `mainEnv.flasks`; a flask whose base is the equipped one's but with different mods activates (it is
  a different item object). Deactivate case: the build's own equipped, active flask's text gives `deactivate`.
- J2. Charm: same as J1 with `toggleCharm`; a build at its charm limit is noted (whatever PoB counts is what is shown;
  no limit logic outside PoB).
- J3. Jewel: on the sunder build (or a synthetic build made in the test with two allocated jewel sockets, one empty,
  one holding a jewel), a written jewel text gives one row per allocated valid socket, each equal to PoB's
  `calcFunc({repSlotName, repItem})` for that socket; a non-allocated socket gives no row; a unique jewel against a
  socket that refuses uniques gives no row there; a jewel valid nowhere gives the skip line.
- J4. Harness `compare` CLI/JSON show the new rows; no verdict words; `test_compare.py` updated (IC5's flask/jewel
  skip assertion replaced by these gates); every other harness test passes; EN1's snapshot: the existing ring and
  two-handed calls are unchanged (the flask/charm/jewel calls are new reference entries, regenerated three identical
  times).
- J5. Appraiser: real-engine CP3-style test for one flask, one charm and one jewel equal to the new reference entries
  (`en2_` prefix, Windows and macOS CI); fake-engine view tests for activate/deactivate headers, jewel socket labels,
  "no change in the values shown", the skip line; UI2 node tests in both languages; no raw Lua strings in zh-TW; the
  420 px layout check with a jewel result of five rows.
- J6. No served number moves for other items: ring/armour/weapon rows byte-identical to before (existing tests pass).
- J7. Red on old (01e2178). CHANGELOG Unreleased (both languages), harness SKILL.md/README notes updated.

## Out of scope
zh-TW items (phase 4); choosing which socket or flask slot to replace beyond PoB's tooltip behaviour; changing the
build's active-flask configuration.

## Edits from the gate review (Opus, 2026-12-03; binding, they replace the text above where they conflict)
Probes on sunder (harness engine, no network): Flask 1 Ultimate Life, Flask 2 Ultimate Mana, Charm 1 Sapphire, Charm 2
Thawing, Charm 3 empty; every flask/charm slot `active=false` (env.flasks/charms empty), charm limit 2; 3 of 19 tree
jewel sockets allocated (7960, 26196, 54127), each with a jewel; no item jewel sockets; headless `initSockets=true`,
`activeSocketList=nil`. The misc calculator is `calcs.getMiscCalculator(build)` in CALCULATOR mode (combat mode on,
CalcSetup.lua:930-937), so a toggled copy counts through env.flasks/charms without an active slot or config.
1. `action` is always "activate" (a parsed copy is a new object; `mainEnv.flasks[copy]` is always nil; text matching
   is unreliable). No Deactivating keys. When an equipped item in an active slot of the same type has the same name
   and base, the row has `already_active: "<slot>"` and the panel adds "An item with this name is active in <slot>."
   Test: a build with Flask 1 active (made in the test), given that flask's own text → activate, `already_active:
   "Flask 1"`, numbers equal to `calcFunc({toggleFlask=copy})`.
2. J2 uses a charm whose toggle changes a shown field (For Utopia, written in the test), equal to PoB's
   `calcs.getMiscCalculator(build)` output for `{toggleCharm=item}` after `recalc()`, edit 8 tolerance. J1 asserts a
   flask row with every change zero, the line "no change in the values shown", and equality to PoB; the doc records the
   flask texts tried that changed no shown field. The EN2 charm reference entry is For Utopia.
3. Charm rows carry `charms_empty: {before, after}` from `output.EmptyCharms` (CalcPerform.lua:1841). When `before ==
   0` the panel says the build already uses its N charm slots and PoB counts this charm ahead of the equipped ones.
   Test: sunder with Charm 1 and 2 made active in the test (limit 2) plus For Utopia: row equals PoB, note shown.
4. J3: `UpdateSockets()` is called before the slot loop; on sunder the 16 unallocated sockets give no row; STATE plus
   `checkup`/`feel_skills` JSON identical before and after a jewel compare in one process.
5. Jewel rows ordered by `itemsTab.slotOrder`; non-jewel row order unchanged. Deviation from PoB's tooltip value sort
   (ItemsTab.lua:4510-4533) stated: no ranking.
6. Each jewel row carries `socket: {kind:"tree", index:n}` (n = PoB's `Socket #n` from `activeSocketList`,
   ItemsTab.lua:1754-1757) or `{kind:"item", parent:"<slot>", index:i}`; the panel renders only from these. Test: sunder
   7960=1, 26196=2, 54127=3; a socket refusing the jewel does not renumber the others.
7. Item sockets measured when the parent item has `jewelSocketCount >= i` (CalcSetup.lua:1446-1450) and
   `IsItemValidForSlot` passes. Test: a synthetic parent with `Sockets: J J` gives two rows "<parent> socket 1/2"; a
   unique jewel gives no row there (ItemsTab.lua:2686); the other weapon set's item sockets go to "other weapon set".
8. Limited uniques: PoB's tooltip rule (ItemsTab.lua:4475-4488). Test: a build with a written "Limited to: 1" unique in
   socket A; its copy gives exactly the socket A row.
9. J3 adds a written radius jewel whose row equals PoB; comparing A, then B, then A gives identical A rows (GlobalCache,
   CalcSetup.lua:171-183, 215-226).
10. EN1: the new reference calls run inside EN1's sequence before `anoint_candidates`/`feel_skills`; the recorder and
   test take an explicit list of these new calls (by index), exclude their results, and name them in the snapshot's
   `about` (as phase 3a edit 9); every other call byte-equal to the snapshot.
11. Toggle row keys exactly: `kind`, `slot` ("Flask 1"|"Flask 2"|"Charm"), `action`, `equipped_items` (slot, name,
   active), `already_active`, `charms_empty` (charms only), plus the slot-row number fields; no `offhand`;
   `requirements.own` holds Level only. Jewel rows = `ROW_FIELDS` plus `socket`. Tests assert the exact key sets;
   `ROW_FIELDS` for other items unchanged (J6). New slot names join the closed `slot_key` table in both languages.
12. Add the "no allocated socket" arm to `skip_msg` and its key in both tables. Remove `cmp.skip_not_yet`, the "not
   compared yet" arm and their fixtures (tests/cp/mod.rs ~508, ui-tests/compare.test.js ~100). Rewrite IC5 in
   docs/research/2026-12-03-item-compare.md. Update cli.py ~1116 and SKILL.md ~104-105.
13. PoB facts corrected: jewel sockets are `inactive` only after `UpdateSockets()` (never set headless before it); a
   copied flask or charm is a new object, so PoB's Deactivating header cannot occur in this tool.

Gates approved with these edits by Opus on 2026-12-03 (Fable rate-limited until 2026-12-05; owner allowed Opus).
