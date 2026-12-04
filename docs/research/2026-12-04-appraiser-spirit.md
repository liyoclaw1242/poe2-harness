# Appraiser spirit: a particle-spirit butler in place of the panel (registered 2026-12-04, before implementation)

Why: owner decision 2026-12-04. The appraiser's result should come from a small character pinned on the screen,
not from a tool-like panel. The owner approved the concept mock (a private design canvas,
not in the repository): an original particle spirit, calm-butler tone, speech-bubble
results, position chosen by the player. **There is no AI behind it**: every line is a fixed template filled with
values the panel already shows.

## Owner decisions this spec rests on
- Replaces the panel (not beside it). Tone: calm butler (zh-TW「您」; en plain and polite).
- Original design: a cloud of glowing motes with a thinning tail and two calm eye marks, drawn by our own CSS.
  Inspired by the idea of a spirit made of particles; no game art, no copy of any in-game spirit (public repo, IP).
- Templates only: no free text, no chatting, no questions answered, no verdict words.
- Engine idle default stays 0 (unrelated; this spec does not touch it).

## Facts from the code (appraiser/, at 0692e4a; corrected after review)
- The panel is one Tauri webview window (`winspec.rs` `WindowDef`, built by `main.rs` `build_window` ~110-123):
  overlay mode = borderless, always on top, never focused, hidden until a capture; window mode = an ordinary window.
  `WindowDef` has no `transparent` field and `build_window` never calls `.transparent()`.
- Placement at the cursor + 12 px (`overlay.rs` `place`); closed by `CloseReason::{CtrlReleasedOutside, CloseButton,
  Replaced}`; locked mode (Ctrl+F3, Pin). The 50 ms Ctrl/cursor watch (`Overlay::watch`) runs only while an unlocked
  overlay panel is open and unfocused (`lib.rs` ~1225); the timer thread's 50 ms loop runs always (`main.rs` ~34, ~293).
- Foreground: a 250 ms poll (`hotkeys.rs:7`, `lib.rs` ~1220). Hotkeys are registered when PoE2 is in front, **kept**
  (not re-registered) while one of the app's own windows is in front, released otherwise (`hotkeys.rs` ~104-113).
- Monitors: the `Platform` trait offers `work_area_at(Point)` only (`platform.rs` ~146); no game-window rectangle.
- Focus toggle and no-activate are wired to the label `"panel"`: `FocusPanel` / `RestoreNoActivate` (`main.rs`
  ~248-263), WS_EX_NOACTIVATE via `panel_no_activate` (`main.rs` ~141, ~562).
- Content: `PanelModel` (`appraiser-shell/src/model.rs`) plus the compare view (`appraiser-app/src/compare.rs`).
  Listing prices are shown as lowest and median per currency plus listing lines (`en.json` ~349-351); there is no
  "high". Text renders from `Msg` keys through `i18n/en.json` / `zh-TW.json`, as text nodes only; strict CSP
  (`style-src 'self'`, no inline style from script). The panel capability (`capabilities/panel.json`) grants
  `get_view`, `act`, `get_strings` and `core:event` listen/unlisten.
- macOS: `DevPlatform::foreground()` returns `None`, `cursor()` returns (0,0) (`dev.rs`).

## Behaviour

### S-A. The spirit window (Windows only)
- New window `spirit`: borderless, **transparent**, always on top, never focused, skip taskbar. `WindowDef` gains
  `transparent: bool` (false for every existing window). Collapsed size: the spirit only (about 120×150 px, constant
  in `winspec.rs`).
- Visibility, from the existing 250 ms foreground poll: shown while PoE2 **or one of the app's own windows** is in
  front (so a focused bubble or the settings window does not hide it); hidden within one poll (≤250 ms) when any other
  program is in front; hidden in window mode and on every non-Windows platform (S-F).
