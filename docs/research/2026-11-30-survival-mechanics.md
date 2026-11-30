# Survival mechanics in PoE2 0.5.5: what exists, what PoB computes, what the check-up could say

Research only (2026-11-30). No code was changed. The gates in section (d) are drafts for a later Fable review; none
is approved.

**Motivating case (generic).** A level-67 energy-shield caster with no ES recovery besides recharge: most of the hit
pool is ES, the recharge delay was lengthened by a "more ES, slower recharge" notable, a second notable and an
ascendancy node let part of every hit bypass ES, chaos resistance is 0%. The check-up reported resistances and mana
sustain and nothing else. In content where the character is hit more often than once per recharge delay, the ES pool
does not come back at all, and nothing in the report said so.

**Sources and labels.**
- `[PoB]` = read in the vendored Path of Building PoE2 (version 0.23.1, `vendor/PathOfBuilding-PoE2`, tree data
  `0_5`) or measured with the headless engine. Paths below are relative to `vendor/PathOfBuilding-PoE2/src/`;
  `CalcDefence.lua` means `Modules/CalcDefence.lua`.
- `[PoB data history]` = a change read from PoB's own versioned data: the five tree snapshots `TreeData/0_1` …
  `0_5`, and the `Variant: Pre 0.x.0` lines of uniques. This is evidence of *when PoB's data changed*, which follows
  the game patch; it is not the patch note itself.
- `[web]` = public pages only (official patch-note threads, poe2db.tw); **unverified in PoB**. Collected in section
  (f) and referred to from the text. The newest patch found is 0.5.5h (18 Nov 2026); PoB's rune data already carries
  the 0.5.5 soul-core values (`Data/ModRunes.lua:921, 947, 973`).
- Engine measurements use only `examples/builds/sunder_gemling_pobbin_cbIdNpC1nKDX.code` ("Sunder example") and
  synthetic builds (`new` at level 67 plus custom modifier lines).

Parse status of a modifier line is from `Data/ModCache.lua`: **parsed** (PoB turns the whole line into mods),
**partial** (some text left over; PoB then does not apply the line) and **unparsed**. Of the 6,058 stat lines on the
0.5 tree, 5,445 are parsed, 305 partial, 289 unparsed (19 are continuation lines).

---

## 0. How PoB turns a build into survival numbers

Everything the check-up could report comes out of two functions.

1. `calcs.defence` (`CalcDefence.lua:790`): resistances, block, armour/evasion/ES totals, evade and deflect chance,
   regeneration, ES recharge, recoup percentages, flat damage reduction, avoidance, thresholds.
2. `calcs.buildDefenceEstimations` (`CalcDefence.lua:2222`): an *enemy hit* is built from the Configuration tab,
   pushed through "taken as" conversion, armour, resistance and "damage taken" multipliers, and then drained from the
   pools in a fixed order. Outputs: `{Type}MaximumHitTaken`, `TotalEHP`, `{Type}DotEHP`, `EHPSurvivalTime`, recoup
   averages, net regeneration against degens.

Facts about that pipeline that decide what the numbers mean:

- **The enemy is a Pinnacle boss by default.** `enemyIsBoss` has `defaultIndex = 3` (`ConfigOptions.lua:1982`): enemy
  level 82, elemental penetration `pinnacleBossPen = 15/5 = 3%` (`Data.lua:296`, `ConfigOptions.lua:2089-2091`),
  chaos damage at 1/2.5 of the other types (`ConfigOptions.lua:2088`). `MaximumHitTaken` for the three elements
  therefore already includes 3% penetration. Measured: a naked synthetic build reports `FireEnemyPen = 3`.
- **Order in which a hit is paid** (`calcs.reducePoolsByDamage`, `CalcDefence.lua:473-693`): allies that take damage
  before you (totems, spectres, companion, frost shield; l.529-542) → Aegis (Sorcery Ward; l.546-563) → Guard
  (l.564-575) → Energy Shield, except the bypassed share (l.592-610) → mana through Mind over Matter (l.611-620) →
  life, with "life loss prevented" effects (l.621-661) → Runic Ward only when life would drop to 0 (l.663-672: life is
  first taken down to 1, then Ward, then the last point of life).
- **Chaos damage removes ES twice as fast**: `esDamageTypeMultiplier = 2` for Chaos unless the flag
  `ChaosNotDoubleESDamage` is set (`CalcDefence.lua:592`, again at l.3202 for the pool). No parser rule sets that flag
  (it is only read), and the line "Chaos Damage taken does not cause double loss of Energy Shield" is partial in the
  cache (`ModCache.lua:6927`), so PoB always doubles.
- **`MaximumHitTaken` ignores chance layers.** It is the largest single hit of one type that leaves you alive, from
  the full pools, after armour, resistance (less penetration) and "damage taken" multipliers
  (`CalcDefence.lua:3635-3799`). Block, evasion, suppression and deflection are not in it, with one exception:
  deflection is applied when the deflect chance is exactly 100% (l.2652). Armour is solved for the hit size itself
  (quadratic, l.3716-3751), so armour's share shrinks as the answer grows.
- **`TotalEHP` includes chance layers and nothing else that takes time.** It is `TotalNumberOfHits ×` the configured
  enemy hit (l.3416), where the number of hits is divided by the chance to be hit (l.3365) and each hit is scaled by
  block, deflect and avoidance on average (l.3324). The only recovery inside the loop is "gain on block/suppress"
  (l.3261-3270, 2159-2163). Regeneration, recharge, leech, recoup, flasks and on-kill effects do not change `TotalEHP`
  or any `MaximumHitTaken`. Measured: adding "Regenerate 2% of maximum Energy Shield per second", 10% ES recoup and
  20% life recoup to a synthetic build left `TotalEHP` at 3200.24 and every max hit unchanged.
