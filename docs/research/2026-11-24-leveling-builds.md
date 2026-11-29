# Early (pre-ascendancy) builds in 0.4 and 0.5: methodology notes

Date: 2026-11-24. Sources: public guides and official patch notes, gathered by two web-research passes. Reddit,
mobalytics, poe2wiki, game8 and pobarchives blocked automated fetches, so several facts rest on search snippets;
those are marked. "Fastest" claims come from video titles and commercial blogs, not measured data.

## 1. What people actually level with

| archetype | 0.4 | 0.5 | damage comes from | clear comes from | source |
|---|---|---|---|---|---|
| Essence Drain + Contagion (chaos DoT, "凋零"), Bonestorm/Dark Effigy for bosses | Witch standard | still the Witch standard, guides carried forward unchanged | gem level and +skill levels, not the weapon | Contagion spreads the DoT | maxroll ED Lich leveling guide; poe-vault chaos leveling |
| Grenades (Explosive, then Gas/Oil) | Mercenary | Mercenary, Ranger/Huntress variants | crossbow base (upgrades at about lv 4/10/16/33) | overlapping AoE | maxroll grenade leveling guides |
| Whirling Slash + Twister | Huntress | Spear Huntress on maxroll list | spear base | Twister projectiles; movement built in | video titles, snippets |
| Werewolf (Lunar Assault/Shred, Pounce, Cross Slash) | Druid | Druid (Oracle) | talisman base | Lunar Assault; freeze then shatter | maxroll werewolf Oracle; poe-vault |
| Bear (Volcano, Maul, slams, Rampage) | Druid | Druid (Shaman) | talisman base, Rage | slams | maxroll shapeshift leveling |
| Minions (Snipers, Raging Spirits) | Witch | Sorceress→Varashta spike after ascending | minion gems | minions | snippets |
| Ice Shot / Lightning Arrow, Glacial Cascade, Boneshatter | various | maxroll 0.5.5 list | weapon | projectiles / AoE | maxroll list |

No 0.5 evidence for Rapid Shot, Galvanic Shards or Living Bomb as leveling skills (guides only from 0.2–0.3), or
for Wither on its own (only as an amplifier inside ED/Contagion via Withering Presence).

## 2. Availability facts (calibrate the campaign stages)

- Fixed quest uncut skill gems: L2 (Clearfell stash, Devourer), L3 (Rust King), L4 (Hunting Grounds, Ogham
  Farmlands), L5 (Act 1 end), L6/L7 (Act 2), L9/L10 (Act 3). Source: maxroll league-start guide.
- Drops by area level (poe2wiki, snippet): skill gem L2@4, L5@15, L10@37, L14@58; support tier 2@16, 3@33, 4@45,
  5@55. poe-vault agrees on supports by act.
- Gems have 2 support sockets until Lesser Jeweller's Orbs (monster level 25+); 4th socket in Act 4 (poe-vault).
- Trial 1 (2 points) in Act 2, level about 21–28 (sources conflict, some say delay to 28); Trial 2 in Act 3.
- 0.5.0: campaign martial weapons are more likely to be the highest base for the level (helps attack levelers);
  areas shortened, density reduced in the second half.
- Shred is granted by any talisman set to Werewolf form, gem level 1 has no level requirement (poe2db).
  Changeling Talisman has no requirements; Nettle lv5 9 Str/8 Int; Familial lv16 21/16; Frenzied lv22 28/20.
  Maxroll: werewolf melee is weak at levels 1–3, use Entangle first. Leveling uniques: Amor Mandragora (1–16),
  Hysseg's Claw (16–38).

## 3. Methodology: what makes a good pre-ascendancy build

1. **Damage source vs gear supply.** Gem-scaled spells (ED) need no weapon luck; weapon-scaled attacks need a
   steady stream of bases, which 0.5 made more reliable. A leveling pick should state which one it is and plan
   weapon breakpoints when it is weapon-scaled.
2. **Clear mechanism, not single-target DPS.** Every popular leveler has a cheap clear engine (spread, overlapping
   AoE, projectiles, minions). Single-target is handled by a second skill (Bonestorm, Dark Effigy, Shred).
3. **Availability timeline.** The quest gem schedule is fixed, so a skill's usable level is known; talisman skills
   are available from level 1 if a talisman is found.
4. **Tree start and attributes.** Class start decides nearby notables and the attribute cost of off-colour weapons
   (talisman Str, crossbow Str/Dex for a Witch).
5. **Transition cost.** The best leveler for a target build is not the strongest leveler overall but the one whose
   tree and gear carry into the target (ED Witch → respec; werewolf Druid → no switch).
6. **Safety.** Ranged, minions, freeze or stun.

## 4. Where our PoB-only campaign scan disagrees, and why

Our pre_asc1 scan ranked Rapid Shot, Ember Fusillade, Bonestorm and Living Bomb on top and Essence Drain 27th,
Contagion 64th, minions unranked. The research says ED/Contagion is the Witch standard. The gap is in our model:

- Essence Drain: only the projectile hit is measured; its DoT is another skill part (TotalDot = 0).
- Contagion: value is spreading to a pack; single-target DoT is 21.
- Minions: minion DPS lives in mainOutput.Minion, which the scan does not read.
- Galvanic Shards: likely multi-projectile counting; unverified.
- Item-granted skills (Shred) have Tier 0 and are filtered out.
- No clear-speed, safety or attribute-requirement terms; no weapon upgrade curve.

Fixes, in order: read all skill parts and minion DPS; add a pack/clear proxy (spread, AoE, projectile count);
enforce attribute requirements with the threshold module; model weapon breakpoints per stage; include
talisman-granted skills.

## 5. How leveling builds are derived (reverse-engineered), and the harness plan

Players satisfice constraints, then choose by clear mechanism; our scan maximises one scalar (single-target DPS).
Inferred procedure (E = evidenced by §1–3, I = inferred):
1. Enumerate what exists at each point: quest gem schedule, support tiers, sockets (E).
2. Classify damage source: gem-scaled vs weapon-scaled, plan weapon breakpoints (E).
3. Pick a clear engine by mechanism, then a separate boss skill (E).
4. Gate on attributes / tree from the class start, mana with no gear, safety (E for attributes and safety, I for mana).
5. Bridge weak windows with a stopgap (E for werewolf lv1–3, I as a rule).
6. Minimise transition cost to the target build (E).
7. Optimise time per zone, not DPS; overkill is worthless (I).
8. Carry guides forward until patch notes break them (E as outcome).

Harness changes, in order (PoB hooks verified by grep, not yet by running):
1. Measure the whole skill: every stat set (Essence Drain's DoT is a stat set, `srcInstance.statSet`,
   Build.lua:385) and minion output (`output.Minion`; FullDPS with `includeInFullDPS`). Small.
2. Feasibility gates: ReqStr/Dex/Int (thresholds), mana `ManaPerSecondCost` vs `ManaRegenRecovery`, Spirit. Small.
3. Availability from the quest schedule; include item-granted skills (talisman Shred) by equipping the base. Medium.
4. Pack-clear proxy: targets covered (AoE radius, projectile/pierce/chain count, duration, spread tag) ×
   min(1, damage per use / white monster life from `data.monsterLifeTable`); boss time-to-kill separately. Medium.
5. Rank pairs (clear + boss skill) on the same class/tree/weapon. Medium.
6. Gear robustness: DPS at weapon one tier behind / best base / typical magic roll. Small–medium.
7. Continuity cost to a target build (respec nodes, weapon type, attributes). Medium.
8. Safety tags + EHP as a displayed veto, not scored.

Validation: per-class backtest (Witch → ED+Contagion, Mercenary → grenades, Huntress → Twister, Druid → werewolf/bear)
must land in the top 3 pairs; negative controls (Rapid Shot, Galvanic Shards, Living Bomb not top for Witch);
ablation one change at a time; tune on 0.4 picks, test on 0.5 differences.

## 6. Backtest loop (2026-11-24)

Setup: `leveling.collect` probes every skill a stage allows, per class start (greedy tree from that start, no
ascendancy), and caches raw PoB facts (all stat sets, minion output, area/projectile/pierce/chain, mana,
attributes, cooldown/stored uses, white monster life). `leveling.rank` scores from the cache; `tools/
leveling_backtest.py` checks each class's community pick lands in its top 3 and runs an ablation (each row adds
one term). 111 skills x 8 classes per stage; a collection takes ~12 min on 3 processes.

Engine fixes found by the loop:
- Support gems with levels (Unleash) were pasted at level 20: Int requirement 157 at character level 24.
  Now capped like skill gems.
- Greedy supports by single-target DPS picked Concentrated Area in 447 of 888 probes, shrinking every area.
  A "clear" support objective (DPS x monsters reached) now picks Magnified Area for grenades.
- Minion skills were invisible (DPS lives in output.Minion); Essence Drain's DoT is its second stat set.
- PoE2 attribute nodes are a free choice but PoB books them as Str, so a Witch shows Str 47 at level 24;
  attribute shortfall is computed against the pool gained over the class base.

pre_asc1, first collection (supports by DPS):

| step | passed | MRR |
|---|---|---|
| v0 first stat set, single-target DPS | 0/8 | 0.07 |
| + all stat sets and minions | 0/8 | 0.06 |
| + skip conditional variants (Charged/Infused/Enraged) | 0/8 | 0.07 |
| + attribute requirements (free pool) | 0/8 | 0.07 |
| + pack-clear proxy | 1/8 | 0.08 |
| + Contagion spread pairs | 2/8 | 0.21 |
| + class starting weapon (off-weapon x0.5) | 3/8 | 0.38 |
| + spells off-family for martial classes | 5/8 | 0.42 |
| + setup skills (corpses, consume a state) x0.5 | 5/8 | 0.51 |

