# Appraiser: "I have" holdings pricing on the same key (registered 2026-12-07, before implementation)

Why: owner request 2026-12-07, after the Remnant list read correctly in game (0.3.2 draft): "make Ctrl+F4 also price
我擁有的". Builds on docs/research/2026-12-05-appraiser-remnant-pricing.md (its binding review edits stay in force
unless this file says otherwise).

## Facts (owner's three screenshots, zh-TW client, 2560×1440 windowed; private, never committed)
- The panel titled 「我擁有的」 is the item picker of the currency exchange with the 「已擁有」 filter on the left. It
  sits in the **centre** of the window (about x 22%–56%, y 10%–85%), not at the left.
- Content: section headers centred over the grid (通貨, 工匠的通貨, 通貨碎片, 品質通貨, 鑑定通貨, 液態情感, 徵兆,
  最後通牒碎片, 符文, 高階符文, 靈魂核心, 未切割的技能寶石, 維里西姆, 合金 …), then a **three-column grid** of cells.
  Each cell has an icon, a **small quantity printed over the icon's top-left corner** (1 to 4 digits, e.g. 56, 1779),
  and the name to the right of the icon in larger text.
- Names can wrap onto a second line inside the cell (赫絲緹菈女士的寒冬 / 符文; 流浪女巫艾珊德菈的 / 智慧符文;
  未切割的技能寶石 / （等級 19）).
- The list scrolls: one screen shows about 25–30 cells; the owner's holdings take three screens.
- Item kinds seen: Currency, Verisium (維里西姆 itself and the alloys), Essences/Delirium (液態情感), Ritual omens
  (徵兆), Ultimatum fragments (最後通牒碎片), Abyss bones (保存良好的顎骨 …), Runes, Soul cores, uncut gems with a
  level, Breach/other splinters. Several poe.ninja exchange types on one screen.
- Elsewhere on screen: the inventory (stack numbers without names), map labels, the gold counter. These carry no
  `name + quantity` cell pairing.
- The English client's title is not confirmed (likely "I have"; owner check D5).

## Behaviour
- **Same key** (`reward_hotkey`, Ctrl+F4), same single capture per press, same blanking of our own windows, same
  OCR language, same lists, same poe.ninja path. **One** OCR read per press over the **whole client area** (prepared:
  greyscale, upscaled when small, scaled down to fit `MaxImageDimension`); no second read, no retry.
- **Which panel**: the Remnant parser runs first on the lines in the left 40% (unchanged); if it finds at least one
  `Nx name` row the result is a Remnant list exactly as today. Otherwise the holdings parser runs on all lines. If both
  find nothing: the existing "no list found" line, reworded to name both panels.
- **Holdings parser** (pure Rust, word boxes from the OCR):
  1. The OCR wrapper also returns each line's words with their boxes (today only the line box is kept).
  2. A **quantity** is a word of 1–5 digits (confusables l/I/|→1, O/o→0 as in the Remnant parser) that is not itself
     part of a name.
  3. A **name** is a line (or the remainder of a line after a leading quantity word) that matches the static list
     exactly after `clean_name` and `NAME_CONFUSABLES`; when it does not match, the line directly below with the same
     left edge (± 0.5 line height) and no quantity of its own is joined to it and tried once more (wrap).
  4. Pair: each matched name takes the nearest unused quantity word whose box lies **left** of the name's left edge by
     at most 3 × the name's line height and whose vertical centre lies between the name's top − 1 line height and the
     name's vertical centre (the number sits at the icon's top-left, slightly above the name). A matched name with no
     quantity → quantity unknown, shown as "1?" and not priced into the total (never guessed).
  5. Headers and other text carry no quantity and match nothing that pairs, so they drop out. A quantity with no name
     beside it (inventory stacks) is ignored.
  6. Unmatched cells: a line with a paired quantity whose text matches nothing is a "not recognised" row with its raw
     text (as for Remnant).
  7. Order: by row (y), then column (x).
- **Accumulate across presses** (D4): while the holdings bubble from the previous press is still open, a new press
  merges: the same item id keeps the **latest** quantity (scrolling back over a cell does not double it); new items
  are added. Each press is still one manual capture. Closing the bubble (or 6 s linger ending) starts afresh.
- **Pricing**: as Remnant, but the type cap for a holdings scan is the **14 fixed exchange types** (each at most once
  per 30-minute cache, 300 ms spacing, so the first press can take up to ~4 s and later presses are cached). No
  `Currency` fallback. Uncut gems with a level and anything poe.ninja's exchange lacks → "no price".