- **Recovery is reported per source, never combined with incoming damage**, except recoup (`{Pool}RecoupRecoveryAvg`,
  l.3476-3477, an average over PoB's own `EHPSurvivalTime`) and the net-regeneration figures that subtract
  self-inflicted and enemy degens (l.3930-4004, 4174-4249).

Consequence for the check-up: the gear affix list weights `TotalEHP` at half (`harness/lua/rpc.lua:577`). `TotalEHP`
is blind to every recovery mechanic and treats a 3,000-point ES pool that never recharges exactly like one that
refills in two seconds.

---

## (a) Taxonomy

Each entry: what it does · 0.5.5 sources (examples, not exhaustive) · PoB (output key, file:line, gaps) · history.

### A. Pools

**A1. Life.** Base 12 per level (`Misc.lua:156`, `CalcSetup.lua:961`), flat and increased from gear, tree, runes.
PoB: `Life`, `LifeUnreserved`, `LifeRecoverable` (`CalcDefence.lua:74-129, 2862-2876`). Reservation of life reduces
the pool PoB uses (Infernalist's Beidat nodes reserve 25% each; Atziri's Communion support makes persistent skills
reserve life). Titan "Mysterious Lineage" 15% more life; Blood Mage "Crimson Power" turns body-armour ES into life.

**A2. Energy Shield.** A second pool in front of life. PoB: `EnergyShield`, `EnergyShieldRecoveryCap`
(`CalcDefence.lua:1460-1487`). Sources: ES armour bases, "+# to maximum ES", "% increased maximum ES" (68 tree nodes),
Discipline aura (`Data/Skills/act_int.lua:5469`, parsed as `EnergyShieldTotal`), life or mana converted/gained as ES
("Enhanced Barrier": 5% of life converted; Infernalist "Beidat's Hand": +1 ES per 8 life).
History `[PoB data history]`: "Patient Barrier" 60% → 50% increased ES in the 0.5 tree; "Heavy Buffer" traded its
"10% reduced maximum Life" for "5% of Damage taken bypasses Energy Shield" in 0.2.

**A3. Mana as a pool: Mind over Matter and partial versions.** "x% of Damage is taken from Mana before Life".
Sources: keystone Mind Over Matter (all damage, with 50% less Mana Recovery Rate), 9 small tree nodes, jewel and gear
prefixes, Stormweaver "Force of Will" 20% (since the 0.3 tree), Disciple of Varashta "Varashta's Intuition" (100% of
*elemental* damage), Cloak of Defiance (30% → 50% in 0.4, `Data/Uniques/body.lua:338-339`), Immaculate Adherence
amulet (100%), The Greatwolf's Rune of Willpower. PoB: `sharedMindOverMatter`, `{Type}MindOverMatter`,
`{Type}ManaEffectiveLife` (`CalcDefence.lua:2944-3037`); the pool used is `ManaUnreserved`. Gap: Oracle "Harmony
Within" ("Hit damage is taken from Mana before Life if your current Mana is higher than your current Life") is
unparsed (`ModCache.lua:8219`).

**A4. Eldritch Battery.** "Convert 100% of maximum ES to maximum Mana; Mana Costs are Doubled" (0.5 wording; "Doubles
Mana Costs" was added in 0.2). PoB: parsed, `EnergyShieldConvertToMana` (`CalcDefence.lua:1364-1443`). With MoM this
moves the whole ES pool behind the mana pool. Measured (synthetic, +3000 ES, 485 life): EB + MoM gives 3,685 for
every type including chaos, against 1,985 chaos / 3,485 physical without them, because mana is not hit twice by
chaos.

**A5. Chaos Inoculation.** "Maximum Life is 1; Immune to Chaos Damage and Bleeding" (bleeding immunity added in 0.2).
PoB: `ChaosInoculation`, `Life = 1` (`CalcDefence.lua:124-127`), `ChaosMaximumHitTaken = inf` (measured).
Side effects PoB shows: ailment threshold is 50% of *life* (`CalcSetup.lua:73`), so CI measured `AilmentThreshold = 1`;
stun threshold falls back to life before CI (`CalcDefence.lua:2756-2758`). `[web]` The 0.5.0 notes say CI's life of 1
no longer affects stun and ailment thresholds; if that is the current rule, PoB's ailment threshold under CI is
wrong (it handles stun, not ailments).

**A6. Lich: Eternal Life and Soulless Form.** "Your Life cannot change while you have Energy Shield" (Eternal Life)
and "10% of Damage taken bypasses Energy Shield / No inherent Mana Regeneration / Regenerate Mana equal to 6% of
maximum Life per second" (Soulless Form); both unchanged since they appeared in the 0.2 tree. PoB models Eternal Life
(`EternalLife`, parser `ModParser.lua:3181`; pool code `CalcDefence.lua:597-603, 3203-3205`): while ES remains, the
bypassed share is not taken from life at all, so the ES pool is worth `ES / (1 − bypass)`. Measured: 15% bypass alone
lowers the physical max hit 3,485 → 3,233; 15% bypass plus Eternal Life raises it to 4,014.
"Crystalline Phylactery" adds "50% more Mana Cost of Skills if you have no Energy Shield" (parsed). "Eldritch
Empowerment" ("Sacrifice 5% of maximum ES when you Cast a Spell; Sacrificing ES does not interrupt Recharge") is
partial/unparsed (`ModCache.lua:9338`): PoB applies neither the cost nor the damage. "Necromantic Conduit" loses 5%
of maximum mana per second (parsed as degen).

**A7. Runic Ward (0.5).** A separate pool with its own regeneration (base 300% per minute, `Misc.lua:129`,
`CalcSetup.lua:964`). PoB: `Ward`, `WardRegenRecovery`; in the hit order it is spent only to prevent the killing blow
(`CalcDefence.lua:663-672`) and is ignored when hits are batched ("only protects the first hit", l.2069-2073);
`[web]` poe2db's keyword text agrees that Runic Ward absorbs damage that would be fatal.
Sources: Ward bases, Ward runes (`Data/ModRunes.lua:5846-6323`), "Remnants of Kalguur" spirit skill, Refutation.
Gap: most Runic Ward rune lines are not in the cache with a parse (status "?"), e.g. "Gain #% of maximum Life as
Extra maximum Runic Ward", "Life Recovery from Flasks also applies to Runic Ward".

**A8. Other pools in front of you.** Guard (temporary absorb; Fortifying Cry, Encase in Jade, Vanguard support, Decree
of Flight boots; PoB `sharedGuardAbsorb`, `CalcDefence.lua:3040-3075`, but most Guard-granting lines are unparsed),
Aegis (Witchhunter Sorcery Ward: 30% of armour+evasion as an elemental barrier, parsed, `ElementalAegisValue`,
`Data/Skills/other.lua:16791`; "Ceremonial Ablution" extends it to physical and chaos), allies' life (A-section of
G below), Acolyte of Chayula's Darkness (PoB computes the pool, `CalcDefence.lua:134-144`, but "Damage taken is
Reserved from Darkness…" is unparsed, `ModCache.lua:7134`, so it is not in any max hit).

### B. Energy Shield behaviour

**B1. Recharge.** After a delay with no interruption, ES refills at a percentage of maximum per second.
PoB constants: delay 4 s (`Data.lua:265`), rate 750% per minute = 12.5% per second (`Misc.lua:147`, `Data.lua:264`).
- `EnergyShieldRechargeDelay = 4 / (1 + faster%/100)` (`CalcDefence.lua:1837-1838`); "slower" is a negative
  "faster", so 20% slower gives 5.0 s, 40% faster gives 2.857 s (measured). "-1 second to base ES Recharge delay"
  (Disciple of Varashta "The Fourth Teaching") and "Your base ES Recharge Delay is 10 seconds" (Gloamgown) change the
  base.
- `EnergyShieldRecharge = ES × 12.5% × (1 + inc) × more × recovery-rate mod` per second (l.1818-1819).
- Time from empty to full, once started, is `8 s / ((1 + inc) × more)` regardless of ES size; from the last hit it
  is `delay + 8 s / …` = 12 s with no modifiers.
- Sources of "faster start": 77 small nodes and several notables on the 0.5 tree (sum 488%, raw node count; class
  option nodes may be counted more than once), gear suffix, jewels, corruption. Sources of "increased Recharge Rate":
  gear suffix, jewels, runes (9 lines), uniques (Bitterbloom 50%, Gloamgown 1000% with the 10 s base delay, Silks of
  Veneration, The Mutable Star, Apep's Supremacy, Sierran Inheritance).
- Conversions PoB applies: armour increases → recharge rate (`CalcDefence.lua:1081-1088`), movement speed → recharge
  (Jiquani's Thesis, l.1089-1094), mana regeneration → recharge (Waveshaper, l.1096-1101).
- **History `[PoB data history]`: the 0.5 tree removed almost all recharge *rate*.** Plain "increased Energy Shield
  Recharge Rate" on the main tree: 400% on 23 nodes (0.1, 0.2), 546% on 35 nodes (0.3, 0.4), **12% on one node
  (0.5, "Rapid Recharge", itself cut from 25%/25% to 12%/12%)**. "Faster start" stayed near 440-550% in total but
  was spread from 25-32 nodes onto 77. The notable "Convalescence" went from 40% to 20% faster start; Sierran
  Inheritance and Apep's Supremacy lost their "faster start" lines in 0.5 (`body.lua:796-797`, `focus.lua:12-13`).
- Gap: PoB reports the delay and the rate only. **What interrupts recharge is not in PoB at all.** `[web]` poe2db's
  recharge page says any further loss of ES restarts the 4-second delay, and the 0.5.0 notes say faster-start and
  recharge-rate values were cut by about half or more across passives, runes, item modifiers and uniques, with the
  faster-start suffix removed from foci, Int body armour and jewels.

**B2. Recharge that starts early or is not interrupted.** None of these reach PoB's numbers:
- "Energy Shield Recharge is not interrupted by Damage if Recharge began Recently" — Prayers for Rain body armour,
  with 30% slower start (`Data/Uniques/body.lua:402-403`); unparsed (`ModCache.lua:7375`).
- Spirit skill **Convalescence** (30 Spirit): a button that starts recharge at once and makes it uninterruptible
  until ES is full (`Data/Skills/act_int.lua:4071`); PoB has no stat map for it.
- "Recharge starts when you use a Mana Flask" (Bitterbloom, `body.lua:317`), "…starts on use" (Nascent Hope charm,
  `flask.lua:132`), "20% chance for … Recharge to start when you Kill an Enemy" (Deathrattle focus, `focus.lua:33`;
  the cache entry is partial and its leftover mod would be "+20 ES while killed recently", `ModCache.lua:2745`),
  "…starts when you are Stunned", soul cores "Recharge starts after spending a total of …" (Jiquani's Thesis,
  `ModRunes.lua:1280`) and "…when your Minions are Reformed" (Quipolatl's Thesis, l.1323), Martial Artist "Martial
  Adept" (−0.2 s to the current delay per Combo spent; partial), Lich "Sacrificing ES does not interrupt Recharge".
- Measured: adding the "not interrupted" line to a synthetic build changes no output.

**B3. ES regeneration.** PoB: `EnergyShieldRegenRecovery` (`CalcDefence.lua:1711-1760`). Sources are few: Warding Rune
of Symbiosis ("Regenerate 1% of maximum ES per second", boots), a ring line ("Right ring slot: Regenerate 6%…"),
"Regenerate 400 ES per second if all Equipped items are Corrupted", and **Zealot's Oath** ("Excess Life Recovery
from Regeneration is applied to Energy Shield; Energy Shield does not Recharge"; the Ligurium Talisman amulet has the
unconditional form). PoB applies the keystone only under the Full Life condition (`ModParser.lua:2421`,
`CalcDefence.lua:1753-1756`); measured without that condition, life regeneration stays on life and ES regeneration
reads 0. The keystone text is unchanged since the 0.1 tree. No non-unique gear affix grants ES regeneration.

**B4. ES leech, on hit, on kill, on block.** PoB: `EnergyShieldLeechRate`, `EnergyShieldOnHit(Rate)`,
`EnergyShieldOnKill` (`CalcOffence.lua:4195-4555, 4908-4932`), `EnergyShieldOnBlock` (`CalcDefence.lua:1960`).
Sources: Essentia Sanguis gloves ("Life Leech is Converted to ES Leech", parsed as `GhostReaver`), "Mana Leech
effects also Recover ES" (parsed), "Life Leech effects Recover ES instead while on Full Life" (parsed), Soul Tether
belt ("Excess Life Recovery from Leech is applied to ES", **unparsed**, `ModCache.lua:7440`), Shock Siphon support
(ES on killing a shocked enemy), "Gain # ES when you Block" (Voll's Protection notable), spirit skill **Ghost
Dance** (a Ghost Shroud is consumed when you are hit to recover ES based on evasion; no stat map in PoB).
Two cache entries are wrong rather than missing: "Gain 1 Energy Shield on Kill per Level" is stored as *maximum* ES
while "killed recently" (`ModCache.lua:7490`), and "Recover 1% of maximum ES on Kill" is unparsed (l.9066).

**B5. ES recoup.** A share of damage taken returns as ES over time. PoB: `EnergyShieldRecoup`,
`{Type}EnergyShieldRecoup`, `EnergyShieldRecoupRecoveryAvg` (`CalcDefence.lua:1852-1876, 3441-3477`). Sources: "% of
Elemental Damage taken Recouped as ES" (4 tree nodes since 0.3), "% of Damage Taken Recouped as Life, Mana and ES"
(notable Glazed Flesh, a gear prefix), Sacrosanctum ("Damage taken Recouped as Life is also Recouped as ES", its life
recoup doubled in 0.4), keystone Scarred Faith (0.4: 5% of physical damage *prevented* recouped as ES per enemy
power; no recharge, no ES regeneration, ES cannot exceed armour; the recoup line is partial, the cap is parsed as
`ArmourESRecoveryCap`).

**B6. Bypass.** A share of damage skips ES and goes to mana/life. PoB: `{Type}EnergyShieldBypass`, `AnyBypass`,
`MinimumBypass` (`CalcDefence.lua:2926-2941`). Sources: Lich Soulless Form 10%, notable Heavy Buffer 5%, Atziri's
Disdain 10% (was 20-25% in 0.2, `helmet.lua:183-184`), Stoat Idol 5%. Conditional or typed lines are **not** applied:
"33% of Chaos Damage taken bypasses ES" (partial, `ModCache.lua:3900`), "(15-25)% of Damage taken from Hits bypasses
ES if ES is below half" (The Unleashed, partial, l.3033), "Damage over Time bypasses your ES" (The Black Doubt,
unparsed, l.7129), "Damage over Time cannot bypass your ES" (Decree of Loyalty), "Damage cannot bypass ES" (l.7124).
**Default bypass is missing in PoB**: with no bypass mods every `{Type}EnergyShieldBypass` is 0, also in
`{Type}DotEHP` (l.3864), while `[web]` poe2db's Energy Shield page says bleeding and poison damage bypass ES. If so,
PoB overstates the physical and chaos damage-over-time pools of every ES character.

**B7. ES used for something else.** "Current ES also grants Elemental Damage reduction" (Silks of Veneration; parsed:
ES counted as armour against elemental hits), "Defend with 175% of Armour while you have ES" / "…120% while not on
Low ES" (Decree of Loyalty, notable Barrier of Venarius), "60% of your current ES is added to your Armour…" (Disciple
of Varashta "Sacred Rituals", partial), Barkskin (ES damage taken grants armour; no stat map), stun and ailment
thresholds from ES (section F), "+# Deflection Rating per 50 missing ES" (Forgotten Warden, partial).

### C. Mitigation that applies to every hit

**C1. Resistances and their caps.** Cap 75% base (`CalcSetup.lua:27-30`), hard limit 90% (`Data.lua:249`), floor
−200%. Elemental resistances carry the area penalty (0% in Act 1 to −60% at endgame, `ConfigOptions.lua:113`,
`CalcSetup.lua:972-974`); chaos has none (base 0, l.975). PoB: `{Elem}Resist`, `{Elem}ResistOverCap`,
`Missing{Elem}Resist`, `{Elem}ResistTotal` (`CalcDefence.lua:918-966`).
- **Maximum resistance** sources: gear suffix per element and "all maximum" (shields, corruption), jewels, soul cores
  (Puhuarte / Tzamoto / Xopec: +max fire / cold / lightning), notables (Embracing Frost, Electric Blood; conditional
  ones while Shapeshifted, while Ignited, or with ≥N support gems of a colour), Dread Banner, uniques (Infernoclasp,
  Thunderstep, Forbidden Gaze +3-5%; Kaltenhalt, Rise of the Phoenix, The Eternal Spark +5%; Sunsplinter 1/2/3),
  Gemling "Thaumaturgical Infusion" (+1% per 3 support gems of a colour), Smith of Kitava "Forged in Flame" (max fire
  modifiers also grant max cold and lightning; conversion code l.853-872), Acolyte "Chayula's Gift" (+10% max chaos,
  chaos resistance doubled), Saffell's Frame ("Modifiers to Maximum Block Chance instead apply to Maximum
  Resistances", l.945-950). Negative: The Brass Dome (+5% in 0.1.0, −(5-1)% since 0.1.1), Rune of the Prism.
- Measured: +3% to all maximum resistances at the cap raises each elemental max hit by the factor
  `(1 − 0.72)/(1 − 0.75)` = 1.12 (75 → 78 with 3% enemy penetration).
- Partial lines PoB does not apply: "Crystalline Resistance" (+1% all max with 5 gems of each colour), "Adaptive
  Skin" (+1% max per element hit recently).
- Overcapped resistance is useful only through specific lines: "Armour/ES/Evasion is increased by Uncapped
  Fire/Cold/Lightning Resistance" (l.1109-1192), ailment threshold by uncapped chaos resistance (Skin of the Loyal).

**C2. Penetration and exposure against the player.** PoB: `{Type}EnemyPen` from the Configuration tab only
(`CalcDefence.lua:2295-2304, 2351`), applied as `resist − pen` when resistance is positive (l.2582);
`ExposureEffectOnSelf` (l.2016) and "Immune to Exposure" (notable Dominus' Providence). "x Resistance cannot be
penetrated" is parsed (`ModParser.lua:5443`). Gap: map modifiers that add penetration, exposure or "monsters'
damage penetrates" are not loaded from anywhere; the user would have to type them into Configuration.

**C3. Chaos resistance and ES.** Chaos damage is reduced by chaos resistance first and what is left is taken from ES
at double cost (B-section, `CalcDefence.lua:592`). So for an ES pool each point of chaos resistance is worth more than
for a life pool. Measured on the synthetic ES build (3,000 ES, 485 life): chaos max hit 1,985 at 0% resistance,
3,308 at 40% (+67%); physical stays 3,485. Chaos hits from the default enemy are 2.5 times smaller than other types
(PoB's own assumption, above). Sources of chaos resistance: gear suffix, Impurity aura, Amethyst Charm (+18% for 4 s
when hit by chaos), soul cores, Atziri's Soul Core of Inoculation, notable Dependable Ward.

**C4. Armour.** Reduction % = `armour / (armour + 10 × damage)` (`CalcDefence.lua:57-65`, `ArmourRatio = 10`
`Data.lua:261`), capped at 90% together with flat reduction (`Misc.lua:150`, l.1909-1922). Applies to physical hits
only unless a line says otherwise (l.1910). PoB: `Armour`, `{Type}DamageReduction`, `{Type}EffectiveAppliedArmour`
(l.2553-2602). "Defend with x% of Armour" multiplies armour for this purpose (`ArmourDefense`, l.1467, 2562):
Tactician "Stay Light, Use Cover" 200%, Goregirdle 200% with maximum physical reduction 50%, For Utopia charm.
Armour break on the player: "25% reduced Armour Break taken" exists; PoB's formula accepts negative armour (l.60-63)
but nothing models enemies breaking the player's armour.

**C5. Armour applying to elemental or chaos damage.** "+x% of Armour also applies to Elemental / Fire / Cold /
Lightning / Chaos Damage". PoB sums them per type (`CalcDefence.lua:2556-2562`) and reports
`Fire/Cold/LightningDamageReduction`. Measured: 5,000 armour with 50% applying to elemental gives
`FireDamageReduction = 20` at the max-hit size and raises the elemental max hit 3,747 → 3,982.
Sources: 39 "elemental" small nodes plus 7 each per element on the 0.5 tree, shapeshift variants, Smith of Kitava
"Flowing Metal" (+50% elemental) and "Dedication to Kitava" (+100% chaos), notable Path of the Renegade (chaos),
soul cores (Hayoxi / Topotante / Zalatl: +40% cold / fire / lightning), Blackbraid (100%, 100-150% since 0.3),
Doryani's Prototype (lightning), Blackheart ring and Panther Idol (chaos), Refraction support on banners.
Related: Pathfinder "Sustainable Practices" (50% of *evasion* as elemental reduction; 30% in 0.2), Invoker "…and
Protect me from Harm" (armour reduction uses armour + evasion; the evasion penalty went 40% → 50% → 35% across 0.1,
0.2, 0.4), Iron Reflexes (all evasion to armour).
History `[PoB data history]`: none on the tree in 0.1-0.2; 60% on 5 nodes in 0.3; 85% on 8 in 0.4; **301% on 39 in
0.5** (raw node counts).

**C6. Flat reduction and "less damage taken".** `{Type}DamageReduction` BASE mods ("15% additional Physical Damage
Reduction", The Hollow Mask) and INC/MORE "damage taken" (`{Type}TakenHitMult`, `CalcDefence.lua:2466-2500`).
Sources: Chronomancer "Phased Form" (0.5: "Take 30% less Damage", the delayed 30% payback in the 0.5 tree text is
not in the parsed line), Shaman "Reactive Growth" (10% less elemental; the per-Adaptation line is partial), Keeper of
the Arc (30% → 40% less in 0.4; the "from Hits" half is partial), The Dancing Mirage (20% less if not hit recently),
keystone Bulwark, "less damage taken while on Low Life" prefix, Arctic-Armour-like skill effects, flat "−# Physical
Damage taken from Attack Hits" (`takenFlat`, l.2584-2592). Hits against you having no / reduced critical damage
bonus: Gemling "Gem Studded", Smith "Internal Layer" (`CritExtraDamageReduction`, l.2010, used in `EnemyCritEffect`
l.2289).

**C7. Damage taken as another type.** PoB builds a shift table per incoming type (`CalcDefence.lua:2388-2410`) and
each part is then mitigated as its new type (l.443-460). Sources: Infernalist "Altered Flesh" (20% cold→fire, 20%
lightning→fire, 20% physical→chaos), Shaman "Avatar of Evolution" (5% physical to each element), Smith "Molten
Symbol" (25% physical from hits as fire), notables Molten Being and Catalysis, Cloak of Flame (40% → 50% physical
as fire in 0.4), Lightning Coil (20-40% → 30-50% as lightning in 0.4), The Rat Cage (100% fire as physical), Apep's
Supremacy (20% elemental as chaos), Nightfall shield (fire and lightning as cold). **Direction matters for an ES
pool**: measured, "20% of Physical Damage taken as Chaos Damage" at 0% chaos resistance *lowers* the physical max hit
3,485 → 2,903, because the shifted share costs ES double.

**C8. Damage taken by something else first.** Warbringer "Wooden Wall" (20% of hit damage from the nearest totem's
life), Starkonja's Head and Legacy of Starkonja's Head rune (15% from the companion's life), Forgotten Warden (10-15%
of *deflected* hits from the companion), "…from your Spectres' Life before you" prefix, Romira's Requital support.
PoB: `TotemAllyDamageMitigation`, `CompanionAllyDamageMitigation`, `SpectreAllyDamageMitigation` and the allies'
total life (`CalcDefence.lua:3102-3188`); they are in `MaximumHitTaken` only if PoB knows the ally's life.

### D. Mitigation by chance

**D1. Evasion.** Chance to be hit = `1 − 0.95·E / (E + 4·A)`, floor 5% (`CalcDefence.lua:41-47`); evade cap 95%
(`Misc.lua:111`). PoB computes one chance per hit kind (`Melee/Projectile/Spell/SpellProjectileEvadeChance`,
l.1496-1531) and in 0.5 data all four are equal unless a modifier separates them: PoB treats every hit as evadable.
History `[PoB data history]`: keystone Acrobatics ("Can Evade all Hits; 70%, then 75% less Evasion Rating") exists in
the 0.1 and 0.2 trees and is gone from 0.3; Glancing Blows changed in 0.3 from a block keystone to "Chance to Evade is
Unlucky; Chance to Deflect is Lucky". Uniques: Vigilant View ("Maximum Chance to Evade is 50%"), Bramblejack ("Cannot
Evade Enemy Attacks"), Hyrri's Ire (evasion doubled if not hit recently).

**D2. Deflection (0.3).** A deflected hit has 40% of its damage prevented (`Misc.lua:112`, `Data.lua:256`); chance from
deflection rating against enemy accuracy, cap 95% (`CalcDefence.lua:49-55`, `Data.lua:251`). Rating comes from
"Gain Deflection Rating equal to x% of Evasion Rating" (55 tree nodes in 0.5, 31 in 0.3-0.4; a gear suffix; Briskwrap,
Quatl's Molt, Atziri's Step, Drillneck) or of armour (Tactician "Polish That Gear" 20%, Shankgonne). "Prevent +x% of
Damage from Deflected Hits" raises the 40% (`DeflectEffect`, l.1571). PoB: `DeflectionRating`, `DeflectChance`,
`DeflectEffect`; in `TotalEHP` as an average (l.3288); in `MaximumHitTaken` only at 100% chance (l.2652).
Measured: 5,000 evasion with 40% as deflection at level 67 gives 35% evade and 15% deflect; `TotalEHP` +66%, every
max hit unchanged. Unparsed: "Deflected Hits cannot inflict Bleeding / Maim on you", "Cannot be Light Stunned by
Deflected Hits", recoup from deflected hits.

**D3. Block.** Chance from the shield base, cap 50% by default (`CalcSetup.lua:35`), absolute cap 90%
(`Data.lua:253`). PoB: `BlockChance`, `BlockChanceMax`, `BlockEffect` / `DamageTakenOnBlock` (`CalcDefence.lua:
995-1080`); recovery on block (`LifeOnBlock`, `ManaOnBlock`, `EnergyShieldOnBlock`, l.1948-1962) is the one recovery
that enters `TotalEHP`. Sources of maximum block: 4 notables since 0.3 (sum +9%), The Anvil (+3-5%, +5-10% since
0.4), Ancient Rune of Retaliation; Warbringer "Turtle Charm" (0.3: maximum 75%, you take 20% of blocked damage;
before that "Can Block Damage from all Hits while Shield is not Raised" with less block chance) and "Renly's
Training" (35% base block). Partial blocks: Doomgate, Svalinn (lucky block), Dunkelhalt. Bucklers grant Parry.
Raise Shield and Parry are active skills; PoB has their constants (`Data/Skills/other.lua:12631, 13527`) but treats
block as a passive chance. **Open point:** PoB keeps PoE1's separate spell block (`SpellBlockChance` from spell-block
mods only, l.1047-1065), and its "Average" damage type averages four block chances (l.1075), so a shield's block
counts half in the default `TotalEHP`. `[web]` The 0.3.0 notes made all hits blockable except "red-flash" skills and
lowered the base maximum from 75% to 50%; no separate spell-block stat was found. On that reading PoB undervalues
block in `TotalEHP` at default settings.

**D4. Avoidance and "avoid death".** "x% chance to Avoid Fire/Cold/…/Physical/Chaos Damage from Hits" (Perfidy,
10-30% each since 0.4), "33% chance to avoid Projectiles" (The Sunken Vessel): `Avoid{Type}DamageChance`, cap 75%
(`CalcDefence.lua:1964-1974`). The Barrow Dweller's "50% chance to Avoid Death from Hits" is partial with an empty
mod list (`ModCache.lua:4472`). Dodge roll, Ab Aeterno ("Dodge Roll avoids all Hits"), keystone Bulwark, Hinekora's
Future-Past and Chronomancer's Temporal Rift are player actions PoB cannot value.

### E. Recovery

**E1. Life regeneration.** `LifeRegenRecovery` = flat + % of life, × increased rate × recovery-rate mod, minus degen
(`CalcDefence.lua:1711-1760`). Sources: "# Life Regeneration per second" suffix, "Regenerate x% of maximum Life per
second" (12 small nodes, conditional notables: while stationary, surrounded, on low life, hit recently, used a life
flask), Vitality support on a persistent buff, Time of Need (30 Spirit; parsed as life regeneration), Smith "Leather
Bindings" (3%/s), Titan's small-node effect, runes (10 lines). Degens: "Lose 5% of maximum Life per second" uniques.
Titanrot Cataphract: "You have no Life Regeneration". Keystone Vaal Pact (0.5 rework: 50% more life leeched, leech
67% less quickly, **cannot recover life other than from leech**, leech not removed at full life; before 0.5 it was
"Life Leech is Instant; Cannot use Life Flasks"): PoB sets `LifeRecoveryRateMod` to 1 and zeroes on-block/on-kill
life under the flag (l.1669-1672, 1951), but "Leech Life 67% less quickly" is unparsed (`ModCache.lua:8420`).