Act 1 snapshot (level 12, gems to L5, tier-1 supports): 4/8, MRR 0.51 with the same terms.

Reading: single-target DPS alone ranks the community picks 5th–54th. What moves them is (a) the Contagion
pair, (b) the class's weapon family, (c) clear over single-target. Off-weapon x0.25 gives 6/8 (MRR 0.62);
at that strength the term is close to a hard family filter, i.e. the backtest then measures ranking within the
class's weapon family, which is the question a player who has picked a class actually asks.

Second round (supports chosen per role, burst, fire-and-forget), pre_asc1 using both collections (damage
supports and clear supports; a skill keeps its better solo score, pairs use damage supports):

| step | passed | MRR |
|---|---|---|
| + spells off-family for martial classes | 5/8 | 0.34 |
| + setup skills x0.5 | 4/8 | 0.38 |
| + stored-use burst (grenades: 3 uses cover a pack, cooldown refills between packs) | 5/8 | 0.44 |
| + DoT fire-and-forget (a DoT that kills within its duration costs one cast, not the kill time) | 6/8 | 0.56 |
| off-weapon factor 0.25 (≈ ranking within the class's weapon/spell family) | 7/8 | 0.74 |

Held-out check: the Act 1 snapshot (level 12) was not used for any tuning: 7/8, MRR 0.66 at the same settings.
Sensitivity at 0.25: pack 4/6/10 → 6/7/6 passed; density 0.15/0.3/0.6 → 6/7/6; setup factor 0.3–0.8 → 7/7/7.
Terms that moved nothing: default radius for radius-less area skills, cooldown rotation (burst covers it),
attribute point cost (the free attribute pool covers every requirement at level 24).

Boss skill (single-target DPS, same family factors, no tuning): Witch → Bonestorm 1st, which matches the
community's ED/Contagion + Bonestorm pairing.

Still failing: Druid (shapeshift picks rank 13–21; spells and ED/Contagion outrank them). Two engine causes
found: Lunar Assault has no radius in PoB data (crescent), and tree mods "while shapeshifted" were off because
the probe did not set PoB's `conditionShapeshifted` — now implied by any shapeshift skill (recollecting).
Warrior passes at 0.25 (Boneshatter 2nd behind Earthquake).

Witch → Werewolf Lich target: restricting the tree to the target build's notables (no-respec path) keeps
Contagion + Essence Drain first (96% of its free-tree clear); werewolf skills before ascendancy clear 8–20x
slower (Shred is single-target; no Wildwood Solace or Eternal Life yet). The research's Witch fallback (level
with ED/Contagion, respec to Shred) is what the model also says.

Third round: class family from gem colour. PoE2 gem attribute splits follow the class archetypes (Int: Witch/
Sorceress; Str/Int: Druid; Dex/Int: Monk; Str/Dex: Mercenary; Str: Warrior; Dex: Ranger/Huntress), and a
class's base attributes above 7 are exactly its archetype. A skill is in the class family when its gem split
equals the class's primary attributes AND (for weapon skills) the weapon is the class's starting weapon. This
replaced the hand-written caster list and fixed Druid (spells like Essence Drain are Int-only, Druid is Str/Int).
Correction recorded: the first Druid expectation list missed Cross Slash, Pounce and Shockwave Totem, which the
research table rows list; it was corrected before this round.

Final config (`leveling.DEFAULT`), leave-one-out:

| removed term | pre_asc1 passed | MRR | act1 (held out) passed | MRR |
|---|---|---|---|---|
| (none: final config) | 8/8 | 0.77 | 8/8 | 0.71 |
| all stat sets + minions | 4/8 | 0.54 | 6/8 | 0.62 |
| skip conditional variants | 8/8 | 0.83 | 6/8 | 0.75 |
| attribute check | 8/8 | 0.77 | 8/8 | 0.71 |
| pack-clear proxy | 6/8 | 0.32 | 3/8 | 0.32 |
| Contagion pairs | 8/8 | 0.77 | 8/8 | 0.67 |
| family (gem colour + weapon) | 2/8 | 0.31 | 2/8 | 0.31 |
| setup skills x0.5 | 7/8 | 0.61 | 7/8 | 0.68 |
| stored-use burst | 7/8 | 0.67 | 7/8 | 0.61 |
| cooldown rotation | 8/8 | 0.77 | 8/8 | 0.71 |
| DoT fire-and-forget | 7/8 | 0.65 | 7/8 | 0.62 |

Terms that earn nothing on this set: attribute check (the free attribute pool always covers level-24
requirements) and cooldown rotation (burst covers grenades). Kept for later stages where they may bind, flagged.
The shapeshift condition fix also changed nothing (no "while shapeshifted" damage within 25 points of Druid).

