# Pre-1.0 fixes from the creation→trial-3 retrospective (registered 2026-11-30, before implementation)

Source: a retrospective of one real character played from creation to the third ascendancy trial with the tool
(private; no character data here). The owner accepted its recommendations on 2026-11-30:

- **Spine change.** A target build is a hypothesis with dated gates, not a day-1 input. At creation, commit only to
  the shared, irreversible choices (class, ascendancy); decide a switch at a checkpoint from a measurement on the
  player's own export. This replaces point 4 of the 11-23 spine ("decide by enabler gates, not DPS-curve crossings").
  The tools for it (a switch curve on the player's export, gear rows) come after 1.0.
- **Before 1.0** only fixes to output that is already served and wrong or misleading, none of which moves a ranking:
  R3, R1, F1, F10 below, plus the `trade-query` default. (`readiness`, R2, only if these land by 12-06.)
- **After 1.0:** Sacrifice in the baseline (it would multiply affected builds by 1.30), switch curve, gear rows,
  EHP/mana columns, path vs notable split, `checkup --prev`.

Each gate below is written before the code; "red on old" means the new test fails on 9744f8c.

## R3 — wording and workflow
- R3a. `bridge` rendered for a target given by `--build`: no "Switch when the target is available"; says the
  switch-when-available rule was validated on guide targets only and that a switch should be measured on the
  player's export. Red on old.
- R3b. `bridge` rendered for `--skill/--class` (guide-style target): text byte-identical to old for targets with
  `playable_from` set; for the others only the header and the "unknown" cell of R1a differ. `bridge.compare` and
  `bridge.plan` unchanged (no code change there; `gated` / `use_target` and served lists identical).
- R3d. For `--build`, the header says the level is the gem and lowest-weapon-base level, not the build's gear.
- R3c. `harness/SKILL.md` carries the rule "no switch advice without a measurement on the player's export"; README
  says a ladder or planner build is a hypothesis, not a levelling plan. String tests, red on old.

## R1 — `switch` statements on tier-0 gems and weapons
- R1a. A tier-0 skill with no granting ascendancy notable (e.g. Shred) no longer prints "comes from an item or a
  reward" nor the header "not available from campaign gem drops". It says PoB gives the gem no tier, so its drop level
  is unknown from PoB data, and prints the gem-level → character-level requirement table from PoB (for Shred: gem 14
  needs 58, gem 20 needs 90, as PoB's data gives them). Red on old. Same header fix in `bridge`, whose stage cell reads
  "unknown" (not "not available yet") when `playable_from` is None; `gated` / `use_target` values unchanged.
- R1b. The weapon row no longer reads as "from level 1" alone: it states that the level is the lowest base of the
  type and lists the type's highest-level base with its level and damage from PoB (talisman: Maji Talisman, level
  79; the gate first said "the level-67 base", which is the base the retro's target used, not the highest). Red on old.
- R1c. `playable_from` / `act` unchanged for every entry of the frozen 16-entry switch key and for every active skill
  PoB lists (computed before and after; identical). S1/S2 counts unchanged. Existing switch tests pass.

## F1 — resistances now vs endgame
- F1a. `checkup --act N` (N = 1..6 or `endgame`, PoB's own list: Act 1 0% … Act 6 -50%, endgame -60%; any other
  value is an argparse error) reports each elemental resistance twice, now and endgame; chaos (not affected by the
  penalty in PoB) once. `--act` wins over a penalty the export sets; "endgame" is always -60%. On a synthetic gearless level-30 character, "now" at `--act 3` equals PoB's own
  FireResist/ColdResist/LightningResist with `resistancePenalty = -20`, and "endgame" equals them at -60. The
  below-cap flag uses the "now" values when `--act` is given. Red on old (no option).
- F1b. Without `--act`, every resistance number is identical to old; the row and flag name the penalty used (the
  build's own setting, -60% by default). Exact strings:
  flag `Resistances below cap at the endgame -60% penalty: Fire -29%.` (with `--act 3`: `... at the Act 3 -20%
  penalty: ...`, values now); row head stays `Resistances`, value cell `Fire -29%, Cold 5%, ... (endgame -60%
  penalty)`, with `--act` followed by `; endgame -60%: Fire .., Cold .., Lightning ..`; verdict from the "now" values.
  Deliberate test updates: `tests/test_smoke.py` l.630/633 (the old flag string). `thresholds` RPC called without a
  penalty returns output identical to old (`thresholds.margins` uses it).
- F1c. Sunder example: the check-up JSON with `--act 3` differs from the one without only in the resistance fields;
  value, groups, supports, next passives, gear and spirit rows are identical. `configTab.input.resistancePenalty` is
  equal before and after the measurement (nil included).
- F1d. `checkup --html`, with and without `--act`, renders the flag and the row in zh-TW naming the penalty; no
  English flag text leaks into the page.

## F10 — duplicated socket groups
- Exact copy: no item source, and every field PoB saves equal: for the group slot, Full DPS flag, group count and
  selected active skill; for each gem, in order, the gem, level, quality, count, enabled flags, corruption, skill
  part, stage and mine counts, selected minion and minion skill, and stat set; not their `*Calcs` twins, which only
  pick what the Calcs tab shows and which PoB fills lazily on the main group (the first version compared only gem,
  level, quality, count and enabled flags; Fable's review found two groups differing only in the selected minion
  would have counted as copies, and then that a duplicated main minion group was never matched through
  `skillMinionCalcs`).
  Copies are disabled, never removed, so group indices stay stable across every `checkup_prepare` call in
  `checkup.py`. Of k copies one stays enabled: the main group if it is one of them, else the last.
- F10a. A synthetic build whose Spirit skill group (Withering Presence) and damaging group appear twice as exact
  copies (same gems, levels, quality, enabled flags, no item source): the check-up disables one copy of each (the
  earlier one, unless it is the main group), free Spirit equals the single-copy build's value, the skill is listed
  once, and a flag names the disabled groups. Red on old.
- F10b. Groups that differ in any of those fields (tested: gem level, a gem's enabled flag, the selected minion with a
  non-minion main group in front; a main minion group and its copy are matched), and
  item-granted groups, are not touched.
- F10c. Sunder example (no duplicates): check-up JSON identical to old.
- F10d. The flag renders in `--html` (zh-TW). Commands other than check-up give identical output on the duplicated
  build (`checkup_prepare` is check-up only).

## Trade links default to Instant Buyout
- T1. `trade-query` builds links with `"status":{"option":"securable"}` by default; `--status available` gives the
  old URL byte for byte. Weights identical. Red on old. `--status` choices are PoB's five (securable, available,
  onlineleague, online, any). Only the CLI default changes: the `trade_query` RPC with no status still means
  `available`. The `harness/SKILL.md` usage line gains `--status`.

## Release notes
No 1.0 release-notes file exists yet. The README sentence of R3c (a ladder or planner build is a hypothesis) must be
carried into the release notes when they are written.

Gates approved with the edits above by Fable on 2026-11-30.

# R2 — `readiness <target build>` (registered 2026-11-30, before implementation)

Facts only: what the target's DPS is made of, sorted by how each piece is acquired, and the dated gates PoB data
can state. No verdict, no thresholds, no flags, no cumulative strip (the strip and the switch curve are after 1.0).
Input: one build (file, code or link). No character, no network.

Output:
1. Sources table: every `decompose` source at or above `--min` (default x1.05), with its multiplier, layer, one
   acquisition class, the level it can be worn from (gear), and a note. Classes: weapon (non-unique, rarity in the
   note; first registered as "rare weapon", renamed in Fable's code review); rare/magic gear;
   unique: boss drop (PoB's `Source:` line quoted); unique: drop/trade (PoB's league tag if any); rare jewel; unique
   jewel; tree node; jewel-gated node (the radius jewel that allows it, and that jewel's own class/source); ascendancy
   node; support (tier N); support with no tier (PoB gives no tier); condition kept by a piece (named); condition with
   no keeper (the allocated nodes, equipped items and socketed gems whose text names it); enemy-state condition.
2. Gates table: item level requirements (highest first); the weapon's base level and attribute requirements; the main
   skill's tier and PoB's gem-level → character-level table (tier 0: "drop level unknown from PoB data", R1 wording);
   jewel-gated nodes with their host jewel; uniques with a PoB source line; league-tagged uniques; attributes
   have/required; ascendancy points and notables; supports with no tier.

Gates:
- RD1. Sunder example: every source ≥ x1.05 has exactly one non-empty class; 0 boss-drop uniques; 0 jewel-gated
  nodes; the Rage condition row (no keeper) names at least one allocated or socketed piece whose text has "Rage".
- RD2. Synthetic build: an allocated notable not connected to the tree, allowed by a radius unique jewel (From
  Nothing) → the node row is "jewel-gated node" naming the jewel, and the gates table lists the jewel with PoB's
  source line. A unique with a PoB `Source:` line equipped → "unique: boss drop" with that source quoted.
- RD3. A tier-0 main skill (synthetic): the gates table prints the drop-level-unknown sentence and the level table.
- RD4. No verdict: the text has no "Flags" section and none of: "should", "not reachable", "WEAPON-GATED",
  "GEAR-FREE", "switch at", "is ready", "not ready" (the title word "readiness" is allowed).
- RD5. `decompose` output (text and JSON) on Sunder byte-identical before and after; `decompose.py` only gains
  fields if anything, no change in served values. Existing tests pass.
- RD6. Red on old: the `readiness` command does not exist at 9744f8c+49bd20f (new tests fail).

R2 gate edits from Fable's review (2026-11-30, approved with changes):
1. The unique class is "unique: PoB source line" with the line quoted; "boss drop" only when it starts "Drops from".
   RD2b: a unique whose line reads "No longer obtainable" is not labelled boss drop.
2. RD2: From Nothing's radius is around the keystone its variant names. Construction: the jewel with a variant in an
   allocated, connected socket; a notable within that keystone's radius allocated after the jewel; tree rebuilt; a
   hard assertion that the node is allocated and unconnected. The unique's raw text has no `Source:` line, so the
   lookup goes through PoB's unique list.
3. RD2c (pure Python on fabricated facts): host is a jewel → "jewel-gated node"; host is an allocated node →
   "node allowed by <node>"; unconnected with no host → "unconnected, no allowing piece found".
4. RD1: classes come from a closed registered set, no row falls to a default. Enabler rows are classed by the
   keeper's own piece; `skill_option` and `custom_mod` conditions get "skill option (config)" and "custom modifier
   (config)".
5. Conditions without a keyword scan print "not scanned", never "no piece names it". RD1b: Sunder's Armour Broken row
   is the enemy-state class without "no piece names it".
6. RD3: a tier-0 skill granted by an ascendancy notable names the notable, without the unknown sentence.
7. RD5: `decompose` after `readiness` in the same engine equals `decompose` before it; two `readiness` runs are
   byte-identical (sorted Lua iteration); `switch`, `enablers` and existing RPC handlers unchanged.
8. RD4 banned strings also: "JEWEL-GATED", "BOSS DROPS", "Cumulative strip", "Product of", "orders of magnitude",
   "not a regular drop", "lineage", "cannot", "must". No per-class product table.
9. `--json` carries the same class strings (RD1 asserts on JSON); uniques absent from PoB's list print "not in PoB's
   unique list"; weapon-swap slots excluded; RD6 includes a test for the SKILL.md line.
