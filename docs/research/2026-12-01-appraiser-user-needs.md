# Appraiser: user needs from the issue trackers of existing price checkers (read 2026-12-01)

Input for the appraiser improvement loop. Everything here is taken from public GitHub issues and discussions of
existing Path of Exile price checkers, read through the GitHub API on 2026-12-01. It records what users asked for
and what broke for them, not what we expect them to want. Appraiser's own status was checked against
`docs/research/2026-12-01-appraiser-design.md` and the code under `appraiser/` (working tree on top of 163b365).

Issue text is summarised in our own words. No usernames or other personal data are recorded; issues are cited by
repository and number only.

## (a) Method and sources

Read-only `gh api` calls (REST for issues and comments, GraphQL for discussions). Nothing was posted, cloned,
downloaded or run. Window: issues created from 2025-12-01 to 2026-12-01, plus older issues where they carry the
strongest demand signal (reactions, comment counts).

| Repository | Stars | What it is | Issues read (title, labels, state, counts, start of body) | Read in full with comments | Discussions read |
|---|---|---|---|---|---|
| Kvan7/Exiled-Exchange-2 | 1,210 | The main PoE2 checker (Electron, fork of Awakened PoE Trade) | 727 (whole tracker); 196 created in the window (91 open, 105 closed) | 38 | 100 newest of 160 (66 in the window); 43 bodies read |
| SnosMe/awakened-poe-trade | 2,641 | PoE1 checker; the origin of the overlay design | 126 created in the window (82 open, 44 closed), plus the 180 most-reacted of all time | 24 | 100 newest of 118 (10 in the window); 10 bodies read |
| Sidekick-Poe/Sidekick | 519 | PoE1 and PoE2 checker (.NET) | 206 created in the window (36 open, 170 closed) | 24 | 29 (all); 7 bodies read |
| Hsiung-Shao/exile-appraiser | 40 | PoE1 and PoE2 checker, TW-focused; appraiser's feature reference | 83 (whole tracker; 6 open) | 7 | none (discussions off) |
| maxensas/xiletrade | 116 | PoE1 and PoE2 checker (.NET), found with `gh search repos` | 16 (whole tracker; 12 in the window) | 6 | not read |

Other search hits (`poe2 price check`, `path of exile 2 trade overlay`, `poe2 trade`) were browser extensions, web
pages, MCP servers or repositories with under 25 stars and no tracker activity, and were left out.

Limits of this evidence:

- **Reactions are rare in these trackers.** Only six Exiled Exchange 2 issues ever reached three reactions. Demand
  therefore shows mostly as repeated issues and long comment threads, and the counts below are counts of distinct
  issues and discussions we could tie to a need by title or body. They are lower bounds.
- Much support traffic for these tools is on Discord, which was not read.
- 56 of exile-appraiser's 83 issues are machine-filed reports from its Report button (one unrecognised modifier or
  unparsable item each), and 79 of the 83 concern PoE1.