Ascendancy stages (asc1 = after trial 1, 2 points; asc2 = after trial 2, 4 points). The greedy ascendancy pick
missed Eldritch Empowerment (the ED Lich guide's first node) because its 30% more needs PoB's "Are you
Sacrificing?" box. Config checks gated on a flag that one of the ascendancy's own nodes grants are now turned on
(same idea as the enabler table); the greedy pick then matches the guide. Two scoring holes found at asc1:
Incinerate's "Ignited Ground" variant (a lingering ground effect, now treated as conditional) and Lightning Warp
(a movement skill, now x0.2 as a main skill). With both fixed, Witch asc1 is Contagion + Essence Drain first for
Lich, Infernalist and Blood Mage; pre_asc1 and act1 backtests unchanged (8/8, 8/8).

Known limits: white monsters only (clear saturates once a DoT kills within its duration, so extra damage stops
counting); no gear beyond a plain weapon base (Eldritch Empowerment's ES cost, Necromantic Conduit's mana drain
are not checked); the backtest set is 8 classes x 1–8 picks, mostly from maxroll/poe-vault guides.

### Round: magic and rare packs

Monster life by rarity comes from the hidden rarity mods on poe2wiki: MonsterMagic2 gives 148% more life
(x2.48), MonsterRare2 gives 700% more (x8). PoB has no rarity life table. Clear is now taken over a pack mix by
count: total monsters / total time.

The first try ranked the clear skill alone against tougher packs, and the backtest got worse as packs got harder:

| mix (white/magic/rare) | pre_asc1 | act1 |
|---|---|---|
| white only | 8/8, 0.77 | 8/8, 0.71 |
| 80/20/0 | 8/8, 0.65 | 8/8, 0.69 |
| 60/30/10 | 7/8, 0.59 | 7/8, 0.68 |
| rare only | 5/8, 0.51 | 5/8, 0.46 |

It drags high single-target skills up. Community setups do not clear rares with the clear skill: they carry a
boss skill. Modelled as a loadout, a rare-led pack is cleared by whichever is faster: the clear skill alone, or the
clear skill on the whites plus the class's top boss skill on the rare. With that, 60/30/10 holds 8/8 on both stages
(MRR 0.65 / 0.71) and 50/35/15 gives 8/8 (0.67 / 0.71).

It still does not beat white-only on pre_asc1 (0.77). Sorceress moves from Contagion + ED to Living Bomb (2.40 vs
2.27), and Mercenary from Explosive Grenade to Rapid Shot. The mix is an assumption; the pack counts were not
measured. (This round first kept white-only ranking for its higher MRR; the review round below reverses that.)

The mixed figure is still informative. For Witch it puts Contagion + ED (4.14) well above Essence Drain alone
(2.05). On white packs alone the solo clear-support ED edged ahead of the pair (8.02 vs 7.80), which read wrong
against how the build is played.

### Round: independent review (Fable) and evaluation fixes

An independent review, given the code and this log without conclusions, made these points. The numbers were checked
before acting on them.

- **Top-3 is a weak bar once the family filter is on.** Families hold 9–25 rows, so a random order within the family
  passes about 4.3 of 8 classes on pre_asc1. Druid, with 7 accepted rows out of 13, passes by chance 93% of the time.
  Top-1 was only 5/8 (pre_asc1) and 4/8 (act1).
- **act1 is not held out.** It uses the same classes and answer key, and it was consulted throughout the loop; x0.25
  was preferred over x0.35 on act1's word.
- **Fire-and-forget scored a DoT at cast time however long it took to kill.** Vine Arrow (37 DoT DPS against 89-life
  act1 monsters, 2.4s to kill) was scored at 0.65s. It ranked 1st for act1 Ranger and 2nd for act1 Warrior, despite
  being off-family there.
- **Keeping white-only ranking for MRR 0.77 vs 0.65 was fitting to the key.** The gap is two classes moving from rank
  1 to rank 2 at n=8.

Changes:

1. **Evaluation.** The backtest now also reports:
   - top-1;
   - the rank within the class family against a uniformly random within-family order (expected top-1, top-3, MRR);
   - a permutation p-value.

   The answer key is frozen and a test pins its hash.
2. **DoT.** A DoT that kills within its duration now costs `max(cast time, time to die − travel)`, and every pack adds
   2s of walking. Travel of 1–5s gives the same backtest; 0s with the honest DoT drops to 7/8.
3. **Ranking uses the campaign mix (60/30/10) with the clear + boss loadout.** White-only is a CLI column.

| config | pre_asc1 top-3 / top-1 / MRR | family MRR (random) | p | act1 top-3 / top-1 / MRR | p |
|---|---|---|---|---|---|
| before (white, cast-time DoT) | 8/8, 5/8, 0.77 | 0.77 (0.44) | 0.003 | 8/8, 4/8, 0.71 | 0.009 |
| honest DoT, no travel | 7/8, 3/8, 0.65 | 0.65 (0.44) | 0.038 | 7/8, 2/8, 0.62 | 0.09 |
| + travel 2s | 8/8, 5/8, 0.75 | 0.75 (0.44) | 0.004 | 8/8, 4/8, 0.75 | 0.009 |
| + campaign mix and boss loadout (shipped) | 8/8, 4/8, 0.69 | 0.69 (0.44) | 0.018 | 8/8, 4/8, 0.73 | 0.015 |

The shipped config ranks Contagion + ED first for Witch and Sorceress, above ED alone. Vine Arrow leaves Warrior's
top 4.

Still open:

- **Vine Arrow is still act1 Ranger's #1.** Its DoT is a planted ground area. Monsters that chase the player leave it,
  but the model treats it like a debuff. A ground/debuff split for fire-and-forget is the principled fix; it was not
  applied to one skill by hand.
- **Mana and EHP** are next, as displayed vetoes rather than fitted factors.
- **Independent labels are needed before more tuning.** Sources: asc1 picks for other classes, a second guide
  source, or 0.4 vs 0.5 changes.

### Round: held-out keys, scored once (2026-11-24)

Two new answer keys were frozen before scoring (`HELDOUT_SOURCE2`, `HELDOUT_ASC1`; a test pins their hash). Each was
scored once with the shipped config. Neither was used for tuning.

| key | n | top-3 | top-1 | MRR | family MRR (random) | p |
|---|---|---|---|---|---|---|
| pre_asc1, second guide source | 8 classes | 8/8 | 6/8 | 0.83 | 0.83 (0.58) | 0.018 |
| asc1 (level 32, 2 ascendancy points) | 19 ascendancies | 8/19 | 3/19 | 0.36 | 0.37 (0.32) | 0.20 |

The pre-ascendancy model holds on an independent source. **At asc1 it is no better than chance.**

Why, from the per-ascendancy output:

- **The ascendancy barely moves the ranking.** Every ascendancy of a class gets nearly the same top 5. Witch's three
  all show Contagion + ED, Living Bomb, Bonestorm. Monk's two are identical.
- **Guides pick skills that the ascendancy is built around.** Those are the misses:

  | ascendancy | guide pick | our rank |
  |---|---|---|
  | Blood Mage | Spark | 6 |
  | Stormweaver | Ice Nova | 7 |
  | Tactician | Galvanic Shards | 21 |
  | Shaman | Fury of the Mountain | 45 |
  | Acolyte of Chayula | Staggering Palm | 12 |
  | Pathfinder | Poisonburst Arrow | 7 |
  | Ritualist | Spearfield | 7 |

  Two points of ascendancy at level 32 add little DPS in PoB. Guides still pick these skills because they scale with
  the later ascendancy nodes and gear. Our model scores the level-32 snapshot only.
- **Hits:** Infernalist and Lich (Contagion + ED, #1), Deadeye (Ice Shot, #1), Witchhunter and Gemling (Explosive
  Grenade, #2), Titan and Warbringer (Leap Slam, #2), Oracle (Entangle, #3).
- **Sorceress inherits Witch's list.** The family filter only checks gem colours and the starting weapon, so both
  classes rank the same Intelligence spells.

Conclusion: do not tune on this key; it is spent. The asc1 output should not be shown as a recommendation without a
caveat. Candidate fixes need a fresh key: score with the ascendancy's full node set or a later stage (for example
level 45, 4 points), or rank skills by the ascendancy's own tags.

### Round: asc2 held-out, one tuning round, and a change of direction (2026-11-25)

Changes before the asc2 run:

- **asc1 is ranked per class.** It no longer uses an ascendancy.
- **asc2 stage facts corrected from 0.5.x guides.** Trial of Chaos, Act 3, about level 38–40:

  | setting | was | now |
  |---|---|---|
  | level | 45 | 40 |
  | gem level | 11 | 10 |
  | support tier | 4 | 3 |

- **All four ascendancy points are spent, notable-first** (`ascFill`). The greedy pick used to stop at zero gain.
- **"Any Martial Weapon" skills** are probed with the class weapon. Shockwave Totem had 0 DPS before.
- **When two variants tie on DPS**, the one with an area is kept.

`HELDOUT_ASC2` was frozen and hash-pinned before collection. It covers 21 ascendancies from maxroll and poe-vault
0.5.x guides; Smith of Kitava has no current guide and is excluded.

Scored once:

| test | family MRR (random) | p |
|---|---|---|
| independent entries, as in earlier rounds | 0.52 (0.38) | 0.023 |
| class-clustered: one random order per class | 0.52 (0.38) | **0.068** |
| ascendancy-blind: per-class median across ascendancies | 0.55 (0.38) | 0.039 |

The pass rests on Monk (Storm Wave, ×3) and Witch (Essence Drain, ×3). Huntress, Ranger and Sorceress score below
random. The ascendancy-blind ranking does as well as the per-ascendancy one, so the ascendancy adds no measurable
signal.

**Tuning round 1.** The split was pre-registered by class:

- tune half: Witch, Mercenary, Druid, Ranger;
- check half: Sorceress, Huntress, Monk, Warrior.

| change | result | decision |
|---|---|---|
| **DoT bug fix.** A DoT part's combined DPS can include the hit (Vine Arrow Vines: 684, of which 68 is DoT). The DoT part now counts only its DoT. | tune 0.554 → 0.562; check unchanged; no regression | kept |
| no movement penalty for attack dashes | no change | dropped |
| melee-strike reach default | no change | dropped |
| pack cap 8 or 10 | asc2 clustered p falls to about 0.02, but pre_asc1 regresses (p 0.017 → 0.07) | rejected |

A stage-specific pack size would have no source and would be fitted to the key, so it was not tried.

After the round: family MRR 0.525 vs 0.382, clustered p 0.061.

**Direction review (independent).** Ranking every skill by a PoB snapshot is the wrong model after ascendancy:

- Before ascendancy, the decision is which class skill clears fastest now. The model answers that and holds on an
  independent source.
- After ascendancy, a player already has a target skill. The questions are:
  - when that skill becomes playable;
  - what bridges until then;
  - what each ascendancy step buys.
- The asc keys mix two things: the strongest skill now, and the build's identity skill. A correct snapshot model
  could still fail them.
- The known gaps form a long tail: minions counted as one body, totems, poison, melee targets, conditional variants,
  ascendancy-granted skills, and a pack cap that saturates casters.

Decision:

- asc1 and asc2 leveling output is ascendancy-blind and labelled experimental.
- Per-ascendancy lists are no longer shown.
- No further tuning on `HELDOUT_ASC2`.
- Post-ascendancy work moves to target-based tools, in this order:
  1. ascendancy checkpoints at 2/4/6/8 points;
  2. a switch-readiness checklist (discrete gates per stage);
  3. target vs bridge ratio;
  4. a bridge on the target's tree path, with respec gold;
  5. a patch-diff re-run of gates and checkpoints.

  Each is validated on a new key of about 15 guide builds, frozen before scoring.

### Round: ascendancy checkpoints, scored once (2026-11-25)

**Tool.** `checkpoints --skill X --class C` puts one skill on a class template at the asc2 stage. It spends two
points per trial, notable-first, on the node that adds most DPS, and records the nodes and the DPS after 2/4/6/8
points. A step that adds nothing is flagged "no DPS gain".

**Key.** `pob_agent/checkpoint_key.py`, frozen and hash-pinned before the run:

- 23 guide builds from maxroll and poe-vault 0.5.x, all 8 classes;
- every node name checked against the PoB 0.5 tree.

**Pre-registered metrics:**

- **M1:** our first notable is the guide's first.
- **M2:** overlap of the first two notables.

There were 20 scorable entries. The two minion builds were skipped because their target is not a gem; Spiral Volley
was skipped because its order is only in an image.

| metric | ours | random |
|---|---|---|
| M1, first notable | 6/20 | 3.6 (p 0.13) |
| M2, first two notables | 0.38 | ~0.36 |

The damage-greedy order does not reproduce guide orders. What the per-entry output shows:

- **Hits are damage-first notables:**
  - Eldritch Empowerment (Essence Drain Lich);
  - Constant Gale (Arc and Ice Nova Stormweaver);
  - Unleash Hell! and A Solid Plan (Tactician);
  - Critical Strike (Rake Amazon);
  - the Gemling order, which matched all four.
- **Misses are mostly defensive or utility firsts:**
  - Soulless Form;
  - Zealous Inquisition;
  - Predatory Instinct;
  - The Lesser Harm;
  - Answered Call.

  Survivability is not scored, so a damage-only order cannot match these.
- **Many steps add no DPS**, and there the pick is arbitrary: tree order among equals.
- **Three targets had zero DPS on the template** (Walking Calamity, Shield Wall ×2). They are now reported as errors
  instead of arbitrary picks.

**Decision.**

- The tool is kept as a damage view: what each notable adds to this skill.
- Its output now says it is not a recommended order and gives the score above.
- A recommended order would need a survivability or utility score, which is not built.
- The key is spent for order and is not tuned on. Its switch fields (bridge, switch level, gate) are still unscored,
  for the switch-readiness checklist.

### Round: switch-readiness checklist, scored once (2026-11-25)

**Tool.** `switch --skill X --class C` reads each gate from game data. Nothing is fitted.

| gate | how it is read |
|---|---|
| skill gem | The tier is the uncut gem level the skill needs. poe2wiki gives the area level where each uncut level drops: L2 at 4, L5 at 15, L10 at 37, L14 at 58. Levels in between are interpolated, and character level is assumed to track area level. |
| tier 0 | The ascendancy notable whose text grants the skill is named. It counts from the first trial, about level 22. With no granting notable, the skill comes from an item or reward. |
| weapon | The weapon types the skill accepts, against the class's starting weapon. |
| attributes | The gem's attribute requirement at the level usable then. |
| spirit | The reservation is shown; spirit income is not modelled. |

**Scoring.** The switch fields of `CHECKPOINT_KEY` were scored with metrics registered in its docstring before the
run. 16 entries were scorable. Seven were skipped: three targets come from items or rewards, two are no-switch
builds, and two give no switch point.

| metric | result |
|---|---|
| S1: the guide never switches before our gate | 16/16 |
| S2: the guide switches in the same act as our gate | 13/16 (a naive "Act 1 for everything" baseline: 6/16) |

Numeric cases land within 3 levels:

| build | our gate | guide switch |
|---|---|---|
| Ice Shot | 33 | 31 |
| Walking Calamity | 53 | 52 |
| Spiral Volley | 53 | 54 |
| Shield Wall | 24 | 22 |
| Arc | 15 | 14 |

The three misses all switch later than the gate, for reasons the gates do not cover:

- Supporting Fire (Tactician) at 36: respec gold and four supports.
- Whirling Assault in maps: needs a 400+ physical DPS quarterstaff.
- poe-vault Ice Nova in Act 2: waits for level-5 gems.

The gate is the earliest point; whether to switch then is a build decision.

## Target vs bridge, bridge on the target tree, patch tie-in (2026-11-25)

### Fixes found on the way

- Shield Wall and Shield Charge probed 0 DPS: the weapon template had no shield. `templateWeapon` now builds an
  armour shield. Shockwave Totem probed 0 DPS: "Any Martial Weapon" now resolves to the class's martial weapon.
  act1 and pre_asc1 caches were re-probed for these skills. The backtests did not move: pre_asc1 8/8 in top 5,
  4 at #1, MRR 0.69, p 0.015; act1 MRR 0.73; second source 0.83.

### Target vs bridge (`bridge`, free tree)

For each stage the target skill, as played (no family factor), is compared with the best leveling skill
probed the same way. Scoring was registered in `checkpoint_key.py` before the run: the guide plays the target
at a stage iff the stage level is at or past its switch point. Rule A plays the target iff our gate is open;
rule B also needs target clear >= bridge clear.

Disclosure: a syntax check of the scoring script printed two rows from partly collected data. The rules were
already written; nothing was changed after it.

| rule | agreement with guides (44 entry-stage pairs, 11 builds) |
|---|---|
| always play the target | 36/44 |
| A: gate only | **40/44** |
| B: gate and ratio >= 1 | 14/44 |

Rule B is worse than doing nothing. Guides switch as soon as the target is usable, even where our ratio puts it
at x0.2–x0.9 of the bridge (Bleed Rake x0.19, Ice Strike x0.37, Arc x0.55–0.73). Either the guides take a
slower skill to avoid a second respec and gem budget, or the model underrates targets on a leveling tree
without their supports; this data cannot separate the two. `use_target` now follows rule A; the ratio is
shown as information only.

### Bridge on the target build's tree (`bridge --build`)

`register_target` stores a build's notables; the class is re-probed with the tree restricted to them, and the
free-tree bridge's notables off that path are priced with PoB's `goldRespecPrices`. Sample (Twister Gemling
Legionnaire): free tree act1 x0.87 (10 points, 1,280 gold to respec), pre_asc1 x1.19 (25 points, 8,600 gold);
on the target tree x1.15 and x1.49.

Check registered before running: the class's pre_asc1 leveling pick stays in the top 3 on the target tree.
Passed for both builds tried (Mercenary: Explosive Grenade #2; Witch on the Werewolf Lich tree: Contagion +
Essence Drain #2). Two builds is a smoke test, not an evaluation.

### Patch tie-in (`gate-diff`)

`Engine(pob_src=...)` runs another PoB checkout; `gate_diff` compares each skill's tier, weapon types, spirit
cost and ascendancy grant between two checkouts. Same-checkout diff is empty (test). A dry run against an
older PoB-PoE2 has not been done: it needs a download.

## Third source: devilcatpoe.com (2026-11-25)

devilcatpoe.com is a Traditional Chinese guide site written by veteran players. From its build and leveling
guides we took facts only: skill names, levels and acts. No text or tables were copied. Labels and scoring
rules were registered before the run. Every guide is tagged 0.5 and marked under review, so these are weak
labels.

Guides used, one primary class each:
- chaos/Bonestorm (Witch);
- Oil Barrage (Huntress);
- grenade crossbow (Mercenary);
- Twister (Huntress);
- Lightning Arrow into Ice Shot (Ranger);
- Invoker (Monk);
- Titan (Warrior);
- Chronomancer (Sorceress);
- dragon Druid.

| check | result | random / baseline |
|---|---|---|
| act1 ranking: family top 3 | 7/8, MRR 0.52 | 3.0, 0.32 (p 0.029) |
| pre_asc1 ranking: family top 3 | 6/8, MRR 0.60 | 3.3, 0.36 (p 0.019) |
| switch: never before our gate | 9/9 | |
| switch: same act as our gate | 9/9 | "Act 1 for all" 3/9 |

**Ranking.** Most guide picks overlap the development key: Contagion + Essence Drain, Lightning Arrow,
Rolling Slam, Twister and grenades. The ranking therefore mostly shows this source agrees with ones we tuned
on, rather than testing it independently. The new picks are Flash Grenade (Mercenary, #2–3), Frozen Locus
(Monk pre_asc1, #4) and Cross Slash (Druid, #6). Misses:
- Monk's act1 "Contagion spells" has no setup given and ranks low.
- Druid's Contagion and Essence Drain, from a speedrunner, rank low.
- Huntress's Tear is not probed for Huntress.

**Switch.** All 9 numeric switches fall within 2 levels of our gate:
- Essence Drain: gate 8, guide 6.
- Ember Fusillade: gate 15, guide 13.
- Ice Shot and Oil Barrage: gate 33, guide 31.
- Whirling Assault: gate 43, guide 45.

**Ascendancy order.** Not scorable: only the Monk guide gives an order, and its node names cannot be verified.

## DoT skills: support choice and run-to-run determinism (2026-11-26)

**Problem.** PoB splits some skills into stat sets. Supports and passives were judged on the first set only. For
Essence Drain that is the projectile hit, but its clear comes from the DoT set, so hit supports were picked.

**Fix.** A skill with a DoT-only stat set (no hit, not one of the conditional labels the ranking skips) is now
valued as the first set plus the best DoT-only set. The DoT set gets full credit only if one cast kills a magic
monster at the stage level within its duration:

`ddps × min(1, ddps × duration / magic life)`

This stops supports that buy DoT DPS with a shorter duration (Swift Affliction) from winning. Every other skill
is valued exactly as before. On the Python side, the fire-and-forget kill time is no longer a cliff. When one
cast deals fraction f of a monster's life, the time is f × fire-and-forget + (1 − f) × standing (config
`ff_soft`, default on).

**Rounds.** Five rounds, each registered before its run, with gates fixed in advance and an independent review
(Fable) after each.
- **Round 3** failed: Swift Affliction cost the Contagion + Essence Drain pair its one-cast kill on act1 magic
  packs.
- **Round 4** valued every hit set as well. It failed for three reasons:
  - Enemy-state-gated sets scored at full value (Shockwave on a Shocked, Marked or Primed enemy).
  - Lua and Python disagreed on which hit set counts (Ember Fusillade's chaining Beam).
  - A zero-DPS first set blinded the tree search (Frozen Locus).

  These three are pre-existing model issues, filed separately.
- **Round 5** is the narrow fix above.

**Round 5 result.** Baseline and new code collected with the same template and the same determinism fixes, for 8
classes across act1 and pre_asc1, with and without clear supports. Every gate passed:
- **Rankings:** dev pre_asc1 0.771 = 0.771, dev act1 0.729 = 0.729, source2 0.771 = 0.771, devilcat pooled
  0.656 = 0.656. No class moved.
- **DoT-dominant skills:** pre_asc1 Essence Drain clear ×1.165 (Witch) and ×1.077 (Sorceress), Vine Arrow
  ×1.36 / ×1.32. Nothing went down.
- **Per-skill score:** 736 multi-set entries, none down more than 5%.
- **One-cast kill:** the act1 pair now kills a magic pack per cast (276 and 271 against 221 life).
- **Equality check:** 3136 of 3200 cache entries are identical. The 64 that differ are Essence Drain and Vine
  Arrow, the only skills with a DoT-only set.

The review then found the DoT factor was set only by `leveling_probe`. Checkpoints in a fresh engine had no
factor, and a shared engine used whatever the last probe left. The factor is now set per skill, and a test
checks that both commands pick the same supports.

**Nondeterminism found on the way (all fixed).** LuaJIT seeds its string hash per process, so `pairs` order
changes between runs:
- **Earthquake's Aftershock radius:** the set has two stats both mapped to skill radius, so it came out 2.1 or
  3.0 per run. The set's own mapping now wins. It is the only such stat in the data; a test pins the count.
- **Exact ties:** support candidates (Cold vs Fire Attunement) and tree nodes went either way. Both are now
  iterated in sorted order.
- **Shared gem names:** four names are shared, e.g. Unleash is both a spell and a support. A chosen Unleash
  support sometimes resolved to the spell and did nothing (Druid Arc act1: 39.6 or 32.2). Support lookups now
  ask for a support.

**Headline numbers move: a re-score, not tuning.** The determinism fixes and the new template change the
committed act1/pre_asc1 caches in about half their entries:

| metric | previous cache | after |
|---|---|---|
| dev pre_asc1 fam MRR | 0.646 | 0.771 |
| dev act1 fam MRR | 0.583 | 0.729 |
| source2 (held-out) fam MRR | 0.792 | 0.771 |

On source2, Warrior 2 → 3, Druid 1 → 2, Monk 2 → 1. The DoT fix itself moved no rank metric; the baseline equals
the new code on every one.

**Recollected since.** The asc1, asc2, ascendancy-specific and bridge-target caches were recollected on
2026-11-27; see "Recollection and one-time re-score" below for the re-scored held-out numbers.

**Open, not fixed here.**
- **Hourglass picks.** Vine Arrow with clear supports picks Hourglass + Prolonged Duration I. This was first
  blamed on cooldown; the actual cause is target attribution (see the Vine Arrow section below).
- **Single-set DoT skills get no duration factor** (Contagion, Profane Ritual).
- **Reports use a different measure than the picker.** Fixed for ascendancy checkpoints (2026-11-27). Their DPS
  is now the first set plus the DoT set, with no kill factor, so Essence Drain Lich's 8-point lift reads x1.43
  instead of x1.59. Infernalist goes 2.39 → 1.96 and Blood Mage 1.11 → 1.05. Picks and the checkpoint-key score
  are unchanged. Build-up, campaign and ascendancy-lift still report first-set DPS: switching them needs the
  support scan's numbers in the same unit.

## Vine Arrow: hit ailments counted once (2026-11-27)

**Problem.** PoB's hit set for Vine Arrow (Impact) already includes the hit's poison and bleed in its combined
DPS. The DoT-only Vines set's TotalDotDPS repeats that same ailment on top of the vines' own DoT. Example, Ranger
act1:
- Impact: 20.64, of which 5.52 is the ailment.
- Vines: 15.98 of its own DoT, plus the same 5.52.

Both the support picker and the ranking added the two sets, so single-target DPS was overstated by up to 31%
(mean 5%). Over the whole cache, only Vine Arrow has this gap. Essence Drain's DoT set has none.

**Fix.** When a hit set is counted, a DoT-only set adds only its own DoT (TotalDot), in both Lua and Python.
Vine Arrow's single-target DPS now equals PoB's Vines combined DPS. The `dot` field used by Contagion pairs is
unchanged.

**Gates and result.** Registered before the run, with gates approved and the result reviewed by Fable. All
passed:
- **Essence Drain:** entries identical to before.
- **Vine Arrow:** single-target DPS equals PoB's total within 0.5% in all 32 entries.
- **Picks:** the picker's own value never fell below the old picks'.
- **Rankings:** unchanged (0.771 / 0.729 / 0.771, devilcat 0.656).
- **Other skills:** over 37,212 metrics on the whole cache, nothing changed for any other skill.

Ranger's Vine Arrow scores lower but keeps its rank: act1 served 0.999 → 0.903, still #1; pre_asc1 0.850 →
0.801, still #2.

**Exposed, not fixed here.** With the inflated ailment gone, Vine Arrow in the pre_asc1 clear-support collection
now picks Prolonged Duration I + Hourglass in every class, as act1's already did. Python scores that entry
lower, and every consumer takes the better of the plain and clear-support collections, so served ranks do not
change (the plain entry wins in all 75 Vine Arrow class × stage pairs).

The cause was first thought to be cooldown. It is target attribution: the Lua picker weights Impact's hit by
its own target count (1) and the Vines by their area (5.4 targets), while Python multiplies hit plus DoT by the
larger count, so it credits Impact's 0.8 m hit with 5.4 targets. Fixing that moves served ranks (Vine Arrow is
Ranger #1 / #2), so it is left for a decision. Hourglass is also picked for other skills in served stages
(Contagion, Profane Ritual, Rain of Arrows, Thunderstorm), where uptime against its cooldown is not checked.

**Filed.** Witchhunter's combined DPS carries a multiplier that TotalDot lacks. It affects 2 Vine Arrow asc2
entries (single-target DPS 7.3% below PoB's total) and does not touch the gated stages.

## Recollection and one-time re-score (2026-11-27)

Every leveling cache other than act1 / pre_asc1 (and their clear-support variants, already current) was
recollected with the committed code: 116 class × stage files. Vine Arrow was then re-probed in all of them with
the hit-ailment fix. Two bridge-target files for the Lich target cannot be recollected because their target
definition no longer exists; they keep their old entries. 6,430 entries changed.

The held-out keys were then scored once, frozen, with no tuning. "Before" is the live cache immediately before
the swap, so it differs from the asc2 figures published earlier in this note:

| test | before | after |
|---|---|---|
| asc2 class-clustered fam MRR (random 0.38) | 0.549, p 0.038 | 0.571, p 0.024 |
| asc2 tune half | 0.613 | 0.662 |
| asc2 check half (random 0.36) | 0.491, p 0.148 | 0.488, p 0.154 |
| asc1 per-class fam MRR (random 0.31) | 0.346, p 0.30 | 0.342, p 0.32 |

The gain is all in the tune half; the check half is flat and still not significant, so it is not evidence of
better generalisation. asc1 stays at chance. The pre_asc1 / act1 numbers (0.771 / 0.729 / source2 0.771,
devilcat act1 0.60, pre_asc1 0.76) and the ascendancy checkpoint key (M1 6/19, random 3.4) do not read these
caches and are unchanged.

## Hourglass excluded from the support pickers (2026-11-27)

**Problem.** Hourglass trades a skill's cast rate for a cooldown, and nothing in the pickers checks how much of
that cooldown the skill's effect covers.
- 409 cache entries picked it, across 5 skills: Rain of Arrows, Thunderstorm, Contagion, Profane Ritual and
  Vine Arrow.
- That includes Contagion in the "Contagion + Essence Drain" pair, which is #1 for Witch and Sorceress in 19
  served lists. The ranking casts Contagion once per pack, but Hourglass gives it a 10 s cooldown.

**Fix.** Hourglass is never offered as a candidate:
- in the shared skill picker (skill scan, ascendancy lift, build-up, ascendancy checkpoints, leveling probe);
- in the check-up's support search.

A socketed Hourglass is still scored as it is. A real uptime factor is left for later.

**Gates and result.** Registered before the run, with gates approved by Fable:
- **Old code reproduces the cache:** 432 control entries.
- **Hourglass removed:** 406 of the 409 entries were re-probed and none picks it now. The other 3 were in the
  two dropped orphan caches (below). No new probe errors.
- **Nothing else moved:** non-Hourglass entries, every other skill, every boss-ranking #1, and every ranked row
  not involving the five skills are identical.
- **Rankings:**
  - pre_asc1 0.771, source2 0.771, devilcat 0.656: unchanged.
  - act1 0.729 → 0.719: Thunderstorm enters Druid's top 3, so the guide skill's rank falls 3 → 4.
- **Contagion + Essence Drain:** stays #1 in all 19 lists. The pair score falls 0–2%. The closest runner-up is
  at 94% (Witch act1).

**Stop rule hit, accepted by the owner.** In 6 Ranger lists (asc1 and asc2, generic, Deadeye and Pathfinder),
#1 becomes Rain of Arrows, replacing Detonating Arrow (and Ice Shot for Deadeye asc1).
- **Why:** the picker chose Hourglass for Rain of Arrows on single-target DPS (1716 vs 1342 at asc1), which put
  it on a 10 s cooldown. The ranking then scored its clear at 1.12 at asc1 (1.13 at asc2).
- **Without Hourglass:** it has no cooldown, and its served clear is 1.75 at asc1 (1.80 at asc2).
- **Held-out keys** (a re-use of already scored keys, informational):
  - asc1: 0.342 → 0.333; Deadeye's guide skill falls #2 → #3.
  - asc2 class-clustered: 0.571 → 0.567; check half 0.488, unchanged. Deadeye's guide skill falls #3 → #4.

**Not regenerated.** These tracked outputs still contain Hourglass picks from before:
- data/results/scan_start, scan_mid, lift_mid, analysis and profiles_055.

The two orphan bridge-target caches for the Lich target (no target definition) were dropped.

## Vine Arrow: hit and vines reach their own targets (2026-11-27)

**Problem.** The ranking took the larger of the two sets' target counts and applied the combined hit + DoT to
every target. Vine Arrow's Impact (a 0.8 m hit, about 1 monster) was therefore credited with the Vines area's
5.4 monsters. The support picker already weighted each set by its own targets, so the two disagreed.

**Fix.** When a hit set and a separate DoT-only set reach different numbers of monsters, the clear rate is the
better of two estimates:
- **(A')** both sets on the narrower set's targets;
- **(B)** the wider set alone on its own targets. A DoT set then counts only its own DoT, with no hit ailments.

Monsters outside the hit's reach take only the vines, so (B) is a lower bound for a pack that spans both.
Single-target DPS, the `dot` field used by pairs, speed and all factors are unchanged.

**Gates and result.** Registered before the run, with gates approved by Fable. All passed:
- **Scope:** only Vine Arrow changes (146 entries). With the change switched off, every entry is identical to
  before.
- **Unchanged parts:** Vine Arrow's single-target DPS, DoT, speed and factors are unchanged, and its clear never
  rises. Boss rankings and every Contagion pair row are identical.
- **Other skills:** with Vine Arrow removed, every served list keeps its order, and no class other than Ranger
  changes its #1.
- **Rankings:**

  | key | before | after |
  |---|---|---|
  | pre_asc1 | 0.771 | 0.771 |
  | source2 | 0.771 | 0.771 |
  | act1 | 0.719 | 0.781 |
  | devilcat pooled | 0.656 | 0.687 (devilcat act1 0.604 → 0.667) |
  | asc1 held-out (re-used key, informational) | 0.333 | 0.334 |

  asc2 held-out (re-used key) is unchanged. The act1 and devilcat act1 gains are on development keys and are
  not evidence of generalisation.

**Ranger.**
- **act1:** #1 is now Lightning Arrow, the community pick. Vine Arrow goes to #2.
- **pre_asc1:** Vine Arrow falls from #2 to #11, further than the #3–4 estimated beforehand.
  - Most of its pre_asc1 damage is Impact's hit: 131 DPS against the Vines' own 32.5 DoT. Neither estimate
    gives much: (B) leaves only the DoT across the pack, and (A') covers about one monster.
  - The true value lies between this lower bound and the old score.
- **Which estimate wins:**
  - act1 and pre_asc1: (B) in all entries.
  - asc1: (B) in 35, (A') in 19.
  - asc2: (B) in 19, (A') in 37.
- **Collections:** Vine Arrow's clear-support collection now beats its plain one in 54 of 74 class × stage pairs
  (was 6 of 74). (B) rewards the Vines' area and duration, which the clear supports raise.

## Every support that grants a cooldown is excluded (2026-11-27)

A harness audit found that Expanse (8 s cooldown, +50% area), from the same family as Hourglass, was still picked:
175 entries, all for Contagion, Profane Ritual or Thunderstorm.

**Rule.** The name list is replaced by a rule read from gem data. A support is never a candidate if any of its
levels has a cooldown, or if it adds the Cooldown skill type. Today that covers nine supports:
- Hourglass, Expanse, Excise, Execrate, Nova Projectiles II, Zarokh's Revolt;
- three lineage supports.

Supports that only change an existing cooldown, such as Cooldown Recovery, stay eligible. The rule applies to the
skill picker and to the check-up; socketed supports are still scored as they are.

**Gates and result.** Registered before the run, with gates approved by Fable:
- **Control:** 368 control entries reproduce the cache exactly.
- **Picks:** no entry picks a cooldown support any more.
- **Nothing else moved:** non-Expanse entries, other skills and boss #1s are identical.
- **Rankings:** all unchanged (0.771 / 0.781 / 0.771, devilcat 0.687). No served #1 changes.
- **Contagion + Essence Drain:** keeps its score in all 19 lists it leads.
- **Top 3:** one change, Druid Shaman asc1, where Thunderstorm enters at #2.

## The loadout's boss skill is in-family and takes at least one use (2026-11-27)

The leveling loadout lets the class's boss skill finish the tough monster in a pack. The audit found two gaps:
- **Family.** The loadout took the top boss row even when that skill is off-family. Such a skill is scaled ×0.25
  in its own ranking, yet it finished rares at full DPS:
  - act1 Ranger: Wing Blast
  - asc1 Huntress: Detonating Arrow, 3,709 DPS against the best in-family 703
  - asc2 Monk: Oil Barrage
- **No use-time floor.** A 2.4 s Perfect Strike "killed" a magic monster in 0.44 s, while the clear skill's own
  kill time is floored at one use.

**Fix.** The boss skill is the first in-family boss row, and each monster it finishes costs at least one use at
its raw use rate. With the off-family penalty switched off, the top row is used as before.

**Gates.** Registered before the run, with gates approved by Fable. All passed:
- **Boss row:** changes in exactly those three cells.
- **Isolation:** no score rises. With the loadout off, every row is identical. With the use floor forced off,
  the 29 other cells are identical.
- **Rankings:** all unchanged.
- **Served #1:** no change.
- **Rows moved:** 725 rows in 7 of 32 cells. In four of those cells (asc1/asc2 Ranger and Warrior) only the floor
  is responsible. Some moves are large; asc2 Warrior's Voltaic Grenade scores ×0.6.
- **Top 3:** one change, act1 Ranger, where Escape Shot and Vine Arrow swap #2 and #3.
- **Top 5:** asc1 Warrior #5 Rolling Slam → Earthshatter; asc2 Monk #5 Ice Strike → Oil Barrage.

## Harness audit (2026-11-27)

Three independent reviews covered the harness:
- support selection;
- the ranking math;
- the character-facing commands.

Every finding was required to come with a reproducing script. Fixes went through pre-registered gates and a
separate code review.

**Fixed:**
- **Cooldown supports.** Every support that grants a cooldown is now excluded, not only Hourglass.
- **Visible supports.** Leveling rows show the supports their numbers assume.
- **Loadout boss skill.** The loadout's boss skill must be in-family, and each kill takes at least one use.
- **Magic and Normal items.** headroom and decompose now measure them. Before, 9 slots were silently dropped.
- **Minion main skills.** Character reports now use the minion's DPS. Before, 10 of 126 sample builds read
  "DPS 0".
- **Check-up text.** It now agrees with its own numbers: 19 contradictions on 5 sample builds before.
- **trade-query.** It now prints the heaviest weights in the link.
- **Check-up with meta gems.** The check-up measures the skill a group is used for, including one behind a totem,
  trigger or meta gem, and its what-ifs no longer leave the build changed: 16 of 93 sample main groups were
  affected before. A support that grants the selected skill (Impending Doom granting Doom Blast) is kept in place.

**Open, for a decision.** The items up to and including the delayed hit sets change served ranks or need a cache
rebuild; the rest are reporting or character-tool items:
- **Contagion pairs** are timed with one cast, not two. Adding the spreader's cast flips #1 in 7 of 32 lists to
  Living Bomb, which is a negative control in the devilcat key. Living Bomb's own explosion condition is not
  modelled.
- **Stored-use skills** ignore their cooldown. pre_asc1 Mercenary's Explosive Grenade scores the same from ×0.9
  to ×1.1 damage and jumps from #2 to #1 at ×1.2. Fixing it would change asc2 Mercenary's #1.
- **Travel** is charged per monster reached, not per pack, so clear is roughly proportional to target count. One
  #1 changes, and the fix needs design for DoTs.
- **The support picker** maximises a different quantity from the ranking score. "Lua generates, Python judges"
  would flip Ranger act1 #1.
- **Fresh Clip** is valued at PoB's continuous-fire uptime, and Mercenary asc1 #1 rests on it.
- **Costs.** The mana factor is off, and Extraction's life sacrifice and Deliberation's movement penalty are not
  counted. Turning mana on changes #1 in 8 of 32 lists.
- **Area supports** on area skills without a PoB radius change nothing. Fixing it needs a new probe field and a
  full recollection, and changes 3 served top-3 lists.
- **Stage drop tables.** The stage drop table (scan) and the switch / check-up table disagree: act1 tier-5 skills
  require level 14–15 at stage level 12.
- **Delayed and charge-gated hit sets** are scored as instant (Earthquake's Aftershock, Glacial Lance's
  Explosion). Related to the open question of which hit sets a skill can actually reach.
- **Held-out keys** largely re-test development labels. On source2's new labels only, family MRR is 0.35 against
  random 0.39, so source2 should not be read as generalisation.
- **Main socket group.** A non-damaging exported main group (for example a buff) still gives an all-zero report
  on 15 of 126 sample builds; automatic selection needs care around totems.
- **trade-query** emitted an off-hand link when the main hand is two-handed (fixed 2026-11-28: an empty off-hand that
  PoB allows no item into is skipped).
- **Smaller items:**
  - The check-up can recommend supports with a condition PoB does not model: Hit and Run's movement gate, and
    Inexorable Critical credited at its cap.
  - Its support slots (2) differ from the ranking's 3 from asc1.
  - Its gem cap differs from the stage table.
  - The attribute pool ignores unspent passive points (no rank change).
  - diagnose shows two "map monsters" numbers when the author set enemy stats.
  - A skill granted by a support (Doom Blast) is labelled in the check-up with the group's first gem (Despair),
    although every number is the granted skill's.
  - The devilcat scoring script reads the plain collection, while the served ranking also uses the clear-support
    collection (0.667 / 0.760 against 0.650 / 0.671).


## Check-up next steps: passives, next ascendancy trial, mana (2026-11-28)

Following a test character through the campaign raised three questions that the check-up could not answer:
which notable to take next, which ascendancy notable the next trial should buy, and whether the main skill's
mana holds. They were answered with one-off scripts. The check-up now answers them itself.

**What it adds**
- **Next passives.** Every unallocated notable or keystone within 7 points is measured alone, with its shortest
  path, in one PoB calculation. The check-up lists:
  - the best 5 for the main skill, ranked by gain per point;
  - the best 3 for life plus energy shield;
  - the best 3 for resistances;
  - allocated jewel sockets that hold no jewel.
- **Next ascendancy trial.** Each unallocated notable of the character's own ascendancy reachable with the next
  2 points is shown with its main-skill multiplier, its defence change and its mana effect. Nothing is listed
  once PoB counts 8 points spent.
- **Mana.** The main skill's mana line compares PoB's mana cost per second with its net mana regeneration. When
  regeneration falls short, it gives the seconds of nonstop casting until low mana (35% of maximum).

**Why mana matters here.** Necromantic Conduit adds to Essence Drain only while Unholy Might lasts,
and Unholy Might ends on low mana.
- When the main skill already costs more mana per second than the character regenerates, Conduit's 5% per second
  loss shortens the time to low mana further; the mana column shows that time for each candidate.
- An ascendancy notable that removes the deficit is shown as sustained.

**Limits**
- Rows are not additive when paths overlap.
- Attribute nodes on a path count as unchosen. Against a real allocation this is the only gap found. PoB's
  allocation defaults them to Strength, which adds 10 life per node, and on two rows 4 energy shield. With the
  attribute nodes switched away from Strength, life and energy shield match exactly.
- The mana figure assumes nonstop casting of the main skill alone, and ignores flasks, leech and mana on kill.
  PoB's cost per second is cost × cast speed, which overstates a fire-and-forget DoT.
- Notables whose text depends on a configuration condition use the build's configuration. An example is
  Crystalline Phylactery's mana cost "if you have no Energy Shield": PoB applies it unless its "Do you always
  have Energy Shield?" option is ticked.

**Side finding (not acted on).** PoB counts every socketed gem by name, but warns only for lineage supports used
in more than one skill (limit 1) and for more than 9 skill groups. In PoB, a normal support may sit in two
skills. Whether 0.5.5 allows this in game was not verified, so the check-up's "not checked" note stays.

## Check-up report format and gear affixes (2026-11-28)

The check-up text grew section by section into mixed tables and long prose lines, with several multiplier formats.
It now follows one layout:
- **Do now.** A table whose rows are ranked only within one measure, in this order:
  - the main skill's value;
  - each other skill's value;
  - clear speed, which is an estimate and always carries its single-target multiplier.
- **Detail tables.** Skills, supports, sustain and defences, allocated passives, next passives, next ascendancy
  trial, and gear.
- **Notes.** One keyed list, cited by the sections, instead of caveat sentences after each section.

Formatting:
- Multipliers always show two decimals.
- Values use the shared short format (1.44M).
- Empty cells show "—".

Three choices are the owner's:
- Do now shows up to five passive rows.
- Values use the short format.
- During the campaign (character level below 65), chaos resistance is left out of the below-cap flag.

**Gear: affixes to look for.** Each equipment slot lists up to five affixes to watch for when picking up items.
- **Ranking.** The order comes from PoB's own trade generator. It sets each affix to a mid roll for that slot,
  with the current item removed, and ranks by the gain in the main skill's DPS plus half-weighted EHP.
- **Ties** are broken by text, because PoB's own order is not stable between runs.
- **Only affixes that can drop on the slot's base are listed.** Runes, implicits, enchants and corrupted lines
  are excluded. So are Desecrated or other crafted-only mods that have no spawn weight.
- **Agreement.** On three builds, an independent recompute with try_items at the mid roll on a blank rare gives
  the same order.
- **Blocked off-hand.** An empty off-hand that PoB allows no item into, behind a two-handed main hand, is shown as
  blocked rather than measured.
- **Limits.**
  - Spirit and minion or ally affixes are not scored. A sceptre off-hand can therefore list only one affix.
  - The mid roll spans every tier and is not capped by character level.

## Spirit skills and build settings that work through PoB configuration (2026-11-28)

The check-up's Spirit sweep reported x1.00 for every Spirit skill on a leveling Essence Drain build. The reason is
that PoB gates some effects behind configuration options. Withering Presence, for example, only marks the enemy as
able to be withered; the stacks come from the "# of Withered Stacks" option, which is empty by default.

**What the check-up does now**
- **Detection.** It records which options PoB shows before a Spirit skill is pasted and after, using PoB's own
  visibility test.
- **Credit.** A Spirit skill is credited only for options it newly reveals. Each option is measured as follows:
  - a check option is turned on;
  - a list option is set to its best value;
  - a count option is set to 1, and the result is reported per unit, because the effect is additive.
- **Count limits.** For counts, PoB's cap is found by measuring at increasing counts.
- **Restoring state.** Each measurement recalculates, then restores the option.

**Build-level flags.** An option the build already uses but leaves empty or off is reported as a build-level
flag, for example "'# of Withered Stacks' is empty though Chaos Bolt uses it: +4.9% per stack (max 10)". The flag
also names Spirit skills that would feed the same option, such as Withering Presence (30 Spirit), without crediting
them a number. Two related cases:
- An option gated by a flag from an allocated node of the character's own ascendancy is worded as always on in game,
  for example Eldritch Empowerment's "Are you Sacrificing?". The report's absolute values are low while that option
  is off.
- Only mechanic gates raise a build flag (skill, skill type, flag, node). Situational ones, such as "Is the enemy
  Frozen?", do not.

**Not modelled.** How many stacks a source keeps up in play: Withering Presence applies one every 1.6 s for 6 s, so
roughly 3-4. On the example build, War Banner is now credited x1.26 via "Is Banner Planted?".

## Blasphemy and its supports in the Spirit sweep (2026-11-28)

The Spirit sweep listed only skills with a flat Spirit reservation. Blasphemy has none. It reserves Spirit per curse
socketed in it, and its supports scale that cost, so "Blasphemy + a curse" never appeared. Blasphemy carries a final
"less curse effect", so the same curse cast by hand can be worth more for no Spirit; the report shows both numbers.

**What the check-up does now**
- **Candidates.** Each curse gem in range at the character's level is pasted into a Blasphemy group, one curse at a
  time, in a fresh engine.
- **Kept rows.** A curse is kept only if PoB puts the Blasphemy support on the curse, the measured cost is above 0,
  and the pair fits the free Spirit.
- **Costs.** Every cost is PoB's own: free Spirit minus what is left.
- **Supports.** Up to 2 supports are picked greedily on the curse, with the same filter as the support check. Each
  pick must keep PoB's Spirit left at 0 or more.
- **What each row reports:**
  - the hand-cast value of the same curse;
  - a curse the build already applies that the pair displaces under the curse limit;
  - a pick that is already socketed in another group.
- **Spirit settings.** Options the pair newly reveals are measured on the plain pair. A support set and a setting are
  never combined in one number.
- **Fits together.** The best Blasphemy row is checked against the best other Spirit skill, including one listed only
  under a build setting, such as Withering Presence. Both are pasted in one engine and PoB's Spirit left is reported,
  for the plain pair and for the support set. No combined multiplier is computed.
- **Already using Blasphemy.** A build that already uses Blasphemy is not swept, and the report says so.

**Not modelled.** Supports that only widen area or duration read as no gain. Spirit supports that attach to Blasphemy
itself rather than to the curse are not covered.

## Reference metrics, stage drop tiers and cooldown use rates (2026-11-29)

Three pre-1.0 items, registered before code with gates approved by Fable. Baseline 5f3ff33.

### T1: devilcat and the re-used keys become reference metrics

**Why.** Every devilcat and source2 number since their first run has been read after a model change, and most of
their labels repeat the development key. Split by label, their new labels score at chance: devilcat act1 new-label
family MRR 0.053 (random 0.092), pre_asc1 0.066 (random 0.093); source2 new labels 0.346 (random 0.389). They
measure agreement with picks we tuned on, not generalisation. SOURCE2, ASC1 and ASC2 are therefore renamed
"reference keys (re-used, informational)" in code comments; none of them is a held-out key any more. They are
reported, never used to accept or reject a change.

**What changed (reporting only, no model change).**
- The devilcat labels are frozen in the repo as `REFERENCE_DEVILCAT`: exactly the 2026-11-25 pre-registration,
  act1 and pre_asc1, 8 classes. They are skill names only; a test pins the hash.
- `harness/tools/reference_report.py` prints, for each key and stage (never pooled):
  - the served metric, `leveling.backtest("<stage>,<stage>+clearsup", key=...)`;
  - the plain collection alone. This is a dated amendment: older numbers were registered on it;
  - family MRR, random MRR and p;
  - the used/new split, where "used" means the label is already a development-key label for that class. Each
    subset is averaged over all of the key's entries, where an entry with no label in the subset counts 0. This is
    the registered form. Each subset is also averaged over its own entries, and the entry count is printed;
  - labels the model cannot score, never pruned: not probed for the class, or only off-family.

**Gates.** All passed:
- **GT1a:** the tool reproduces the baseline served numbers: dev act1 0.781, dev pre_asc1 0.771, source2 0.771,
  devilcat act1 0.650, pre_asc1 0.671. Used/new split: act1 0.650 / 0.053, pre_asc1 0.655 / 0.066.
- **GT1b:** a test pins the `REFERENCE_DEVILCAT` hash and checks that the split separates a fixture key's used and
  new labels. It fails on the old code.
- **GT1c:** all 78 served ranking lists (every collection pair and class in the cache) are byte-identical.

### T2: stage drop tiers from the switch table

**Problem.** `scan.STAGES` hard-coded each stage's skill tier, gem level and support tier. The switch checklist and
the check-up read the poe2wiki drop tables instead, and the two disagreed at two stages:

| stage | level | skill tier (stage → table) | support tier |
|---|---|---|---|
| act1 | 12 | 5 → 4 | 1 → 1 |
| asc1 | 32 | 9 → 8 | 2 → 2 |

act1 offered 28 tier-5 skills whose gems cannot drop by level 12.

**Fix.**
- The drop tables, `level_for_tier` and `max_level_for` move to a leaf module, `drops.py`. `switch` and `checkup`
  re-export them, which avoids a scan → switch import cycle.
- Every stage derives `maxSkillTier = gemLevel = max_level_for(level, GEM_DROP)` and
  `maxSupportTier = max_level_for(level, SUPPORT_DROP)`. The check-up's gem cap uses the same function.
- Stage levels are unchanged. asc1 stays at level 32, one level below skill tier 9 and support tier 3 (both from 33).
  The level was not moved to reach them.
- The 48 act1 and asc1 cache directories (6 + 42, including clear-support, ascendancy and target variants) were
  moved aside and recollected. The pre_asc1 (6) and asc2 (46) caches are unchanged.

**Gates.** All passed:
- **GT2a:**
  - A test checks every stage's tiers against `max_level_for` and probes `stage_skills` at act1: the highest
    tier is 4. On the old code the test fails, and act1 offered 28 tier-5 skills.
  - In the 76 recollected files (7,548 rows) the skill set equals `stage_skills`, and every row's tier and gem level
    are within the cap. The only exception is Ice-Tipped Arrows at asc1, a probe error row with no tier in the old
    cache and the new one alike.
  - `stage_params` differs in exactly {maxSkillTier, gemLevel} for act1 and asc1, and nowhere else.
- **GT2b:** all 40 pre_asc1 and asc2 lists are byte-identical.
- **GT2d:** act1 recollected a second time (8 classes) is byte-identical.
- **GT2c:** every served #1 and top-3 change has an allowed cause.
  - act1: no #1 change. Four top-3 changes, each a removed skill leaving the top 3: Thunderstorm (Druid), Vaulting
    Impact (Monk), Perfect Strike (Warrior), Ember Fusillade (Witch target tree).
  - asc1: 13 #1 changes in 38 lists:
    - **Removed by tier** (9 lists):
      - Druid generic, Oracle and Shaman: Oil Barrage → Rolling Magma or Entangle;
      - Huntress generic, Amazon and Ritualist: Primal Strikes → Explosive Spear;
      - Ranger generic, Deadeye and Pathfinder: Rain of Arrows → Lightning Arrow. Detonating Arrow and Ice Shot are
        removed as well.
    - **Gem-level cap** (4 lists):
      - Mercenary generic, Gemling and Tactician: Rapid Shot → Explosive Grenade. Both skills keep their supports at
        gem level 8. Explosive Grenade now leads by 0.1% (1.1217 vs 1.1205).
      - Witch on the target tree: Contagion + Essence Drain → Living Bomb, with the same supports. The pair falls 17%,
        Living Bomb 12%.
        Disclosure: Living Bomb is a registered negative control (devilcat key, and "not top for Witch" in the
        section 5 plan), and it is now #1 on this list. The cause is a threshold, not a new Living Bomb gain. At gem
        level 8 one Essence Drain cast deals about 597 DoT against about 683 white-pack life, so the pair no longer gets
        full fire-and-forget credit (the soft share is below 1). Living Bomb leads by about 4%. Reported as it is; nothing was reverted or tuned.
    - **Other top-3 changes:**
      - Oil Barrage leaves the Warrior top 3 (Boneshatter enters).
      - Essence Drain leaves the Witch top 3 (Bonestorm, or Living Bomb for Lich, enters).

One existing test read its example from the local asc1 cache: asc1 Huntress, whose top boss row (Detonating Arrow,
off-family) is now removed by tier. It now uses asc2 Monk (Oil Barrage), the third cell named in the boss-skill
section above.

**Reference numbers after T2** (served; reported, not gated):

| key | before | after |
|---|---|---|
| dev act1 | 0.781 | 0.792 |
| dev pre_asc1 | 0.771 | 0.771 |
| source2 | 0.771 | 0.771 |
| devilcat act1 (used / new) | 0.650 (0.650 / 0.053) | 0.656 (0.656 / 0.057) |
| devilcat pre_asc1 (used / new) | 0.671 (0.655 / 0.066) | 0.671 (0.655 / 0.066) |
| ASC1, per entry (used / new, own entries) | 0.334 (0.400 / 0.225) | 0.444 (0.579 / 0.198) |
| ASC2, per entry (used / new) | 0.617 (0.560 / 0.346) | 0.617 (0.560 / 0.346) |

The asc1 gain is in used labels only. New labels stay at chance (0.198 vs random 0.238). The ASC2 figures here
are per entry, not the class-clustered figure published earlier.

### T3: cooldown skills are not used faster than their cooldown allows

**Problem.** In the pack-clear model a cooldown skill could be used faster than its cooldown refills:
- burst branch: with stored uses >= the uses a pack needs, the pack took need / burst_rate seconds whatever the
  cooldown (Explosive Grenade act1: a white pack every 3 s against a 4.35 s cooldown);
- rotation branch: speed x rotation, capped at max_rate, let one cooldown skill fire faster than 1 / cooldown;
- PoB gives Snap, Frost Wall and Frost Bomb Speed = 2 / Cooldown, so even the plain hp / DPS path broke the bound.

**Fix (formula frozen before code, T-1).** For a row of the Cooldown type with c = Cooldown > 0 and S = StoredUses:
D = per_target / speed0, n = max(1, ceil(hp / D)); t0 = n / burst_rate if burst and S >= n, else
max(hp / per_target, 1 / speed0); after fire-and-forget, t = max(t, (n - S) x c, n x c - travel). When
fire-and-forget blends with share f, the floor blends the same way (1 use for the f part, n for the rest). Rotation and
max_rate are inert for cooldown rows. The old branches stay behind `cooldown_cap: False`, used only by the ablation
table. Skills without a cooldown are untouched; Contagion keeps its once-per-pack rule. No new constant.

**Gates.**
- GT3a: 1,660 cooldown rows, 8,300 pack evaluations over all stages and caches: 0 violations of
  n <= S + t / c and n <= (t + travel) / c. A test checks a synthetic Snap row (Speed = 2 / Cooldown); it fails on the
  old code (kill time 1.0 s against a 2.026 s floor). 537 row-files have a new n different from the old need (the old
  need used AverageDamage, the new one PoB's damage per use, dps / speed).
- GT3b: a synthetic Explosive Grenade row over the campaign mix, damage set so the uses each pack needs step at
  x0.9 / x1.0 / x1.1: clear rises strictly (0.163 / 0.212 / 0.218), every pack within the bound. The old code also
  rises on this row (0.273 / 0.312 / 0.326) but breaks the bound (white pack t = 1.0 s vs a 2.35 s floor). So the
  monotonicity part of GT3b is not red on the old code. GT3b is red on the old code only through the bound check:
  the old code has no `cooldown_packs`, and the test fails with a KeyError.
- Real rows. On the served Explosive Grenade rows the score is a non-decreasing step function of damage, not a
  smooth one. At x0.9 / x1.0 / x1.1: asc1 Mercenary 0.723 / 0.723 / 1.008, asc2 1.230 / 1.475 / 1.475, pre_asc1
  0.523 / 0.530 / 0.530. The score moves only when the uses a pack needs change. T3 therefore does **not** remove
  the earlier finding that a damage change of x0.9 to x1.1 can leave a score unchanged. The formula is not
  iterated.
- GT3c: 7,450 rows not involving a cooldown skill are identical in all 78 lists.
- GT3d: 3 served #1 changes, all asc1 Mercenary (generic, Gemling Legionnaire, Tactician): Explosive Grenade ->
  Rapid Shot. A white pack needs 2 grenades; the old burst took 2.0 s, the floor 2 x 3.03 - 2 = 4.06 s; Explosive
  Grenade falls 1.122 -> 0.723 (Rapid Shot 1.1205, unchanged). This restores the 5f3ff33 #1 that T2's gem-level cap
  had flipped by 0.1%. The expected asc2 Mercenary change does not happen: one grenade per white pack, floor
  2.70 - 2 = 0.70 s below the 1.0 s burst, so Explosive Grenade stays #1 (1.475 vs 1.448). pre_asc1 Mercenary's
  dev-key rank falls 2 -> 4 as expected. Top-3: 12 lists (Oil Grenade, Flash Grenade, Forge Hammer, Pounce, Leap Slam,
  Furious Slam, High Velocity Rounds moving in or out). The three asc1 Mercenary #1 changes were not in the
  registered expectations; the implementer stopped, and the owner accepted them on 2026-11-29 after review.

Fable recomputed all 1,660 cooldown rows independently: 0 mismatches. One path is latent: a row of the Cooldown
type with no Cooldown value falls back to the uncapped branch. No cached row hits it; an assert is a follow-up.

Boss DPS stays 2x overstated for Snap, Frost Wall and Frost Bomb (PoB's Speed = 2 / Cooldown in the single-target
number); out of scope.

**Reference numbers after T3** (served): dev act1 0.792, dev pre_asc1 0.771 -> 0.740, source2 0.771,
devilcat act1 0.656 (used 0.656 / new 0.057), devilcat pre_asc1 0.671 -> 0.640 (used 0.655 -> 0.624 / new 0.066),
ASC1 0.444 -> 0.392 (used own 0.579 -> 0.491 / new own 0.198), ASC2 0.617 -> 0.621 (used own 0.562 / new 0.358).