**E2. Life recharge.** Keystone Eternal Youth: "Life Recharges instead of Energy Shield; 50% less Life Recovery from
Flasks" (since 0.3; before that flasks applied to ES instead). PoB: `LifeRecharge` (`CalcDefence.lua:1792-1800`),
same delay key. Tetzlapokal's Desire "Life Recharges" is unparsed.

**E3. Leech.** A hit creates a leech instance that recovers over time; PoB: base rate 2% of the pool per second per
instance (`LeechRateBase`, `Data.lua:268`), at most 10% of the pool per instance and 20% of life per second in total
(`CalcSetup.lua:52-61`). **Only physical damage leeches unless a line widens it** (`CalcOffence.lua:481-503`): Amazon
"Mystic Harvest" (elemental), Acolyte "Sap of Nightmares" (chaos), The Ordained (lightning), Spire of Ire (chaos
instead of physical), Blood Mage "Vitality Siphon" (20% of spell damage leeched). Sources of leech: weapon/glove
suffixes ("Leeches x% of Physical Damage as Life"), Life Leech support, runes, Atziri's Acuity (instant leech from
crits until 0.5; now 10% of physical attack damage), Couture of Crimson and a suffix ("Life Leech can Overflow
Maximum Life", unparsed). PoB: `LifeLeechRate`, `LifeLeechInstantRate`, `LifeLeechGainRate`, `MaxLifeLeechRate`
(`CalcOffence.lua:4195-4531, 4908-4945`). The rate depends on the main skill's hit rate and on the configured enemy.
History `[PoB data history]`: "% increased amount of Life Leeched" on the tree fell from 314% (24 nodes) to 216% (20)
in 0.5. `[web]` 0.5.0 also limited leech to one instance per resource at a time and caps the hit used for leech at
40,000 damage; poe2db says leech recovers over 1 second. PoB still multiplies instances by hit rate
(`CalcOffence.lua:3341-3346, 4909`), so its `LifeLeechRate` may overstate 0.5 leech for fast-hitting skills.

**E4. Recoup.** "x% of Damage taken Recouped as Life/Mana/ES": the amount returns over 8 seconds, or 4 with a
"4SecondRecoup" flag (`CalcDefence.lua:774-787, 3455`). PoB: `LifeRecoup`, `{Type}LifeRecoup`, `anyRecoup`,
`LifeRecoupRecoveryAvg/Max` (l.1852-1876, 3441-3477). Recoup counts only damage *you* take, after allies and before
ES (l.544). Sources: 23 small life-recoup nodes (87% in total), mana recoup nodes, gear suffixes, Temporalis (5-30%
life and mana), Midnight Braid (50% as mana), Estazunti's soul core, "% increased speed of Recoup Effects" (10 nodes;
partial, not applied), "Physical Damage *prevented* Recouped as Life" (Wandering Reliquary, Made to Last; PoB has a
pseudo-recoup, l.1877-1900, but these lines are partial), "Damage Blocked is Recouped as Mana" (unparsed).

