# Appraiser: Remnant reward-list pricing through the spirit (registered 2026-12-05, before implementation)

Why: owner request 2026-12-05. On the Runes of Aldur remnant recipe screen the price hotkey does nothing (the game
does not copy these entries; owner-tested). The feasibility study (docs/research/2026-12-04-reward-screen-pricing-
feasibility.md, option B) found one compliant way: **one manual key press → one screenshot of the game window → read
the names → price them**. The owner asked for it "in the spirit version": the spirit says the result.

## Facts
- Owner's screenshot (zh-TW client, 2560-wide windowed game, kept private, never committed): the panel titled
  「符形組合」 sits at the left; each row is 3–4 rune icons on the left and right-aligned text `<N>x <name>`
  (e.g. `1x 氣旋合金`, `3x 點金石`, `3x 玻璃彈珠`, `2x 崇高石`); up to ~7 rows seen. The names are stackable
  currency-like items. The English client's panel title and row text are not yet confirmed (owner check).
- The appraiser already: prices currency-like items by name from poe.ninja's exchange overview (cached 30 min) and
  the bulk exchange; maps zh-TW names to items through the TW trade lists (the `NeedZhData` path); has the spirit
  bubble, templates (`spirit.line.*`), the Windows smoke test (decoy window, pixel capture under the `smoke` feature).
- GGG rules (feasibility study): reading the screen is allowed **once per manual key press**; no input is sent to the
  game for this; no timer-driven reading.
- Windows ships an OCR engine (`Windows.Media.Ocr`, WinRT) that reads zh-Hant when the Chinese language/OCR
  capability is installed (typical on a zh-TW Windows) and English always. No new dependency, no network.

## Behaviour
- **Hotkey** `reward_hotkey` (new slot, default `Ctrl+F4` unless reserved/conflicting — see D1; rebindable, empty to
  disable), registered under the same foreground rules as the others.
- On press, while PoE2 is in front: **one** capture of the game window's client area (Windows.Graphics.Capture or
  BitBlt of the game window; whichever works for windowed and borderless; exclusive fullscreen: not supported, stated)
  into memory. Never saved to disk, never sent anywhere; the log records only "reward scan: N rows read in T ms".
  No key or mouse input is sent to the game. A second press while a scan runs is dropped.
- **Read**: OCR (Windows.Media.Ocr) on the capture in the client's language (the configured client language; zh-TW →
  `zh-Hant-TW`, en → `en-US`); if that OCR language is missing, the bubble says so and how to add it (Windows
  settings → Language → add the OCR feature) and nothing else happens.
- **Find the rows**: lines whose text matches `^\s*(\d{1,3})\s*[xX×]\s*(.+?)\s*$` within the left 40% of the window,
  grouped top to bottom; the panel title (`符形組合` / the English title once confirmed) raises confidence but is not
  required. Names are normalised (OCR confusables table, e.g. full/half-width, 合/台 only via an explicit table) and
  matched **exactly** against the known currency-like names of that language (TW lists / international lists); a row
  that matches nothing is shown as "not recognised" with the raw text, never guessed by fuzzy matching beyond the
  table.
- **Price**: each recognised row = quantity × unit price from the poe.ninja exchange data already used by the price
  check (same league, same cache, same request budget, no new host); a name poe.ninja lacks → "no price"; units shown
  as the panel shows them today (divine/exalted per the existing rules). Taiwan realm: poe.ninja has no TW prices, so
  rows show names and quantities with "no price on this realm" (unchanged rule from the study).
- **Spirit**: the bubble opens with the Idle look (a result is shown); one sentence
  `spirit.line.reward.summary` ("這份清單共 {n} 個選項，總價最高的是 {qty}x {name}（約 {value}）。" / en equivalent;
  facts only, no verdict words) and, below it, the rows **in screen order**: `{qty}x {name} — {value}` with the highest
  total marked by position only (bold), unrecognised rows listed as such. Buttons: Close; per row a Trade link
  (bulk exchange link, built in Rust as today). Details shows the same table with unit prices. Linger/locked rules as
  for a price check.