- Awakened PoE Trade is PoE1 only. Its maintainer declined PoE2 support ([APT#1507](https://github.com/SnosMe/awakened-poe-trade/issues/1507), 22 reactions on the request, 67
  on the answer). It is used here for failure modes and for needs that are not game-specific.
- Linux, Wayland, macOS and Docker issues are a large share of every tracker (by title: 19 of 196 for Exiled
  Exchange 2, 14 of 126 for Awakened PoE Trade, 11 of 206 for Sidekick in the window, and the longest threads).
  They are counted once in section (d) as out of scope and otherwise ignored.

Reference style: every reference is a link; `EE2` = Kvan7/Exiled-Exchange-2, `APT` = SnosMe/awakened-poe-trade, `SK` = Sidekick-Poe/Sidekick,
`XT` = maxensas/xiletrade, `EA` = Hsiung-Shao/exile-appraiser. "r" is the reaction count and "c" the comment count
at the time of reading.

## (b) Needs catalogue

Appraiser status: **have**, **partial** or **missing**, with what was checked.

### Search defaults and filters

**N1. Instant Buyout as a remembered listing type**
- Ask: search Instant Buyout (merchant) listings only, as a saved default, because in-person listings are full of
  bait prices. Complaints continue after the feature exists when the choice does not stick or silently flips back.
- Evidence: 12. [APT#1669](https://github.com/SnosMe/awakened-poe-trade/issues/1669) (r20, c23), [APT#1686](https://github.com/SnosMe/awakened-poe-trade/discussions/1686) (4 upvotes), [APT#1681](https://github.com/SnosMe/awakened-poe-trade/discussions/1681), [EE2#577](https://github.com/Kvan7/Exiled-Exchange-2/discussions/577) (3 upvotes), [EE2#580](https://github.com/Kvan7/Exiled-Exchange-2/issues/580) (c11),
  [EE2#648](https://github.com/Kvan7/Exiled-Exchange-2/issues/648), [EE2#885](https://github.com/Kvan7/Exiled-Exchange-2/issues/885), [EE2#914](https://github.com/Kvan7/Exiled-Exchange-2/issues/914), [EE2#1007](https://github.com/Kvan7/Exiled-Exchange-2/issues/1007), [EE2#563](https://github.com/Kvan7/Exiled-Exchange-2/issues/563) (c8), [SK#796](https://github.com/Sidekick-Poe/Sidekick/discussions/796), [XT#132](https://github.com/maxensas/xiletrade/issues/132).
- PoE2-specific: no (both games since asynchronous trade).
- In those tools: done in all four. EE2 still has open reports of the setting reverting ([EE2#914](https://github.com/Kvan7/Exiled-Exchange-2/issues/914), [EE2#1007](https://github.com/Kvan7/Exiled-Exchange-2/issues/1007)); one
  user asks for the opposite view, both types together ([SK#796](https://github.com/Sidekick-Poe/Sidekick/discussions/796)); users note some items cannot be listed for
  instant buyout and need a fallback ([APT#1669](https://github.com/SnosMe/awakened-poe-trade/issues/1669) comments).
- Appraiser: **partial**. Default status is `securable`, saved in settings, never changed by the tool
  (`query.rs`, `settings.rs`). The panel has no per-check status switch (actions are toggle, bounds, Search, Trade,
  Report, Close) and no hint or fallback when an Instant Buyout search returns nothing.

**N2. Buyout-currency filter and off-currency price fixing**
- Ask: restrict a search to exalted or divine (PoE1: chaos or divine) and remember it, because cheap listings in
  odd currencies sort first and distort the price; also show real exchange rates instead of bulk-exchange offers.
- Evidence: 13. [EE2#1039](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1039), [EE2#724](https://github.com/Kvan7/Exiled-Exchange-2/discussions/724), [EE2#634](https://github.com/Kvan7/Exiled-Exchange-2/discussions/634) (2 upvotes), [EE2#29](https://github.com/Kvan7/Exiled-Exchange-2/issues/29) (c8), [EE2#396](https://github.com/Kvan7/Exiled-Exchange-2/issues/396), [APT#1881](https://github.com/SnosMe/awakened-poe-trade/issues/1881) (r2), [APT#1814](https://github.com/SnosMe/awakened-poe-trade/issues/1814),
  [APT#1971](https://github.com/SnosMe/awakened-poe-trade/issues/1971), [APT#1850](https://github.com/SnosMe/awakened-poe-trade/discussions/1850), [APT#970](https://github.com/SnosMe/awakened-poe-trade/discussions/970) (4 upvotes), [XT#132](https://github.com/maxensas/xiletrade/issues/132), [APT#1694](https://github.com/SnosMe/awakened-poe-trade/issues/1694) (r11, c14), [APT#1699](https://github.com/SnosMe/awakened-poe-trade/discussions/1699) (4 upvotes).
- PoE2-specific: stronger in PoE2 (more trade currencies).
- In those tools: EE2 and APT have a per-check currency selector, EE2 can remember it; XT added a divine-only
  option. APT removed bulk-exchange prices because the first results were price fixers, and users objected
  ([APT#1694](https://github.com/SnosMe/awakened-poe-trade/issues/1694)); its maintainer and EE2's moved to poe.ninja exchange data.
- Appraiser: **partial**. Listings are converted to one display unit (chaos, exalted, divine) from poe.ninja rates,
  and the bulk-exchange summary sets outliers aside against a reference rate. There is no buyout-currency filter in
  the request, so a search can still be filled with off-currency listings.

**N3. Rarity control for magic and normal items**
- Ask: a magic item should be compared with magic items, a white base with white bases at its item level; the user
  should be able to switch (price my rare's mods on a magic item, or my magic jewel as a rare).
- Evidence: 15. [EE2#592](https://github.com/Kvan7/Exiled-Exchange-2/discussions/592) (4 upvotes), [EE2#827](https://github.com/Kvan7/Exiled-Exchange-2/discussions/827) (2), [EE2#642](https://github.com/Kvan7/Exiled-Exchange-2/discussions/642), [EE2#923](https://github.com/Kvan7/Exiled-Exchange-2/discussions/923), [EE2#1006](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1006) (2), [EE2#350](https://github.com/Kvan7/Exiled-Exchange-2/issues/350) (c6), [EE2#785](https://github.com/Kvan7/Exiled-Exchange-2/issues/785),
  [EE2#808](https://github.com/Kvan7/Exiled-Exchange-2/issues/808), [EE2#843](https://github.com/Kvan7/Exiled-Exchange-2/issues/843), [EE2#423](https://github.com/Kvan7/Exiled-Exchange-2/issues/423), [EE2#408](https://github.com/Kvan7/Exiled-Exchange-2/issues/408), [SK#949](https://github.com/Sidekick-Poe/Sidekick/issues/949), [SK#979](https://github.com/Sidekick-Poe/Sidekick/issues/979), [SK#981](https://github.com/Sidekick-Poe/Sidekick/issues/981), [SK#1100](https://github.com/Sidekick-Poe/Sidekick/issues/1100).
- PoE2-specific: yes in practice (magic and normal bases carry real value in PoE2 crafting).
- In those tools: EE2 added a normal-rarity filter and a "base item" preset, and later forced rarity on magic and
  normal items, which drew the opposite complaint ([EE2#923](https://github.com/Kvan7/Exiled-Exchange-2/discussions/923)). Sidekick made its auto-select rules user-editable.
- Appraiser: **missing**. Rare and magic equipment both send `rarity: nonunique` (`query.rs`), so a two-mod magic
  wand is priced against rares, which is exactly the [EE2#827](https://github.com/Kvan7/Exiled-Exchange-2/discussions/827) complaint. Normal items fall through to a base-type
  search with no item level. No rarity control in the panel.

**N4. Select all / clear all modifiers**
- Ask: one control to tick or untick every modifier.
- Evidence: 5. [EE2#246](https://github.com/Kvan7/Exiled-Exchange-2/issues/246) (c6), [EE2#973](https://github.com/Kvan7/Exiled-Exchange-2/discussions/973), [APT#1940](https://github.com/SnosMe/awakened-poe-trade/issues/1940), [APT#1723](https://github.com/SnosMe/awakened-poe-trade/discussions/1723) (2 upvotes), [SK#1150](https://github.com/Sidekick-Poe/Sidekick/issues/1150).
- PoE2-specific: no.
- In those tools: closed as done in EE2; open in APT and Sidekick.
- Appraiser: **missing** (only per-row toggles).

**N5. Weapon and defence totals as filters**
- Ask: filter on DPS, physical DPS, elemental DPS, attacks per second, crit chance, armour, evasion, energy shield
  in the overlay, not only on individual affixes.
- Evidence: 7. [EE2#1064](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1064) (2 upvotes, filed 2026-09), [EE2#363](https://github.com/Kvan7/Exiled-Exchange-2/issues/363), [EE2#310](https://github.com/Kvan7/Exiled-Exchange-2/issues/310), [EE2#368](https://github.com/Kvan7/Exiled-Exchange-2/issues/368), [EE2#773](https://github.com/Kvan7/Exiled-Exchange-2/discussions/773), [EE2#339](https://github.com/Kvan7/Exiled-Exchange-2/issues/339) (c7), [APT#118](https://github.com/SnosMe/awakened-poe-trade/issues/118)
  (r14, old).
- PoE2-specific: no.
- In those tools: APT done long ago; EE2 has DPS rows but users still ask for the trade site's full weapon block.
- Appraiser: **partial**. The core and the CLI have `--props dps,pdps,edps,aps,crit,ar,ev,es,block,spirit`; the
  tray panel does not expose them.

**N6. Item level, corrupted, fractured, quality and socket defaults**
- Ask: (i) cap the item-level filter at the highest level that matters for the base instead of the item's own
  level; (ii) do not exclude fractured items by default; (iii) on corrupted items, match socket count, since
  sockets cannot be added; (iv) do not silently add rune effects that are not on the item.
- Evidence: 26. Item level: [EE2#850](https://github.com/Kvan7/Exiled-Exchange-2/issues/850), [EE2#994](https://github.com/Kvan7/Exiled-Exchange-2/issues/994), [EE2#1009](https://github.com/Kvan7/Exiled-Exchange-2/issues/1009), [EE2#736](https://github.com/Kvan7/Exiled-Exchange-2/issues/736), [EE2#706](https://github.com/Kvan7/Exiled-Exchange-2/issues/706), [SK#1045](https://github.com/Sidekick-Poe/Sidekick/issues/1045), [APT#1972](https://github.com/SnosMe/awakened-poe-trade/issues/1972), [APT#1976](https://github.com/SnosMe/awakened-poe-trade/issues/1976), [APT#1843](https://github.com/SnosMe/awakened-poe-trade/issues/1843).
  Fractured: [EE2#797](https://github.com/Kvan7/Exiled-Exchange-2/issues/797), [EE2#802](https://github.com/Kvan7/Exiled-Exchange-2/issues/802), [EE2#776](https://github.com/Kvan7/Exiled-Exchange-2/issues/776), [APT#1935](https://github.com/SnosMe/awakened-poe-trade/issues/1935), [APT#1888](https://github.com/SnosMe/awakened-poe-trade/issues/1888), [SK#1004](https://github.com/Sidekick-Poe/Sidekick/issues/1004), with one request for the opposite default
  ([EE2#662](https://github.com/Kvan7/Exiled-Exchange-2/discussions/662)). Corrupted and sockets: [EE2#252](https://github.com/Kvan7/Exiled-Exchange-2/issues/252) (c9), [EE2#804](https://github.com/Kvan7/Exiled-Exchange-2/issues/804), [EE2#970](https://github.com/Kvan7/Exiled-Exchange-2/issues/970), [EE2#967](https://github.com/Kvan7/Exiled-Exchange-2/discussions/967) (2 upvotes), [EE2#223](https://github.com/Kvan7/Exiled-Exchange-2/issues/223) (c6). Runes:
  [EE2#1053](https://github.com/Kvan7/Exiled-Exchange-2/issues/1053) (c5), [EE2#1054](https://github.com/Kvan7/Exiled-Exchange-2/issues/1054), [EE2#1058](https://github.com/Kvan7/Exiled-Exchange-2/issues/1058), [EE2#904](https://github.com/Kvan7/Exiled-Exchange-2/issues/904), [EE2#176](https://github.com/Kvan7/Exiled-Exchange-2/issues/176) (c7).
- PoE2-specific: runes, sockets and the level-82 cap are; the rest is shared.
- In those tools: EE2 caps item level at 82 (81 for caster weapons) and explains why on request; fractured default
  changed to "any" after complaints; EE2's remembered default runes are an open source of confusion and its clear
  button did not work ([EE2#1054](https://github.com/Kvan7/Exiled-Exchange-2/issues/1054)). Sidekick plans an automatic item-level cap.
- Appraiser: **partial**. No fractured filter is sent (so "any", the default users settled on); nothing is added
  that is not on the item; rune lines have their own mechanism. Item level and corrupted exist only as CLI flags,
  with no cap table; there is no socket-count filter and no quality handling ("values are taken as copied").

**N7. Value bounds: exact values, tolerance, and stats where lower is better**
- Ask: a quick switch between "exact roll" and "roll minus tolerance"; downside stats should fill the max field.
- Evidence: 13. [EE2#1017](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1017), [EE2#996](https://github.com/Kvan7/Exiled-Exchange-2/discussions/996) (2 upvotes), [EE2#745](https://github.com/Kvan7/Exiled-Exchange-2/issues/745), [EE2#1013](https://github.com/Kvan7/Exiled-Exchange-2/issues/1013), [EE2#1008](https://github.com/Kvan7/Exiled-Exchange-2/issues/1008), [EE2#716](https://github.com/Kvan7/Exiled-Exchange-2/issues/716), [EE2#527](https://github.com/Kvan7/Exiled-Exchange-2/issues/527), [EE2#290](https://github.com/Kvan7/Exiled-Exchange-2/issues/290), [EE2#319](https://github.com/Kvan7/Exiled-Exchange-2/issues/319),
  [SK#973](https://github.com/Sidekick-Poe/Sidekick/discussions/973), [SK#1005](https://github.com/Sidekick-Poe/Sidekick/issues/1005), [SK#1236](https://github.com/Sidekick-Poe/Sidekick/issues/1236), [APT#1955](https://github.com/SnosMe/awakened-poe-trade/issues/1955).
- PoE2-specific: no.
- In those tools: mostly fixed case by case; inverted and "reduced" stats are a steady source of bugs.
- Appraiser: **partial**. Tolerance is a setting (0 to 100), each row has editable min and max with steppers, and
  negated stats are handled in matching. No per-check exact/tolerance switch; whether downside stats default to a
  max bound was not verified.

### Result display

**N8. Listing detail on hover, with tiers**
- Ask: hovering a result shows the listed item (mods, tiers as P1/S3, corruption, sockets) so the user can see why
  it is cheaper, without leaving the overlay.
- Evidence: 10. [APT#1908](https://github.com/SnosMe/awakened-poe-trade/issues/1908) (r1, c4; notes that the fetch response already holds everything), [EE2#293](https://github.com/Kvan7/Exiled-Exchange-2/issues/293) (r2), [EE2#984](https://github.com/Kvan7/Exiled-Exchange-2/discussions/984),
  [EE2#925](https://github.com/Kvan7/Exiled-Exchange-2/discussions/925) (2 upvotes), [EE2#380](https://github.com/Kvan7/Exiled-Exchange-2/issues/380), [EE2#946](https://github.com/Kvan7/Exiled-Exchange-2/issues/946), [EE2#1066](https://github.com/Kvan7/Exiled-Exchange-2/issues/1066), [SK#1151](https://github.com/Sidekick-Poe/Sidekick/issues/1151), [SK#1153](https://github.com/Sidekick-Poe/Sidekick/issues/1153), [SK#1205](https://github.com/Sidekick-Poe/Sidekick/issues/1205).
- PoE2-specific: no.
- In those tools: EE2 done (hover plus key); XT improved its tooltip; APT open.
- Appraiser: **missing**. A listing is reduced to amount, currency and indexed time when fetched (`price.rs`), and a
  panel row shows amount and currency only. The design lists "hover detail" under the overlay, not yet built.

**N9. Tier and mod-level display for the checked item**
- Ask: show each modifier's tier, the game's numbering, and the item level that tier requires.
- Evidence: 11. [EE2#1063](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1063) (2 upvotes), [EE2#630](https://github.com/Kvan7/Exiled-Exchange-2/issues/630), [EE2#385](https://github.com/Kvan7/Exiled-Exchange-2/issues/385), [EE2#355](https://github.com/Kvan7/Exiled-Exchange-2/issues/355), [EE2#356](https://github.com/Kvan7/Exiled-Exchange-2/issues/356), [EE2#357](https://github.com/Kvan7/Exiled-Exchange-2/issues/357), [EE2#270](https://github.com/Kvan7/Exiled-Exchange-2/issues/270), [EE2#474](https://github.com/Kvan7/Exiled-Exchange-2/issues/474), [EE2#414](https://github.com/Kvan7/Exiled-Exchange-2/issues/414),
  [SK#943](https://github.com/Sidekick-Poe/Sidekick/issues/943), [XT#91](https://github.com/maxensas/xiletrade/issues/91).
- PoE2-specific: the numbering dispute is.
- In those tools: EE2 done after several rounds on which numbering to use; Sidekick open ("harder than it looks").
- Appraiser: **have** for tiers (stated or inferred, tier 1 = best since phase 4.1, range in the tooltip);
  **missing** for the required item level of a tier.

**N10. Listing age, repeated sellers and stale prices**
- Ask: show how old listings are; collapse many identical listings; see which results are instant-buyout.
- Evidence: 5. [EE2#286](https://github.com/Kvan7/Exiled-Exchange-2/issues/286) (c12), [EE2#1050](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1050), [EE2#742](https://github.com/Kvan7/Exiled-Exchange-2/discussions/742), [EE2#563](https://github.com/Kvan7/Exiled-Exchange-2/issues/563) (c8), [APT#1147](https://github.com/SnosMe/awakened-poe-trade/discussions/1147).
- In those tools: EE2 marks merchant listings and collapses by account; tracking one's own listings over time was
  declined because it would mean storing data on the user's machine.
- Appraiser: **partial**. Listing age is computed in the core but not shown in the panel; account names are
  dropped by design, so there is no collapsing by seller.

**N11. Copy the trade link instead of opening it**
- Ask: a way to copy the search URL (other browser, other Windows user, sharing).
- Evidence: 4. [EE2#451](https://github.com/Kvan7/Exiled-Exchange-2/issues/451) (c8), [EE2#983](https://github.com/Kvan7/Exiled-Exchange-2/discussions/983) (2 upvotes), [EE2#508](https://github.com/Kvan7/Exiled-Exchange-2/issues/508), [APT#1141](https://github.com/SnosMe/awakened-poe-trade/discussions/1141).
- In those tools: open in EE2 (planned as right-click on the button).
- Appraiser: **missing**. Trade opens the default browser only.

**N12. Price-check history**
- Ask: look back at items checked earlier in the session.
- Evidence: 2. [SK#1305](https://github.com/Sidekick-Poe/Sidekick/issues/1305), [APT#1027](https://github.com/SnosMe/awakened-poe-trade/discussions/1027).
- In those tools: open everywhere.
- Appraiser: **missing** (the log page records events, not items or prices).

### Item coverage

**N13. New and unusual items after a patch**
- Ask: the checker should work on the first days of a league: new bases, new modifier wording, new item classes.
- Evidence: the largest class in every tracker. In the window, by title: about 27 EE2 issues (for example [EE2#1019](https://github.com/Kvan7/Exiled-Exchange-2/issues/1019),
  [EE2#1013](https://github.com/Kvan7/Exiled-Exchange-2/issues/1013), [EE2#980](https://github.com/Kvan7/Exiled-Exchange-2/issues/980), [EE2#975](https://github.com/Kvan7/Exiled-Exchange-2/issues/975), [EE2#974](https://github.com/Kvan7/Exiled-Exchange-2/issues/974), [EE2#954](https://github.com/Kvan7/Exiled-Exchange-2/issues/954), [EE2#920](https://github.com/Kvan7/Exiled-Exchange-2/issues/920), [EE2#896](https://github.com/Kvan7/Exiled-Exchange-2/issues/896), [EE2#836](https://github.com/Kvan7/Exiled-Exchange-2/issues/836), [EE2#828](https://github.com/Kvan7/Exiled-Exchange-2/issues/828), [EE2#824](https://github.com/Kvan7/Exiled-Exchange-2/issues/824), [EE2#809](https://github.com/Kvan7/Exiled-Exchange-2/issues/809)), about 50
  Sidekick issues, 56 of exile-appraiser's 83, and [XT#122](https://github.com/maxensas/xiletrade/issues/122), [XT#113](https://github.com/maxensas/xiletrade/issues/113). Earlier: [EE2#613](https://github.com/Kvan7/Exiled-Exchange-2/issues/613) (c11), [EE2#608](https://github.com/Kvan7/Exiled-Exchange-2/issues/608) (c14), [EE2#311](https://github.com/Kvan7/Exiled-Exchange-2/issues/311)
  (c9), [EE2#585](https://github.com/Kvan7/Exiled-Exchange-2/discussions/585) ("needs faster updates", user uninstalled), [EE2#595](https://github.com/Kvan7/Exiled-Exchange-2/discussions/595) (search without the base while it is unknown).
- PoE2-specific: yes; PoE2 changes its item text and stat list between patches far more than PoE1.
- In those tools: fixed one by one in new releases; EE2 and APT keep a pinned "known upstream bugs" list ([EE2#777](https://github.com/Kvan7/Exiled-Exchange-2/issues/777)).
  Sidekick shows unsupported and fuzzily matched stats with a marker ([SK#996](https://github.com/Sidekick-Poe/Sidekick/issues/996), [SK#997](https://github.com/Sidekick-Poe/Sidekick/issues/997), [SK#1411](https://github.com/Sidekick-Poe/Sidekick/issues/1411)).
- Appraiser: **partial**. Unmatched lines are listed in the panel, the stat list is refreshed from the official
  endpoint at run time, an unknown zh item class falls back to a search without category, and the Report button
  pre-fills an issue. Bases, tiers and uniques come from a PoB-derived pack that needs a regenerate, and an
  unknown English base has no "search by category only" fallback.

**N14. Tablets and waystones**
- Ask: price tablets by rarity, uses remaining and their real modifiers; waystones by tier and the implicit
  totals; presets for map checks.
- Evidence: 20. [EE2#1070](https://github.com/Kvan7/Exiled-Exchange-2/issues/1070), [EE2#1068](https://github.com/Kvan7/Exiled-Exchange-2/issues/1068), [EE2#1067](https://github.com/Kvan7/Exiled-Exchange-2/issues/1067), [EE2#1011](https://github.com/Kvan7/Exiled-Exchange-2/issues/1011), [EE2#941](https://github.com/Kvan7/Exiled-Exchange-2/issues/941), [EE2#936](https://github.com/Kvan7/Exiled-Exchange-2/issues/936) (c5), [EE2#844](https://github.com/Kvan7/Exiled-Exchange-2/issues/844), [EE2#807](https://github.com/Kvan7/Exiled-Exchange-2/issues/807), [EE2#749](https://github.com/Kvan7/Exiled-Exchange-2/issues/749), [EE2#743](https://github.com/Kvan7/Exiled-Exchange-2/issues/743),
  [EE2#1006](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1006), [EE2#1021](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1021), [EE2#666](https://github.com/Kvan7/Exiled-Exchange-2/discussions/666), [EE2#805](https://github.com/Kvan7/Exiled-Exchange-2/discussions/805), [SK#1276](https://github.com/Sidekick-Poe/Sidekick/issues/1276), [SK#1125](https://github.com/Sidekick-Poe/Sidekick/issues/1125) (c4), [SK#972](https://github.com/Sidekick-Poe/Sidekick/issues/972) (r1), [SK#946](https://github.com/Sidekick-Poe/Sidekick/issues/946), [SK#918](https://github.com/Sidekick-Poe/Sidekick/issues/918), [SK#1244](https://github.com/Sidekick-Poe/Sidekick/issues/1244).
- PoE2-specific: yes.
- In those tools: mostly fixed; three tablet bugs open in EE2 as of reading.
- Appraiser: **partial**. Waystones are searched by tier. Tablets have no dedicated handling or fixture.

**N15. Desecrated and unrevealed modifiers**
- Ask: recognise desecrated mods, let the user search them as desecrated or as normal, and show any hidden
  constraint the tool adds for unrevealed mods.
- Evidence: 10. [EE2#608](https://github.com/Kvan7/Exiled-Exchange-2/issues/608) (c14), [EE2#626](https://github.com/Kvan7/Exiled-Exchange-2/issues/626), [EE2#607](https://github.com/Kvan7/Exiled-Exchange-2/issues/607), [EE2#618](https://github.com/Kvan7/Exiled-Exchange-2/issues/618), [EE2#633](https://github.com/Kvan7/Exiled-Exchange-2/issues/633) (c5), [EE2#963](https://github.com/Kvan7/Exiled-Exchange-2/issues/963), [EE2#1060](https://github.com/Kvan7/Exiled-Exchange-2/issues/1060), [EE2#649](https://github.com/Kvan7/Exiled-Exchange-2/discussions/649), [EE2#606](https://github.com/Kvan7/Exiled-Exchange-2/discussions/606),
  [SK#932](https://github.com/Sidekick-Poe/Sidekick/issues/932).
- PoE2-specific: yes.
- In those tools: fixed over several releases; [EE2#1060](https://github.com/Kvan7/Exiled-Exchange-2/issues/1060) (filter applied but not shown) is open.
- Appraiser: **have** for desecrated (mechanism per modifier, fixture); **missing** for unrevealed lines.

**N16. Items linked in chat**
- Ask: price check an item someone linked in chat.
- Evidence: 10. [EE2#900](https://github.com/Kvan7/Exiled-Exchange-2/issues/900) (r3, c8), [EE2#935](https://github.com/Kvan7/Exiled-Exchange-2/issues/935), [EE2#927](https://github.com/Kvan7/Exiled-Exchange-2/issues/927), [EE2#1034](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1034), [EE2#175](https://github.com/Kvan7/Exiled-Exchange-2/issues/175), [EE2#157](https://github.com/Kvan7/Exiled-Exchange-2/issues/157), [APT#1870](https://github.com/SnosMe/awakened-poe-trade/issues/1870), [APT#1877](https://github.com/SnosMe/awakened-poe-trade/issues/1877), [APT#1873](https://github.com/SnosMe/awakened-poe-trade/issues/1873),
  [APT#1910](https://github.com/SnosMe/awakened-poe-trade/issues/1910) (r5).
- PoE2-specific: no; reported for both games in 2026.
- In those tools: upstream. The game gives a reduced text for chat items under advanced copy; EE2 treats it as
  low priority, APT closed as upstream.
- Appraiser: **partial**, untested. Plain copy is the default and its parser accepts plain text; nobody has tried a
  chat-linked item.

**N17. Unidentified items and uniques with variants**
- Evidence: 9. [EE2#975](https://github.com/Kvan7/Exiled-Exchange-2/issues/975), [EE2#824](https://github.com/Kvan7/Exiled-Exchange-2/issues/824), [EE2#809](https://github.com/Kvan7/Exiled-Exchange-2/issues/809), [EE2#669](https://github.com/Kvan7/Exiled-Exchange-2/issues/669) (c5), [EE2#617](https://github.com/Kvan7/Exiled-Exchange-2/issues/617), [EE2#360](https://github.com/Kvan7/Exiled-Exchange-2/issues/360), [APT#1780](https://github.com/SnosMe/awakened-poe-trade/issues/1780), [APT#1947](https://github.com/SnosMe/awakened-poe-trade/issues/1947) (c5), [APT#1939](https://github.com/SnosMe/awakened-poe-trade/issues/1939).
- Appraiser: **have** for unidentified uniques (candidate list, search by name). Unidentified rares and legacy
  variants are not handled.

**N18. poe.ninja coverage and league match**
- Ask: prices for more than currency and uniques (gems by level and quality, special maps), and never the previous
  league's prices.
- Evidence: 16. [EE2#895](https://github.com/Kvan7/Exiled-Exchange-2/issues/895), [EE2#930](https://github.com/Kvan7/Exiled-Exchange-2/issues/930), [EE2#754](https://github.com/Kvan7/Exiled-Exchange-2/issues/754), [EE2#710](https://github.com/Kvan7/Exiled-Exchange-2/issues/710), [EE2#741](https://github.com/Kvan7/Exiled-Exchange-2/issues/741), [SK#1417](https://github.com/Sidekick-Poe/Sidekick/issues/1417), [SK#1413](https://github.com/Sidekick-Poe/Sidekick/issues/1413), [SK#1395](https://github.com/Sidekick-Poe/Sidekick/issues/1395), [SK#1346](https://github.com/Sidekick-Poe/Sidekick/issues/1346), [SK#1241](https://github.com/Sidekick-Poe/Sidekick/issues/1241), [SK#1234](https://github.com/Sidekick-Poe/Sidekick/issues/1234),
  [SK#1088](https://github.com/Sidekick-Poe/Sidekick/issues/1088), [SK#1077](https://github.com/Sidekick-Poe/Sidekick/issues/1077), [SK#1064](https://github.com/Sidekick-Poe/Sidekick/issues/1064), [SK#953](https://github.com/Sidekick-Poe/Sidekick/issues/953), [SK#968](https://github.com/Sidekick-Poe/Sidekick/issues/968).
- In those tools: fixed case by case; Sidekick shows which poe.ninja filters produced a price to give confidence.
- Appraiser: **partial**. Currency and uniques, per configured league, with cache age and a stale label. No gems
  or maps from poe.ninja.

### Platform, languages, extras

**N19. Client languages and regional realms**
- Ask: work with Russian, Korean, Japanese, Spanish, German, French, Traditional Chinese clients; follow the
  Korean realm's new host; detect a wrong language setting.
- Evidence: 28. [EE2#1038](https://github.com/Kvan7/Exiled-Exchange-2/issues/1038), [EE2#1033](https://github.com/Kvan7/Exiled-Exchange-2/issues/1033), [EE2#968](https://github.com/Kvan7/Exiled-Exchange-2/issues/968) (c4), [EE2#929](https://github.com/Kvan7/Exiled-Exchange-2/issues/929), [EE2#924](https://github.com/Kvan7/Exiled-Exchange-2/issues/924), [EE2#790](https://github.com/Kvan7/Exiled-Exchange-2/issues/790), [EE2#775](https://github.com/Kvan7/Exiled-Exchange-2/issues/775), [EE2#771](https://github.com/Kvan7/Exiled-Exchange-2/issues/771), [EE2#811](https://github.com/Kvan7/Exiled-Exchange-2/issues/811), [EE2#677](https://github.com/Kvan7/Exiled-Exchange-2/issues/677)
  (r3), [EE2#659](https://github.com/Kvan7/Exiled-Exchange-2/issues/659) (c10), [EE2#603](https://github.com/Kvan7/Exiled-Exchange-2/issues/603) (c15), [EE2#446](https://github.com/Kvan7/Exiled-Exchange-2/issues/446) (c13), [EE2#447](https://github.com/Kvan7/Exiled-Exchange-2/issues/447) (c11), [EE2#437](https://github.com/Kvan7/Exiled-Exchange-2/issues/437), [EE2#972](https://github.com/Kvan7/Exiled-Exchange-2/issues/972), [EE2#931](https://github.com/Kvan7/Exiled-Exchange-2/issues/931), [APT#1869](https://github.com/SnosMe/awakened-poe-trade/issues/1869) (c5),
  [APT#1863](https://github.com/SnosMe/awakened-poe-trade/issues/1863) (c5), [APT#1867](https://github.com/SnosMe/awakened-poe-trade/issues/1867), [APT#1766](https://github.com/SnosMe/awakened-poe-trade/issues/1766), [APT#1826](https://github.com/SnosMe/awakened-poe-trade/discussions/1826), [SK#1167](https://github.com/Sidekick-Poe/Sidekick/issues/1167), [SK#1147](https://github.com/Sidekick-Poe/Sidekick/issues/1147), [SK#1141](https://github.com/Sidekick-Poe/Sidekick/issues/1141), [SK#995](https://github.com/Sidekick-Poe/Sidekick/issues/995), [SK#994](https://github.com/Sidekick-Poe/Sidekick/issues/994), [XT#114](https://github.com/maxensas/xiletrade/issues/114) (r2).
- PoE2-specific: no.
- In those tools: EE2 supports several languages and regresses often; Sidekick added Thai and Traditional Chinese
  and an "English trade site" option; XT treats every-language support as a core goal.
- Appraiser: **partial**. English and Traditional Chinese, with the language detected from the text rather than
  set by hand (which removes the [EE2#931](https://github.com/Kvan7/Exiled-Exchange-2/issues/931) class). No other language; no Korean or Japanese realm.

**N20. Stash-tab scrolling and chat-command hotkeys**
- Evidence: 13. [EE2#934](https://github.com/Kvan7/Exiled-Exchange-2/issues/934), [EE2#579](https://github.com/Kvan7/Exiled-Exchange-2/issues/579), [EE2#901](https://github.com/Kvan7/Exiled-Exchange-2/discussions/901) (2 upvotes), [EE2#417](https://github.com/Kvan7/Exiled-Exchange-2/issues/417) (c7), [EE2#899](https://github.com/Kvan7/Exiled-Exchange-2/issues/899), [EE2#1023](https://github.com/Kvan7/Exiled-Exchange-2/issues/1023), [EE2#276](https://github.com/Kvan7/Exiled-Exchange-2/issues/276), [EE2#367](https://github.com/Kvan7/Exiled-Exchange-2/issues/367) (c5),
  [EE2#229](https://github.com/Kvan7/Exiled-Exchange-2/issues/229), [APT#1954](https://github.com/SnosMe/awakened-poe-trade/issues/1954), [APT#1862](https://github.com/SnosMe/awakened-poe-trade/issues/1862), [APT#1791](https://github.com/SnosMe/awakened-poe-trade/issues/1791), [APT#1759](https://github.com/SnosMe/awakened-poe-trade/issues/1759).
- Notable details: commands break when the game's chat key is rebound ([EE2#899](https://github.com/Kvan7/Exiled-Exchange-2/issues/899)); the hotkey types a stray
  character when a text field has focus ([EE2#989](https://github.com/Kvan7/Exiled-Exchange-2/discussions/989)); wrap-around at the last tab is disliked ([EE2#901](https://github.com/Kvan7/Exiled-Exchange-2/discussions/901)).
- Appraiser: **missing** (planned as phase 5).

**N21. Small conveniences**
- Start with Windows ([EE2#868](https://github.com/Kvan7/Exiled-Exchange-2/discussions/868)); a really portable build with settings beside the executable ([EE2#829](https://github.com/Kvan7/Exiled-Exchange-2/discussions/829)); a network
  proxy setting ([EE2#682](https://github.com/Kvan7/Exiled-Exchange-2/discussions/682), 2 upvotes; from a country where Cloudflare is throttled); theming ([EE2#1074](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1074),
  [EE2#992](https://github.com/Kvan7/Exiled-Exchange-2/discussions/992)); an exchange-rate widget ([EE2#830](https://github.com/Kvan7/Exiled-Exchange-2/discussions/830)); a structured local output for other programs ([EE2#1035](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1035),
  [EE2#1076](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1076), [SK#1416](https://github.com/Sidekick-Poe/Sidekick/discussions/1416)).
- Appraiser: themes, accent, font size and background **have**; the floating menu shows the divine rate (**have**);
  the CLI prints JSON (`--json`), which answers the local-output ask (**have**, undocumented as such); autostart,
  portable settings and a proxy setting **missing**.

## (c) Recurring failure modes, and how those tools handled them

| # | Failure | Evidence | How the tools handled it | Appraiser today |
|---|---|---|---|---|
| F1 | **Trade site changes its response or its stat wording in a patch; every check fails until a release.** | [EE2#976](https://github.com/Kvan7/Exiled-Exchange-2/issues/976) (r3, c10; all lookups failed after 0.5.3, maintainer's note got 15 reactions), [EE2#997](https://github.com/Kvan7/Exiled-Exchange-2/issues/997) (c14), [SK#1143](https://github.com/Sidekick-Poe/Sidekick/issues/1143), [SK#1145](https://github.com/Sidekick-Poe/Sidekick/issues/1145), [SK#1146](https://github.com/Sidekick-Poe/Sidekick/issues/1146), [SK#1175](https://github.com/Sidekick-Poe/Sidekick/issues/1175), [SK#1128](https://github.com/Sidekick-Poe/Sidekick/issues/1128), [XT#106](https://github.com/maxensas/xiletrade/issues/106), [APT#1925](https://github.com/SnosMe/awakened-poe-trade/issues/1925) (r8, c20; a regression in the tool's own release) | Hotfix releases within hours to days; auto-update delivers them. | Partial. Decoding failures surface as an error; stat list refreshes at run time. No auto-update, so a fix means a new build. Tolerant decoding of unknown fields should be a gate. |
| F2 | **"Failed to load leagues"** at start; tool unusable. | [EE2#910](https://github.com/Kvan7/Exiled-Exchange-2/issues/910) (c35, reopened), [EE2#911](https://github.com/Kvan7/Exiled-Exchange-2/issues/911), [EE2#1024](https://github.com/Kvan7/Exiled-Exchange-2/issues/1024), [EE2#897](https://github.com/Kvan7/Exiled-Exchange-2/issues/897), [EE2#569](https://github.com/Kvan7/Exiled-Exchange-2/issues/569), [APT#1840](https://github.com/SnosMe/awakened-poe-trade/issues/1840) (c27), [APT#1773](https://github.com/SnosMe/awakened-poe-trade/issues/1773), [APT#1761](https://github.com/SnosMe/awakened-poe-trade/issues/1761), [SK#966](https://github.com/Sidekick-Poe/Sidekick/issues/966), [SK#1015](https://github.com/Sidekick-Poe/Sidekick/issues/1015) | Causes were mixed: a Cloudflare challenge on the leagues call, the tool asking the PoE1 endpoint for PoE2, an empty result, ISP-level blocks. EE2 fixed the endpoint; both tell users to press Browser and Retry, which showed raw JSON over the game. | Have. League is a setting with a manual Refresh; no request without a league (B1); a configured league survives a failed refresh (B8). |
| F3 | **Cloudflare challenge, block page, VPN or ISP block.** HTML arrives where JSON was expected. | [EE2#1025](https://github.com/Kvan7/Exiled-Exchange-2/issues/1025), [EE2#1028](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1028), [EE2#89](https://github.com/Kvan7/Exiled-Exchange-2/issues/89) (c13), [EE2#894](https://github.com/Kvan7/Exiled-Exchange-2/issues/894), [EE2#646](https://github.com/Kvan7/Exiled-Exchange-2/issues/646), [EE2#330](https://github.com/Kvan7/Exiled-Exchange-2/issues/330), [EE2#470](https://github.com/Kvan7/Exiled-Exchange-2/issues/470), [APT#1961](https://github.com/SnosMe/awakened-poe-trade/issues/1961) (c14, open), [APT#1977](https://github.com/SnosMe/awakened-poe-trade/issues/1977), [APT#1924](https://github.com/SnosMe/awakened-poe-trade/issues/1924), [APT#1804](https://github.com/SnosMe/awakened-poe-trade/issues/1804), [APT#1718](https://github.com/SnosMe/awakened-poe-trade/discussions/1718), [SK#1089](https://github.com/Sidekick-Poe/Sidekick/issues/1089), [SK#939](https://github.com/Sidekick-Poe/Sidekick/issues/939), [SK#927](https://github.com/Sidekick-Poe/Sidekick/issues/927), [EA#45](https://github.com/Hsiung-Shao/exile-appraiser/issues/45) | Embedded browser window to solve the captcha or log in, reusing its cookies; "turn the VPN off"; "get a new IP". APT's maintainer cannot reproduce without meeting a captcha. Users report the captcha not appearing in the embedded window at all. | Have, by refusing: challenge and block are separate states with the browser link, never retried or bypassed. No embedded browser, by owner decision; when the site challenges API clients, only the link remains. |
| F4 | **The tool's own relay is a single point of failure.** EE2 serves poe.ninja data from its own Cloudflare bucket; where that host is blocked or reset, currency prices vanish and error dialogs interrupt the game. | [EE2#1020](https://github.com/Kvan7/Exiled-Exchange-2/issues/1020) (c6), [EE2#988](https://github.com/Kvan7/Exiled-Exchange-2/issues/988) (c5), [EE2#779](https://github.com/Kvan7/Exiled-Exchange-2/issues/779) (c35, reopened) | Open. Maintainer will not disable certificate checks; asked poe.ninja for a dense endpoint. | Have. poe.ninja is called directly, lazily, with a 30-minute disk cache and a stale copy for 24 hours; no project-run server exists. |
| F5 | **Rate limits and long lockouts.** Users report 30-minute and 6-hour blocks after ordinary use. | [APT#1968](https://github.com/SnosMe/awakened-poe-trade/issues/1968) (c5), [APT#1779](https://github.com/SnosMe/awakened-poe-trade/issues/1779), [EE2#502](https://github.com/Kvan7/Exiled-Exchange-2/issues/502) (c6), [APT#1414](https://github.com/SnosMe/awakened-poe-trade/discussions/1414), [XT#132](https://github.com/maxensas/xiletrade/issues/132) | "Limits are set by GGG"; the limit is per IP and shared with the user's browser tabs and with everyone behind the same NAT. EE2 shows a limiter box that turns red. Logging in raises limits. | Have. Header-driven limiter with a margin for the browser, state shared between CLI and tray, countdown in the panel, searches only on Search, 5-minute result reuse. |
| F6 | **"Query is too complex"** for anonymous clients on items with many filters. | [EE2#101](https://github.com/Kvan7/Exiled-Exchange-2/issues/101) (c23), [EE2#165](https://github.com/Kvan7/Exiled-Exchange-2/issues/165), [EE2#333](https://github.com/Kvan7/Exiled-Exchange-2/issues/333), [EE2#344](https://github.com/Kvan7/Exiled-Exchange-2/issues/344), [EA#86](https://github.com/Hsiung-Shao/exile-appraiser/issues/86), [EA#63](https://github.com/Hsiung-Shao/exile-appraiser/issues/63), [EA#48](https://github.com/Hsiung-Shao/exile-appraiser/issues/48) | EE2 added an explanatory note and moved resistances into pseudo totals; logging in raises the limit. | Partial. Pseudo totals reduce the filter count. The error is not recognised: it would show as an invalid request and count toward the invalid-request stop. |
| F7 | **Hotkey pressed, nothing happens.** Keys swallowed by another program, game running as administrator, a system hotkey on the copy chord (Copilot), non-QWERTY layouts, IME, controller mode. | [EE2#338](https://github.com/Kvan7/Exiled-Exchange-2/issues/338) (c21), [EE2#432](https://github.com/Kvan7/Exiled-Exchange-2/issues/432) (c13), [EE2#1026](https://github.com/Kvan7/Exiled-Exchange-2/issues/1026), [EE2#1030](https://github.com/Kvan7/Exiled-Exchange-2/issues/1030), [EE2#1022](https://github.com/Kvan7/Exiled-Exchange-2/issues/1022) (crash on a Dvorak layout), [EE2#703](https://github.com/Kvan7/Exiled-Exchange-2/issues/703), [EE2#218](https://github.com/Kvan7/Exiled-Exchange-2/issues/218), [EE2#190](https://github.com/Kvan7/Exiled-Exchange-2/issues/190), [EE2#906](https://github.com/Kvan7/Exiled-Exchange-2/discussions/906), [EE2#898](https://github.com/Kvan7/Exiled-Exchange-2/discussions/898), [APT#1792](https://github.com/SnosMe/awakened-poe-trade/issues/1792), [APT#1913](https://github.com/SnosMe/awakened-poe-trade/issues/1913), [XT#84](https://github.com/maxensas/xiletrade/issues/84) (c11), [XT#86](https://github.com/maxensas/xiletrade/issues/86) (c6), [XT#114](https://github.com/maxensas/xiletrade/issues/114) | A "nothing happens" help page; ask for logs; XT explained Windows privilege isolation and changed which Ctrl key it sends for Korean IME. Mostly unresolved per user. | Partial. Hotkeys are registered only while the game is in front; reserved chords refused; game-key chords warned; a blocked key send has its own message (B6). Not verified on Windows: layouts, IME, Copilot-style collisions. |
| F8 | **The game's tooltip stays stuck on screen** after a check, when the copy chord includes Alt. | [EE2#124](https://github.com/Kvan7/Exiled-Exchange-2/issues/124) (c24), [EE2#153](https://github.com/Kvan7/Exiled-Exchange-2/issues/153), [EE2#152](https://github.com/Kvan7/Exiled-Exchange-2/issues/152), [APT#1865](https://github.com/SnosMe/awakened-poe-trade/issues/1865) (r3, c7), [APT#1910](https://github.com/SnosMe/awakened-poe-trade/issues/1910) (r5, c9, open) | EE2 added a short delay before releasing keys; APT closed the same report as fixed; still fragile after game patches. | Unverified. The key plan sends the whole chord in one batch and the panel never takes focus. Plain copy (no Alt) is the default, which avoids it; advanced copy needs a Windows check. |
| F9 | **First check shows the previous item, or the hotkey needs two presses** (clipboard read too early). | [EE2#926](https://github.com/Kvan7/Exiled-Exchange-2/issues/926) (c14), [EE2#752](https://github.com/Kvan7/Exiled-Exchange-2/issues/752), [XT#84](https://github.com/maxensas/xiletrade/issues/84), [XT#86](https://github.com/maxensas/xiletrade/issues/86), [APT#1790](https://github.com/SnosMe/awakened-poe-trade/issues/1790), [APT#1760](https://github.com/SnosMe/awakened-poe-trade/issues/1760) | Timing tweaks; XT switched clipboard APIs and back. | Have. Capture waits for the clipboard to change (up to 300 ms), reads once, restores the previous text. |
| F10 | **Overlay costs frames or breaks G-Sync, FreeSync, HDR capture, Reflex.** | [EE2#571](https://github.com/Kvan7/Exiled-Exchange-2/issues/571) (c12), [EE2#1055](https://github.com/Kvan7/Exiled-Exchange-2/issues/1055), [EE2#1047](https://github.com/Kvan7/Exiled-Exchange-2/issues/1047), [EE2#636](https://github.com/Kvan7/Exiled-Exchange-2/issues/636), [EE2#855](https://github.com/Kvan7/Exiled-Exchange-2/issues/855), [EE2#526](https://github.com/Kvan7/Exiled-Exchange-2/issues/526), [EE2#479](https://github.com/Kvan7/Exiled-Exchange-2/issues/479), [EE2#467](https://github.com/Kvan7/Exiled-Exchange-2/issues/467), [EE2#381](https://github.com/Kvan7/Exiled-Exchange-2/issues/381), [EE2#127](https://github.com/Kvan7/Exiled-Exchange-2/issues/127), [EE2#1045](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1045), [APT#1941](https://github.com/SnosMe/awakened-poe-trade/issues/1941), [APT#1936](https://github.com/SnosMe/awakened-poe-trade/issues/1936), [APT#1772](https://github.com/SnosMe/awakened-poe-trade/issues/1772) (r1), [APT#1832](https://github.com/SnosMe/awakened-poe-trade/issues/1832), [APT#1785](https://github.com/SnosMe/awakened-poe-trade/issues/1785), [APT#1481](https://github.com/SnosMe/awakened-poe-trade/discussions/1481) (5 upvotes) | Declared architectural: both tools keep a full-screen transparent window over the game. Workarounds are windowed mode or running without the overlay. | Have by design, unverified. The panel is a small window created on demand, not a permanent full-screen layer. The floating menu is a permanent topmost window and needs the same check. |
| F11 | **Installer does not start; antivirus flags the binary.** | [EE2#575](https://github.com/Kvan7/Exiled-Exchange-2/issues/575) (c35, open), [EE2#1048](https://github.com/Kvan7/Exiled-Exchange-2/issues/1048), [EE2#525](https://github.com/Kvan7/Exiled-Exchange-2/issues/525), [EE2#516](https://github.com/Kvan7/Exiled-Exchange-2/issues/516), [EE2#425](https://github.com/Kvan7/Exiled-Exchange-2/issues/425), [EE2#638](https://github.com/Kvan7/Exiled-Exchange-2/issues/638), [EE2#138](https://github.com/Kvan7/Exiled-Exchange-2/issues/138), [APT#1789](https://github.com/SnosMe/awakened-poe-trade/issues/1789) (r3), [APT#1784](https://github.com/SnosMe/awakened-poe-trade/issues/1784), [APT#1296](https://github.com/SnosMe/awakened-poe-trade/discussions/1296), [SK#1246](https://github.com/Sidekick-Poe/Sidekick/issues/1246), [SK#487](https://github.com/Sidekick-Poe/Sidekick/discussions/487), [SK#372](https://github.com/Sidekick-Poe/Sidekick/discussions/372) | "False positive, build it yourself"; Sidekick explains it is unsigned. A Windows 8 compatibility flag is the installer workaround. The portable build is what works. | Missing. No release exists yet; the design plans attested builds, no installer requirement, optional signing. |
| F12 | **Self-update fails or nags.** | [SK#1207](https://github.com/Sidekick-Poe/Sidekick/issues/1207), [SK#924](https://github.com/Sidekick-Poe/Sidekick/issues/924), [SK#1089](https://github.com/Sidekick-Poe/Sidekick/issues/1089), [SK#483](https://github.com/Sidekick-Poe/Sidekick/discussions/483), [EE2#685](https://github.com/Kvan7/Exiled-Exchange-2/issues/685), [EE2#578](https://github.com/Kvan7/Exiled-Exchange-2/issues/578), [APT#1726](https://github.com/SnosMe/awakened-poe-trade/discussions/1726) | Manual reinstall to get the fixed updater. | Not applicable: no auto-update by design. The cost is F1. |
| F13 | **Wrong or regressed localisation**; a non-English client breaks after an update. | See N19; [EE2#1038](https://github.com/Kvan7/Exiled-Exchange-2/issues/1038) (black overlay in two languages after one release) | Fixed per language per release. | Partial; two languages, detected from the text. |
| F14 | **Error pop-ups that take focus from the game.** | [EE2#779](https://github.com/Kvan7/Exiled-Exchange-2/issues/779) (c35), [APT#1926](https://github.com/SnosMe/awakened-poe-trade/issues/1926), [APT#1794](https://github.com/SnosMe/awakened-poe-trade/issues/1794), [APT#1847](https://github.com/SnosMe/awakened-poe-trade/issues/1847) | Open. | Have. Errors are panel states and log lines; no modal dialogs. |
| F15 | **Game-side changes to what Ctrl+C returns** (controller mode, chat items, charm and gem slots). | [EE2#471](https://github.com/Kvan7/Exiled-Exchange-2/issues/471) (c9), [EE2#452](https://github.com/Kvan7/Exiled-Exchange-2/issues/452) (c9), [EE2#867](https://github.com/Kvan7/Exiled-Exchange-2/issues/867), [EE2#900](https://github.com/Kvan7/Exiled-Exchange-2/issues/900), [APT#1912](https://github.com/SnosMe/awakened-poe-trade/issues/1912) (c7) | Reported upstream to GGG; tracked in a pinned list. | Unverified. |

## (d) Ranked backlog for appraiser

Weighting: demand evidence above, then fit to appraiser's constraints (Windows only; anonymous trade API plus
poe.ninja; no login, cookies or embedded browser; no timer-driven screen reading; clean-room code; no auto-update).
Counts are distinct issues and discussions cited in sections (b) and (c).

| Rank | Item | Kind | Evidence | Why here |
|---|---|---|---|---|
| 1 | **Rarity-aware search for magic and normal items** (N3): send `magic` or `normal` for those items, add item level for bases, and a rarity control in the panel. | fix | 15 | Current behaviour gives a wrong price for a common PoE2 case. Core change is one filter. |
| 2 | **Recognise "Query is too complex"** (F6): its own panel state, not counted as an invalid request, with advice to untick filters or use totals. | fix | 7 (one with 23 comments) | Anonymous-only makes appraiser hit this limit more than tools with login. Risk of tripping its own 4xx stop. |
| 3 | **Listing-type switch in the panel, and a hint when Instant Buyout finds nothing** (N1). | small feature | 12 (top one r20, c23) | The most-reacted request of the last year. Default and persistence already exist. |
| 4 | **Buyout-currency filter** (N2): exalted or divine only (or exclude off-currencies), remembered. | small feature | 13 | Directly addresses price fixing in odd currencies; one request field plus a control. |
| 5 | **Patch-day degradation** (N13, F1): category-only search when a base is unknown, tolerant response decoding as a gate, pack date and "data may be outdated" note in the panel, documented regenerate step. | fix and small feature | 130+ parser reports across four trackers; [EE2#976](https://github.com/Kvan7/Exiled-Exchange-2/issues/976), [EE2#585](https://github.com/Kvan7/Exiled-Exchange-2/discussions/585), [EE2#595](https://github.com/Kvan7/Exiled-Exchange-2/discussions/595) | The largest class by far. Appraiser has no auto-update, so it must fail soft. |
| 6 | **Property, item-level, corrupted and quality filters in the panel**, with an item-level cap per base (N5, N6). | small feature | 7 + 26 | Core and CLI already build these; the panel does not offer them. |
| 7 | **Listing detail on hover**: mods, tiers, corruption, sockets and listing age from the fetch response already received (N8, N10). | small feature | 10 + 5 | No extra requests. Needs the fetch reduction to keep item fields (still no account data). |
| 8 | **Hotkey and copy robustness check on Windows** (F7, F8, F9, F15): keyboard layouts, IME, a system hotkey on Ctrl+Alt+C, stuck tooltip with advanced copy, chat-linked items, a "nothing happened" diagnostic line. | fix (verification first) | 15 + 5 + 10 | The most common support thread in every tracker; appraiser's Windows layer is the least tested part. |
| 9 | **Overlay cost check** (F10): confirm no frame-rate, VRR or HDR effect from the panel and the floating menu; document window mode as the fallback. | fix (verification) | 17 | A design advantage only if measured. |
| 10 | **Select all / clear all** (N4). | small feature | 5 | Cheap; asked in three trackers. |
| 11 | **Trustworthy distribution** (F11, F12): portable archive, checksums and attestations, signing if available, no installer needed; pull phase 8 forward. | large feature | 13 + 7 | Install and antivirus threads are long and unresolved elsewhere. |
| 12 | **Tablets and waystones** (N14): rarity, uses remaining, implicit totals, fixtures. | small feature | 20 | PoE2 endgame items; currently tier only. |
| 13 | **Copy trade link** (N11). | small feature | 4 | Very cheap; needs one closed-set action, link still built in Rust. |
| 14 | **Unrevealed desecrated lines and visible hidden constraints** (N15); **required item level per tier** (N9). | small feature | 10 + 11 | PoE2-specific correctness; every constraint sent must be shown. |
| 15 | **More client languages** (N19): Korean and Russian first by issue volume; Korean realm host. | large feature | 28 | High demand elsewhere, but the owner's focus is intl and TW; data refresh per language already has a pattern (zh). |

Next in line: exact/tolerance switch per check (N7, 13); stash scrolling and chat commands, already phase 5 (N20,
13), with the chat-key and stray-character lessons; poe.ninja prices for gems (N18, 16); session history of checks
(N12, 2); autostart and a proxy setting (N21).

Out of scope, with the reason:

| Request | Evidence | Reason |
|---|---|---|
| Linux, Wayland, Steam Deck, macOS, Docker | 44 issues by title in the window; the longest threads ([APT#1647](https://github.com/SnosMe/awakened-poe-trade/issues/1647) c63, [EE2#673](https://github.com/Kvan7/Exiled-Exchange-2/issues/673) c40) | Windows only (owner decision). |
| Logging in for higher limits, private leagues, session-cookie paste, embedded captcha browser | [EE2#832](https://github.com/Kvan7/Exiled-Exchange-2/issues/832), [EE2#852](https://github.com/Kvan7/Exiled-Exchange-2/issues/852), [APT#1758](https://github.com/SnosMe/awakened-poe-trade/issues/1758), [EE2#887](https://github.com/Kvan7/Exiled-Exchange-2/discussions/887), [SK#1165](https://github.com/Sidekick-Poe/Sidekick/issues/1165) | Anonymous only; no cookies (owner decision). |
| Controller-mode price checks | [EE2#957](https://github.com/Kvan7/Exiled-Exchange-2/issues/957), [EE2#872](https://github.com/Kvan7/Exiled-Exchange-2/issues/872), [EE2#452](https://github.com/Kvan7/Exiled-Exchange-2/issues/452), [EE2#471](https://github.com/Kvan7/Exiled-Exchange-2/issues/471), [EE2#661](https://github.com/Kvan7/Exiled-Exchange-2/discussions/661), [SK#824](https://github.com/Sidekick-Poe/Sidekick/discussions/824) | The game returns different text in controller mode; upstream. Revisit if GGG changes it. |
| Scanning a whole inventory or stash for valuable items | [EE2#1012](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1012) | Many game actions from one key press; against the one-action macro rule. |
| Trade-whisper alerts with invite buttons | [SK#513](https://github.com/Sidekick-Poe/Sidekick/discussions/513) | Reacting to log changes is automated triggering under GGG's policy. |
| Runeshape pricing by continuous screen reading | [EE2#1059](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1059) | Only the hotkey-triggered form planned for phase 6 fits the policy. |
| GeForce Now | [EE2#133](https://github.com/Kvan7/Exiled-Exchange-2/issues/133), [APT#1387](https://github.com/SnosMe/awakened-poe-trade/discussions/1387) | No local game window or clipboard. |
| Tracking how long one's own listings have been up | [EE2#286](https://github.com/Kvan7/Exiled-Exchange-2/issues/286) | Needs account identity; appraiser drops account fields. |

## (e) What users dislike or distrust: design warnings

1. **Silent constraints.** The most irritated reports are about filters the tool adds or changes without showing
   them: an unrevealed-mod count sent but never displayed ([EE2#1060](https://github.com/Kvan7/Exiled-Exchange-2/issues/1060)), remembered runes added to every search
   ([EE2#1053](https://github.com/Kvan7/Exiled-Exchange-2/issues/1053), [EE2#1054](https://github.com/Kvan7/Exiled-Exchange-2/issues/1054)), the listing type flipping back ([EE2#914](https://github.com/Kvan7/Exiled-Exchange-2/issues/914)), a currency setting ignored for some item kinds
   ([APT#1971](https://github.com/SnosMe/awakened-poe-trade/issues/1971)). Rule for appraiser: everything in the request is visible in the panel and reproducible from it.
2. **Credentials in an embedded browser.** A user asked for a way to get login limits without typing credentials
   into the tool's captive browser ([EE2#887](https://github.com/Kvan7/Exiled-Exchange-2/discussions/887)). Appraiser's no-login stance avoids the question; keep it visible in
   the README.
3. **Unsigned binaries and installers.** Defender detections and installers that never open recur in three
   trackers ([EE2#138](https://github.com/Kvan7/Exiled-Exchange-2/issues/138), [EE2#575](https://github.com/Kvan7/Exiled-Exchange-2/issues/575), [APT#1789](https://github.com/SnosMe/awakened-poe-trade/issues/1789), [SK#1246](https://github.com/Sidekick-Poe/Sidekick/issues/1246), [SK#487](https://github.com/Sidekick-Poe/Sidekick/discussions/487)). "Build it yourself" is the usual answer and does not
   reassure. Checksums, attestations and a portable archive are the minimum.
4. **Updaters.** Complaints are about nagging on every start ([SK#483](https://github.com/Sidekick-Poe/Sidekick/discussions/483)), an updater that could not update itself
   ([SK#1207](https://github.com/Sidekick-Poe/Sidekick/issues/1207)), updates resetting settings ([EE2#578](https://github.com/Kvan7/Exiled-Exchange-2/issues/578)), and a no-update flag that did not work ([APT#1726](https://github.com/SnosMe/awakened-poe-trade/discussions/1726)). Nobody in
   the material read asks for auto-update to be removed, and slow fixes after a patch cost users ([EE2#585](https://github.com/Kvan7/Exiled-Exchange-2/discussions/585)). No
   auto-update is defensible only with fast, easy manual updates and run-time data refresh.
5. **Dependence on the tool author's server.** EE2's relay host being unreachable broke prices for whole countries
   ([EE2#1020](https://github.com/Kvan7/Exiled-Exchange-2/issues/1020), [EE2#988](https://github.com/Kvan7/Exiled-Exchange-2/issues/988), [EE2#779](https://github.com/Kvan7/Exiled-Exchange-2/issues/779)). Appraiser should never need a project-run endpoint.
6. **Policy doubt.** Users ask whether screen reading breaks GGG's rules ([EE2#135](https://github.com/Kvan7/Exiled-Exchange-2/issues/135), c8) and whether GGG has approved
   anonymous use of the trade endpoints ([EE2#1076](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1076), [SK#1416](https://github.com/Sidekick-Poe/Sidekick/discussions/1416)). No tool has a confirmation. Appraiser's documented
   risk table and "no timer screen reads" rule answer the first; the second stays an accepted risk and should be
   stated plainly.
7. **Wasting the shared rate limit.** The old 18-reaction request to never search automatically ([APT#314](https://github.com/SnosMe/awakened-poe-trade/issues/314)) and the
   request to avoid a second search for offline results ([APT#1414](https://github.com/SnosMe/awakened-poe-trade/discussions/1414)) show users know the limit is shared with
   their browser. Keep searches manual for rares.
8. **Interruptions.** Modal error dialogs over the game ([EE2#779](https://github.com/Kvan7/Exiled-Exchange-2/issues/779)), a system sound on every hotkey press
   ([EE2#918](https://github.com/Kvan7/Exiled-Exchange-2/discussions/918), [EE2#481](https://github.com/Kvan7/Exiled-Exchange-2/issues/481)), stray characters typed into chat ([EE2#989](https://github.com/Kvan7/Exiled-Exchange-2/discussions/989)), the game minimising when the overlay opens
   ([EE2#1002](https://github.com/Kvan7/Exiled-Exchange-2/discussions/1002), [EE2#705](https://github.com/Kvan7/Exiled-Exchange-2/issues/705), [EE2#622](https://github.com/Kvan7/Exiled-Exchange-2/issues/622)). The tool should never take focus or make noise unasked.
9. **Performance cost of an always-present overlay** (F10). Users will give up variable refresh rate or the tool,
   and resent the choice.
10. **Requiring administrator rights** ([EE2#218](https://github.com/Kvan7/Exiled-Exchange-2/issues/218), [EE2#703](https://github.com/Kvan7/Exiled-Exchange-2/issues/703)). Appraiser should run unelevated and say clearly when the
    game's elevation blocks it, which B6 does.
11. **Storing data about the user.** One maintainer refuses to write anything beyond settings to disk ([EE2#286](https://github.com/Kvan7/Exiled-Exchange-2/issues/286)),
    and bug-report flows routinely paste full item text and config files in public. Appraiser's Report button
    already strips account-like keys; a history feature (N12) should be local, bounded and clearable.
12. **Stale prices shown with confidence** ([EE2#895](https://github.com/Kvan7/Exiled-Exchange-2/issues/895), [SK#953](https://github.com/Sidekick-Poe/Sidekick/issues/953)). Always show the source and age of a price.