**E5. On kill, on hit, on block, on events.** PoB: `LifeOnKill`, `ManaOnKill`, `EnergyShieldOnKill`, `LifeOnHit`,
`LifeOnHitRate` (`CalcOffence.lua:4535-4555`), `LifeOnBlock`. Sources: "Gain # Life per enemy killed", "Recover x% of
maximum Life on Kill" (6 nodes, suffix, soul core), "Gain # Life per Enemy Hit with Attacks", Cannibalism support,
Life Remnants / Mana Remnants / Sanguine Revelry (remnant pick-ups; no stat map for the life ones), The Surrender (4%
on block), Defiance of Destiny ("Recover 20-30% of Missing Life before being Hit by an Enemy", raised in 0.2.1 and
0.4; unparsed), The Devouring Diadem (corpse consumption; unparsed). Many event lines are unparsed: recover on warcry,
per Endurance Charge consumed, on remnant, on offering, on heavy stun, on mana flask use.

**E6. Flasks.** PoB: `LifeFlaskRecovery` (the equipped flask's total, `CalcSetup.lua:1431-1433`,
`CalcOffence.lua:768`), `LifeFlaskChargeGen`, `LifeFlask1MaxCharges` (`CalcPerform.lua:1594-1642`). Bases go from 50
life (Lesser) to 920 (Ultimate) over 3 s, 10 of 60-75 charges per use (`Data/Bases/flask.lua`). Modifiers: instant
share ("x% of Recovery applied Instantly", "Instant Recovery"), "more Recovery if used while on Low Life", recovery
rate; charges per second (Keelhaul, Shavronne's Satchel, notables Hale Traveller / Waters of Life), Alchemist's Boon
(30 Spirit, passive charges). Shavronne's Satchel: life flask recovery also applies to ES (parsed flag
`LifeFlaskAppliesToEnergyShield`). Keystone Oasis (no charms, 30% more flask recovery), Pathfinder "Enduring
Elixirs", Amazon "Azmeri Brew" (unparsed), Blood Mage "Sanguine Tides" (flasks do not recover life; unparsed),
Reverie (no instant recovery; unparsed). PoB gives the amount per use, not a rate; flask charges depend on kills.

**E7. Charms.** Up to 3 slots (`CalcPerform.lua:1781`), granted by the belt. Each fires on its own trigger for 3-4 s
(`Data/Bases/flask.lua`): Thawing (freeze), Staunching (bleeding), Antidote (poison), Dousing (ignite), Grounding
(shock), Stone (stun), Silver (slow), Ruby / Sapphire / Topaz (+25% resistance when hit by that element), Amethyst
(+18% chaos resistance), Cleansing (curse), Golden (rarity). Charm slots: belt implicit/suffix, notable Hunter's
Talisman, Ritualist "Intricate Sigils", Legacy of Elevore. PoB reports `CharmLimit` and `CharmEffect`; the immunity
or resistance of a charm is applied only if the charm is ticked active, and never enters a max hit by default.

**E8. Mana recovery as survival.** Regeneration (`ManaRegenRecovery`), leech, recoup, on kill, flasks; matters for
survival only through A3/A4 (mana as pool) and for Lich Soulless Form (mana regeneration replaced by 6% of life per
second). MoM's "50% less Mana Recovery Rate" is in `ManaRecoveryRateMod` (l.1673).

### F. Thresholds, ailments and control

**F1. Stun.** Threshold = life (`CalcDefence.lua:2744-2771`); "Stun Threshold is based on 30% of your ES instead of
Life" (notable Asceticism) and "Gain additional Stun Threshold equal to x% of maximum ES" (18 tree nodes, runes,
jewels) are parsed; armour-based additions (Polished Iron, Strong Chin). PoB: `StunThreshold`, `StunAvoidChance`,
`SelfStunChance`, `StunDuration`. PoB's note: having any ES gives 50% chance to avoid stun, applied only when ES is
larger than the configured hit (l.2774, 2797-2798). "Cannot be Light Stunned" (Unwavering Stance, since 0.2; Eye of
Chayula since 0.2). Heavy stun on the player has constants (`Misc.lua:52-54`) but no output.

**F2. Ailment threshold.** `AilmentThreshold` = 50% of maximum life plus additions (`CalcSetup.lua:73`,
`CalcDefence.lua:1998-1999`): "Gain additional Ailment Threshold equal to x% of maximum ES" (14 nodes), "Gain x% of
maximum ES as additional Freeze Threshold", Tactician (evasion as ailment threshold), "+# to Ailment Threshold",
Dread Banner. PoB computes the threshold and the avoid chances (`{Ailment}AvoidChance`, l.2000-2006) and durations on
self (l.2037-2049); it does not compute the chance that a given enemy hit freezes, shocks or ignites the player from
the threshold. Measured: 3,000 ES / 485 life has `AilmentThreshold = 243`; with 30% of ES added, 1,143.

**F3. Immunities and avoidance.** Parsed flags: immune to poison, bleeding, chill, ignite, shock (colour-majority
notables "Crystallised Immunities"), corrupted blood, maim, hinder, exposure, "Your speed is unaffected by Slows"
(Pathfinder, Wanderlust), Smith "Heatproofing" (unaffected by damaging ailments), "Cannot be Shocked / Ignited /
Poisoned / Chilled or Frozen" uniques. Unparsed: "You cannot be Electrocuted", Shackles of the Wretched, "Damaging
Ailments Cannot Be inflicted on you while you already have one". "% reduced Slowing Potency of Debuffs on You" is
partial.

**F4. Damage over time on the player.** `{Type}TakenDotMult`, `{Type}DotEHP` (`CalcDefence.lua:2504-2513, 3864`);
enemy ignite/bleed/poison degens are estimated only from configured enemy chances (l.4025-4170). Keystone
Heartstopper is partial. Chaos-over-time and physical DoT use the same pools and bypass as hits in PoB.

### G. Class and ascendancy summary (0.5 tree, 22 ascendancies)

