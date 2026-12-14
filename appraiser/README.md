# appraiser

使用說明（繁體中文，附截圖）：[docs/guide-zh-TW.md](docs/guide-zh-TW.md)

A price checker for Path of Exile 2 items, written in Rust. This directory is a Cargo workspace,
independent of the Python harness in the rest of the repository.

This project is not affiliated with or endorsed by Grinding Gear Games.

## Phase 1: what it does

Phase 1 is a command-line tool for PoE2, English item text and the international realm:

- parses an item copied from the game with Ctrl+C (plain copy) or Ctrl+Alt+C (advanced copy);
- matches each modifier line to its trade-site stat id, using a data pack generated from
  Path of Building's data;
- builds the trade2 search request and a browser link to the trade site;
- optionally searches the trade site anonymously and summarises the cheapest listings, per
  listing currency (no currency conversion yet).

There is no GUI, no hotkey and no screen reading.

## Phase 2: pricing depth, realms and languages

- **Realms and languages.** `--realm intl|tw`. Item text in English or Traditional Chinese is
  detected from the `Rarity:` line. Traditional Chinese text is matched against the TW site's stat
  list, which `appraiser data refresh --realm tw` fetches first. Supported: intl with English
  text; tw with Traditional Chinese text (no poe.ninja on tw); Traditional Chinese text on intl for
  rare and magic equipment, through stat ids and category; from phase 4.3 also currency and other
  stackables (by their trade-site id) and uniques (identified from their modifiers), see below.
  Gems and `--base` need an English name there and are refused. English text on tw is refused.
- **poe.ninja** (intl only): currency rate in the primary currency and in exalted, the 7-day
  change and daily points, volume, and the stack total; unique prices with listing count and a
  low-confidence label; a converted estimate of trade listings in exalted and divine. Data is
  fetched lazily per type, cached for 30 minutes in the user cache folder (`--ninja-max-age` may
  only raise that), and a cached copy up to 24 hours old is used, labelled stale, when a refresh
  fails. `--source auto|ninja|trade|both` picks the source (auto: poe.ninja for currency,
  poe.ninja plus trade for uniques, trade otherwise; on tw the bulk exchange for currency).
- **Pseudo totals** for rare and magic equipment: total elemental resistance, chaos resistance,
  life, mana and attributes, summed over every modifier of the item. Our sum is a lower bound of
  the site's own pseudo value (we add only the stats our table lists), so its `min` never excludes
  the item itself. Lines that make up a total are absorbed into it and listed as such;
  `--no-pseudo` gives the phase-1 request.
- **Property and item filters** (opt-in): `--props dps,pdps,edps,aps,crit,ar,ev,es,block,spirit`
  from the copied properties (quality is not normalised: values are taken as copied),
  `--ilvl-min N`, `--corrupted yes|no`; waystones are searched by their tier.
- **Mechanism per modifier**: `--mechanism <index>=fractured|explicit|desecrated|crafted|rune|any`
  (`any` sends a `count` group over the groups the realm lists).
- **Bulk exchange** for stackable currency (`--have <id>` overrides what you pay with). The
  offer fields were checked against a live response (phase 3): the buyer pays `exchange.amount`
  and receives `item.amount`, and the summary's median landed near poe.ninja's rate. Since phase 3
  the summary resists price fixing: an offer counts only when its amounts are positive and its
  stock (when given) covers its get amount; the reference ratio is poe.ninja's rate for the pair
  on intl (cached or fetched under the usual rules), otherwise the plain median of the counted
  offers; offers below half or above twice the reference are set aside as outliers. The line shows
  offers counted, outliers set aside, the lowest and median ratio of the rest, their total stock,
  the reference used, and `few` when fewer than 3 remain. Stock never weights the median.
- **Tiers** inferred from PoB's mod tables, labelled `inferred` (tier 1 = best, as the game
  counts since phase 4.1; a stated tier from advanced copy is shown as stated and a disagreement
  is noted; when the game counts more tiers than our table, the note says the counts differ).
- **Unidentified uniques**: `appraiser candidates <item>` lists every unique on the base;
  `price --name <unique>` searches one of them by name.