- Position: `spirit_anchor: "tl"|"tr"|"bl"|"br"|"rm"` (rm = right edge, vertically centred), 16 px from the edges of
  the work area. The monitor is `work_area_at(cursor at the last capture)`, or `work_area_at(primary centre)` before
  any capture (no new `Platform` method). Re-placed on every capture. Dragging is **not** in this round.
- Mouse (changed 2026-12-04 after the four audits of the 0.3.0 draft): the window is shaped with `SetWindowRgn` to the
  spirit's ellipse and, while open, the bubble's rounded rectangle (`Layout::region`, window pixels, recomputed on every
  open, close, Details, resize, anchor or scale change). Outside that region nothing is drawn and clicks reach the
  game, so the window is neither layered nor `WS_EX_TRANSPARENT` and nothing polls the cursor for clicks (the linger
  rule still reads it). The first design (ignore-cursor toggled by a 50 ms poll, layered window) lost clicks during
  the toggle and risked a layered window that is never drawn. The page reports the bubble's size through the existing
  `act` command (a closed action `SpiritSize{w,h,scale}`, numbers range-checked in Rust), once per new bubble
  (`open_seq`) even at the last one's size; no new command, no new permission.
- On Windows every call on the spirit window is a raw Win32 call posted to the main thread (the timer never waits on
  it): shown with `SetWindowPos(HWND_TOPMOST, SWP_SHOWWINDOW | SWP_NOACTIVATE)`, a tool window (no taskbar button),
  no system shadow, never activated except for Ctrl+F1. The process is per-monitor DPI aware before the first
  work-area reading.

### S-B. States and look
- Three looks, CSS only, our own: **teal, slow drift** (idle, a result shown); **bright teal, motes orbit** (request in
  flight, rate-limit wait, engine computing); **amber, slow drift** (no listings, an error, a stop, the player must
  act). Chosen by a pure function `spirit_state(view) -> Idle|Busy|Attention` in `appraiser-shell`; the page gets a
  class name only.
- Motion: `spirit_motion: "calm"|"off"` (default `calm`). `calm` = 30 motes, transforms/opacity only, per-mote delays
  and offsets as `:nth-child` rules in `style.css` (no per-node style from script; CSP unchanged), no canvas, no JS
  animation loop. Animation paused (`animation-play-state: paused` class) 20 s after the last state change while Idle,
  and whenever the window is hidden. `off` and `prefers-reduced-motion` draw the same spirit still.

### S-C. The bubble
- Opens on every capture (Ctrl+F2 / Ctrl+F3) and on a state change of the current item (search result, error).
- Line 1: a state label (`spirit.state.idle|busy|attention`). Line 2: **one template sentence** (S-D). Below: the
  actions the view already offers (Search when `press_search`, Trade, Copy link, Report, Close); same closed action set.
- Window size and position: when the bubble opens or Details expands, the window grows toward the screen centre from
  the spirit's anchored corner (right anchors grow left, left anchors grow right; bottom anchors grow up, top grow down,
  `rm` grows left and centred vertically), clamped to the work area; the spirit stays where it was on screen. Bubble
  width = the panel width setting; collapsed bubble height from its content (reported via `SpiritSize`); Details
  height = today's `PANEL_HEIGHT` rule.
- **Details** expands the bubble into today's panel content (filters, bounds, listings, compare rows) rendered by the
  existing `render.js`, scrolling. Focus toggle (Ctrl+F1), `FocusPanel`, `RestoreNoActivate` and the no-activate setup
  act on **the window currently presenting** (`spirit` or `panel`), not a fixed label.
- Closing: Close, Esc while focused, a new capture (Replaced), or the linger rule: Ctrl released and the cursor
  outside the window for `spirit_linger_s` seconds (default 6; 0 = stays until closed). Ctrl+F3 / Pin = locked (no
  linger). The panel's cursor-distance rule does not apply. Closing the bubble collapses the window to the spirit.