| Ascendancy | Survival nodes (text abridged) | PoB |
|---|---|---|
| Lich | Eternal Life; Soulless Form (10% bypass); Crystalline Phylactery; Eldritch Empowerment (ES sacrifice does not interrupt recharge) | first three parsed; Eldritch Empowerment not |
| Blood Mage | Grasping Wounds (25% of life loss from hits prevented, lost over 4 s); Crimson Power; Vitality Siphon; Sanguine Tides | parsed except Sanguine Tides; life-loss prevention l.2878-2893 |
| Infernalist | Altered Flesh; Beidat's Hand/Gaze/Will (reserve 25% life each) | parsed; Pyromantic Pact and Grinning Immolation self-damage unparsed |
| Stormweaver | Force of Will (20% from mana before life) | parsed |
| Chronomancer | Phased Form (30% less damage, delayed payback); Temporal Rift | "30% less" parsed, payback not |
| Disciple of Varashta | Varashta's Intuition (100% elemental from mana); The Fourth Teaching (−1 s recharge base, 40% more recharge on low ES); Sacred Rituals | first two parsed; Sacred Rituals partial |
| Titan | Stone Skin (50% more body armour); Mysterious Lineage (15% more life) | parsed |
| Warbringer | Turtle Charm; Renly's Training; Wooden Wall | parsed |
| Smith of Kitava | body-armour grants: +75% fire res, max-res sharing, armour to elemental/chaos, 3% life regen, 15% life, no crit bonus against you, unaffected by damaging ailments, 25% phys as fire | parsed |
| Invoker | …and Protect me from Harm | parsed |
| Acolyte of Chayula | Chayula's Gift; Embrace the Darkness (Darkness pool) | Gift parsed; Darkness not in EHP |
| Martial Artist | Martial Adept (recharge delay cut per Combo) | partial |
| Deadeye / Pathfinder | Sustainable Practices; Enduring Elixirs; Relentless Pursuit; Running Assault | parsed except "do not Queue" |
| Amazon | Mystic Harvest (elemental leech); Azmeri Brew | leech parsed; brew not |
| Ritualist | Intricate Sigils (+1 charm); Wildwood Persistence; Mind Phylacteries | charm slot parsed; others partial/unparsed |
| Witchhunter | Sorcery Ward (Obsessive Rituals: 50% less armour and evasion); Ceremonial Ablution | parsed as Aegis |
| Gemling Legionnaire | Thaumaturgical Infusion (max res per coloured supports); Gem Studded | parsed |
| Tactician | Polish That Gear; Stay Light, Use Cover | parsed |
| Shaman | Reactive Growth; Avatar of Evolution | first line parsed, Adaptation line partial |
| Oracle | Harmony Within (15% less life and mana; mana-before-life when mana > life) | penalty parsed, benefit unparsed |
| Spirit Walker | Idolatry (−4% elemental res per non-Idol augment) | parsed |

Keystones touching survival (0.5): Chaos Inoculation, Eldritch Battery, Mind Over Matter, Zealot's Oath, Eternal
Youth, Vaal Pact, Blood Magic, Iron Reflexes, Glancing Blows, Unwavering Stance, Bulwark, Heartstopper, Oasis,
Scarred Faith, Pain Attunement, Giant's Blood (halves life from Strength).

Spirit skills with a defensive effect and what PoB does with them (`Data/Skills/*.lua`): Convalescence (none),
Ghost Dance (none), Barkskin (none), Arctic Armour (none), Iron Ward (none), Life Remnants (none), Remnants of
Kalguur (none), Time of Need (life regeneration), Wind Dancer (evasion per stage), Scavenged Plating (armour per
stack), Magma Barrier (block chance), Charge Regulation (armour/evasion/ES by charges), Mana Remnants (mana
regeneration), Alchemist's Boon (flask charges), Defiance Banner (armour, evasion), Dread Banner (thresholds), auras
Discipline / Impurity / Purity of Fire, Ice, Lightning (ES / chaos / elemental resistance), Sorcery Ward (Aegis),
Virtuous Barrier (several). "None" means the skill costs Spirit in PoB and changes no survival number.

---

## (b) Synergies and anti-synergies

Synergies:
1. **ES recharge + anything that starts it or protects it.** Recharge refills the whole pool in 8 s but only after
   the delay; "starts when/on …" removes the delay and "not interrupted" removes the condition. Faster start alone
   helps only if gaps between hits exceed the new delay. None of the start/protect sources is in PoB's numbers.
2. **ES pool + chaos resistance.** Chaos costs ES double, so chaos resistance is the cheapest max-hit gain for a pool
   that is mostly ES (measured +67% chaos max hit for 40% resistance).
3. **Bypass + Eternal Life.** Bypass alone leaks every hit into a small life pool; with Eternal Life the leaked share
   is cancelled while ES holds, so bypass *adds* pool (measured −7% vs +15% physical max hit at 15% bypass).
4. **Mind over Matter + mana recovery + Eldritch Battery.** MoM turns unreserved mana into pool; its keystone halves
   mana recovery, so regeneration/recoup/leech of mana is what keeps the pool there. EB moves ES behind mana, which
   removes the chaos double cost and the recharge dependence, and doubles skill costs drawn from the same pool.
5. **Armour + "armour applies to elemental/chaos".** Armour is worth nothing against elemental hits without it; with
   it, armour stacks multiplicatively with resistance. Its share falls as the hit grows (formula C4).
6. **Evasion + deflection.** Evasion decides whether a hit lands; deflection takes 40% off many of those that do;
   both scale from the same evasion rating.
7. **Life + ES hybrids need both pools' recovery.** Life regeneration, leech and flasks do not refill ES; recharge
   does not refill life. A hybrid with one recovery path refills half its pool. Bridges: Zealot's Oath, Shavronne's
   Satchel, Soul Tether, Essentia Sanguis, "Recouped as Life, Mana and ES", Sacrosanctum.
8. **Recoup + large pool or high mitigation.** Recoup pays back over 8 s what was survived; it needs the pool to
   survive the hit first. "Physical damage prevented recouped" (Scarred Faith, Wandering Reliquary) scales with
   armour instead.
9. **Block + recovery on block; block + reduced damage from blocked hits** (Turtle Charm, Svalinn): the only
   recovery PoB already folds into `TotalEHP`.
10. **Maximum resistance + overcapped resistance.** +max is only worth its number if the resistance is there to fill
    it; "Forged in Flame" and Saffell's Frame convert other investments into max resistance.
11. **Thresholds from ES.** Stun and ailment thresholds come from life; an ES character needs the "x% of maximum ES"
    lines or CI's side effect is an ailment threshold of 1.
12. **Leech + damage type widening.** Spell and elemental builds leech nothing by default; one line (Mystic Harvest,
    Sap of Nightmares, Vitality Siphon) turns their damage into recovery.

Anti-synergies:
1. **"More ES, slower/worse recovery" notables on a recharge-only character** (Patient Barrier: +50% ES, 20% slower
   start; Heavy Buffer: +40% ES, 5% bypass). They raise the max hit and lengthen the time the pool is missing.
2. **Bypass without Eternal Life on a low-life character**: the life pool is spent while ES is still there.
3. **"Physical taken as chaos" on an ES pool with low chaos resistance** (Altered Flesh): measured −17% physical max
   hit at 0% chaos resistance.
4. **Zealot's Oath / Scarred Faith + recharge investment**: both keystones switch recharge off.
5. **Vaal Pact (0.5) + regeneration, flasks, recoup, on-kill life**: only leech recovers life.
6. **Eternal Life + life costs** (PoB raises `EternalLifeWarning`, `Calcs.lua:561`) and + life recovery investment
   (life does not change while ES holds).
7. **Eldritch Battery + ES-based lines**: thresholds from ES, "while you have ES", "on full ES", Crystalline
   Phylactery's "no ES" mana cost penalty, Ghost Dance.
8. **CI + life recoup/regeneration/flasks** (nothing to recover) and + bypass (the bypassed share hits 1 life).
9. **MoM keystone + mana-hungry skill**: the pool that pays for skills is the pool that pays for hits; "50% less Mana
   Recovery Rate".
10. **Oasis + charm-based immunities; Smith's "Can only use a Normal Body Armour"; Witchhunter's 50% less armour and
    evasion for Sorcery Ward; Goregirdle's 50% physical reduction cap.**
11. **Iron Reflexes + deflection from evasion** (no evasion left to convert).
12. **Glancing Blows on a low-deflection character**: evade becomes unlucky.

---

## (c) Proposed check-up survival measures (PoB numbers only)

No damage thresholds are invented. Every row is a PoB output or a difference of two PoB outputs, with the enemy
configuration it was computed under printed next to it (boss setting, penetration, resistance penalty).

**M1. Hit pool by damage type.** The five `{Type}MaximumHitTaken`, sorted; the weakest named with its ratio to the
next one. Sunder example: Physical 4,217; Fire, Cold, Lightning 13,698; Chaos 14,162 → "weakest: Physical, 0.31 of
the next". Synthetic ES build: Chaos 1,985; Physical 3,485; elements 3,747 → "weakest: Chaos, 0.57 of the next".
`inf` (CI) is printed as immune. Stated limits: chance layers excluded; default enemy is a Pinnacle boss with 3%
elemental penetration; chaos is not scaled down by PoB's 1/2.5 chaos share here.

**M2. What the pool is made of.** Per type, `{Type}TotalHitPool` split into life, ES (shown at half for chaos, with
the reason), mana through MoM, Ward, Guard/Aegis/allies, and the `{Type}EnergyShieldBypass`. Facts printed when true:
"chaos damage costs ES double" (ES > 0, no CI), "x% of each hit bypasses ES" with or without Eternal Life, "ES share
of the non-chaos pool: y%".

**M3. Recovery inventory, grouped by what it depends on.**
- Always on: `LifeRegenRecovery`, `EnergyShieldRegenRecovery`, `WardRegenRecovery`, mana regeneration when mana is
  part of the pool; as per-second values and as % of their pool. Net of self-degens when PoB has them
  (`NetLifeRegen`, `NetEnergyShieldRegen`).
- On damage taken: `LifeRecoup`, `EnergyShieldRecoup`, `ManaRecoup` and typed variants (% of damage, over 8 or 4 s);
  `LifeOnBlock` etc. with the block chance.
- On dealing damage: `LifeLeechRate`, `EnergyShieldLeechRate`, `LifeOnHitRate`, `EnergyShieldOnHitRate`, on-kill
  amounts; labelled "main skill, configured enemy".
- On a button: `LifeFlaskRecovery` per use and uses per full flask (`LifeFlask1MaxCharges` / charges per use).
- Only without being hit: ES recharge (M4), life recharge under Eternal Youth.
- Present but not in PoB's numbers: a closed registry of lines and skills that PoB does not parse (B2, Convalescence,
  Ghost Dance, Soul Tether, Defiance of Destiny, …), found by text on allocated nodes, equipped items and socketed
  gems, printed verbatim with their source.