- **Related items**: pricing a Calamity Fragment lists the other fragments of the set and the
  uniques its boss drops (derived from PoB's source lines).

## Phase 3: the Windows tray application

`appraiser-tray` (crate `appraiser-app`) is a tray application for PoE2 on Windows, built on
Tauri 2 with a hand-written HTML, CSS and JavaScript front end embedded in the binary (no npm, no
bundler, no dev server):

- **Ctrl+F2 over an item** (`Ctrl+D` before phase 4.1; only while the game is in front; the hotkey is released for every other
  program) sends the game's own copy keys, waits for the clipboard to change (up to 300 ms), reads
  the item once, and puts your previous clipboard text back. A second press during a capture is
  dropped. Plain copy is the default; `copy_mode: "advanced"` in the settings file uses
  Ctrl+Alt+C.
- **The panel** opens 12 px right of and below the cursor, kept inside the monitor's work area. It
  is a borderless, always-on-top window that is never focused and works by mouse: tick filters,
  change bounds (the number fields' arrows step them), Search, Trade (opens the trade site),
  Report (opens a pre-filled GitHub issue with the item text, the request body, version and realm;
  nothing private), Close. It closes when Ctrl is up and the cursor has left it, on Close, or when
  a new capture replaces it.
- **Pricing**: uniques and currency stacks price at once (poe.ninja, the bulk exchange); rares
  wait for Search. A worker thread owns the network clients, so the interface never waits on the
  network; the panel shows a countdown while the rate limiter waits, and the error states (no
  data pack, unsupported item, Cloudflare challenge with the browser link, invalid-request stop,
  network). Searches are reused for 5 minutes and poe.ninja data for 30. Closing the panel drops
  requests not yet sent; one already on the wire finishes and its result is cached.
- **Tray menu**: Paste an item… (a window with a text box and Parse, the entry point on macOS),
  Settings… (since phase 4 an editable form), Log, Open settings folder, Refresh leagues, the
  version, Quit. The icon is drawn by our own code: `build.rs`
  writes it into the git-ignored `crates/appraiser-app/icons/`.
- **Settings** live in `settings.json` under `%APPDATA%\poe2-harness-appraiser` (realm, league per
  realm, status, tolerance, pseudo, copy mode, hotkey, panel width, font size). A broken file is
  kept aside as `settings.json.bad` and defaults are used, with a note.
- **Traditional Chinese** uses the system webview's own font fallback; no font is shipped.
- **Data pack**: `--data-dir`, then `data` beside the executable, then `APPRAISER_DATA_DIR`, then
  the checkout's `data/generated`.
- **Rate-limit state** is the command line's own file (`limiter.json` in the user cache folder,
  under the same lock), so a block or a spent window seen by one is respected by the other.
- **Front-end safety.** Each window can call only its own commands (phase 4: `get_view`, `act`,
  `paste_parse`, `get_settings`, `set_settings`, `refresh_leagues`, `get_log`, `menu_action`,
  `localhost`, split per window) and listen to one event (`view`); no window has a file, shell,
  HTTP, clipboard or opener permission. Actions are a closed set checked in Rust
  (indices in range, finite numbers, no URL, path, host or league from the page); Trade and Report
  links are built in Rust. Text reaches the page only as text nodes (no `innerHTML`). A strict
  Content-Security-Policy allows only the app's own files and its IPC, and the webview refuses to
  navigate anywhere else or open new windows.
- The tool never reads game files or game memory. It reads the screen only for the Remnant reward
  list and the "I have" list (below): one copy of the game window, in memory, once per press of the
  reward key. Windows
  APIs used: listed at the top
  of `crates/appraiser-win/src/lib.rs`.

`appraiser-tray --self-test` builds the application state without a window or webview, builds
and serialises the view of an embedded synthetic item, runs the `get_view` and `act` commands,
and exits 0 without any request. The front end's tests run with the installed Node's built-in
runner (`node --test`, Node 20 or later), started by `cargo test`, which lists the test files
itself and passes each one to Node (no glob pattern is needed from Node).

**What has been verified, and what has not.** Phase 3 was built and reviewed on macOS. The
capture flow, key plan, overlay rules, pricing jobs, links, settings and the command bridge are
tested there with a fake platform and mock HTTP; the front end's rendering is tested in Node
against a stand-in DOM; the app builds and runs on macOS with the system WebKit view. The
Windows crate has **not** been compiled for Windows yet (the local Windows type-check is pending);
CI compiles it once the workflow runs. **Nothing has been run on Windows, in WebView2, or seen
working with the game.** Until the owner's checks below are done, treat the tray application as
untested on Windows.

Owner's checks on Windows, with the game (build with `cargo build --release -p appraiser-app` and
put a data pack beside the executable; PoE2 windowed or borderless):

1. The tray icon appears; no window opens; no network traffic at start.
2. The price-check hotkey (Ctrl+F2) over an item opens the panel next to the cursor within about 150 ms (the line
   `hotkey to panel shown: N ms` in `tray.log` in the settings folder is the measurement), and
   the game keeps keyboard focus.
3. The panel closes when Ctrl is released and the cursor has left it, and stays while either holds.
4. The hotkey in another program (a browser) does what that program does.
5. The clipboard holds its previous text after a price check.
6. A rare waits for Search; a unique and a currency stack price at once; Trade and Report open the
   browser with the right page; the countdown shows when requests are made quickly.
7. Advanced copy mode on a few items, and the same items saved as text through
   `parse --check-dir`, including the tier-convention count of TI4.
8. A Traditional Chinese client, if used: text displays, and the class names match.
9. Exclusive fullscreen: the panel is expected not to show; this is a stated limit.
10. The page looks right in WebView2: Chinese text displays, nothing is cut off at the panel's
    width, and the panel shows no white flash when it appears.

## Phase 4: overlay parity

- **Locked panel.** `Ctrl+F3` (`Ctrl+Alt+D` before phase 4.1) makes the same single capture and opens the panel locked: it
  stays when Ctrl is released or the cursor leaves, and closes on Close, on Esc while it has
  focus, or on the locked hotkey pressed again with no item under the cursor. A new capture
  replaces its content in place. The Pin control locks a transient panel. A locked panel can be
  dragged by its header; the position is remembered per mode and re-clamped to a visible screen
  at start. While a panel is locked, the Ctrl and cursor checks do not run.
- **Window mode** (`panel_mode: "window"`, after a restart): the panel is an ordinary window that
  stays open and can be focused; captures replace its content.