- **Spirit**:
  - sentence `spirit.line.holdings.summary` (facts only): 「目前看到 {count} 項，可估價的合計約 {total}；最多的是
    {name}（約 {value}）。」 / en equivalent; when merged: 「累計 {screens} 個畫面，…」.
  - list: rows sorted by **total, highest first** (D3), `{qty}x {name} — {value}`; unpriced and unrecognised rows
    after the priced ones; at most 12 rows in the bubble, the rest in Details with unit prices; raw lines in Details
    (never logged), as today.
- **Log**: "holdings scan: N rows read in T ms" — no names, no quantities, no text.

## Gates
- HP1. Holdings parser, table tests over synthetic word-box sets modelled on the screenshots (zh-TW and en): three
  columns, quantity above-left, 4-digit quantity, wrapped names (two-line join), section headers ignored, inventory
  stack numbers without names ignored, a name with no quantity → unknown, a confusable digit, an unknown name with a
  quantity → not recognised, order by row then column.
- HP2. Panel choice: a line set with `Nx name` rows in the left 40% → Remnant result unchanged (all existing RP tests
  pass unmodified); a holdings line set → holdings; neither → "none".
- HP3. Names: every holdings name in the screenshots that has a static-list entry resolves through the test pack (add
  the needed public list texts: e.g. 增幅石, 混沌石, 神聖石, 符文合金, 維里西姆, a rune, an omen, a soul core, an
  essence); one that has none is "not recognised", not guessed.
- HP4. Merge: second scan of overlapping cells keeps the latest quantity, adds new ones, counts screens; closing the
  bubble resets; a Remnant scan never merges with holdings.
- HP5. Pricing: all distinct types requested (no cap of 3 on this path), through the cache (mock counts requests:
  a second scan within 30 min makes none); unknown quantity excluded from the total; sort order and the sentence's
  numbers appear in the rows.
- HP6. Templates `spirit.line.holdings.*` in both tables, lint (no verdict words), every slot filled.
- HP7. RP5 still holds: one capture and one OCR read per press (fake platform counts both), no capture from any other
  path, nothing written to disk.
- HP8. Windows smoke: the decoy draws a synthetic English holdings grid (GDI text: small numbers over a square at
  the left of each cell, names beside; a header line; one wrapped name) in the centre; gates on the rows read and
  priced from the fixture. Remnant smoke unchanged.
- HP9. README/CHANGELOG/PRIVACY.md (the screen read now covers the whole game window, still once per press, in
  memory only).
- HP10. Red on old: HP1, HP2 (holdings half), HP4, HP5 fail on HEAD.

## Out of scope
- Automatic scrolling or any input to the game (never).
- Prices for uncut gems by level, and items poe.ninja's exchange lacks.
- The stash tabs (stash analyzer is not being built).

## Owner decisions (defaults used unless the owner says otherwise)
- D3. Order in the bubble: highest total first (default) vs screen order.
- D4. Merge presses while the bubble is open (default) vs each press stands alone.
- D5. English client title / one cell's look, if the owner plays English (optional).
- Owner in-game checks after the build: the small quantity numbers read correctly (Details raw lines on two or three
  screens), wrapped names, the first-press wait.

## Review (Fable, 2026-12-07) — approve with edits; binding, overriding the text above where they differ

Checked against HEAD (`e0208ee`). The approach is workable: `appraiser-win/src/ocr.rs` already walks `line.Words()` and reads each `BoundingRect`, so word boxes cost nothing new. Four things in the spec do not hold against the code as written: the read region, the line model, the session handling and the "tests unmodified" gate.

Not verified here (no Windows machine): how the zh-Hant engine groups words and lines on this grid, and whether a cancelled worker job still fills the cache.

1. **Read region is the left 60%, not the whole client.** `Image::prepare` doubles under 1200 px height and then fits `MaxImageDimension` (2600). A whole-client read drops Remnant from 2.0× to about 1.35× at 1080p and from 1.0× to about 0.68× at 4K; only 1440p is unchanged. A left-60% crop (panel ends at 56%) keeps today's Remnant scale at all three 16:9 sizes and gives holdings the same. Add an `HP0` table test of the scale at 1920×1080, 2560×1440 and 3840×2160. Wider than 16:9 is unverified and stated as such.