**M4. ES recharge timing.** `EnergyShieldRechargeDelay`, `EnergyShieldRecharge` per second, and "full from empty,
counted from the last interruption" = delay + `EnergyShield / EnergyShieldRecharge`. Sunder example: 3.57 s, 69.1/s,
11.6 s. Synthetic ES build: 4 s, 375/s, 12.0 s; with 20% slower start 5 s and 13.0 s. Printed with the sentence that
PoB does not state what interrupts recharge.

**M5. Pool coverage statement (the motivating case).** For each pool that is at least a stated share of the
non-chaos hit pool (share printed, not thresholded), list its refill sources from M3. If ES > 0 and ES regeneration,
ES recoup, ES leech, ES on hit/kill/block are all 0 and the registry of M3 finds nothing, print the fact: "Energy
Shield (N, x% of the pool) returns only by recharge: D s without interruption, then R per second." Same for life
with no regeneration, leech, recoup, on-kill or flask. This is a statement of which outputs are zero, not a verdict.

**M6. Trade-off pieces.** For each allocated notable/keystone and each equipped unique: remove it, recalculate,
record the change in the weakest max hit, in each max hit, in recharge delay and rate, in each recovery row and in
DPS. A piece is listed when at least one survival number gets better and at least one gets worse on removal.
Expected on the motivating pattern: "Patient Barrier: with it, max hit +a%, recharge delay +1.0 s"; "Heavy Buffer:
max hit +b%, bypass +5%". (Removal follows the existing next-passive machinery; a path node whose removal
disconnects others is skipped and named.)

**M7. Thresholds.** `StunThreshold`, `AilmentThreshold` with what they are built from. Fact printed when true:
"ailment threshold is 50% of life + additions; ES (x% of the pool) adds y". No chance-to-be-frozen number (PoB has
none).

**M8. Resistances, extended.** Existing rows plus `{Elem}ResistMax` when it is not 75 and chaos resistance next to
the ES-double fact of M2.

**M9. Layers that work by chance.** `EvadeChance`, `DeflectChance` × `DeflectEffect`, `BlockChance` (and PoB's spell
block separately), `Avoid…Chance`; one line saying these are in `TotalEHP` and not in M1.

**M10. "What improves survival most" — candidate rankings, never one score.**
- R-a (one-shot protection): rank candidates by change in the weakest `MaximumHitTaken`.
- R-b (pool refill): rank by change in each M3 row that is non-zero or relevant to the pool of M5; recharge delay
  and rate are rows.
- R-c (average): change in `TotalEHP`, kept as today.
Candidates: (1) unallocated notables within N points, reusing the next-passive search with the stat swapped;
(2) gear affix lines at PoB's own tier values for the item level, reusing the gear affix list; (3) charms and
resistances missing from M8; (4) spirit skills, split into those PoB can measure and those it cannot (listed, not
ranked). The gear affix list would gain R-a next to its half-weighted `TotalEHP`; whether the weight changes is a
separate decision.

---

## (d) Gate drafts (not approved; for Fable review)

Style of `2026-11-30-retro-fixes.md`. "Red on old" = fails at 631fb67. Synthetic builds: `new` at level 67, custom
modifier lines, `enemyIsBoss` left at PoB's default (Pinnacle) and the resistance penalty pinned by the test; "ES
build" = "+3000 to maximum Energy Shield / +400 to maximum Life / +60% to all Elemental Resistances" at a −50%
penalty (Life 485, ES 3,000, Fire 10%).