- **Focus toggle.** `Ctrl+F1` (`Shift+Space` before phase 4.1; rebindable, or empty to disable; registered only while the
  game or one of the app's windows is in front): with a panel open it gives the panel keyboard
  focus, so bounds can be typed (Enter searches, Tab moves, Esc returns to the game); pressed
  again it gives focus back to the game window. With no panel open it opens the floating menu.
  It is a window-focus change only; no key is ever sent to the game.
- **Floating menu**: the league chooser (stored leagues only), the rate-limit state, the
  divine-to-exalted rate and its 7-day change from the poe.ninja cache only (no request; it
  appears after the first price check), and Paste an item, Settings, Log, Refresh leagues (the
  one entry that sends a request).
- **Editable settings.** The settings window edits every setting; one validation function checks
  each change (ranges, the five statuses, the three exchange statuses, `#rrggbb` accents,
  hotkeys that differ and are not reserved) and nothing is half-applied. Hotkeys are recorded by
  pressing them and re-register at once; realm, panel mode and the localhost switch take effect
  after a restart and are marked so.
- **Appearance**: four themes of our own (`dark`, `light`, `slate`, `sand`), an accent colour,
  font size, panel width and opacity. A custom background is a file you put into the settings
  folder (tray menu: Open settings folder) as `background.png`, `.jpg` or `.webp`, at most 2 MB;
  it is checked by size and file signature, never decoded by the app, never sent anywhere.
- **Log window** (tray and menu): the last 2,000 lines with category and text filters, from
  `tray.log` in the settings folder (rotated at 1 MB, lines older than 7 days dropped). It holds
  timings, state changes, request lines and setting names; never item or clipboard text, search
  bodies, account names or the localhost token. `log_level`: `errors`, `normal` (default) or
  `verbose` (adds the rate-limit headers of each request).
- **Exchange default**: bulk exchange requests use status `any` (`--status online` or
  `onlineleague` still work); the line names the status, and a book with fewer than 3 usable
  offers or more than 80% outliers is reported as too thin to price, with no median.
- **The settings page on localhost** (optional, off by default; turn `localhost` on and restart,
  then start it from the settings window). It is a small server built into the app that listens
  only on `127.0.0.1`, on a port the system chooses, under a random 128-bit path token that is
  new at every start, and stops when you press Stop, when the app quits, or after 10 minutes
  without use. It serves the settings page and reads and changes settings, nothing else (no
  prices, no items, no log). It cannot be reached from other machines. Anyone on this computer
  who can read the URL while it runs can change your settings (within the same validation as the
  settings window; nothing outside settings). The app opens the URL in your browser itself.

**Verification for phase 4.** Everything above is tested on macOS with the fake platform, mock
HTTP, plain TCP clients against the localhost server, and Node's built-in test runner for the
front end. The Windows additions (`SetForegroundWindow` and `IsWindow` to give focus back to the
game, `ShellExecuteW` for the settings folder, the no-activate style removed and restored, three
hotkeys on the hotkey thread) have **not** been compiled for Windows locally or run there.

Owner's checks on Windows for phase 4 (after phase 3's ten):

11. If a window shows blank, check the log for a refused navigation first; `about:blank` is
    allowed, any other refused URL at start is a finding to report.
12. The locked hotkey opens a panel that stays; Pin locks a transient one; dragging works and the
    position is remembered.
13. The focus hotkey (Ctrl+F1) gives the panel keyboard focus, typing a bound and pressing Enter
    searches, and the hotkey or Esc returns input to the game with no stuck modifier.
14. The focus hotkey with no panel opens the menu; it closes on Esc and the game has focus again.
15. A rebound hotkey works immediately; a reserved chord is refused in the settings window.
16. Each theme, an accent, a font size and a background file look right in WebView2.
17. The localhost page opens in the browser, changes a setting, shows restart notes, and stops;
    the same URL from another device on the network does not connect.
18. Window mode after a restart: an ordinary window that stays open and can be focused normally.

## Phase 4.1: fixes from the first run on Windows

The owner ran phase 4 (5792e59) on Windows 11 with a Traditional Chinese client on the
international realm. **What worked there:** the data generator (after an antivirus exclusion,
below), `--self-test`, the command-line price check of a zh-TW item, and game detection with the
hotkey. **What this round fixes:**

- **No request without a league.** The tool never sends a search, exchange or poe.ninja request
  with an empty league (the command line exits 2 for `--league ""`). In the tray, a panel without
  a usable league shows "Choose a league first", a "Get the league list" button (one request,
  only when pressed) and then the stored leagues to choose from; the choice is saved and the item
  priced as if just opened.
- **Traditional Chinese text on either realm** is matched against the TW lists, which are needed
  once: press "Download them now" in the panel (three requests to the TW site), or run
  `.\target\release\appraiser.exe data refresh --realm tw`. Without them the panel says so and
  tries nothing.