- **Errors** (each a template line): no rows found ("沒有在畫面左側找到符形組合清單"), OCR language missing,
  capture failed, poe.ninja unavailable (existing error), game not in front (hotkey not active anyway).

## Gates
- RP1. Row parser (pure Rust): table tests over OCR-like line sets in zh-TW and en, including noise lines, `×`/`x`/`X`,
  full-width digits, extra spaces, a name with an OCR confusion in the table, a name not in the list (shown raw, not
  guessed), rows outside the left 40% ignored, ordering by y.
- RP2. Name → item: every zh-TW name in the owner's screenshot (氣旋合金, 點金石, 玻璃彈珠, 延展合金, 富豪石, 崇高石) and
  their English names resolve through the existing lists in a test with the committed test pack (no network).
- RP3. Pricing: quantity × unit from a poe.ninja fixture; missing price; TW realm rule; highest-total pick with a
  tie → first on screen; numbers in the sentence appear in the rows (SP3-style).
- RP4. Templates: `spirit.line.reward.*` in both tables, lint (no verdict/thinking words), every slot filled.
- RP5. One capture per press: the capture function is called exactly once per hotkey event and never from the timer
  or any other path (fake platform counts calls; a source test that the capture symbol is referenced only from the
  reward-scan handler); a second press during a scan is dropped; nothing written to disk (temp dir unchanged).
- RP6. Windows OCR wrapper (cfg windows): language selection, missing-language error.
- RP7. **Windows smoke**: the decoy draws a synthetic reward panel (our own text rendered with GDI: an English panel
  with 4 rows such as `3x Chaos Orb`, plus a zh-Hant panel when the runner has the zh-Hant OCR language, otherwise
  reported as skipped) at the left of the decoy; the smoke sequence presses the reward action through the same code
  path as the hotkey (not a key press) and gates on the rows read, names resolved, priced from the fixture, and the
  bubble showing them. No game art; text only.
- RP8. Settings: `reward_hotkey` validated (not reserved, differs from the other hotkeys), settings window + localhost
  page, both languages; README/CHANGELOG; PRIVACY.md gains the screenshot sentence (in memory only, once per press).
- RP9. Red on old (HEAD at registration): RP1–RP5 tests fail (compile failure counts).

## Out of scope
- Ritual favours (uniques shown as icons; the hover + Ctrl+F2 path already works per item).
- Labels drawn beside each row on the game screen (a second overlay window) — candidate for a later round (D2).
- Exclusive fullscreen; resolutions where the text is too small for OCR are reported, not worked around.

## Owner decisions needed
- D1. Hotkey default: `Ctrl+F4` (recommended; next to the others) or another?
- D2. Display: prices in the spirit's bubble as a list in screen order (this round), and labels beside each row on the
  game screen later? Or labels beside the rows now (larger: a second always-on-top window over the game)?
- D3. Owner check when convenient: the English client's panel title and one row's text (only if you play the English
  client; zh-TW alone is fine for this round).

## Phase 0 result (2026-12-05, appraiser CLI `data refresh` tw + intl and `price`, anonymous)
| zh-TW | static group | id | English | poe.ninja type |
|---|---|---|---|---|
| 氣旋合金 | Verisium | cyclonic-alloy | Cyclonic Alloy | Verisium (priced: 1.43 divine, volume 5) |
| 延展合金 | Verisium | expansive-alloy | Expansive Alloy | Verisium |
| 點金石 | Currency | alch | Orb of Alchemy | Currency |
| 玻璃彈珠 | Currency | bauble | Glassblower's Bauble | Currency |
| 富豪石 | Currency | regal | Regal Orb | Currency |
| 崇高石 | Currency | exalted | Exalted Orb | Currency |
The TW list also holds the other alloys (符文合金, 適應合金, 防護合金, 迅捷合金, 煥彩合金, 秘能合金, 君主合金, 星界合金,
超凡合金, 符文縛者的合金, 符文之父的合金), all in group Verisium. No new ninja type is needed.