2. **Remnant rows are built from words left of the 40% limit.** `scan` currently passes `left_limit = prepared.width + 1` because the crop did the filtering; that must become 40% of the original width in prepared pixels. A wider image also lets the engine join a Remnant row with text to its right into one line, which would turn the row into "not recognised". Clip each line to its words left of the limit before `parse_line`; test a line spanning the limit.

3. **`OcrLine` stays as it is.** Adding a field breaks every literal in `tests/reward.rs`, `tests/reward_app.rs` and `tests/smoke.rs`, so HP2's "pass unmodified" could not hold. Return words in a parallel structure (`OcrWord { text, box, line }`). The only permitted test change is the fake reader's return type.

4. **The holdings parser works on words, never on the engine's lines.** The engine may return one line per grid row (three cells joined), and for zh-Hant typically one word per character. So:
   - a name segment is a run of words with gaps under about 1 line height;
   - a quantity is a run of adjacent digit words, 1–5 digits, no leading zero, at least one real digit;
   - a confusable-only token (a lone `l`, `I`, `O` from icon art) is never a quantity.

   HP1 fixtures cover three groupings of the same grid: line per cell, line per row, digits split per character.

5. **Pairing is deterministic.** Build all (name, quantity) candidates inside the window, sort by distance, assign greedily one-to-one, ties to row-then-column order. The constants (3× line height left, top − 1 line height to centre) are named and their measured ratios from the screenshots recorded in this file. Digits inside a name segment or its continuation (the `19` of `（等級 19）`) are never candidates; tested.

6. **Wrap rule pinned.** A continuation is the segment below with the same left edge (± 0.5 line height), top-to-top at most 1.6 line heights, and no paired quantity. Try the joined text first (CJK without a space, English with one), then the first line alone. A parenthesised continuation always gives a name-only row with no price, so a level-qualified gem is never priced as its generic first line.

7. **Panel choice by matched rows.** As written, an English cell such as `12 Xoph's …` parses as a Remnant row (`parse_line` takes the `x`) and holdings never runs. Order: Remnant if at least one Remnant row matches the list; else holdings if at least one cell is paired and matched; else Remnant's unrecognised rows as today; else "none". Test the `12 X…` case.

8. **Merge state defined.** `reward_pressed` calls `close_session()`, which sets `self.reward = None`, cancels the worker session and bumps `session_id`; ninja events are filtered by session. A second press within the first press's ~4 s of requests would therefore lose screen 1's prices. Required:
   - take the accumulated holdings out before `close_session` and re-attach under the new session;
   - carry priced rows over, and re-submit still-pending types under the new session (served from cache once fetched);
   - key by static id (unrecognised rows by cleaned text); the latest known quantity wins, and an unknown never overwrites a known one (cells clipped at the scroll edge);
   - a failed, empty or timed-out press keeps the accumulated list and shows the error sentence;
   - a Remnant result, or a change of league, realm or language, replaces it;
   - the count is presses merged ("累計 {presses} 次讀取"), not "screens": an unscrolled second press is not a new screen.

   HP4 tests each of these, including a press while types are pending.

9. **Linger.** Replace "6 s" with the `spirit_linger_s` setting (default 6, max 60). Each merged press restarts it; a locked bubble keeps accumulating. New owner decision D6: is the default enough for scroll-then-press, or does the holdings bubble need its own longer linger?

10. **Own-window blanking over a centred panel.** `occluded` is computed against the 40% crop; compute it against the read region. A 12-row bubble from the previous press may cover cells, and those cells must keep their earlier values (covered by edit 8). Add an owner check that the anchor does not cover the picker.

11. **Request budget.** Request only the types present among matched rows, at most 14, through the existing cache and 300 ms spacing. Remnant keeps `MAX_TYPES = 3`. HP5's mock asserts one request per present type, none on a second press within 30 minutes, and none repeated when a press interrupts pending ones. Taiwan-realm and no-league states apply as for Remnant.

12. **Privacy.**
    - The capture now includes chat and other players' names. Details shows raw text only for words inside paired cells and unrecognised cells, never the whole read.
    - Holdings rows, quantities and totals never reach the log, the disk, the report URL (`PanelEffect::Report`) or any copy action; a source or behaviour test covers this.
    - PRIVACY.md says "the left 60% of the game window", per edit 1.
    - README states that small quantities are read by text recognition and may be misread, so totals are approximate.