- **Traditional Chinese on the international realm (phase 4.3).** Opening a Traditional Chinese
  currency or other stackable on intl **sends a bulk-exchange request at once** (one request, by
  the item's trade-site id; the name is shown as copied), with poe.ninja by the same id. An item
  search by name needs the English name from the international static list; when that list is not
  cached, Search is not offered and the panel says why (the exchange still runs). A unique is
  identified from its modifiers only when the match is strong (at least 80% of its matched
  modifiers explained and 80% of the unique's own covered, from three or more agreeing, with a
  clear runner-up); otherwise the panel offers candidates and searches nothing until one is
  chosen. "None of these: search by its modifiers" is always offered.
- **Refreshed lists are picked up** at the next capture or paste (a refresh from the command line
  while the tray runs included), and the tray menu has "Reload data".
- **Tier 1 is the best tier**, as the game counts.
- **New default hotkeys**: price check `Ctrl+F2`, locked panel `Ctrl+F3`, focus toggle and menu
  `Ctrl+F1` (they keep Ctrl because the panel closes on Ctrl release). An existing settings file
  keeps what it holds; rebind in Settings… ("Press keys") or in `settings.json`. A chord on a key
  the game often binds (W, A, S, D, Q, E, R, F, T, Space, digits) is accepted with a warning.
- **A blocked copy key** says so: "The copy key could not be sent. Security software or a game
  running as administrator can block it." It is no longer reported as "no item".
- **One instance**: a second start exits quietly (a lock file, `tray.lock` in the settings folder).
- The localhost page drops a request that takes longer than 10 seconds in total.

**First use, in order:** start `appraiser-tray`; the settings window opens on the first start
(that is, while there is no settings file yet: it opens at every start until something is saved) and
names the three hotkeys; press Refresh leagues; choose your league; press Save; price check an
item. From the settings file instead: set `"leagues": {"intl": "<league id>"}` (ids from
`appraiser leagues`) in `settings.json` in the settings folder and restart.

**Building on Windows:** run `rustup update stable` first; the workspace needs Rust 1.89 or later.
An older compiler stops with an error such as
`package ... cannot be built because it requires rustc 1.89 or newer`.

**Antivirus:** one antivirus product's heuristic flagged a freshly built, unsigned
`appraiser-datagen.exe` and removed it, which stops the data step. That program loads Path of
Building's Lua data files with an embedded Lua interpreter limited to its table, string and maths
functions, reads PoB's `.git/HEAD` (following the submodule's `gitdir` pointer) to record the
commit, and writes four JSON files; it makes no network request and reads nothing else. The
remedy is to exclude the `appraiser\target\` folder from scanning, not to turn protection off.

**Reading `--self-test` on Windows:** `appraiser-tray.exe` is a windowed program and prints
nothing in a terminal. Its result line and exit status are also written to `self-test.txt` in the
settings folder (overwritten each run), or capture the output with
`Start-Process -Wait -PassThru -RedirectStandardOutput out.txt .\target\release\appraiser-tray.exe -ArgumentList --self-test`.

**Still unseen on Windows:** the overlay's timing and focus items of the owner's list (2, 3, 5,
6, 9, 10 to 18), which the report does not cover, and everything this round changes; CI compiles
the Windows crate on every push.

## Phase 4.2: second Windows retest, and the interface language

The owner confirmed phase 4.1's fixes on Windows. This round:

- **Interface language.** The panel, menu, settings, log window labels and tray menu are in
  Traditional Chinese by default (the owner's choice), or English, or "auto" (follows the language
  of the last item you checked). Switch in the settings window or the floating menu; it changes at
  once. Item text, modifier text, ids, currency ids, the log's lines, the Report body and the
  command line stay as they are. Chinese terms follow the TW client and trade site (聯盟, 稀有度,
  階級, 偽屬性, 混沌石, 崇高石, 神聖石).
- **Every setting has a short help line** under it, saying what it changes, when it takes effect
  and any caution (for example, a hotkey on a movement or skill key will clash).
- **Converted prices in chaos, exalted or divine.** A three-way control on the panel (also in the
  settings) shows the converted estimate, each listing's converted value and the menu's rate in
  the chosen unit, from the poe.ninja rates already fetched; it changes at once with no request,
  and the rate's source and age are shown once. Divine shows 2 decimals; exalted and chaos whole
  numbers from 10 up and 1 decimal below. On the TW realm (no poe.ninja) or without a rate, prices
  stay in their own currencies with one note; no rate is ever guessed.
- **Background image from the settings window.** Choose a PNG, JPEG or WebP of at most 2 MB; the
  app copies it into the settings folder and shows it at once, or removes it. The page sends only
  the image's bytes, never a path or name. The localhost settings page cannot upload images.
- **A configured league is kept** in the settings window even when it is not in the stored list
  (it is marked), and saving without touching it never changes it.
- **The panel fits 420 px**: each modifier is two lines (the modifier with its bounds, then the
  tier as `T4 / 4 (range)`; the PoB mod key is a hover title only). Measured on this Mac's system
  webview with `cargo run -p appraiser-app --features layout-check -- --layout-check zh-TW` (and
  `en`): no horizontal scroll and no field overlapping text, in both languages. WebView2 on
  Windows is for the owner's list.
- **Tolerance** rounds the allowance down (see `--tolerance` below); search bounds are slightly
  tighter than before (52 at 10% is 47, not 46).
- **Converted estimate** names its lowest listing's own price and, when that is a stray currency,
  the lowest among common currencies (the CLI says the same).
- A start that cannot create `tray.lock` exits with code 3, says why on standard error and writes
  the same line to `startup-error.txt` in the system temporary folder.

**Line endings on an existing Windows clone** (since phase 4.1's `.gitattributes`): first make
sure `git status` shows nothing to commit (commit or stash otherwise), then run
`git rm --cached -r -q .` followed by `git reset --hard`. The second command rewrites the working
files with LF line endings and **discards uncommitted changes**, which is why the first step
matters.

Owner's checks added for this round: at width 420 with the Chinese client, no horizontal scrollbar
and no overlapping fields on an item with a long-key modifier; with the Chinese interface, the
panel, menu, settings, log and tray menu show no English interface text and nothing is cut off;
switching language in the menu changes everything at once; the unit control and the background
upload work in WebView2.

## Loop round 5: waystones, tablets, unrevealed modifiers, tier levels

- **Waystones and tablets** are searched by category (`map.waystone`, `map.tablet`) and rarity. A
  waystone sends its tier (a row, on) and starts with its modifiers unticked; a tablet sends its
  modifiers and, when the copied text states them, its remaining uses (a row, on).
- **Waystone property lines** are matched against a small table of names (the site's own filter
  labels, plus a few names the game is believed to use, marked "assumed" in
  `crates/appraiser-core/src/endgame.rs`). A known line becomes a row, off until ticked; any other
  line is listed under "Not used in the search" and never sent. `parse --check-dir DIR` prints each
  property line of a waystone or tablet and what it was bound to, so real copies can settle the
  assumed names. In the command line, `--map-filters map_bonus,…` ticks rows.
- **Unrevealed desecrated modifiers** (`Desecrated Prefix` / `Desecrated Suffix`) are counted, one
  row per kind, off until ticked (`--unrevealed` in the command line).
- **Tier lines** name the item level each candidate tier needs.
- `--layout-check <lang> waystone` measures a waystone with every row.

## Item compare: a copied item against your build

English client items only for now (Traditional Chinese items come later).

- **Saving your build.** Open the paste window (tray menu: **Build code…**) and paste your Path of
  Building export code — the code itself, not a pobb.in or poe.ninja link (links are never
  opened). Path of Building, running inside the app as a second `appraiser-tray --engine` process
  with no network connection, loads it; the code is then stored as `build.txt` in the settings
  folder and the paste window, the settings window and the panel show a build line: class,
  ascendancy, level, main skill and the date it was saved. A code PoB cannot read, a Path of
  Exile 1 build or a link is not stored and the window says why. The settings window has **Remove
  build** (deletes `build.txt` and stops the engine).
- **Main skill**: as the harness's `compare`, the check-up's highest-value socket group
  ("automatic"). Under the build line, the settings window lists every socket group with a value
  (skill, weapon set as PoB resolves it — Set 1, Set 2, or Both and the set it uses — and level)
  to choose the main skill the compare measures instead; the choice is stored as `build-main.txt`
  in the settings folder (index, skill name, weapon-set label), cleared by a new paste or Remove
  build, and falls back to automatic with a note when the build no longer holds it. The build line
  and the compare section say which main skill is used and "(automatic)" or "(chosen)"; the
  section also names the weapon set compared against: a Set 2 skill compares against weapon set 2.
  The localhost settings page shows the build line but no picker.
- **Idle stop**: the setting `engine_idle_minutes` ("Stop PoB when idle": never, 10, 30 or 60
  minutes; never by default) stops the engine process after that long without a compare. The build
  stays saved; the next compare shows "starting PoB…", loads the build and its main skill again and
  answers as usual.
- **A build from a newer Path of Building** (a passive tree version or target version this
  appraiser's PoB does not know) is refused and not saved: the paste window says it was made with
  a newer Path of Building than this appraiser's (its PoB version) and to update appraiser when a
  new version is out. The build line always shows the engine's PoB version. After any build PoB
  refuses or cannot read, the engine process is restarted for the next load.
- **The compare section.** With a build saved, a captured or pasted English item's panel gains
  **Compare with my build** under the prices: "calculating…" until PoB answers, then one row per
  slot the item can go in: the slot and the equipped item (or "empty"); the main skill's multiple
  and Full DPS's ratio (n/a when the build's Full DPS is 0); the EHP change in percent; life and
  energy shield changes; each resistance whose value changes (with its maximum when it drops
  below it); attribute changes; requirement notes; the two-handed off-hand note. A flask or
  charm gets one "Activating this flask/charm" row, measured as PoB's item tooltip measures it
  (the equipped ones are named for reference); a jewel gets one row per allocated passive tree
  socket and item jewel socket, in PoB's slot order, tree sockets numbered as PoB numbers them.
  Slots not compared (the other weapon set) are listed. The values are PoB's
  numbers; the panel says nothing about which item to take. Prices never wait for the compare,
  and a compare that fails says so in one line and is tried again with the next item.
- No build saved: no section and no engine process. The engine is started at launch when
  `build.txt` exists, and stopped by Remove build and on quit.
- `--layout-check <lang> compare` measures the panel with a three-row compare section;
  `--layout-check <lang> settings` measures the settings window with the main-skill picker;
  `--layout-check <lang> jewel` measures the panel with a five-row jewel result.

## The spirit: a particle-spirit butler in place of the cursor panel (Windows)

docs/research/2026-12-04-appraiser-spirit.md. In overlay mode on Windows the cursor panel is
gone: a capture's result comes from the spirit, an original character of glowing motes drawn by
the app's own CSS (no image file, no game art). There is no AI behind it: every sentence is a
fixed template of the string tables filled with values the panel already shows.

- **The spirit window** is borderless, transparent, always on top, never focused and not in the
  taskbar. It is shown while PoE2 is in front (checked every 250 ms with the hotkeys), kept while
  one of the app's own windows is in front, and hidden for any other program. It sits at
  `spirit_anchor` — `tl`, `tr`, `bl`, `br` or `rm` (the right edge's middle, the default) — 16 px
  from the edges of the work area of the monitor of the last capture. It cannot be dragged in
  this round. Clicks pass through: the window ignores the cursor except while the cursor is over
  the spirit or the bubble (checked every 50 ms), and the no-activate style is set again after
  every change, so the game keeps keyboard focus.
- **Looks**: teal and slowly drifting (ready, a result shown); bright teal with orbiting motes (a
  search in flight, a rate-limit wait, PoB calculating); amber (no listings, an error, a stop,
  something to do). `spirit_motion` is `calm` (30 motes, transforms and opacity only, resting
  20 s after the last change and whenever the window is hidden) or `off`; the system's reduced
  motion always stops it.
- **The bubble** opens with each capture toward the screen centre: a state label, one sentence
  (the lowest and median price of the first listings line, the poe.ninja or exchange price, the
  compare's first row in one line with the largest resistance change — a tie goes to fire, cold,
  lightning, chaos — an error as today's message, a busy or wait line), and Search (when the item
  waits for it), Trade, Copy link, Details, Report and Close. **Details** grows the bubble into the
  whole panel (the same tree as the panel), where filters, Search, the focus hotkey and locking
  work as before. It closes on Close, on Esc, on the next capture, or `spirit_linger_s` seconds
  (0–60, 6 by default; 0 keeps it) after Ctrl is released with the cursor outside it; a locked
  bubble (Ctrl+F3 or Pin) stays. The sentences say nothing about which item to take.
- **Window mode and macOS** keep the panel window unchanged. The spirit window has the panel's
  commands only (`get_view`, `act`, `get_strings`, the `view` event); the Content-Security-Policy
  is unchanged.
- `--layout-check <lang> spirit`, `spirit-error` and `spirit-details` (each optionally `:360` for
  the bubble's width) measure the bubble with a long Chinese item name, a long error line, and the
  whole panel inside it.
- **The Windows smoke test** (docs/research/2026-12-04-appraiser-windows-smoke.md; CI job
  `smoke (windows-latest)`, and the release workflow's `smoke` job, which the draft release waits
  for). `appraiser-tray --smoke <out> [--smoke-fault tao-flag|layered|hang]`, built only with the
  `smoke` feature (never in a release build), starts the real tray application on the runner with
  a decoy "game" window (a copy of the binary under the game's executable name, one solid colour),
  no network and every file under `<out>`. It opens bubbles, expands and collapses Details,
  replaces a bubble, shows an error bubble, closes it, hides and shows the spirit, moves it to the
  five positions, switches the language and runs the focus toggle, and after each step checks what
  Windows reports about the spirit window (visible, extended styles, rectangle, shape, DWM frame,
  the web view's child window, the foreground, the page's painted signal, a stable rectangle) and,
  when the screen can be read, its pixels against the decoy's colour (drawn, no box, nothing when
  hidden). A watchdog thread reports a hang. Each built-in fault (`tao-flag`, `layered`, `hang`) must fail the run at its step; `shadow`
  is not run because DWM draws no shadow on a window with a region, so it cannot fail. The start
  order is the real one (the decoy, as the game, first): the app must not take the foreground
  from it. The foreground lock timeout the run lowers is put back when it ends. The
  report (`<out>/smoke.json`) is printed to the job log. It cannot check DPI scaling (runners are
  at 100%), the real game's fullscreen modes or clicks reaching the game.

Owner's checks on Windows for the spirit:

1. The spirit appears at the chosen position when the game is in front, stays when the settings
   window is in front, and hides when another program is.
2. Clicks on the game around the spirit reach the game; after clicking the spirit or the bubble,
   the game still has keyboard focus.
3. Ctrl+F2 over an item: a bubble with one sentence within about 150 ms (`hotkey to bubble
   shown: N ms` in `tray.log`); Details shows the whole panel and grows toward the screen centre.
4. Changing the spirit's position in the settings moves it at once; it survives a restart.
5. With motion `calm`, no visible frame-rate drop in the game; with `off`, the spirit is still.
6. The bubble closes 6 s after Ctrl is released with the cursor away, and stays when locked.

## The Remnant reward list (docs/research/2026-12-05-appraiser-remnant-pricing.md)

The game does not copy the rows of the Runes of Aldur remnant list, so the price key cannot read
them. Over that list, press the **reward key** (`Ctrl+F4` by default; settings: "Reward list key",
empty turns it off):

- One press makes **one** copy of the game window's client area into memory (a screen copy of the
  foreground game window; never saved, never sent, nothing sent to the game), and Windows' own
  text recognition reads its left part in the client's language (settings: "Reward list language";
  Automatic follows the last copied item). A second press while a scan runs is dropped.
- Each `<N>x <name>` row is matched exactly on the realm's item lists (a short table of known
  reading confusions aside; nothing is guessed) and priced as N × poe.ninja's exchange value, at
  most three item types per list, through the same cache as a price check. The Taiwan realm shows
  the rows without prices (poe.ninja has none for it).
- The spirit says how many options the list has and which has the highest total; the bubble lists
  the rows in screen order with their totals ("not recognised" rows as read). Details shows the
  unit prices and the lines as read (they are never written to the log; the log says only how many
  rows were read and how long it took).
- Needs windowed or borderless mode (exclusive fullscreen gives a black copy, which is reported),
  and the text recognition of the client's language (for Traditional Chinese: Windows Settings >
  Time & language > Language > the optical character recognition feature).

Owner's checks in the game (this round):

1. The copy is not black: windowed and borderless.
2. Two or three real lists at your resolution (and at 1080p if you can): Details shows the lines
   as read; tell us which rows came out "not recognised" and how they were read.
3. The Traditional Chinese text recognition is present on your Windows (the spirit says so if not).
4. With the spirit at a left corner, the list is still read (rows under the spirit are skipped
   and the bubble says so).
5. `Ctrl+F4` clashes with nothing in the game.

## The "I have" list (docs/research/2026-12-07-appraiser-holdings-pricing.md)

The same key prices the currency exchange's item picker with its "I have" (我擁有的) filter on:

- The one copy per press now reads the **left 60%** of the game window (the picker sits in the
  centre, ending at about 56% of the width); the Remnant list is still read only from the left
  40%, at the same scale as before at 1080p, 1440p and 4K (wider than 16:9 is not checked).
- If a Remnant row is on screen, the press is a Remnant list as before. Otherwise names are
  matched exactly on the realm's item list (wrapped names joined; an uncut gem with its level is
  shown without a price), and each cell's small quantity (white, over the icon's top-left corner)
  is read in a **quantity pass** (round 2): one capture, at most two recognitions. The app cuts the
  icon corner of every name from the same capture in memory, keeps only near-white pixels (black on
  white, specks dropped), lays the tiles out in one picture and reads that once more; the tile's
  number wins over what the first read saw beside the name, which fills in when a tile gives
  nothing. A name counts as a cell when a quantity was read for it, or when it starts at another
  name's column edge and its icon corner shows white digits (section headers have no icon). A cell
  whose quantity was not read shows as `?` and is left out of the total. If the second read fails,
  the first read's result stands.
- **The quantities are small text read by text recognition and may be misread, so the totals are
  approximate.** Details shows the text read for each row so you can check it.
- The bubble lists the rows by total, highest first (at most 12; the rest in Details with unit
  prices), the priced total, and the spirit says how many items it has seen ("seen", not "all":
  the list scrolls). While the bubble is open, each press **adds** what the list shows now: the
  same item keeps its latest quantity, new items are added; closing the bubble, the linger time
  ("Bubble stays (seconds)", 6 by default), a Remnant list, or a change of league, realm or language starts
  afresh. Nothing is scrolled for you and nothing is sent to the game.
- Prices: every exchange type present is asked of poe.ninja once (up to 14 types), through the
  30-minute cache, so the first press can take a few seconds and later ones are immediate. The
  Taiwan realm shows names and quantities without prices.
- Prices under 10 keep two significant digits (0.03, 0.42, 2.4) instead of rounding to 0.
- Names, quantities and totals are never written to the log (it says only how many rows were read,
  how many tiles the quantity pass read and how long each read took), to any file, or into a report
  link; the mosaic is never stored or logged.
- Development: `appraiser dev tiles <png> <words.json> <out-mosaic.png> <out-rects.json>` runs the
  same name stage and tile builder on a saved screenshot and word boxes (no screen, no network;
  writes only the two given paths), to re-check the quantity pass with another recognition engine.

Owner's checks in the game (this round):

1. The small quantity numbers read correctly: Details on two or three screens at 1440p.
2. Wrapped names (two-line rune names, an uncut gem with its level) come out as one row.
3. The first press's wait for prices.
4. The spirit's anchor does not cover the picker (cells under it are blanked and keep their earlier
   values).
5. Whether the default linger is long enough to scroll and press again (owner decision D6).

## After a game patch

The tool has no automatic update; it keeps working, degraded and honest about it, with what can be
refreshed at run time:

1. Press **Update the lists** (in the panel's patch-day note, or in the floating menu) for the
   current realm, or run `appraiser data refresh --realm intl` (or `tw`). This fetches the trade
   site's stat, item and static lists (three requests, only when pressed). A list that does not
   parse, or has under half the usable entries of the one in use, is kept aside as
   `<kind>.json.rejected` and the previous list stays in use; the panel and the log say so.
2. If modifiers still do not match, regenerate the data pack:
   `git -C ../vendor/PathOfBuilding-PoE2 pull` and
   `cargo run -p appraiser-datagen -- --pob ../vendor/PathOfBuilding-PoE2 --out data/generated`.
3. Meanwhile: the search uses the modifiers that did match (the panel says how many of how many
   lines it understood), an unknown item class is searched without a category, the Trade link and
   Copy link work, and Report sends the item text and, when the site answered in an unknown form,
   that answer's key names (never its values). The settings window and the menu show a Data line
   with the pack's date and the lists' fetch dates.

## Commands

Run from `appraiser/`:

```
# once, and after updating vendor/PathOfBuilding-PoE2: build the data pack
cargo run -p appraiser-datagen -- --pob ../vendor/PathOfBuilding-PoE2 --out data/generated