### S-D. Templates
- Keys `spirit.line.*` in both tables; chosen by a pure Rust function
  `spirit_line(&PanelModel, Option<&CompareView>) -> Msg` (in `appraiser-shell`, testable without a window):
  - `idle` (the bound price hotkey).
  - `busy.search` (item) / `busy.wait` (seconds, through the existing `rate.*` rendering) / `busy.engine`.
  - `price.listings` (item, lowest, median, currency of the **first** price line shown, listing count, data age) —
    the same values as the panel's first listings line; other currencies only under Details.
  - `price.single` (item, value, currency, source ninja | exchange), from the first `Ninja`/`Exchange` block line.
  - `price.press_search` (item), `price.none` (item), `price.offer_wider` (the LT2 offer).
  - `compare.summary` (weapon set, main skill, main-multiple change, life change, the resistance with the largest
    absolute change; tie → fire, cold, lightning, chaos order; none changed → the clause is left out via a second key
    `compare.summary_nores`), `compare.toggle` (flask/charm activate/deactivate), `compare.skipped` (the skip line).
  - `error`: one frame key whose slot is today's `err.*` message for that `ErrorState` (rendered in the same
    language); no per-variant spirit keys. `pob.too_new` (version). `ritual.hint` (hover each unique, press the key).
- Numbers come from the view only; a template never computes a new number.
- Forbidden in every `spirit.*` value (test-held list): en, whole-word, case-insensitive: worth, deal, cheap,
  expensive, should, recommend, good, bad, junk, upgrade, "I think", "I feel", "I believe", maybe; zh-TW, substring:
  划算, 值得, 便宜, 太貴, 建議, 推薦, 很好, 不錯, 爛, 垃圾, 升級, 我覺得, 我想, 我認為, 也許.

### S-E. Settings
- New (three settings): `spirit_anchor` (five values, default `rm`), `spirit_motion` (calm|off), `spirit_linger_s` (0–60, default 6),
  Validated by the one validation
  function; settings window and localhost page, both languages. Theme, accent, font size, opacity and background
  apply to the bubble; the spirit uses its three state colours only.

### S-F. What the panel becomes
- Windows overlay mode: the cursor panel is removed (D1); its content lives under Details. No fallback setting.
- Window mode and every non-Windows platform: today's panel window, unchanged. No `macOSPrivateApi`, no new Tauri
  feature.

## Gates
- SP1. `spirit_state` and `spirit_line` are total: a table test covers every `ErrorState` variant, every `PriceKind`,
  `press_search`, `offer_available`, rate Waiting/Blocked, an empty result, a compare result with slot rows (including
  a resistance tie and no resistance change), a toggle row and a skip line; each returns a key present in **both**
  tables, and the rendered string has no `{` left.
- SP2. Template lint per S-D (en whole-word, zh-TW substring); zh-TW values contain CJK characters (no untranslated
  English sentence).
- SP3. Numbers: for a fixed set of fake-engine and mock-HTTP views, every number token in the rendered sentence (after
  removing thousands separators) appears in the panel render of the same view; unit-rendered slots (age, seconds) are
  compared as the `age.*`/`rate.*` strings themselves.
- SP4. `window_defs_for(Windows, overlay)` gains `spirit` (transparent, borderless, on top, unfocused, skip-taskbar)
  and creates no panel on capture; `window_defs_for` for window mode and non-Windows equals a frozen copy of today's
  output.
- SP5. Visibility and position (fake platform, fake clock): shown with PoE2 in front, still shown with an app window in
  front, hidden at the first poll after another program comes to the front; five anchors inside the work area on
  1080p and 1440p fake monitors at 100% and 150%; monitor from the last capture's cursor; growth direction per anchor
  for the bubble and for Details, clamped.
- SP6. Mouse (changed 2026-12-04): the window's region is the spirit's box plus the bubble, relative to the window, at
  every anchor and scale; the gap between them is outside it; `SpiritSize` out of range is refused; the shape is one
  raw op posted to the main thread, and the spirit is never made layered or transparent.