## Review (Fable, 2026-12-05) — approve with edits; binding, overriding the text above where they differ
1. Phase 0 recorded above. A name absent from the static list or poe.ninja is "name only / no price". The reward path
   never uses the `Currency` fallback of `exchange_type_for`: an unknown group is "no price".
2. Facts corrected: zh-TW → item is an exact match on the TW `data/static` list (runtime cache, `static_id`,
   `zh_intl.rs`), not committed; poe.ninja is fetched per exchange type (14 fixed types). RP2 adds the six recorded
   entries (public list texts) to `testpack::STATIC` (raise its cap if needed) and a ninja fixture per type involved
   (Currency, Verisium).
3. Request budget: at most one exchange-overview request per distinct type on the panel, through the existing 30-minute
   cache and 300 ms spacing, capped at three types; rows beyond show "no price yet". Tested with the mock.
4. Missing TW lists → the existing `NeedZhData` error. OCR language from a `reward_language` setting
   (auto = `detected_language`, else en / zh-TW), not the UI language.
5. Capture method pinned: screen-DC `BitBlt` of the game's client rectangle (`GetClientRect` + `ClientToScreen`;
   per-monitor-v2 aware). No window-DC BitBlt, no PrintWindow, no Windows.Graphics.Capture this round.
6. The screen DC includes our own topmost spirit/bubble: hide the spirit window for the capture (synchronously, then
   restore) or exclude its rectangle from the OCR region; tested. A uniform frame → "capture failed (exclusive
   fullscreen?)".
7. WN3 and WS1 amended deliberately: capture symbols allowed in exactly one module (`appraiser-win/src/screen.rs`),
   every other ban kept; README lines 19 and 107 and PRIVACY.md updated ("reads the screen once per press of the
   reward key, in memory only"). RP5's source test names that module and its single call site.
8. OCR details: windows features `Media_Ocr`, `Graphics_Imaging`, `Globalization`, `Storage_Streams`,
   `Foundation_Collections`; run on the worker thread (MTA), never the Tauri or hotkey thread, 3 s timeout; blocking wait
   per windows 0.62 (`.join()`/`.get()` as the crate provides; confirm at compile); `SoftwareBitmap::CreateCopyFromBuffer`
   (Bgra8) within `OcrEngine::MaxImageDimension`; `IsLanguageSupported` before `TryCreateFromLanguage`; pure-Rust
   pre-processing (crop left region, upscale small text, greyscale); strip inner whitespace from CJK names; confusables
   table includes `l`/`I`/`|` → `1` in the quantity position.
9. Matching decided from data: round 1 shows the raw OCR lines in Details (never logged) as a diagnostic. The owner's
   first in-game run decides whether exact + table suffices or a unique edit-distance-1 match against the closed list,
   shown as "read as", is needed; the result is recorded here.
10. RP7 honest: windows-latest has en-US OCR only. CI gates the English synthetic panel (drawn in the decoy process's
    paint); zh-Hant is an owner in-game gate. Smoke capture and product capture remain separate symbols.
11. RP5 complete: a fourth `HotkeySlot::Reward` with `MOD_NOREPEAT`; one capture per hotkey event; no retry,
    re-capture, or capture on language fallback.
12. RP9 red list includes RP2 and the amended WN3.
- Round 1 scope: zh-TW and English by the same code; bubble list with quantity × unit, total, "not recognised";
  windowed and borderless. Cut: per-row Trade links, panel-title confidence, the localhost settings page (settings
  window only). Later: on-screen labels (D2), Ritual.
- Owner in-game checks: capture not black (windowed, borderless); raw OCR lines on two or three real panels; zh-Hant OCR
  language present; spirit at a left anchor does not corrupt the read; Ctrl+F4 clashes with nothing.