cargo build --release
appraiser parse item.txt              # modifiers and their stat ids (no network)
appraiser query item.txt --league L   # the trade2 request body (no network)
appraiser link item.txt --league L    # browser link to the trade site (no network)
appraiser price item.txt --league L   # search + fetch, then a listing summary
appraiser price item.txt --league L --dry-run   # request and link only (no network)
appraiser leagues [--realm tw]        # league ids for --league
appraiser data refresh --realm intl   # official stat, item and static lists into the cache
appraiser candidates item.txt --league L   # uniques an unidentified unique can be
```

Item text is read from a file or, with `-` or no file, from standard input. Options:
`--status securable|available|onlineleague|online|any` (default `securable`, Instant Buyout),
`--tolerance 0..100` (percent of each rolled value allowed below it, default 10; the allowance
rounds down, so +4 at 10% stays 4 and 52 at 10% becomes 47; a tier with a single value gets no
allowance), `--mods all|none|2,3,5`,
`--base`, `--listings 1..20` (default 10), `--json` (one JSON document on standard output),
`--data-dir DIR` (else `APPRAISER_DATA_DIR`, else `data/generated` of this checkout).
`appraiser parse --check-dir local/items` parses every `*.txt` in a folder and prints the
matched and unmatched line counts per file. `appraiser <command> --help` documents each command.

Exit codes: 0 success, 2 usage, 3 parse error, 4 network or rate-limit error, 5 Cloudflare
challenge or block.

## Network behaviour

- **Development: the network is switched off for anything cargo runs.** `appraiser/.cargo/config.toml`
  sets `APPRAISER_NO_NETWORK=1` for every cargo-driven run (`cargo test`, `cargo run`, the CI
  steps). Under it the real transport refuses any request whose host is not loopback, at once and
  before a socket opens, with its own error ("the network is switched off"). The test suite needs
  no network: its test sites are local mock servers. An **authorised live run** starts the built
  binary directly (`./target/debug/appraiser …` or the release `.exe`), which this setting does
  not reach; never use `cargo run` for one. The installed tray application is not affected.

- Only `price` and `leagues` use the network. `parse`, `query`, `link` and `price --dry-run`
  never do.
- Hosts: `https://www.pathofexile.com` and `https://pathofexile.tw` (the official trade2 API) and
  `https://poe.ninja`, nothing else. Each client reaches only its own host; every request is
  checked before it is sent, and redirects are never followed. Commands that only parse or build
  requests (`parse`, `query`, `link`, `price --dry-run`) make no request at all, and nothing is
  fetched at start-up.