- SP7. Details and focus: the expanded bubble's DOM equals today's panel DOM for the same view (walk.js), both
  languages; Ctrl+F1, `FocusPanel` and `RestoreNoActivate` target `spirit` when it presents and `panel` otherwise.
- SP8. Closing: linger (Ctrl up + cursor outside N s), linger 0, Close, Esc, Replaced, locked via Ctrl+F3 and Pin,
  with the fake clock; the cursor-distance rule is not applied to `spirit`.
- SP9. Motion: `calm` 30 animated motes, `off` 0 (node test counts animated nodes); paused class after 20 s Idle and
  while hidden (fake clock); `prefers-reduced-motion` gives still; the stylesheet's animations apply only to spirit
  selectors.
- SP10. Safety: `capabilities/spirit.json` = `get_view`, `act`, `get_strings`, `core:event` listen/unlisten, nothing
  else; `spirit` registered in `tauri.conf.json`; CSP string unchanged; text as text nodes; no image file added.
- SP11. Settings: the three new settings validated (ranges, enums), round-trip through `settings.json`, shown in the
  settings window and the localhost page in both languages; a broken value falls back with a note; no `presenter` key exists (an
  old file carrying one is accepted and the key ignored).
- SP12. Layout check (`layout-check` feature): collapsed bubble and Details at 360 and 420 px with a long zh-TW item
  name and a long error line; nothing cut off.
- SP13. Red on old (1cddc12, separate build folder, deleted after): SP1, SP4, SP5, SP6, SP7, SP8, SP10 fail (a compile
  failure of the new test counts as red and is recorded as such). CHANGELOG Unreleased in both languages; README phase
  section and the owner's Windows checklist updated.

## Owner checks on Windows (added to the checklist)
1. The spirit appears at the chosen anchor when the game is in front, stays when the settings window is in front,
   hides when another program is.
2. Clicks on the game around the spirit reach the game; after clicking the spirit or the bubble, the game keeps
   keyboard focus (no-activate held).
3. Ctrl+F2 over an item: bubble with one sentence within ~150 ms; Details shows the full panel content and grows
   toward the screen centre.
4. The anchor setting moves the spirit; it survives a restart.
5. With motion `calm`, no visible frame-rate drop in the game; with `off`, the spirit is still.

## Out of scope (later rounds)
- Dragging the spirit / a free position; motion `full` (60 motes).
- Remnant reward-list OCR (separate gated spec).
- Voice, sound, idle chatter, random lines, any line not tied to a view state; skins or imported characters.
- Any change to prices, compare numbers, network or engine behaviour; the spirit on macOS.

## Review (Opus, 2026-12-04; Fable unavailable until 2026-12-05 07:00)
Approve with edits. All binding edits applied above: foreground and cursor-poll facts corrected (1, 2); no-activate
re-apply (3); anchor monitor from the last capture's cursor (4); full capability list and registration (5); focus
re-targeting (6); resize/growth rule and `transparent` field (7); `price.range` replaced by values shown (8); non-Windows keeps the panel (9; the Windows fallback was declined by the owner, D1); SP2/SP3/SP4 wording and the red list (10); scope
cuts: drag, motion `full`, per-variant error keys (11); resistance tie-break (12).

## Owner decisions (2026-12-04, after review)
- D1. **The cursor panel is removed on Windows**: no `presenter` setting. Windows overlay mode always presents through
  the spirit. Kept as today only where the spirit cannot exist: non-Windows (the Paste-window flow, development) and
  window mode (`panel_mode: "window"`, an ordinary window, not the cursor panel).
- D2. Default anchor `rm` (right edge, vertically centred).
- D3. Linger default 6 s (Ctrl released and cursor outside the window).
- D4. Not answered; this round ships the five fixed anchors (review scope cut), dragging stays a later round.
