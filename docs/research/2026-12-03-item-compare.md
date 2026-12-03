# `compare`: a copied item against the player's build (registered 2026-12-03, before implementation)

Why: the engine half of the item-compare feature (architecture: docs/research/2026-12-02-item-compare-architecture.md).
It needs none of the owner's open appraiser decisions: it is a harness command and an RPC the appraiser's engine
can reuse later. Input: a build (file, code or link) and an item as the game copies it (Ctrl+C or Ctrl+Alt+C text,
English client), from a file or stdin. Output: for every slot the item can go in, what swapping it in changes.

PoB facts (from the architecture probe): `new("Item"):Item(raw)` parses the game's copy text directly (plain and
advanced copies give identical results); a zh-TW copy fails inside PoB (`CalcSetup.lua:1229`, nil base); the misc
calculator takes `{ repSlotName, repItem }`; PoB's own tooltip compare is `ItemsTab.lua:4428-4441`; slot validity is
`itemsTab:IsItemValidForSlot`; `repItem` must not be combined with `requirementsItems` (it is ignored,
`CalcSetup.lua:1182`).

## Behaviour
- Parse: `Item(raw)`. If PoB gives no base (`item.base == nil`) or the text is not an item, the command says "PoB could
  not read this item" and, when the text has CJK characters, "only the English client's copy text is supported";
  nothing is calculated. Lines PoB did not parse (its own `extraLines`/unsupported list on the item) are listed.
- Slots: every slot of the build's active weapon set (and the non-weapon slots) for which
  `IsItemValidForSlot(item, slot)` is true; both ring slots for a ring; flasks, charms and jewel sockets are out of
  scope for this round ("not compared yet"), listed by name only.
- Per slot, against the build as exported (same fresh-calculator rule: no `requirementsItems` with `repItem`):
  the main group's value multiple (the check-up's value, `setsValue`, main group = the check-up's highest-value group,
  prepared as the check-up prepares the build), Full DPS ratio, EHP (`TotalEHP`) delta, life, ES, mana deltas, each
  resistance before → after with overcap (`FireResist`/`FireResistOverCap` etc., chaos included), Str/Dex/Int deltas,
  movement speed delta, Spirit delta, and requirements: the item's own (level, Str, Dex, Int) against the character's
  attributes after the swap, plus any gem or item whose requirement becomes unmet (as `checkup_unmet_requirements`
  reports it), and resistances that drop below cap.
- The equipped item in that slot is named (or "empty").

## Gates
- IC1. RPC `compare_item(raw, group)` returns `{parsed, base, name, rarity, unparsed_lines, slots:[...], skipped:[...]}`;
  each slot row has the fields above. Two calls identical; after the call `stats`, every equipped item and
  `mainSocketGroup` are unchanged. Errors in one slot (pcall) are reported in that row, not raised.
- IC2. Synthetic build (made in the test): a Witch with a known ring in Ring 1 and a different ring in Ring 2. A
  copied ring with `+40% to Cold Resistance` gives two rows (Ring 1, Ring 2) whose cold-resistance after value equals
  PoB's own value when the item is equipped in that slot (equip, recalc, read, restore), and the main-skill multiple
  equals PoB's value ratio for the same swap (1e-9 relative).
- IC3. Game copy formats: the same ring as a plain Ctrl+C text (with `Item Class:`, `--------`, `Item Level:`) and as
  an advanced Ctrl+Alt+C text (`{ Prefix Modifier ... }` headers and ranges) give identical rows. Texts are written in
  the test, modelled on the game's format; no real copied item from a player is committed.
- IC4. Requirements: a two-handed weapon copied onto a build using a one-hander + off-hand reports the off-hand slot
  as emptied (PoB's own behaviour for two-handers, stated, not invented); an item whose Int requirement exceeds the
  character's Int after the swap is reported unmet; a ring swap that drops a resistance below 75% says so.
- IC5. Unreadable input: a zh-TW copy (test text with CJK) → "PoB could not read this item" plus the English-client
  sentence, exit code 0, no slot rows; an empty or non-item text → the first sentence only. (Rewritten by phase 3b,
  docs/research/2026-12-04-appraiser-compare-phase3b.md edit 12: a flask, charm or jewel is compared, gates J1-J4 there;
  the "not compared yet" skip no longer exists.)
- IC6. CLI `compare <build> [ITEM_FILE|-]`: reads the item from the file or stdin; text table, one row per slot
  (slot, equipped item, main skill multiple, Full DPS ratio, EHP delta, life/ES delta, resist changes, attribute
  changes, requirement notes); `--json` gives the RPC data. No verdict words ("better", "worse", "upgrade",
  "recommended", "should").
- IC7. No served number moves: the check-up and every existing command untouched (no shared code changed except a new
  RPC and a new CLI command); existing tests pass.
- IC8. Notes printed: values are PoB's on the build as exported; the main skill is the check-up's; conditional mods
  follow the export's configuration; English-client text only; flasks, charms and jewels not compared yet (phase 3b
  replaced this note with how flasks, charms and jewels are measured).