### SV1 — hit pool by type (M1)
- SV1a. Sunder example: the row lists Physical 4,217, Fire 13,698, Cold 13,698, Lightning 13,698, Chaos 14,162
  (PoB's `{Type}MaximumHitTaken` at default config) and names Physical as weakest. Red on old (no row).
- SV1b. ES build: Chaos 1,985 weakest, Physical 3,485, elements 3,747. With "Maximum Life is 1 / Immune to Chaos
  Damage and Bleeding": chaos printed as immune, Physical 3,001 weakest.
- SV1c. The row prints the enemy setting and penetration used (`Pinnacle`, 3%); with the export's own `enemyIsBoss`
  the values equal PoB's for that setting. The configuration is equal before and after the measurement.
- SV1d. No number in the row is compared with a constant; the text has no "low", "enough", "safe", "squishy".

### SV2 — pool composition (M2)
- SV2a. ES build: Physical pool = 3,000 ES + 485 life; Chaos pool = 1,500 (ES at half) + 485; the sentence "chaos
  damage costs Energy Shield double" is present. Sunder example: Physical pool 3,817 = life 3,198 + ES 553 + Ward 66.
- SV2b. ES build + "15% of Damage taken bypasses Energy Shield": bypass 15% printed, Physical 3,233, Chaos 1,985.
  Plus "Your Life cannot change while you have Energy Shield": Physical 4,014, Chaos 2,250, and the Eternal Life fact
  is named.
- SV2c. ES build + "+40% to Chaos Resistance": Chaos 3,308, others unchanged.

### SV3 — recovery inventory (M3)
- SV3a. Sunder example: always-on life regeneration 95.9/s (3.0% of life); life recoup 5% over 8 s; life flask
  1,104 per use; leech, on-hit, on-kill rows read 0 and are still shown; ES regeneration 0.
- SV3b. ES build + "Regenerate 2% of maximum Energy Shield per second / 10% of Damage taken Recouped as Energy
  Shield": ES regeneration 60/s, ES recoup 10%; `TotalEHP` and every max hit identical to the ES build (asserted, to
  document that PoB's EHP ignores them).
- SV3c. ES build + "Energy Shield Recharge is not interrupted by Damage if Recharge began Recently": every PoB output
  in the report is identical to the ES build, and the line appears under "present but not in PoB's numbers" with its
  source. A build with the Convalescence gem socketed lists the skill there.
- SV3d. The registry is a closed, registered list; a line outside it is never printed as "no effect".

### SV4 — recharge timing (M4)
- SV4a. Sunder example: delay 3.57 s, 69.1/s, full after 11.6 s.
- SV4b. ES build: 4.0 s, 375/s, 12.0 s. + "20% slower start of Energy Shield Recharge": 5.0 s, 13.0 s.
  + "40% faster start… / 50% increased … Recharge Rate": 2.86 s, 562.5/s, 8.2 s.
- SV4c. "Energy Shield does not Recharge" (Zealot's Oath, Scarred Faith): the row says recharge is off; no delay.

### SV5 — coverage statement (M5)
- SV5a. ES build: the statement "Energy Shield (3,000, 86% of the pool) returns only by recharge: 4.0 s without
  interruption, then 375 per second" is printed. Red on old.
- SV5b. ES build + 2% ES regeneration: the statement is not printed; the regeneration row is.
- SV5c. ES build + the "not interrupted" line: the statement is printed and is followed by the unmodelled line.
- SV5d. Sunder example: the same statement is printed for its 553 ES with the share (14% of the pool); nothing in
  the text ranks or judges it. Life has regeneration, recoup and a flask, so no life statement.
- SV5e. zh-TW rendering in `--html`; no English sentence leaks.

### SV6 — trade-off pieces (M6)
- SV6a. Synthetic build with a notable granting "50% increased maximum Energy Shield / 20% slower start of Energy
  Shield Recharge" allocated: listed with max hit up and recharge delay +1.0 s. A notable with only "+8% to Chaos
  Resistance / 12% faster start" is not listed.
- SV6b. Group indices, allocated nodes and items are identical before and after (measurement restores state).
- SV6c. Sunder example: the list is whatever PoB yields; the test asserts only that each listed piece has one
  improving and one worsening survival number, and that check-up JSON without the survival section is identical to
  old.

### SV7 — thresholds (M7)
- SV7a. ES build: stun threshold 485, ailment threshold 243, with "from life" stated. + "Gain additional Stun /
  Ailment Threshold equal to 30% of maximum Energy Shield": 1,385 and 1,143.
- SV7b. CI: ailment threshold 1 and the sentence naming life as its base.

### SV8 — rankings (M10)
- SV8a. Three separate lists; no combined score. On the ES build with candidate lines {+40% chaos resistance,
  +3% all maximum resistances with +30% resistance, 5,000 armour with 50% to elemental}, R-a ranks chaos resistance
  first (weakest 1,985 → 3,308; the others leave Chaos at 1,985).
- SV8b. Spirit skills without a PoB model (Convalescence, Ghost Dance, …) appear in "not measurable", never with a 0.
- SV8c. Existing gear affix ranking: identical output unless the new column is requested.

### SV9 — no regression
- Check-up JSON for the Sunder example differs from old only by the new section; `thresholds`, `decompose`,
  `readiness` outputs identical; configuration and build state restored after every measurement.

---

## (e) Open questions and what PoB cannot tell

1. **What interrupts ES recharge** (any damage taken? damage to life only through bypass? damage over time? spending
   ES?) and whether the delay restarts on every hit. PoB has no such rule. The motivating statement "may never
   recharge in high-tier maps" needs a hit frequency PoB does not have.
2. **Hit frequency and size in real content.** `MaximumHitTaken` and `TotalEHP` are against one configured enemy.
   PoB has no map modifiers for monsters (extra penetration, extra damage as, reduced recovery, "cannot be evaded").
3. **Chaos double ES loss.** PoB always doubles and cannot switch it off; the line that removes it is not applied.
   `[web]` poe2db's current keyword text agrees with the doubling and no patch note changing it was found.
4. **Default bypass.** `[web]` says bleeding and poison bypass ES; PoB has 0% bypass by default (B6). A check-up row
   built on `{Type}DotEHP` would inherit that.
5. **Spell block.** PoB's separate spell-block chance halves a shield's weight in the default `TotalEHP`, while
   `[web]` says block is unified since 0.3.0. Also `[web]`: CI and thresholds (A5), one leech instance per resource
   (E3). These are places where PoB and the public sources disagree; none was tested in game.
6. **Runic Ward rules** (when it absorbs, how it regenerates after damage): PoB spends it only on the killing blow.
7. **Unmodelled recovery**: Convalescence, Ghost Dance, Life Remnants, recharge-start lines, Soul Tether, Defiance of
   Destiny, recoup speed, most "recover on event" lines, Darkness, Guard grants. The check-up can name them, not
   value them.
8. **Wrong rather than missing in PoB's cache**: "Gain 1 Energy Shield on Kill per Level" becomes maximum ES; the
   partial "20% chance for Recharge to start when you Kill" would become +20 ES if it were applied. Worth a guard
   before any line-by-line candidate ranking.
9. **Zealot's Oath** is applied by PoB only with the Full Life condition ticked; a check-up row for ES regeneration
   would read 0 for a Zealot's Oath character at default config.
10. **Leech, on-hit and on-kill rates** depend on the main skill, hit rate and configured enemy; on-kill has no rate
    at all in PoB.
11. **Flask uptime** (charges gained per kill) and **charm uptime** are not computed.
12. **Ailments on the player**: no chance-to-be-frozen/shocked/ignited from the ailment threshold; heavy stun on the
    player has no output.
13. **Node counts across tree versions** are raw; class-specific option nodes can be counted more than once.
14. **Active defence** (dodge roll, raised shield, parry, positioning) is outside PoB.

---

## (f) Web findings (unverified in PoB)

Read from the official Early Access patch-note threads (`pathofexile.com/forum/view-thread/<id>`) and poe2db.tw
keyword pages, through a summarising fetch: numbers are paraphrases and should be spot-checked before any is quoted
as fact. poe2wiki.net refused automated fetches and was not read. Thread ids: 0.1.0e 3645467, 0.1.1 3696353, 0.2.0
3740562, 0.2.1 3787044, 0.3.0 3826682, 0.3.1 3862213, 0.4.0 3883495, 0.5.0 3932540, 0.5.1 3949197, 0.5.2 3960375,
0.5.3 3968601, 0.5.4 3975218, 0.5.5 4000864, 0.5.5h 4016665.

Agreement with PoB (the rule is in both):
- ES recharge 12.5% per second after 4 s; chaos removes ES twice as fast; resist cap 75%, hard cap 90%; deflected
  hits lose 40%; stun threshold = life, ailment threshold = half of life (halved in 0.2.0); recoup over 8 s; leech
  physical-only by default; charms capped at 3 slots.
- Hit formula against players `1 − 0.95·Ev/(Ev + 4·Acc)` (0.2.1); deflect formula `150 × (1 − A/(A + 0.12·D))`,
  cap 95% (0.5.0). Both match `CalcDefence.lua:41-55`.
- Keystone and Lich texts match the 0.5 tree; soul-core maximum resistance +2% (0.5.5) matches PoB's rune data.

Patch history by version:
- **0.1.0e / 0.1.1**: extra map resistance penalties at tier 6 and 11+ removed; monster critical bonus −40%; armour
  about 15% more effective.
- **0.2.0**: ailment threshold halved; Unwavering Stance → cannot be light stunned; Eldritch Battery doubles mana
  costs; Grim Feast disabled (it returned in 0.3.0 as a minion-revive skill with no ES); all monster armour −30%;
  up to 6 respawns per map, fewer with more waystone modifiers.
- **0.2.1**: new hit formula; base evasion 27 → 7 and per-level evasion removed; parry stun buildup −30%.
- **0.3.0**: evasion applies to all hits except boss red-flash skills, Acrobatics removed; Deflection appears;
  base maximum block 75% → 50%, all hits blockable, shield block modifiers cut; armour-to-elemental sources added
  (suffix, soul cores 20% → 30%, Flowing Metal, Blackbraid); ES overflow 2× → 1.5×; Eternal Youth reworked; light
  stun chance under 15% counts as 0; Eldritch Empowerment 3% → 5% ES.
- **0.3.1**: "of Penetration" waystone modifier 15-25% → 10-15%.
- **0.4.0**: armour cannot reduce a hit below 1; soul cores 30% → 40% armour-to-element; Ghost Dance fixed at 3
  shrouds; Invoker evasion penalty 50% → 35%; Oracle and Shaman added; Thaumaturgical Infusion per 3 supports.
- **0.5.0**: ES recharge values roughly halved everywhere (matches the PoB tree history in B1); leech limited to one
  instance per resource, capped at 40,000-damage hits, Vaal Pact reworked, instant-leech modifiers removed; item
  armour and evasion about +33% at item level 65 tapering to +15% at 80+ (ES +8% at 65, 0 at 80+); small deflection
  passives 6% → 8% of evasion; Ghost Dance interval lengthened to 10-12 s and it now gives ES regeneration of 2% of
  evasion per second after losing a shroud; CI's life of 1 no longer affects thresholds; Runic Ward added; waystone
  modifiers for monster damage, penetration and reduced maximum resistances lowered; Sorcery Ward cost 35% → 50%
  less armour and evasion; Phased Form, Martial Artist and Spirit Walker added.
- **0.5.1**: Eternal Life no longer prevents life reservation; boss damage reductions.
- **0.5.2**: recovery-blocking effects no longer block checkpoints, wells or level-ups (Eternal Life excepted);
  broad monster damage reductions (Delirium, Breach).
- **0.5.3**: Staunch Deflection also grants 8% of evasion as deflection; a previously attempted map gives 50%
  reduced experience.
- **0.5.4 / 0.5.4b**: Dominus' Providence gives 30% reduced curse effect; pinnacle boss tuning.
- **0.5.5**: maximum-resistance soul cores +1% → +2%; Atmohua's soul core lost "15% of ES to stun and ailment
  threshold". 0.5.5b-h: nothing defensive.

Not found in any allowed source: the armour formula in official text, evasion entropy, the patch that introduced
Mind over Matter's or Zealot's Oath's current text, life-flask instant-recovery rules, official per-act resistance
penalties, the experience loss on death, and any 0.5.x waystone modifier that makes hits unevadable or reduces
recovery.

---

## (g) Registered gates for the first survival section (scope: M1, M3, M4, M5)

Fable gate review 2026-12-01: APPROVED WITH EDITS. The text below is the edited, approved version; the edits are
listed at the end of the section. Nothing is implemented yet.

Owner decision 2026-12-01: build M1, M3, M4 and M5 first, through the usual workflow. M2, M6–M10 are later. The section
is a new block in the check-up (text and `--html`) and a new `survival` key in its JSON; nothing else changes.
"Red on old" = fails at 631fb67. Every number is a PoB output or a sum/quotient of PoB outputs; no number is compared
with a constant chosen by us.

**State the section is read in.** The section sets no configuration and changes no build state. It reads
`mainOutput` after one full `recalc()` in the state the existing `thresholds` call sees: after `checkup_prepare`, with
the check-up's main group selected. Never a misc-calculator output. It is one RPC on the loaded engine plus a pure
Python renderer, so synthetic tests call the RPC on an engine they built and Sunder tests go through the check-up.
A test's "direct read" is `mainOutput` in that same state.

**Synthetic builds.** `new`, then custom modifier lines, PoB's default enemy (`enemyIsBoss` unset = Pinnacle), and
`resistancePenalty` pinned by the test to -60 (PoB's default, "Endgame"). "ES build" = "+3000 to maximum Energy
Shield / +400 to maximum Life / +60% to all Elemental Resistances". Measured 2026-12-01: Life 485, ES 3,000, Fire
10%, Physical 3,485, Fire/Cold/Lightning 3,747, Chaos 1,985, `TotalEHP` 3,200.24. Two corrections to (d): those
numbers belong to the -60 penalty (at -50 PoB gives Fire 20%, elements 4,199, `TotalEHP` 3,447.04), and the build is
level 1, not 67: `new level=67` holds for the first recalc only (Life 897), the next recalc returns
`build.characterLevel` to 1 (`characterLevelAutoMode`). The gates do not depend on the level; tests read Life from
PoB and do not hard-code a share. The `new` level behaviour is registered separately, not changed here.

**Red on old, for every gate.** Each test calls the new RPC, the new renderer or the `survival` key, so it fails at
631fb67. A test whose point is an absence (G1d, G3e, G4b, G4e) also asserts that the section itself is present.

### G1 — hit pool by type (M1)
- G1a. Sunder example: the row lists PoB's `{Type}MaximumHitTaken` for Physical, Fire, Cold, Lightning, Chaos, sorted
  ascending (ties in that fixed order), and names the lowest with its ratio to the next distinct value. Values equal
  the direct read (at registration: Physical 4,217; Fire, Cold, Lightning 13,698; Chaos 14,162; "lowest: Physical,
  0.31 of the next"). Types that share the lowest value are all named. No ratio when there is no second distinct
  finite value. Red on old.
- G1b. ES build: Chaos is lowest (1,985 at registration, asserted against the direct read). With "Maximum Life is 1 /
  Immune to Chaos Damage and Bleeding" and, separately, with the line "Chaos Inoculation": chaos is printed as immune
  and Physical is lowest (3,001). PoB returns infinity there; the JSON carries `immune: true` and no number (the RPC
  layer turns infinity into null).
- G1c. The row prints the enemy setting PoB used: the boss tier (`enemyIsBoss`, PoB's default when unset), the
  penetration per type read from `{Type}EnemyPen` (Sunder and the ES build: 3 for the three elements, 0 for Physical
  and Chaos; not a constant in our code), and the resistance penalty through the existing `penalty_label`. The row
  also says that chance layers (block, evasion, deflection) are not in these numbers. Configuration, main group,
  allocated nodes and items are identical before and after the RPC.
- G1d. Our own sentences (the templates, not PoB lines, names or item text quoted verbatim) contain none of these as
  whole words, case-insensitive: "low", "weak", "weakest", "enough", "safe", "unsafe", "squishy", "too", "should",
  "must", "need", "needs", "bad", "good". No number is thresholded. ("lowest" is allowed: it is the sort order.)

### G2 — recovery inventory (M3)
- G2a. Rows, each with its PoB key, per second and as a percentage of its pool where the pool is not 0:
  - always on: `LifeRegenRecovery`; `EnergyShieldRegenRecovery`; `WardRegenRecovery` when `Ward` > 0;
    `ManaRegenRecovery` only when PoB reports mana in the pool (`sharedMindOverMatter` or a `{Type}MindOverMatter`
    above 0); `NetLifeRegen` / `NetEnergyShieldRegen` beside them when PoB produces them (they are nil without
    degens: measured on both builds);
  - on damage taken: `LifeRecoup`, `EnergyShieldRecoup`, `ManaRecoup` (mana under the same condition), with PoB's
    recoup time; `LifeOnBlock`, `EnergyShieldOnBlock` with `BlockChance`;
  - on dealing damage: `LifeLeechRate`, `EnergyShieldLeechRate`, `LifeOnHitRate`, `EnergyShieldOnHitRate`,
    `LifeOnKill`, `EnergyShieldOnKill`, labelled "main skill, configured enemy" with the main skill named;
  - on a button: `LifeFlaskRecovery` per use;
  - only without being hit: ES recharge (G3), `LifeRecharge` when PoB produces it.
  A row PoB reports as 0 is shown as 0. A key PoB does not produce (nil) is shown as "not given by PoB", or "no life
  flask" for the flask row; it is never printed as 0. Energy Shield rows are omitted when `EnergyShield` is 0.
  Sunder at registration: life regeneration 95.9/s, ES regeneration 0, Ward regeneration 3.3/s, life recoup 5%, life
  flask 1,104, leech / on hit / on kill 0. Red on old.
- G2b. ES build + "Regenerate 2% of maximum Energy Shield per second" and "10% of Damage taken Recouped as Energy
  Shield": ES regeneration 60/s and ES recoup 10% appear; `TotalEHP` and every `MaximumHitTaken` equal the ES build's
  (asserted; documents that PoB's EHP ignores recovery). Red on old.
- G2c. A closed, registered list of recovery lines and skills that PoB does not model is matched against (1) stat
  lines of allocated nodes, (2) mod lines of equipped items in the active weapon set, including runes and charms,
  (3) enabled gems in enabled groups, (4) custom modifier lines. A line entry matches a whole stat line after number
  normalisation (`norm_mod`: numbers and ranges become `#`); a skill entry matches PoB's granted-effect id. Each hit is
  printed verbatim (the build's own line, with its numbers) under "present but not in PoB's numbers" with its source:
  node name, item name, gem name, or "custom modifier (config)". Hits are sorted, so two runs are byte-identical.
  The list is a constant in code. An entry is admitted only if both hold: its text states recovery of life or Energy
  Shield, or when recharge starts or is interrupted (pools, mitigation and thresholds are M2/M7, not here); and a
  test shows it changes no number of the survival section (line entries: added as a custom modifier to the ES build;
  skill entries: the gem socketed in the ES build). That test runs over every entry by name, so a PoB update that
  starts modelling one turns the suite red. A line outside the list is never printed as "no effect" or "not
  modelled"; the section makes no statement about it.
  Cases: ES build + "Energy Shield Recharge is not interrupted by Damage if Recharge began Recently": every PoB
  number equals the ES build's and the line is listed with "custom modifier (config)". The same line on an equipped
  synthetic item: listed with the item's name. ES build with Convalescence socketed: the skill is listed. The plain
  ES build and Sunder: the list is empty and the heading is not printed. Red on old.
- G2d. One second kind of entry, "applied by PoB only under a condition": "Excess Life Recovery from Regeneration is
  applied to Energy Shield" (PoB: `ZealotsOath` flag under the Full Life condition, `ModCache.lua:7441`). ES build +
  that line + "Energy Shield does not Recharge" + "Regenerate 3% of maximum Life per second": ES regeneration reads
  0, recharge is off, and the line is listed with the words "PoB applies this only with Full Life ticked". The
  section does not tick the condition.

Initial registry (each measured 2026-12-01 as a custom modifier on the ES build: 0 of 637 numeric `mainOutput` keys
change; skills: 0 survival numbers change):

| Entry (normalised) | PoB evidence | Example source |
|---|---|---|
| Energy Shield Recharge is not interrupted by Damage if Recharge began Recently | unparsed, `ModCache.lua:7375` | Prayers for Rain |
| Energy Shield Recharge starts on use | unparsed, l.7376 | Nascent Hope charm |
| Energy Shield Recharge starts when you are Stunned | unparsed, l.7377 | unique line |
| Energy Shield Recharge starts when you use a Mana Flask | unparsed, l.7378 | Bitterbloom |
| #% chance for Energy Shield Recharge to start when you Kill an Enemy | partial, l.2745 | Deathrattle |
| #% chance for Energy Shield Recharge to start when you Block | partial, l.2744 | unique line |
| Energy Shield Recharge starts after spending a total of # Mana, no more than once every # seconds | `ModRunes.lua:1280` | Jiquani's Thesis |
| Your Energy Shield Recharge starts when your Minions are Reformed | `ModRunes.lua:1323` | Quipolatl's Thesis |
| Sacrificing Energy Shield does not interrupt Recharge | unparsed, l.9338 | Lich, Eldritch Empowerment |
| -# seconds to current Energy Shield Recharge delay per Combo expended when using Skills | partial, l.1263 | Martial Artist, Martial Adept |
| Excess Life Recovery from Leech is applied to Energy Shield | unparsed, l.7440 | Soul Tether |
| Recover #% of Missing Life before being Hit by an Enemy | unparsed, l.9076 | Defiance of Destiny |
| #% increased speed of Recoup Effects | partial, l.3011 | tree nodes |
| Recover #% of maximum Energy Shield on Kill | unparsed, l.9066 | tree / item line |
| Leech Life #% less quickly | unparsed, l.8420 | Vaal Pact |
| Life Recharges | unparsed, l.8486 | Tetzlapokal's Desire |
| Life Leech can Overflow Maximum Life | unparsed, l.8477 | Couture of Crimson, suffix |
| Flasks do not recover Life | unparsed, l.7461 | Blood Mage, Sanguine Tides |
| skill: Convalescence (`ConvalescencePlayer`) | no stat map | spirit gem |
| skill: Ghost Dance (`GhostDancePlayer`) | no stat map | spirit gem |
| skill: Life Remnants (`LifeRemnantsPlayer`) | no stat map | spirit gem |
| conditional: Excess Life Recovery from Regeneration is applied to Energy Shield | Full Life only, l.7441 | Zealot's Oath |

Left out on purpose: "Gain # Energy Shield on Kill per Level" and "Lose #% of maximum Energy Shield on Kill" (PoB
parses them into maximum ES under "killed recently": wrong rather than missing, (e) 8, registered separately);
Darkness, Guard grants, Barkskin, Arctic Armour, Iron Ward, Remnants of Kalguur (pools and mitigation: M2); other
"recover on event" lines, Azmeri Brew, The Devouring Diadem (not measured; each is added with its own test).

### G3 — ES recharge timing (M4)
- G3a. Sunder example: `EnergyShieldRechargeDelay`, `EnergyShieldRecharge` per second, and full-from-empty = delay +
  `EnergyShield` / `EnergyShieldRecharge`, each equal to the direct PoB read (3.57 s, 69.1/s, 11.6 s at
  registration). Red on old.
- G3b. ES build: 4.0 s, 375/s, 12.0 s. + "20% slower start of Energy Shield Recharge": 5.0 s, 375/s, 13.0 s.
  + "40% faster start of Energy Shield Recharge" and "50% increased Energy Shield Recharge Rate": 2.86 s, 562.5/s,
  8.2 s.
- G3c. ES build + "Energy Shield does not Recharge" (PoB: `EnergyShieldRecharge` 0, delay nil): the row says recharge
  is off and prints no delay or time. ES build + "Life Recharges instead of Energy Shield" (PoB: `EnergyShieldRecharge`
  nil, `LifeRecharge` 60.6): the ES row says recharge is off and the life recharge row shows PoB's `LifeRecharge`
  with the same delay key.
- G3d. The row carries the sentence that PoB does not model what interrupts recharge.
- G3e. No row when maximum ES is 0 (and the section is still present).

### G4 — coverage statement (M5)
- G4a. ES build: "In PoB's numbers, Energy Shield (3,000, x% of life + Energy Shield) returns only by recharge: 4.0 s
  without interruption, then 375 per second." N = `EnergyShieldRecoveryCap`, x = `EnergyShieldRecoveryCap` /
  (`LifeRecoverable` + `EnergyShieldRecoveryCap`), the two amounts PoB's own pool code adds
  (`CalcDefence.lua:3199-3213`); 86% at registration, asserted against the direct read. The share is labelled "of
  life + Energy Shield", not "of the hit pool": `{Type}TotalHitPool` is not used as the denominator (it also holds
  Ward, mana through MoM, Guard, Aegis and allies, and with bypass or Eternal Life it rescales the ES part, so
  ES / pool is not a share). The condition is: `EnergyShield` > 0 and the rows ES regeneration, ES recoup, ES leech,
  ES on hit, ES on kill, ES on block all read 0. Red on old.
- G4b. ES build + 2% ES regeneration: no ES statement; the regeneration row is shown.
- G4c. ES build + the "not interrupted" line: the statement is printed and followed by the unmodelled line from G2c.
  Registry hits never remove a statement; the words "In PoB's numbers" are what keeps it true.
- G4d. Life: when life regeneration, life recoup, life leech, life on hit, on kill, on block all read 0 and there is
  no life flask and no `LifeRecharge`: "In PoB's numbers, Life (N, x% of life + Energy Shield) has no recovery row
  above 0." With `LifeRecharge` as the only one: the recharge form of G4a. The ES build has no life recovery, so it
  prints the life statement (485) as well as the ES one. With recharge off and every ES row at 0 (G3c, G2d), the ES
  statement is the "no recovery row above 0" form. Sunder: the ES statement is printed for its 553 ES with its share
  (553 / (3,198 + 553) = 15% at registration; (d)'s 14% divided by a pool that includes 66 Ward); no life statement
  (regeneration 95.9/s). The text does not rank or judge either.
- G4e. Each statement appears once, in the survival section only; it is not a "Do now" flag (it is a fact, not an
  action). `_do_now_flags` output for Sunder is unchanged.

### G5 — rendering and no regression
- G5a. `--html` renders the section in Traditional Chinese with English names kept for search; no English sentence
  from the section leaks into the page. Registry lines stay verbatim in English (they are PoB text).
- G5b. Check-up JSON for the Sunder example differs from old only by the new `survival` key; check-up text and
  `--html` differ only by the new section; `decompose`, `readiness`, `thresholds` outputs identical. Checked in the
  verification step by diffing both trees' output, with the result recorded here; existing tests pass unmodified.
  Result 2026-12-01 (Sunder example, 631fb67 vs working tree): check-up JSON equal after removing `survival`; text
  differs by the 24 added lines of "### Survival (PoB's numbers)" only; `--html` differs by the survival section,
  its table-of-contents link and one separating newline; `decompose` and `readiness` (text and JSON) and
  `thresholds` (RPC, default and -30 penalty) byte-identical.
- G5c. Build state (configuration, main group, allocated nodes, items, selected stat sets) identical before and
  after the RPC; `thresholds` and `checkup_value` called after it return what they return without it; two runs of the
  section are byte-identical.
- G5d. Full test suite passes. Tests use only the Sunder example and synthetic builds.

Gate edits from Fable's review (2026-12-01, approved with changes):
1. Synthetic-build facts corrected: the stated numbers are at the -60 penalty, and the build is level 1 because
   `new level=N` does not survive the second recalc. Tests pin -60 and read Life from PoB.
2. The state the section reads is fixed (after `checkup_prepare`, main group selected, `mainOutput`, no configuration
   set), and the seam is one RPC plus a renderer so synthetic tests need no build file.
3. G1: "weakest" became "lowest"; ties and the missing-ratio case are defined; penetration is read from
   `{Type}EnemyPen`; immune is a JSON flag (infinity arrives as null).
4. G1d: banned words are whole words in our own templates only. As a substring test "low" would hit "slower start",
   "Low Life" and "below" in quoted PoB lines. More words added.
5. G2a: rows named by PoB key and brought back to M3 (Ward regeneration, on block, life recharge; mana only when
   mana is in the pool). nil is not 0. ES rows omitted without ES.
6. G2c: custom modifier lines are a scanned source (the gate's own test line is one); matching is whole-line after
   number normalisation; admission needs a per-entry test of "changes no survival number"; initial entries listed.
7. G2d added: Zealot's Oath as a conditional entry, so a Zealot's Oath character is not told only that ES has no
   recovery.
8. G3c covers Eternal Youth; G3b keeps the faster-start case from (d).
9. G4a: the share is `EnergyShieldRecoveryCap` / (`LifeRecoverable` + `EnergyShieldRecoveryCap`), labelled as such;
   `{Type}TotalHitPool` rejected as the denominator. "In PoB's numbers" added, because with a registry hit (Ghost
   Dance, Convalescence) the bare sentence would be false.
10. G4d: the life statement's text is defined; the ES build prints it too; Sunder's share is 15%, not 14%.
11. Every absence test also asserts the section is present, so it is red on old. G5b is a two-tree diff in the
    verification step.