- Requests are anonymous: no login, no OAuth, and no cookies are sent or stored (no cookie store
  exists). The tool never uses POESESSID or any other session id.
- Every request carries exactly the User-Agent `poe2-harness-appraiser/0.4.1` (the crate version follows
  the product name; no other token).
- Rate limiting follows the `X-Rate-Limit-Policy`, `X-Rate-Limit-Rules`, `X-Rate-Limit-<rule>`
  and `X-Rate-Limit-<rule>-State` headers the site sends, keeps one request per window free for
  your own browser, sends at most one request per 5 seconds until a policy is known, honours
  `Retry-After` (60 s when absent) with a single retry, and blocks while a penalty is active. The
  state is kept between runs in the user cache folder (`APPRAISER_CACHE_DIR` overrides it), so
  separate invocations share one budget. Before waiting, the tool prints how long it waits.
  The state is written to disk after every response and before every wait, so stopping the tool
  with Ctrl-C during a wait keeps a block in force for the next run. A wait longer than 60 seconds
  is not slept through: the tool exits with the rate-limit error and the time to wait.
- With the hidden test options, poe.ninja is used only when a test poe.ninja address is given
  too, so a run against a test trade site never reaches the real poe.ninja.
- poe.ninja is asked at most once per type and run, with at least 300 ms between two requests; a
  429 there is not retried and blocks poe.ninja for its `Retry-After` (or ten minutes).