- IC9. Red on old: the new tests fail on the commit before this feature.
- IC10. `harness/SKILL.md` lists `compare`; README one line.

## Edits from the gate review (Opus, 2026-12-03; binding, they replace the text above where they conflict)

PoB facts, corrected: `Item(raw)` returns without error and `item.base == nil` for zh-TW, empty or non-item text
(`CalcSetup.lua:1229` crashes only if such an item reaches the calculator, so the base check comes before any
calculator call). Unparsed text is `modLine.extra` on implicit/explicit/enchant/rune mod lines (the whole line when
`modList` is empty, the leftover fragment otherwise; `Item.lua:1345`, `1364`, `1371`). Valid slots use the tooltip
filter (`ItemsTab.lua:4430-4433`): `IsItemValidForSlot` and not `inactive` and weapon set = `mainEnv.weaponSet` and
(`weaponSet` or `shown()`); Ring 3 is excluded without The Unseen Hand; the active weapon set follows the main group
(`CalcSetup.lua:1074`); the off-hand check reads the current main hand (`ItemsTab.lua:2698-2721`). The misc calculator
drops the off-hand for a two-hander in Weapon 1 (`CalcSetup.lua:1229-1237`; Giant's Blood, Instruments of Power, Lord
of the Wilds and bow+quiver excepted); a full recalc after `SetSelItemId` does not, so test references clear Weapon 2.
`<Attr>RequirementsOn<slot>` and `Req<Attr>`/`Req<Attr>Item` are in the misc output without `requirementsItems`.
EHP and max hit need `skipEHP` off. FullDPS needs `useFullDPS ~= false` (`Calcs.lua:124`).

Behaviour, per slot, additions: `<Type>MaximumHitTaken` deltas (chaos immunity reads null + immune, as
`checkup_survival` does); `SpiritUnreserved` after; `EffectiveMovementSpeedMod` delta; resistances "below max"
(`Missing<Elem>Resist` 0 → >0), the maximum being the build's own; requirements: the item's own from
`<Attr>RequirementsOn<slot>` and `requirements.level` vs `characterLevel`, a gem that becomes unmet from
`Req<Attr>`/`Req<Attr>Item` (source Gem) reported only if it was met before; the same rules as
`checkup_unmet_requirements` (`IgnoreAttributeRequirements`, `StrengthSatisfiesMeleeWeaponsAndSkills`, " Swap"
rename), not that RPC; Full DPS ratio "n/a" when base FullDPS = 0. Options pattern: `ANOINT_ITEM` (no
`requirementsItems`) on a fresh `getMiscCalculator(build)`.

- IC2 (replaces): the copied ring is `+40% to Cold Resistance` and `Adds 1 to 40 Lightning Damage to Spells`, Spark
  main group. Rows are exactly Ring 1 and Ring 2 (no Ring 3); the multiple ≠ 1; the two rows' cold-resistance values
  differ; "PoB's value" = `setsValue` on a fresh `getMiscCalculator(build)` after equip + recalc, ratio to the same
  before. Synthetic tests assert `characterLevel`.
- IC3 (replaces): both texts include a ranged implicit `+20(20-30)% to Cold Resistance (implicit)` and one unknown
  line; numeric fields and `unparsed_lines` are identical; line text is not compared.
- IC4 (replaces, four parts): (a) a two-hander on a one-hander + shield build: the off-hand is named "not counted
  (two-handed)", and Life/EHP equal PoB with Weapon 1 = the two-hander and Weapon 2 cleared; a bow on a bow + quiver
  build keeps the quiver. (b) a focus with an Int requirement in Weapon 2 on a low-Int Witch is reported unmet with
  required/have values from `IntRequirementsOnWeapon 2`. (c) a ring swap taking `MissingFireResist` from 0 to >0 says
  so; a build with +1% maximum fire resistance uses its own maximum, not 75. (d) a ring swap that removes Int and makes
  a gem's requirement unmet is reported; an already-unmet gem is not reported as new.
- IC4e (new): on a one-hander build, a copied weapon gives no Swap rows and `skipped` names the other set; a copied
  shield with a two-handed main hand gives no rows and `skipped` says "no valid slot with the current main hand".
- IC5 (add): base-less text never reaches the calculator (no per-slot error rows).
- IC8 (add): PoB counts an item's stats even with unmet requirements; Full DPS counts only skills marked in the export;
  a main skill granted by the replaced item reads 0.

Gates approved with these edits by Opus on 2026-12-03 (Fable rate-limited until 2026-12-05; owner allowed Opus).
Code review: passed by Opus on 2026-12-03.