13. **Smoke (HP8).** The decoy's `PANEL` is a single `OnceLock` with one font, so a Remnant panel and a holdings grid on the same screen would always select Remnant. Add a second decoy state (its own step, or a relaunch) with two font sizes and a cell list. Digits are drawn at 20 px or more: the smoke proves the pipeline, not legibility. Prices stay reported, not gated ("no request leaves a smoke run"). zh-Hant and real digit legibility remain owner in-game gates.

14. **Red on old (HP10).** HP0, HP1, HP2 (holdings half and the `X…` case), HP3, HP4, HP5 and HP6 fail on HEAD. HP7 and the Remnant RP tests stay green before and after.

15. **Recorded after the owner's first run.** Quantity digit accuracy on two or three screens at 1440p. If digits are missing or wrong, the next step is a tighter crop and upscale on the same capture, decided here before any code. No second capture, ever.

Scope cuts for round 1: uncut-gem level prices, ultrawide, on-screen labels, and any cell-count completeness claim (the sentence says "seen", not "all").
## Implementation notes (branch review/holdings, 2026-12-07)

- Pairing constants (review edit 5), named in `appraiser-core/src/reward.rs`: `QTY_MAX_LEFT` 3.0 and
  `QTY_ABOVE` 1.0 line heights (the spec's values), `WORD_GAP` 1.0, `WRAP_LEFT` 0.5, `WRAP_TOP` 1.6.
  **Ratios not yet measured**: the implementer had no access to the owner's screenshots; the
  synthetic fixtures assume a 1440p cell of about 290 px with a 24 px name line, the quantity's
  centre about 1 line height above the name's centre and 1.5 to 3 line heights left of it. To be
  measured on the owner's first run (edit 15) and recorded here.
- A name on the list with no quantity is kept (as `1?`) only when it starts at the left edge of a
  column of paired cells (± `WRAP_LEFT`): the section headers 維里西姆 and 未切割的技能寶石 are also
  item names on the TW list, and a centred header must not become a row.
- A run of words split by the engine into one line per grid row is cut into segments at gaps over
  `WORD_GAP` and where the vertical centres differ by more than half a line height (the quantity
  sits above the name's line).
- Defaults used: D3 highest total first, D4 merge while the bubble is open, D6 the existing
  `spirit_linger_s` (no new linger).
- Code review fixes (2026-12-07): types in flight are tracked per session and cleared by each
  answer or failure, so a new item of an already answered type is still asked for; a type that
  failed is asked again on the next merged press; only a Remnant row that matches the list replaces
  a carried holdings list (a chat line or an unknown `N x` line gives "none" and keeps it); Details
  is rebuilt from the rows (each row's latest text); the occluded note is per press; rows are
  grouped with the paired cells' line height. A carried list's waiting types are asked only once
  the read says which panel it is (or at once when the press fails), so a following Remnant result
  stays within its three types.
- Known: rows on no list are keyed by their cleaned text, so a misread of the same cell on two
  presses gives two "not recognised" rows (no fuzzy merge, as for names).
- Test change outside the fake reader: `reward_app.rs` rp3 expects the prepared width 480 instead of
  320 (follows edit 1: the read is the left 60%, not 40%). `spirit_app.rs` sp1 leaves
  `spirit.line.holdings.*` to holdings_app.rs hp6, as it does for `spirit.line.reward.*`.
- The merge context includes the display currency (with realm, league and reading language): a
  change of unit starts afresh.
- Before release: measure the pairing ratios on the owner's first-run screenshots (edit 15) and
  record them here; change the constants only from that data.
- Windows smoke finding (CI runs 47736637080 to 47740717919): the English recognition's word boxes
  are tight (a 24 px Segoe UI line gives a 13 px box; a word with a descender, 17 px), so a
  normal line spacing is about 1.7 box heights, over `WRAP_TOP` 1.6. The decoy now wraps at 18 px.
  Real wrapped names (English and zh-TW) may also exceed 1.6: measure on the owner's first run
  before release. Also found: the spirit's own window (right-middle anchor, bubble open) covered
  the right of the decoy grid and was blanked, as designed; the owner check "the anchor does not
  cover the picker" stands.

## Round 2 (registered 2026-12-07, after the owner's first in-game run of the 0.3.3 draft)

### Facts from the run (zh-TW client, 2547×1361 client, first screen of the picker)
- 14 rows: only 4 quantities read (11 點金石, 20 磨刀石, 10 寶石匠的稜鏡, 13 知識卷軸); 10 names with "quantity not
  read"; the whole third column and several first-column cells (增幅石, 崇高石, 護甲片 …) missing.
- After scrolling, a press finds **nothing at all** (owner: 「只要我擁有的頁面一但滾動就完全找不到了」).
- Cause 1: the quantity is small white text (about 13 px at this size, names about 17 px) drawn over the icon's
  coloured art; Windows OCR skips most of it in a whole-panel read.
- Cause 2: the implementation-notes rule "an unknown-quantity row only at the left edge of a column of *paired*
  cells" — with almost no pairs, columns are not found, so names are dropped (the scrolled screens have none).
- Cause 3 (display): cheap items show "每個 0 崇高石" because `ninja::round_unit` keeps 1 decimal under 10.
- Geometry measured on the owner's screenshot (private): digits' box from name.left − 3.0h to name.left − 1.9h
  horizontally, from name.top − 0.8h to name.top − 0.05h vertically (h = name box height) — inside the round-1
  pairing window. The icon's tier mark (`II`) sits at the icon's bottom-right, below name.top + 0.5h.
- Offline prototype on the screenshot (same capture, no new read of the screen): crop per matched name the region
  x ∈ [name.left − 3.3h, name.left − 1.2h], y ∈ [name.top − 0.95h, name.top + 0.35h]; keep only near-white,
  low-saturation pixels (min(R,G,B) ≥ 185 and max − min ≤ 40) as black on white; upscale ×4 (nearest); tile all crops
  into one mosaic with white gaps. All 29 sampled cells of the first screen came out as clean black digits (56 18 42 29
  21 2 69 15 9 11 5 5 19 7 1 1 1 1 8 8 27 20 6 1 10 13 3 3 1), stray specks only.

### Behaviour changes
1. **Quantity pass**: after the single panel read, when the holdings parser has matched names, build one mosaic
   from the **same captured image** (the original pixels, before greyscale/scale) as in the prototype, one tile per
   matched name (capped at 60 tiles), and run **one** further text recognition on it (same language tag; digits only
   are kept). A tile's digits (1–5, no leading zero, confusables as before, a lone confusable never) become that
   cell's quantity; the quantity from the panel read is used only when the tile gave nothing; both present and
   different → the tile wins and Details shows both. Still exactly one screen capture per press; at most two text
   reads per press (panel, quantities); nothing written anywhere; the mosaic is never logged.
2. **Columns from names, not pairs**: a matched name is a cell when its left edge aligns (± 0.5h) with at least one
   other matched name's left edge on a different row **and** it has a non-empty tile (white pixels in its icon
   corner) — section headers are centred and have no icon, so they drop out. The round-1 "paired column" rule is
   removed.
3. **Small prices**: on the reward/holdings path, a unit price or total under 10 is shown with 2 significant digits
   (0.03, 0.42, 2.4); ≥ 10 unchanged. `ninja::round_unit` itself is unchanged (other paths keep their display).
4. **Unknown quantity text**: "1?x 名稱" becomes "?x 名稱" in the bubble and 「數量未讀到」 in Details.
5. **Details diagnostics**: per cell, show the tile's read text next to the panel-read text (still only for matched
   cells and unrecognised paired cells; nothing else of the screen).

### Gates (round 2)
- H2-1. Pure tile builder (core, no Windows): given an `Image` and name boxes, the crops, the white mask, ×4 scale,
  mosaic layout and the tile → cell mapping; table tests with synthetic images (white digits over a coloured
  square, a gold icon highlight that must not pass the mask, the tier mark below the crop).
- H2-2. Tile text → quantity: per-tile parse with the digit rules; a mosaic read whose words are assigned to tiles by
  box (word centre inside a tile's rectangle); words between tiles ignored.
- H2-3. Column rule: grids where no quantity was read in the panel read still yield every cell (the scrolled-screen
  case); a centred header with no icon is not a cell; a header that is also an item name is not a cell.
- H2-4. Pipeline: one capture, two reads per holdings press (fake platform counts); a Remnant press stays one read;
  no tiles → no second read.
- H2-5. Small-price formatting; "?x" text; Details shows tile text.
- H2-6. Smoke: the decoy draws the quantities small (about 0.75 of the name height) over a coloured square, so the
  panel read alone would be unreliable; the smoke gates on quantities from the tile pass.
- H2-7. Red on old (HEAD at registration): H2-1, H2-2, H2-3, H2-4, H2-5 fail.

### Owner checks after the build
Quantities on two or three screens (first screen and two scrolled ones), wrapped names, the first-press wait.

### Review (Fable, 2026-12-07, round 2) — approve with edits; binding, overriding round 2 above where they differ

**Verdict: approve with edits.** One capture plus a second recognition of the same in-memory image is compliant (no new screen read, no input, no timer), and round-1 edit 15 already allowed for it. As written, though, round 2 cannot be built on HEAD without the structural changes in edits 1–3.

Nothing was run for this review. The Windows engine's reading of a digits-only mosaic (zh-Hant or en-US) is unverified; the prototype's "clean digits" appears to be a visual result, not a Windows OCR result.

1. **Second read lives in `scan()`.** The capture is dropped when `scan` returns, and `parse_holdings` and the panel choice run later on the window thread in `Reward::read_scan`. Move the panel decision and name stage into a pure core function called on the scan thread, after the lists load. `ScanRead` carries cells and tile texts, never an `Image`. `parse_holdings` runs once.

2. **Staged parser.** `parse_holdings(words, entries)` has no pixels, and `HoldingCell` has no name height. Split it into names with boxes, then tile build, then the tile read, then cells.

3. **Panel gate.** `usable` requires a quantity from the panel read, so a scrolled screen still gives "none". New gate: at least one matched cell with a quantity from either read. Aligned names alone never select holdings.

4. **Coordinates.** Tile rectangles are prepared coordinates divided by `prepare_scale` (no offset; the crop starts at x = 0), clamped to the capture. Crops come from the already blanked image. Add a table test at scale 2.0 (1080p), 1.0 and 4K. DPI needs nothing new.

5. **One `h`.** English word boxes are tight (13–17 px for a 24 px line), so a per-name `h` moves the crop by 30%. Use the median matched-name box height of the read. The 3.3/1.2/0.95/0.35 ratios are measured on zh-TW only; say so.

6. **Four-digit quantities.** At about 0.45h per digit from −3.0h, "1779" ends near −1.1h, past the −1.2h crop edge, and would read as a plausible "177". Measure a four-digit cell on the owner's screenshots and widen the crop. Mask pixels touching a crop edge make that tile's quantity unknown; the panel read is then used.

7. **Glyph-height rule.** Accept a tile quantity only when its mask glyph is at least about 0.6 of the expected digit height. This covers specks, white icon highlights and digits cut at the scroll edge. Decide and test whether a lone `l`/`I`/`|` of full height counts as 1 in a tile: 7 of the 29 sampled cells are "1".

8. **Mosaic layout.** Both sides must fit `reader.max_dimension()`, with a 40 px minimum and the scale factor reduced below ×4 if needed. Gaps are at least one tile height, so the engine never joins neighbours. A word spanning two tiles makes both unknown.

9. **Column rule.**
   - A name is a cell if its tile yields a quantity (covers a single-row screen), or if it is aligned and its tile mask passes a pixel threshold; "non-empty" must not mean one speck.
   - Continuation lines are consumed before tiles are built.
   - Unrecognised name segments at an established column edge also get tiles; otherwise they vanish.
   - Test a header that is an item name and lands on the middle column's edge.

10. **Budget and failure.** `READ_TIMEOUT_MS` (3 s) covers the whole scan from its start. If the second read fails or errors, the panel-read result stands and the press does not fail. Log both reads' milliseconds, counts only. Owner check: total time at 1440p.

11. **Small prices.** Formatting alone cannot work: `price_row` and `read_holdings` store totals already rounded by `ninja::round_unit` (0.03 becomes 0.0). Round at display from `each`, and sum unrounded. State whether Remnant output changes; if it does, list the RP assertions edited.

12. **Tests that change.** HP7's "one read per press" assertion and the fake reader (which must answer the second call differently) are modified; name them, as round 1 did. H2-7 adds: H2-6 is CI-only.

13. **Smoke.** "The panel read would be unreliable" is not gateable. The smoke report records each quantity's source, and the gate is tile-sourced for every cell. The decoy adds a gold patch (fails the mask), a white tier mark below the crop, and a four-digit cell, with geometry set in median-box-`h` units. zh-Hant stays an owner gate.

14. **Privacy.** The mosaic and tiles are never logged, stored, or carried in `ScanRead`. Details shows tile text filtered to digits and confusables only. PRIVACY and README wording changes from "read once" to "one capture, at most two recognitions"; extend the round-1 edit 12 source test to cover it.

15. **Merge.** Unchanged, plus: a tile-unknown never overwrites a known quantity, and Details' "both" line is per press.


### Offline evaluation (2026-12-07, macOS Vision as a stand-in for Windows OCR; owner's five new screenshots, private)
Not the Windows engine, so indicative only; used to choose the tile settings. Pipeline: names from the panel read,
median name-box height `h`; crop x ∈ [left − 2.6h, left − 0.5h], y ∈ [c − 1.25h, c − 0.05h] with c the name box's vertical centre;
near-white mask (min ≥ 185, max − min ≤ 40); **connected components shorter than 0.35h
dropped** (specks, highlights); ×4 Lanczos; **6 tiles per mosaic row, gaps = one tile height**; one read; per tile
the **leftmost** word only (a second word, e.g. "8 4" where the icon leaked, is dropped).
- Without the component filter and with 4 per row: 26/34 of the first screen; lone "1" often lost.
- With the filter, 1 per row: 11/29. With the filter, 6 per row: **29/29** on the first screen (all 1-digit "1"s,
  4-digit "1779" on another screen).
- Five screens, 117 item cells with a visible quantity: 3 blanks (6 高階冰川符文, 3 高階重生符文, 1 高階解凍精髓) →
  "quantity unknown"; **no wrong number** after the leftmost-word rule. Uncut-gem cells (silver icons, level line)
  give noise and are out of scope (no price); they must never be priced from a tile.
- Implementation must add a dev-only command that takes a PNG and a word-box JSON and writes the mosaic and the
  tile rectangles (no screen access, no network, writes only the given path), so this evaluation can be re-run on
  the Rust code with the private screenshots kept outside the repo.

### Round 2 implementation notes (branch review/holdings2)
- Pipeline (edits 1–3): `scan()` reads the panel, loads the lists, then `core::choose_panel` runs
  on the scan's thread: Remnant if a row matches; else the name stage (`holdings_names`,
  continuations consumed first), the tiles from the blanked capture (`build_mosaic`), one
  `read_digits` of the mosaic, `read_tiles`, `holdings_cells`, and the gate (a matched cell with a
  quantity from either read). `ScanRead` carries the decision (cells, tile texts), never an image.
- Tile settings as evaluated: crop x [left − 2.6h, left − 0.5h], y [c − 1.25h, c − 0.05h] with the
  median matched-name height `h` and **c = top + h/2** (not the box centre: an English descender
  moves the box centre by about 2 px at 1080p); near-white mask min ≥ 185, max − min ≤ 40;
  8-connected components shorter than 0.35h dropped; **bilinear** ×4 (reduced to fit
  `max_dimension`, sides at least 40 px); 6 per row, margins and gaps of one tile height; leftmost
  word per tile; a word overlapping two tiles makes both unknown.
- Edge rule (edit 6): a kept pixel on any crop edge makes that tile's quantity unknown (the panel
  read's is used). The dev command's `rects.json` reports `edge` per tile so the owner's
  screenshots can show whether −2.6h cuts real four-digit numbers.
- Glyph rule (edit 7): the 0.35h component filter is the speck rule; the 0.6 × expected-digit
  (0.75h) = 0.45h acceptance is also applied. Measured on the synthetic tests: bars of 0.5h to 0.8h
  are accepted, 0.4h (a digit cut at the scroll edge) is rejected; the 0.75h digits of the fixtures
  all pass. A lone full-height `l`/`I`/`|` in a tile reads as 1.
- No placed tile at all (no white digits anywhere, e.g. the picker under the spirit's bubble): no
  second read, and the cell rule falls back to alignment alone (round 1's evidence), as without
  pixels. Uncut gems get no tile and are never priced from one.
- Time (edit 10): the second read is skipped when the scan has already used two thirds of
  `READ_TIMEOUT_MS`; a failed or skipped second read leaves the panel read's result; the log line
  adds "quantity pass: N tiles in T ms" (counts and time only).
- Small prices (edit 11): every reward and holdings price is stored unrounded and rounded only when
  shown (`fmt_amount`). Remnant output changes only for values whose display had fewer than two
  significant digits; no RP assertion changed.
- Tests changed (edit 12): `holdings_app.rs` hp2 and hp5 ("1?x" → "?x"), hp8 (digits about 0.75h
  instead of 20 px, and the gate now requires tile-sourced quantities, covered by
  `holdings2_app.rs` h2_6); the fake reader gains `read_digits` (answers per non-empty tile, found
  by the mosaic's white gaps). RP assertions unchanged.
- Smoke (edit 13): the decoy draws 18 px condensed digits (about 0.75 of the 13 px name box measured
  in CI), a gold patch inside the crop, a white tier mark below it and a four-digit cell; geometry
  checked in box-h units by h2_6; the gate requires every quantity from the tile pass.
- Windows smoke findings (CI runs 47753148254 to 47757063359): with the tiles cut and masked
  correctly, the engine read "12" and "1779" from the mosaic but **no single-digit tile** (3, 1, 5
  all missing), and read condensed digits as letters. Two changes: (1) every tile is drawn **twice**:
  the second copy follows the first copy's ink after half a glyph height (`COPY_GAP` 0.5; a copy
  a whole crop away was still read as two lone glyphs, run 47760455514), so a single digit is two
  neighbouring glyphs;
  the two readings must agree (one word over both copies must be the same text twice; one copy
  read alone counts; different readings → unknown); (2) words of one copy closer than half their
  height join (the engine may split "1779"). Not part of the offline evaluation; the dev command's
  mosaic shows the doubled tiles, so the owner's re-check with Vision covers it. The decoy's digits
  are normal-width 16 px Segoe UI.
- Owner-screenshot eval of 73b6e39 (`dev tiles` + macOS Vision), fixes: (1) the crop's right
  edge moved to **left − 0.3h** (a 1779 ended 0.43h before the name and was read "177"); the edge
  rule now looks **0.1h** in from the edge (an anti-aliased glyph end is not near-white, so the cut
  "9" stopped short of the edge) and is direction-aware: a component near the left, right or top
  edge makes the tile unknown, one near the **bottom** edge is the tier mark ("II", from about
  c − 0.33h down) and is dropped; (2) c is the centre of the **whole** name, first line's top to
  last line's top + h (wrapped names' digits sit at c − 0.8h … c − 0.4h of the whole name); (3) a
  line beginning with an opening parenthesis is never paired and never a name or tile of its own
  (it only continues a name).
- Re-eval of 99570bb: (A) the crop's right edge moved again to **left − 0.2h** (a whole "1779"
  ending 0.43h before its name sat inside the 0.1h edge band through its anti-aliased end; the
  tier mark it lets in reaches the bottom edge and is dropped); (B) **leftmost run**: after the
  speck and tier-mark filters, the mask keeps the leftmost component and each next one no more
  than `LEAK_GAP` **0.25h** after the run so far; anything after a wider gap (an icon sparkle,
  about 0.25h–0.3h after the number) is dropped, not made unknown. Measured on the synthetic
  tests: digits 0.05h and 0.1h apart and a gap of exactly 0.25h are kept, a blob 0.3h on is
  dropped. The game's digit spacing is 0.05h–0.1h, so 0.25h leaves room; a sparkle closer than
  0.25h would still join the number (owner eval).
- Code review (Fable) of 5b9b068, fixes: (1) a component reaching the bottom band counts as the
  tier mark only when its top is in the tier zone (at or below c − 0.45h); one reaching it from
  the digits' rows is a digit joined to art and makes the tile unknown, as does a digit-height
  dropped component inside or within 0.25h of the number, and a kept component taller than
  1.1 × 0.75h; (2) one copy read alone, against a different panel quantity → unknown (Details
  shows both); (3) the second read runs on its own thread and is waited for only until the scan's
  time is nearly up (`READ_TIMEOUT_MS` less 250 ms); a slow read leaves the panel result, the late
  answer is dropped; (4) a word over both copies counts only when it is in the token; (6) Remnant
  `best()` now compares unrounded totals (two rows both shown as "10 exalted": the larger
  unrounded is the best, pinned by `review6_remnant_best_compares_unrounded_totals`; on screen
  order before); (7) `core::price_row` kept for the core RP3 tests only, Details compares the
  two readings by quantity; (8) `appraiser dev tiles` and its png dependency are behind
  appraiser-cli's `dev-tools` feature (`cargo build -p appraiser-cli --features dev-tools`); the CI
  check job lints and tests it, release builds do not enable it.