- poe.ninja 4xx answers do not count toward the invalid-request stop below.
- Other 4xx answers are not retried; three of them within ten minutes stop the client, and that
  stop is kept in the cache folder (`invalid.json`) so it also holds for the next runs.
- Set `APPRAISER_HTTP_LOG=1` to print one line per request on standard error: method, host, path,
  status and the `X-Rate-Limit-*`, `Retry-After` and `cf-mitigated` headers. `APPRAISER_HTTP_LOG=2`
  adds the response's JSON key names (to depth 3, no values; `APPRAISER_HTTP_LOG_DEPTH=1..8`
  changes the depth). An object with more than 8 keys, or whose keys are all hexadecimal hashes,
  is shown as `{<N keys>: <first value>}`, so listing hashes never reach the log. Bodies and other
  headers are never logged.
- On a Cloudflare challenge or block page the tool stops, does not retry and does not work around
  it, and prints the browser link so you can open the trade site in your browser instead.

## Data

The data pack (`data/generated/`) is generated locally from `vendor/PathOfBuilding-PoE2` and is
never committed. Game data belongs to Grinding Gear Games. Tests use a small hand-written mini pack
and synthetic item texts. See `NOTICE.md` for credits and licences.

Data source: `data/unique_names_zh_tw.json` pairs the Traditional Chinese name and base of each
unique with its English name. It comes from [poe2db.tw](https://poe2db.tw/tw/Unique_item) (fetched
2026-12-13; licence CC BY-NC-SA 3.0, not the repository's MIT licence; the names are Grinding Gear
Games' in-game text, collected by poe2db; see `data/NOTICE`). It is built by
`tools/extract_zh_unique_names.py` from a saved copy of the page (no fetch), ships in the release
zip's `data/` folder and is read at start from the data folder; without it, a unique copied in
Traditional Chinese on the international realm is identified by its modifiers as before.
