# Appraiser: a Rust price checker for Path of Exile (design, roadmap, phase-1 gates; registered 2026-12-01, before implementation)

A new component of this repo: a Windows price checker written in Rust, with the feature set of ExileAppraiser as
the target. This document is the design, the phased plan, and the gates for phase 1 only. Nothing is implemented
yet. Later phases get their own gates, written before their code, in this file or a dated sibling.

Process (owner, 2026-12-01): gates → Opus implements → new tests verified red before and green after → Fable reviews
→ commit. No owner sign-off between phases; pushes still need the owner. The questions in section (f) are therefore
answered with defaults, which the owner can overrule at any time.

## Owner decisions this design is built on

- Network: official trade API on `www.pathofexile.com` and `pathofexile.tw`, and poe.ninja. Anonymous only (no
  POESESSID, login or OAuth). Honest, generic User-Agent naming the tool (`poe2-harness-appraiser/<version>`), with
  no repo URL (the owner has not approved sending it to outside services), no email, no spoofing. Obey `X-Rate-Limit-*` and `Retry-After`. A Cloudflare challenge is never bypassed; the user
  is told to open the site in their browser.
- Location: a subdirectory of this repo, as a Cargo workspace. Nothing private is committed: no session ids, no owner
  data, no game art or icons, no poe.ninja dumps. Test fixtures are synthetic item texts written by us.
- Scope: as close to parity as feasible, in phases.
- Platform: **Windows only** (brief updated 2026-12-01; macOS and cross-platform dropped).
- Reference: the third-party repo may be read as source for behaviour (brief updated 2026-12-01). It is never run,
  built or installed, and no code is copied.
- Trade links default to status `securable` (Instant Buyout).

## Sources read for this design

| Source | What was taken | Licence |
|---|---|---|
| `vendor/PathOfBuilding-PoE2` at 601768b (2026-11-10), read-only | `Classes/TradeQueryRateLimiter.lua`, `TradeQueryRequests.lua`, `TradeQueryGenerator.lua`, `TradeQuery.lua`, `TradeHelpers.lua`, `Item.lua`; `Data/ModItem.lua` and siblings, `Data/Bases/*`, `Data/Uniques/*`, `Data/TradeSiteStats.lua`, `Data/QueryMods.lua` | MIT (code); data files are marked "(c) Grinding Gear Games" |
| GGG developer docs, `pathofexile.com/developer/docs`, fetched 2026-12-01 | User-Agent rule, rate-limit headers, third-party policy | official |
| Official trade2 data endpoints, one anonymous GET each on both hosts, 2026-12-01 | `data/leagues`, `data/stats`, `data/items`, `data/static`, `data/filters`: shapes and counts only | official |
| poe.ninja, one anonymous GET of the PoE2 exchange overview, 2026-12-01 | response shape | poe.ninja |
| `github.com/Hsiung-Shao/exile-appraiser` at 7aff92c (2026-11-30), shallow clone, source read only | feature set (README.en.md), endpoints, link shapes, realm model, data provenance (NOTICE.md, data/MANIFEST.json) | MIT (`LICENSE`); its NOTICE lists code and data taken from the projects below |
| Awakened PoE Trade (SnosMe), Exiled Exchange 2 (Kvan7) | licence check only; behaviour known through the repo above, which ports them | MIT, MIT |

Not read: poe.ninja's API documentation page. `poe.ninja/docs/api` answered with a Cloudflare managed challenge to a
non-browser client, so it was left alone. The endpoint paths below come from the reference repo and from the one
successful API call.

---

## (a) Feature analysis

Policy text used below, from GGG's developer docs (third-party policy), paraphrased:

- P-1. Apps should run separate from the game. Executables that interact with the game client or its files are
  forbidden (Terms of Use 7b, 7c, 7i).
- P-2. A macro must be invoked manually by the user. Automated triggers (timers, reacting to file changes, reading
  the screen) are not allowed. Each invocation has one fixed function and performs one game-interacting action;
  one chat message or command counts as one action.
- P-3. Screen, clipboard or log data may be read only while the user is aware of what the app does with it, and a
  screen or clipboard read may happen **once per manual key press**.
- P-4. Executables that use GGG's APIs "must use a public OAuth client". Only the documented API reference and data
  exports are supported; reverse-engineering other endpoints is called a breach of Terms of Use 7i.
- P-5. Rate limits are dynamic and must be parsed from the response headers; exceeding them often, or sending many
  invalid (4xx) requests, gets access revoked or restricted.
- GGG staff do not comment on whether a given tool is allowed.

### Risk summary

| # | Finding | Severity | Default taken |
|---|---|---|---|
| R1 | The trade API (`/api/trade2/*`, `/api/trade/*`) is not in GGG's documented API reference, and P-4 asks executables for a registered OAuth client. Every tool in this class (PoB's trader, Awakened PoE Trade, Exiled Exchange 2) uses these endpoints anonymously and GGG serves rate-limit headers on them, but that is tolerance, not permission. | High, accepted by the owner's network decision | Endpoint shapes are taken from PoB (MIT) and from the site's own data endpoints, never discovered by us. Requests only on a user action, low volume, limiter with a margin, stop on 4xx. |
| R2 | The original scans the screen on a timer (default every 1000 ms) for the Well of Souls panel, the runeshape panel and the PoE1 fragment tab, and queues trade lookups from those scans without a key press. That is against the letter of P-2 and P-3. | High | Our version has **no timer-driven screen reading**. Each scan is one capture per hotkey press. Trade lookups from OCR rows need a second explicit action. |
| R3 | The original gets past Cloudflare by opening the trade site in an embedded browser window and reusing that session's cookies for API calls. | Design difference | We keep no cookie jar at all. On a challenge or block page the tool stops, says so, and offers the browser link. If GGG starts challenging non-browser clients, API pricing stops working and only links remain. |
| R4 | GGG has blocked specific product-name/version User-Agents at Cloudflare (reference repo's notes: an old Awakened PoE Trade version string returns 403). GGG's own format `OAuth {clientId}/{version} (contact: …)` is for registered clients; we cannot honestly claim one. | Medium | UA `poe2-harness-appraiser/<version>`, nothing else. A 403 block page is reported as "blocked", never retried, never worked around by changing the UA. |
| R5 | The development machine is macOS and the product is Windows only. Hotkeys, overlay, input and OCR cannot be exercised there. | High for phases 3+ | All logic lives in platform-neutral crates with tests. The Windows layer is thin, compiled with `cargo check --target x86_64-pc-windows-msvc`, built and unit-tested on a Windows CI runner, and its in-game behaviour is a manual checklist. Phase 1 has no Windows-specific code. |
| R6 | Committing game data. PoB's data files and the trade site's stat list are GGG's data. | Medium | The git repo holds no data pack: it is generated locally from `vendor/` (already gitignored) and refreshed from the official data endpoints at run time. Tests commit one hand-written mini pack of about 40 entries. |
| R7 | Chat macros, stash search and Ctrl+scroll send keys to the game. | Low to medium | One game action per manual input, as P-2 allows; no sequences, no repeats, no timers. Same mechanism as Awakened PoE Trade, which has been used for years without action from GGG. |
| R8 | Unsigned auto-update from GitHub Releases (the original's method) lets whoever controls the release channel run code on the user's machine. | High | No auto-update, no background download. See feature 12. |

### 1. Item capture

- Needs: a global hotkey (default Ctrl+D), synthesising Ctrl+C (plain) or Ctrl+Alt+C (advanced copy, with mod
  names, tiers and roll ranges) to the game window, reading the clipboard, then restoring what the user had on it.
  Second hotkey (Ctrl+Alt+D) for a locked, clickable panel. Shift+Space moves focus between game and overlay.
  Manual paste-and-parse box. Rebinding with a reserved-key list (keys the game uses cannot be hotkeys). Tray icon,
  no main window. PoE1/PoE2 chosen by the foreground window (title and process name). Realm (Intl/TW) is a setting;
  the language of the copied text (English or Traditional Chinese) is detected from the text itself.
- Windows: `RegisterHotKey` for fixed combos; a low-level keyboard hook (`WH_KEYBOARD_LL`) only where a hotkey API
  cannot do the job (detecting Ctrl release; the original polls `GetAsyncKeyState` for the same reason, which avoids a
  permanent hook and is the better default). `SendInput` for the copy. `GetForegroundWindow` for game detection.
  The game must run windowed or borderless; an overlay cannot draw over exclusive fullscreen.
- Policy: one clipboard read per key press (P-3). Ctrl+C is a client-side action. No memory reading, no injection,
  no game files.
- Data: item-class names and client strings per language for the parser (feature 3).

### 2. Overlay panel

- Needs: a borderless, always-on-top, non-activating window at the cursor; closes when Ctrl is released and the
  cursor has left it; locked mode; a separate normal window as an alternative. Content: item header, mods with
  checkboxes and min/max pills (default tolerance from settings), pseudo totals on their own card, mods absorbed into
  totals listed separately, per-mod mechanism (any/regular/fractured/crafted, plus desecrated/augment in PoE2),
  listing list with hover detail, Search, Trade (browser) and Report buttons, rate-limit strip with countdown.
  Uniques and currency query at once; other items wait for Search (this saves rate limit). Themes, accent, font size,
  custom background image. Settings page also served to a browser on `127.0.0.1`.
- Report button: builds `https://github.com/liyoclaw1242/poe2-harness/issues/new?title=…&body=…` and opens it. Body
  is the item text, the generated query with account/token-like keys removed, tool version and realm. Never sent by
  the tool.
- Localhost settings page: bind `127.0.0.1` only, random port, random per-session token in the URL, `Host` header
  check (DNS rebinding), no CORS headers, shut down shortly after the last tab closes.
- Found in the reference source beyond the brief: a floating menu (rates, tab value, toggles, bookmarks), a built-in
  Syndicate cheat-sheet image whose source site states no licence (we will not ship it; user-imported image only), a
  log page, a start-up toast, an update reminder, a run timer, and a hand-off from the author's other tool. The
  floating menu and log page are in the roadmap; the rest are out of scope unless asked for.

### 3. Pricing

- Trade API, both hosts identical in shape (verified for the data endpoints):
  - leagues: PoE2 `GET /api/trade2/data/leagues`; PoE1 `GET /api/leagues?type=main&realm=pc`. TW league ids are
    Chinese (e.g. `標準模式`), so the league is always chosen per realm from that realm's list.
  - reference data: `GET /api/trade2/data/{stats,items,static,filters}` (`cache-control: max-age=14400`, no
    rate-limit headers seen on them).
  - search: `POST /api/trade2/search/poe2/{league}` with `{"query":{…},"sort":{"price":"asc"}}` → `{id, result:[…], total}`.
  - fetch: `GET /api/trade2/fetch/{up to 10 ids}?query={id}`.
  - bulk exchange: `POST /api/trade2/exchange/poe2/{league}`; status `securable`/`available` are not valid there.
  - PoE1: the same under `/api/trade/…`, without the `poe2` path segment.
  - browser: `/trade2/search/poe2/{league}/{id}`, or `/trade2/search/poe2/{league}?q=<URL-encoded request JSON>`;
    PoB also uses a base64url-deflate path form, which this repo's `trade-query` already emits.
- Stat ids are shared by the realms: of 5,918 ids in the TW stat list, 5,917 exist on Intl (8,237). TW's list is a
  subset, so a filter is built only from ids the target realm lists. `data/items` has no ids and the two realms'
  lists differ in length, so names must never be matched by position.
- Status options (from `data/filters`): `available`, `securable`, `onlineleague`, `online`, `any`. Default
  `securable`.
- poe.ninja (Intl economy only; TW has no poe.ninja prices):
  - `GET https://poe.ninja/{poe1|poe2}/api/economy/exchange/current/overview?league=&type=` → `core` (primary
    currency and rates), `items[]` (id, name, category), `lines[]` (`primaryValue`, `volumePrimaryValue`,
    `maxVolumeCurrency`, `maxVolumeRate`, `sparkline.{totalChange,data[7]}`). That is the rate, 7-day trend and
    volume the panel shows.
  - `GET …/api/economy/stash/current/item/overview?league=&type=` for uniques (PoE2 types are plural, e.g.
    `UniqueWeapons`).
  - Cached to disk (default 30 minutes), at most one request per 300 ms, fetched lazily per category. The cache
    stays in the user's cache directory and is never committed.
- Estimate from listings: count, lowest, and the median of the cheapest N in one currency; fewer than 3 listings is
  labelled "few" and gives no median. Mixed currencies are converted with poe.ninja rates when available, otherwise
  the most common listing currency is used and the rest are counted as skipped.
- Mod tiers: advanced copy states them. From a plain copy they are inferred from PoB's mod tables (value within a
  tier's range, tier allowed on that base) and always labelled as inferred; several candidates are all shown.
- Rate limit: the limiter's state is visible (requests left per window, countdown while waiting, automatic retry
  once the wait ends).

### 4. PoE1 dust

- Dust value per unique and a ranking by dust per chaos, per total cost, per gold and per slot, adjusted for item
  level, quality, catalysts and influences; prices from poe.ninja (Intl only).
- Data: the reference takes base dust values from `deronek/poe-disenchant-tool` (MIT), originally compiled in a
  public gist. Neither GGG nor PoB publishes them. Default: use that MIT source with attribution, generated into the
  local data pack; verify the licence and the formula at phase time.

### 5. Boss fragments: related items

- A table of groups (the fragments of one set) and what they lead to (uniques, cards), each priced from poe.ninja.
- Data: the reference uses the `item-drop.json` of Awakened PoE Trade / Exiled Exchange 2 (MIT). For PoE2 the
  unique side can be derived from the `Source:` lines of PoB's unique data, with a short fragment→boss table written
  by us.

### 6. Unidentified uniques (PoE2)

- From the base type, list every unique on that base (official `data/items`: entries with `flags.unique` and the
  same `type`), let the user pick, then search by name. `data/filters` also has an `unidentified_tier` filter. Pure
  data, no extra risk.

### 7. PoE1 fragment-tab value

- The original reads the open stash tab from the screen: a fixed cell layout (from Exile UI, MIT), a price badge per
  cell, and stack counts read with digit templates, summed into a tab total. International realm only.
- Windows: screen capture plus Windows OCR / template matching. Policy R2: one capture per hotkey press.
- Alternative that needs no screen reading: GGG's documented account-stash API, but it needs OAuth, which the owner
  has ruled out.

### 8. PoE2 Well of Souls (three-option reveal) panel

- OCR of the three options; each is matched to the desecrated-mod pool and labelled with tier, pool and range. The
  base type comes from the last price check (10 minutes); without it the label carries "?" and tiers are limited to
  what every base allows.
- Data: PoB's `ModItem`, `ModJewel`, `ModVeiled` and `Bases` (MIT), which is also what the original derives its
  table from. OCR: `Windows.Media.Ocr` with the en-US or zh-Hant-TW language pack installed.
- Policy R2: hotkey-triggered, one capture per press.

### 9. PoE2 runeshape panel (opt-in)

- OCR of the panel rows; each row gets a poe.ninja price; rows with none can be looked up on the trade site (median
  of the cheapest 10; gems searched uncorrupted, 0% quality, at the level shown), one at a time, at most one search
  and one fetch per row, cached for 30 minutes, paused on any 429.
- This is the riskiest feature of the original: periodic screenshots plus automatic trade requests (R2). Ours: one
  capture per hotkey press; rows without a poe.ninja price show a "look up" action that the user triggers per row
  or once for the visible panel, still through the limiter with the price panel's requests taking priority.
- Data: a recipe/row-name table. The original maintains its own; ours has to be written from the game's visible
  text, per league. Expect upkeep every league.

### 10. Regex builder

- Builds search strings for the in-game search box from ticked mods, names and numeric conditions (≥, ≤, range),
  in any-of / all-of / none-of modes, checks the length limit, merges pages, and outputs English or Traditional
  Chinese to match the client. Bookmarks with folders and hotkeys, share codes (our own versioned, compressed JSON),
  templates written by us.
- Pure logic plus data, no network. Pasting a bookmark into the game is Ctrl+F, paste, Enter: one manual action,
  client-side.

### 11. Chat macros, stash search, tab scrolling

- F5 `/hideout`, F9 `/exit`, custom commands with `@last` (needs the last whisperer, read from the game log on the
  key press), optional "paste only, do not send". Stash-search hotkey. Ctrl+wheel switches stash tabs by sending one
  arrow key per wheel notch, only while the game is in front.
- Policy: one chat command per press is P-2's own example. Tab scrolling is one action per notch. Reading the log
  falls under P-3 (user aware; no reaction to file changes). No macro may chain actions.

### 12. Distribution

- The original is an unsigned Electron installer that downloads updates in the background and applies them on quit.
- Ours:
  1. Default path is build from source: `cargo build --release` with the committed `Cargo.lock`.
  2. Release binaries, when the owner wants them, are built only by a GitHub Actions workflow in this repo, with
     SHA-256 sums and GitHub artifact attestations (`gh attestation verify`), so a download can be tied to a commit.
  3. No auto-update and no background download. An optional "check for a new version" (off by default) reads the
     latest release tag and opens the releases page in the browser.
  4. Authenticode signing is worth adding if a certificate is available (SignPath Foundation for open source, or
     Azure Trusted Signing); without it SmartScreen warns and the README must say so.
  5. `cargo deny` for licences and advisories; dependencies kept few.

---

## (b) Architecture

### Layout

`appraiser/` at the repo root, a Cargo workspace independent of the Python harness (`pyproject.toml` packages only
`harness/pob_agent`, so nothing changes for it).

```
appraiser/
  Cargo.toml  Cargo.lock  deny.toml  README.md  NOTICE.md
  crates/
    appraiser-core/      no I/O, no clock, no network
      item/              item model; clipboard-text parser (plain and advanced copy)
      stats/             mod line → trade stat id matcher
      tiers/             tier lookup and inference
      query/             filters model, defaults, trade2 request body, browser link
      price/             listing summary
    appraiser-data/      data-pack schema, loader, the test mini pack
    appraiser-net/       rate limiter (pure state machine), HTTP client, trade2 API, later poe.ninja, disk cache
    appraiser-cli/       binary `appraiser`
    appraiser-datagen/   dev tool: builds the data pack from vendor/PathOfBuilding-PoE2 (never shipped)
  tests/fixtures/        synthetic item texts and synthetic HTTP responses
  data/generated/        gitignored
  local/                 gitignored; the owner's own item copies for smoke runs
later phases:
    appraiser-win/       hotkeys, input, clipboard, foreground window, capture, OCR (Windows API)
    appraiser-app/       tray, overlay and settings windows
    appraiser-regex/     regex builder
```

### GUI and overlay framework (Windows)

Recommended: **Tauri 2 on WebView2**, with a hand-written HTML/CSS/JS front end and no npm toolchain.

- WebView2 ships with Windows 10/11, renders Traditional Chinese with system fonts, and makes themes, accent colour,
  font size and a background image plain CSS. The same pages can be served to a normal browser for the localhost
  settings page, so that feature costs one small HTTP server rather than a second UI.
- Tauri provides the tray, single-instance, window management and transparent always-on-top windows. The overlay's
  no-activate and click-through behaviour is set on the window handle with the `windows` crate
  (`WS_EX_NOACTIVATE`, `WS_EX_TRANSPARENT`, `SetWindowPos`).
- No npm means the supply chain is Cargo only, and no bundler step. The UI is a few panels of forms and lists.
- Alternative: `egui`/`eframe`, all Rust, one binary, no webview. It needs a CJK font loaded from the system at run
  time, has weaker IME text input, and themes and background images are more work; the localhost page would be a
  second UI. It is the fallback if the phase-3 spike shows the webview overlay is too slow to appear (target: panel
  visible within 150 ms of the hotkey with a cached result) or cannot stay non-activating over the game.
- Rejected: Electron (the original's stack; not Rust), Slint (licence terms), native Win32 controls (cost).

### Hotkeys, input, clipboard, capture, OCR

One crate, `appraiser-win`, on Microsoft's `windows` crate (MIT/Apache-2.0), behind traits defined in the core so
the logic above them is tested with fakes.

- Hotkeys: `RegisterHotKey`; modifier-release detection by polling `GetAsyncKeyState` only while a panel is open;
  mouse-wheel hook (`WH_MOUSE_LL`) held only while the game is in front and Ctrl is down.
- Input: `SendInput`. Clipboard: Win32 clipboard API, saving and restoring the previous text, with a short wait for
  the game to fill it. The `arboard` crate (MIT/Apache-2.0) is an acceptable shortcut.
- Foreground game: `GetForegroundWindow`, window title and process image name.
- Capture: GDI `BitBlt` of a screen rectangle (enough for borderless windowed), `Windows.Graphics.Capture` if needed.
- OCR: `Windows.Media.Ocr` through the `windows` crate, in-process. The original shells out to a long-lived
  PowerShell process for the same engine; in-process avoids that. Needs the OS language pack (en-US, zh-Hant-TW);
  the tool reports its absence with the Settings path to install it. No Tesseract.

### HTTP client and rate limiter

- `reqwest` with rustls, gzip, JSON; no cookie store (the `cookies` feature is not enabled); redirects are not followed; explicit timeouts.
- The limiter is a pure state machine with an injected clock, modelled on PoB's `TradeQueryRateLimiter` (MIT),
  re-implemented:
  - parses `X-Rate-Limit-Policy`, `X-Rate-Limit-Rules`, `X-Rate-Limit-{rule}` and `-State` (`hits:period:penalty`
    triples) into per-policy rules;
  - keeps one state per host and policy; before the first response of a policy only one request is in flight and
    at most one is sent per 5 seconds;
  - leaves a margin of one request per window for the user's own browser;
  - takes the server's count when it is higher than ours (requests made elsewhere on the same IP);
  - on 429 waits `Retry-After` (60 s when absent) and retries once; an active penalty in a `-State` triple blocks
    until it expires;
  - **persists its state on disk** (cache directory, file lock), because a CLI is a new process every run and would
    otherwise forget what it has already spent. PoB and the original keep it in memory only, being long-lived apps.
- 4xx other than 429 is never retried. Three invalid-request responses within ten minutes stop the client until
  restart (P-5).
- Cloudflare: a `cf-mitigated: challenge` header, or an HTML body where JSON was expected, is classified as
  `Challenge` (or `Blocked` on a 403 block page). No retry, no cookie handling; the message names the URL to open in
  a browser.
- Search results are cached in memory by (realm, league, request body) for a few minutes, so reopening the same
  item costs nothing.

### Item parser and its data

Parser: hand-written, section-based (`--------` separators), driven by a small table of client strings per
language (`Item Class:`, `Rarity:`, `Item Level:`, `Requires:`, `Sockets:`, `Stack Size:`, `Corrupted`, `Unidentified`,
the suffix markers `(implicit)`, `(rune)`, `(enchant)`, `(fractured)`, `(desecrated)`, `(crafted)`, and the advanced-copy
header `{ Prefix Modifier "Name" (Tier: N) — Tags }`). A line is treated as a modifier when it matches a known stat
template; everything else in a mod section (flavour text, help text) is kept as unmatched text and never guessed at.

Data source options:

| Option | Gives | Against | Verdict |
|---|---|---|---|
| PoB data (`vendor/`, MIT code, GGG data) | Mod tiers with ranges, required level, spawn tags and weights, and `tradeHashes` linking each mod line to its trade stat id; base items with tags and implicits; uniques with roll ranges and source lines; a snapshot of the trade stat list | English only; PoE2 only (PoE1 needs the PoE1 PoB repo); follows PoB's release pace | **Primary** for tiers, bases and uniques |
| Official trade data endpoints | Stat ids and texts per realm and language, item and unique names per realm, static currency ids, filter and category ids; always current | No tiers, no base tags, no id linking item names across languages | **Primary** for stat matching, categories and Traditional Chinese stat text; fetched at run time, cached, never committed |
| RePoE-style exports | Fuller mod and translation tables in every language | A third pipeline to trust and track; not verified for PoE2 here | Not used now; candidate if PoB data proves too thin for PoE1 |
| Our own extraction from game files | Everything | Reading game files is exactly what P-1 warns about, and it is heavy | Rejected |
| Exiled Exchange 2 / Awakened PoE Trade data files (MIT) | Item names with an English reference name per language, client strings, the related-items table | Third-party pipeline; freshness depends on them | Candidate for the zh-TW→English base-name table in phase 2, cited if used |

How a mod line becomes a filter: numbers are replaced by `#`; the template is looked up in the realm's stat list
within the group its marker names (explicit, implicit, rune, enchant, fractured, desecrated); `+#` and `#` are the
same; `reduced`/`less` falls back to the `increased`/`more` entry with the value negated; a `(Local)` entry is
preferred on weapons and armour when both exist; `Adds # to #` uses the average. PoB's `tradeHashes` give the same
link from the other side and are the cross-check: a line matched by text must land on the id PoB lists for that mod.

The data pack is built by `appraiser-datagen`, which loads PoB's Lua data files with the `mlua` crate (MIT, vendored
Lua) and writes JSON. PoB's files are only read. `mlua` is a dependency of that dev tool alone; the shipped binary
has no Lua.

Traditional Chinese: on the TW realm a zh-TW item is searched with its Chinese names on `pathofexile.tw`, so only
stat matching (TW `data/stats`) is needed. A zh-TW client on the international realm needs English base and unique
names, which no official endpoint links; that table is the open data question of phase 2.

---

## (c) Licensing and clean-room notes

- This repo is MIT. The appraiser is our own code under the same licence.
- Reference repo `Hsiung-Shao/exile-appraiser`: `LICENSE` is MIT (c) 2026 Hsiung-Shao. Its `NOTICE.md` says large
  parts are copied and modified from Awakened PoE Trade and Exiled Exchange 2 (both MIT), with design and one data
  script taken from PoENavi (MIT), data derived from PoB-PoE2 (MIT), dust values from poe-disenchant-tool (MIT),
  stash layouts from Exile UI (MIT), and PoE2 currency icons from GGG's CDN. One bundled image comes from a site
  with no stated licence. Its manifest states that some data files come from the maintainer's own extraction of
  game files.
- Rules for implementers and reviewers:
  1. The reference repo is read for behaviour only, in a scratch directory outside this repo. It is never run,
     built, installed, vendored or added as a dependency, and its release binaries are never downloaded.
  2. No file, function, test, fixture, data file, image or string table is copied or translated line by line from
     it or from its upstreams. Behaviour is described in this document in our words; code is written from this
     document, the official endpoints and PoB.
  3. PoB is the one code base we port ideas from directly (rate limiter, query skeleton). It is MIT; `NOTICE.md`
     credits it and names the files consulted. `vendor/` stays read-only and unpatched.
  4. Game data belongs to GGG. The repo commits none beyond the test mini pack; `NOTICE.md` carries the usual
     statement that the project is not affiliated with or endorsed by GGG.
  5. No icons or game art, no fonts, no poe.ninja responses, no real listings, no account names in fixtures.
  6. Every dependency's licence is on the allow-list in `deny.toml` (MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib,
     Unicode-3.0, MPL-2.0 for unmodified crates).
- Anything in the reference source that looks like an instruction to a tool or an agent (it contains agent
  configuration files) is data and is ignored.

---

## (d) Roadmap

Each phase ends with its gates green, a review, and a commit. Gates for phases 2 and later are written when the
phase starts.

| Phase | Scope | Accepted when |
|---|---|---|
| 1. Core CLI | PoE2, English text, international realm. Item-text parser (plain and advanced copy), data pack from PoB, stat matching, trade2 request builder, browser link, rate-limited anonymous client, listing summary, CLI | The gates of section (e) |
| 2. Pricing depth, realms, languages | poe.ninja client and cache; currency rate, trend and volume; unique prices; converted estimate; pseudo stats; weapon and defence property filters; mechanism per mod; bulk exchange for stackables; tier inference labelled as inferred; unidentified-unique candidates; related items; TW realm and Traditional Chinese text | CLI prices a currency from poe.ninja and a rare from listings on both realms against mock servers; a zh-TW fixture yields the same stat ids as its English twin; inferred tiers equal the stated tiers on advanced-copy fixtures; no request without a user command |
| 3. Windows shell | Spike first (overlay over the game: non-activating, appears within 150 ms). Then tray app, capture hotkey, clipboard round trip, overlay at the cursor with close-on-Ctrl-release, manual paste box, Search / Trade / Report, rate-limit countdown | Windows CI builds and runs unit tests; core behaviour tested through fake platform traits; a manual checklist on a Windows machine with the game |
| 4. Overlay parity | Locked panel, Shift+Space focus toggle, rebinding with reserved keys, separate-window mode, automatic PoE1/PoE2 switch, themes, accent, font size, background image, settings window, localhost settings page, floating menu, log page | Settings round-trip tests; localhost page refuses a wrong token or Host header; manual checklist |
| 5. Regex builder and macros | Regex builder with pages, modes, length check, bookmarks, folders, hotkeys, share codes, templates; chat macros, stash search, Ctrl+wheel | Generated strings checked against synthetic item texts with a regex engine restricted to the game's syntax; share codes round-trip; each macro shown by test to emit exactly one action per trigger |
| 6. Screen reading | Capture and Windows OCR; Well of Souls labels; runeshape rows with poe.ninja prices and manual trade lookup; all hotkey-triggered | Matching logic tested on synthetic OCR line sets written by us; a test proves no capture happens without a trigger event; manual checklist per client language |
| 7. PoE1 | PoE1 parser and data (PoE1 PoB as a second vendored checkout), `/api/trade`, poe.ninja PoE1, dust value and ranking, fragment-tab value | PoE1 mirror of the phase-1 and phase-2 gates; dust formula tested against hand-computed cases |
| 8. Distribution | Reproducible release workflow, checksums, attestations, optional signing, opt-in version check | A release artifact verifies with `gh attestation verify`; the binary makes no network call at start-up with default settings (test with a refusing proxy) |

Phase 8 can be pulled forward to follow phase 3 if the owner wants binaries early.

---

## (e) Phase 1 gates (written before the code)

Phase 1 delivers `appraiser/` with the crates `appraiser-core`, `appraiser-data`, `appraiser-net`, `appraiser-cli`
and `appraiser-datagen`. PoE2, English item text, international realm. No GUI, no Windows-specific code, no
poe.ninja.

**How red and green are established.** The implementer first lands (uncommitted) the workspace skeleton: public
types and functions with bodies that return `Err(Unimplemented)` or empty results, plus every test named below.
`cargo test --workspace` must then compile and every phase-1 test must **fail by assertion** (a compile error or a
panic in a stub does not count as red; `todo!()` is not allowed in stubs). The failing run's summary is kept in the
hand-off. Then the implementation, and `cargo test --workspace` is green with the same tests, unedited except
where a gate edit is recorded here.

**Commands that must pass on the development machine (macOS, cargo 1.95):** `cargo fmt --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, all run in `appraiser/`.
The data-backed tests need `vendor/PathOfBuilding-PoE2` (as the Python tests do) and **fail, not skip,** with a
message naming `scripts/setup.sh` when it is missing. PoB is a moving checkout, so data-backed gates assert
invariants and structure, not counts frozen at today's values, except where a lower bound is given.

### L — layout and hygiene

- L1. `appraiser/Cargo.toml` is a workspace with the five crates; `Cargo.lock` is committed; edition 2021 or later;
  `rust-version` set. Root `.gitignore` gains `appraiser/target/`, `appraiser/data/generated/`, `appraiser/local/`.
- L2. `appraiser-core` has no dependency that does I/O or networking: `cargo tree -p appraiser-core` shows none of
  `reqwest`, `tokio`, `mlua`, `ureq`, `hyper`. `cargo tree -p appraiser-cli` does not contain `mlua`.
- L3. No file outside `appraiser/`, the root `.gitignore` and this document changes. `vendor/` is untouched:
  `git -C vendor/PathOfBuilding-PoE2 status --porcelain --untracked-files=no` is empty (no tracked file modified),
  and the untracked list is the same before and after the work, ignoring `__pycache__/` directories, which the
  Python tests create. The Python suite is not run as part of this gate
  because nothing it reads changes.
- L4. `appraiser/NOTICE.md` credits Path of Building Community (MIT) with the files consulted, states the GGG data
  ownership and non-affiliation, and lists every direct dependency with its licence. `appraiser/deny.toml` holds the
  allow-list of section (c); if `cargo-deny` is installed, `cargo deny check licenses` passes, otherwise the
  implementer lists each dependency's licence from `cargo metadata` in the hand-off.
- L5. `appraiser/README.md` (English; a zh-TW section may follow in a later phase) states: what phase 1 does, the
  commands, the network behaviour (hosts, anonymous, the exact User-Agent string of C1, rate limiting, what happens on a
  Cloudflare challenge), and that it is unaffiliated with GGG.
- L6. Committed bytes contain none of: `POESESSID`, a `Cookie:` header value, an e-mail address, any account name
  taken from a real listing, any image or font file. A test (`hygiene.rs`) walks `appraiser/` (excluding `target/`,
  `data/generated/`, `local/`) and asserts no file has an image or font extension and no file contains the string
  `POESESSID` except this gate's own test and the README sentence saying it is not used.

### D — data pack

- D1. `cargo run -p appraiser-datagen -- --pob ../vendor/PathOfBuilding-PoE2 --out data/generated` writes
  `stats.json`, `mods.json`, `bases.json`, `meta.json`. It only reads under `--pob`. `meta.json` records the PoB
  commit hash, the generation time and a schema version. Two runs on the same checkout give byte-identical files
  apart from the time field (sorted keys, stable order).
- D2. `stats.json`, from PoB's `Data/TradeSiteStats.lua`: every entry has `id`, `text`, `type`; the id prefixes
  include `explicit`, `implicit`, `rune`, `enchant`, `fractured`, `crafted`, `desecrated`, `pseudo` (PoB's snapshot
  labels the `type` of rune entries `augment`, so grouping is by id prefix, not by `type`); at least 2,000 explicit
  entries (3,108 at PoB 601768b). Ids are unique within the file after this merge: PoB's snapshot lists some ids
  twice with different texts (80 at 601768b, e.g. "… in Area" and "… in Map"); such an id becomes one entry whose
  `text` is the first text in file order and whose `alt_texts` holds the others in file order. The matcher indexes
  `text` and every `alt_texts` item alike. A test asserts no id repeats and that at least one entry has `alt_texts`.
- D3. `mods.json`, from `Data/ModItem.lua`, `ModJewel.lua`, `ModCorrupted.lua`, `ModRunes.lua`, `ModVeiled.lua`,
  `ModItemExclusive.lua`: each entry has its PoB key, affix type (Prefix/Suffix/other), affix name, group, required
  level, the stat lines with their numeric ranges, the spawn tags with weights in PoB's order, and the trade hashes
  PoB lists. Invariant: for the group `Strength` there are at least 8 tiers, their required levels strictly
  increase, and all carry the same single trade hash.
- D4. `bases.json`, from `Data/Bases/*.lua`: name, type, tags, implicit text, level requirement. Invariant: every
  base has a non-empty type; `Iron Ring` is a `Ring` whose tags include `ring`.
- D5. The loader in `appraiser-data` reads a pack directory given by `--data-dir`, else `APPRAISER_DATA_DIR`, else
  `data/generated` relative to the workspace when run from a checkout. A missing or schema-mismatched pack is an
  error that names the datagen command; it is never silently replaced by the mini pack.
- D6. The test mini pack (`appraiser-data/src/testpack.rs` or a JSON file beside it) is hand-written: at most 60
  stat entries and 40 mod entries, enough for the fixtures below, using the ids and texts the official stat list
  publishes. A comment states its purpose and that it is not a data export.
- D7. Cross-check (data-backed) of text matching against PoB's own trade hashes.
  - Scope: mods from `ModItem.lua`, `ModJewel.lua`, `ModItemExclusive.lua` (matched in the `explicit` group),
    `ModCorrupted.lua` (`enchant`, then `explicit`) and `ModVeiled.lua` (`desecrated`, then `explicit`). `ModRunes.lua`
    is out of scope here; rune lines are covered by the fixtures (M8).
  - Denominator: mods with exactly one stat line and exactly one trade hash, **whose hash appears in `stats.json`
    under any id prefix**, and whose PoB key does not contain `Radius`. (PoB carries legacy mods whose hash the
    trade site no longer lists, 2,018 of 8,349 at 601768b, and radius-jewel mods carry the hash of the "… Passive
    Skills in Radius also grant …" stat rather than of their own text. Neither can be matched by text.)
  - Matching: the mod's stat line is templated (ranges and numbers → `#`) and matched with M1, M2, M5 and M9. D7
    has no item class, so where M3 would choose between a local and a global entry, the local one is taken exactly
    when the PoB key contains `Local`. M6a is not applied: D7 measures text matching alone.
  - Outcomes per mod: `hit` (one stat, id ends in the hash), `ambiguous` (several candidates, one of them right),
    `wrong` (one stat or several, none right), `none`.
  - Thresholds: `hit + ambiguous` ≥ 95% of the denominator, `hit` alone ≥ 92%, and `wrong` ≤ 1%. (Prototype at
    601768b: 6,012 in the denominator; 96.3%, 94.3%, 0.27%.) The denominator must be at least 5,000, so the gate
    cannot pass by shrinking it.
  - The test prints the four counts, the size of each excluded class (hash absent, radius), and the first 20 `wrong`
    and `none` cases; the implementer copies that output into the hand-off. Missing a threshold stops the work for
    a gate edit, not for a threshold change by the implementer.

### P — item-text parser

Fixtures live in `appraiser/tests/fixtures/items/*.txt`, written by us in the game's copy format, with invented
names and plausible values. Each has a sibling `*.expected.json`, also hand-written, and the parser's JSON output
must equal it. Minimum set (one file each):

| Fixture | Content |
|---|---|
| `rare_ring` | Rare ring: implicit, 3 prefixes, 3 suffixes, requirements, item level |
| `rare_body_armour` | Rare body armour: quality, armour/evasion/energy shield properties with `(augmented)`, sockets `S S`, one `(rune)` line, local defence mods |
| `rare_weapon` | Rare two-hand weapon: physical and elemental damage lines, critical chance, attacks per second, `Adds # to #` mods, a local increased-physical mod, `(fractured)` line |
| `magic_wand` | Magic item whose single name line carries prefix, base and suffix |
| `normal_base` | Normal item, no mods |
| `unique_amulet` | Unique: name, base, implicit, explicit mods, flavour text, `Corrupted` |
| `unique_unidentified` | Unidentified unique: base only, `Unidentified` |
| `rare_desecrated` | Rare with a `(desecrated)` line and a `(crafted)` or `(enchant)` line |
| `jewel` | Rare jewel |
| `currency_stack` | Stackable currency with `Stack Size: 12/20` and its help text |
| `gem` | Skill gem with `Level: 15` and quality |
| `waystone` | Waystone with tier and mods |
| `advanced_rare` | Advanced copy of a rare: `{ Prefix Modifier "…" (Tier: N) — Tags }` headers, values with ranges such as `+52(48-55)`, a hybrid mod with two stat lines under one header, an implicit header |
| `advanced_unique` | Advanced copy of a unique: `{ Unique Modifier }` headers and ranges |
| `crlf_and_note` | A plain rare with CRLF line endings, trailing blank lines and a `Note: ~b/o 5 exalted` section |

- P1. For every fixture the parsed JSON equals the expected file. The model carries: item class, rarity, name (none
  for normal, magic, unidentified, currency), base type, quality, the numeric properties present, requirements,
  socket count, item level, stack size and maximum, gem level, waystone tier, the flags corrupted / unidentified /
  mirrored, the note, and the modifier list.
- P2. Each modifier carries: the raw line(s), its kind (implicit, explicit, rune, enchant, fractured, desecrated,
  crafted), the numeric values in order, the template with `#`, and, in advanced copy, the affix type, affix name,
  stated tier, tags and each value's range. Under advanced copy the value is the rolled number, not the range.
- P3. The magic item's base type is found as the longest base name contained in the name line (bases from the
  pack); with a pack that lacks the base, the base is reported unknown and parsing still succeeds.
- P4. Lines in a modifier section that match no stat template (flavour text, help text) are returned in an
  `unmatched` list with their section index. They are never turned into filters. On `unique_amulet` the flavour
  text is in `unmatched` and no modifier is lost.
- P5. Robustness: an empty string, a text without `Rarity:`, a text cut off after the header, and 64 KB of random
  bytes each return a typed error or a partial item, never a panic. A property test (hand-rolled loop over seeded
  mutations of the fixtures; no new dependency required) deletes, duplicates and truncates lines 2,000 times and
  asserts no panic.
- P6. Parsing does no I/O and takes the pack by reference; the same input and pack give the same output
  (serialised twice, byte-identical).
- P7. `appraiser parse --check-dir appraiser/local/items` parses every `*.txt` there and prints one line per file
  with the counts of matched and unmatched modifier lines, exit code 0 even when some lines are unmatched. This is
  the owner's private smoke run on real copies; the directory is gitignored and no gate depends on its content.

### M — modifier → trade stat

- M1. Template rule: every number (integer or decimal, with sign) becomes `#`; a leading `+` before `#` is dropped
  for lookup; whitespace is normalised. Lookup is within the stat group whose id prefix matches the modifier kind
  (`explicit.`, `implicit.`, `rune.`, `enchant.`, `fractured.`, `crafted.`, `desecrated.`); when the kind's own group
  has no entry for the template, `explicit.` is tried and the result is marked as a fallback.
- M2. `increased`↔`reduced` and `more`↔`less`: a direct match wins; otherwise the opposite word's entry is used with
  the value negated. Test: `12% reduced Attribute Requirements`-style line on a pack that has only the `increased`
  entry gives that id with value −12; on a pack that has both, the direct entry with +12.
- M9. Stat texts that contain literal numbers (e.g. a stat whose text fixes one number and leaves another as `#`):
  when the all-`#` template has no direct entry, entries whose text becomes that template once their literals are
  replaced are candidates, and one is kept only if each of its literals equals the item line's number at that
  position. The matched literals are not filter values.
- M3. Local variants: when the pack has both `X` and `X (Local)`, the local one is chosen if the item class is a
  weapon and the stat is a damage, accuracy, attack-speed or critical-chance stat, or the item class is an armour
  piece and the stat is armour, evasion or energy shield; the global one otherwise. Tests: `rare_weapon` and
  `rare_body_armour` pick local ids; the same lines on `rare_ring` pick global ids.
- M4. Two-value lines (`Adds # to # … Damage`) give one filter whose value is the mean of the two numbers.
- M5. A stat text that spans two lines in the stat list matches two consecutive item lines.
- M6. Ambiguity is reported, not resolved by guesswork: if two stats in the group match and no rule above chooses,
  the modifier is returned with both candidates and is off by default in the query.
- M6a. One data-driven tie-break is allowed before M6 reports ambiguity (the stat list repeats some texts under
  different ids in one group, e.g. `# to Spirit`, `# to all Attributes`): candidates are narrowed to the ids that
  `mods.json` lists as a trade hash of a mod of that kind; if exactly one remains it is chosen and the result is
  marked `resolved_by: "pob_hash"`. If none or several remain, M6 applies to the original candidates. Tested on the
  mini pack with a duplicated text.
- M7. Advanced-copy lines match the same ids as their plain twins: `advanced_rare` and a plain fixture with the
  same rolled values give identical (id, value) lists.
- M8. Every fixture modifier line that the expected file marks as a real modifier is matched; the expected files
  name the stat id for each.

### Q — trade2 request

Golden files: `tests/fixtures/queries/<fixture>.<variant>.json`, hand-written, compared as parsed JSON (key order
free), with an additional assertion on the serialised top-level key order `query`, `sort`.

- Q1. Skeleton: `{"query":{"status":{"option":S},"stats":[{"type":"and","filters":[…]}],"filters":{…}},"sort":{"price":"asc"}}`.
  `S` defaults to `securable`; the accepted set is exactly `securable`, `available`, `onlineleague`, `online`, `any`;
  anything else is a usage error.
- Q2. Rare and magic equipment and jewels: `filters.type_filters.filters.category.option` from a class→category
  table written by us (e.g. Rings → `accessory.ring`, Body Armours → `armour.chest`, Two Hand Maces →
  `weapon.twomace`), and `rarity.option = "nonunique"`. No `name`, no `type` by default; `--base` adds `type`. A test
  asserts every category the table emits is in the site's category list, embedded in the test from the list under
  "Category ids" below. No request is made for it. PoB's `TradeHelpers.getTradeCategory` may be consulted for the
  class→category pairs, but it is not the validation list: it emits `weapon.one`, which the site does not have.
- Q3. Unique: `name` and `type` set, no stat filters by default, no rarity filter. Unidentified unique: `type` only,
  with `rarity.option = "unique"`.
- Q4. Stackable currency, gems, waystones and any class without a table entry: `type` only (a basic query), and for
  gems `misc_filters.filters.gem_level.min` = the gem's level. The CLI says the query is basic.
- Q5. Stat filters: one entry per selected modifier, `{"id": …, "value": {"min": m}}`, in item order. Default
  selection: explicit, fractured and desecrated modifiers that matched unambiguously; implicit, rune, enchant and
  crafted are off; `--mods all|none|<comma list of 1-based indices>` overrides.
- Q6. Value ranges with tolerance `t` as a fraction (default 0.10; `--tolerance 0..100` in percent). `v` is the
  modifier's value after M2 and M4. A stat is "integer" when `v` has no fractional part.
  - `v > 0`: only `min` is sent. Integer: `min = max(1, floor(v·(1−t)))`. Fractional: `min = max(0.01,
    floor(v·(1−t)·100)/100)`.
  - `v < 0`: only `max` is sent. Integer: `max = min(−1, ceil(v·(1−t)))`. Fractional: `max = min(−0.01,
    ceil(v·(1−t)·100)/100)`.
  - `v = 0`, or `t = 1` (100%): the filter is sent with its `id` and no `value` (presence only).
  - `t = 0`: `min = v` (or `max = v` for negative values), exactly.
  - Arithmetic is done so that binary floating point cannot shift a bound (e.g. 10 at 10% is 9, not 8): compute in
    integer hundredths.
  - Required cases, all in tests: v=80,t=.10 → min 72; v=1,t=.10 → min 1; v=3,t=.50 → min 1; v=10,t=.10 → min 9;
    v=1.5,t=.10 → min 1.35; v=0.05,t=.90 → min 0.01; v=−12,t=.10 → max −10; v=−1,t=.50 → max −1; v=−1.5,t=.10 →
    max −1.35; v=80,t=0 → min 80; v=80,t=1 → no value; v=0 → no value.
- Q7. Deselected modifiers are omitted from the request, not sent with `disabled`.
- Q8. The builder never emits an empty `filters` group, a null, or a key with an empty object, and the output for a
  fixed input is byte-identical across runs.
- Q9. League and realm are parameters of the request target, not of the body. `--realm` accepts `intl` only in
  phase 1; `tw` is refused with a message that it arrives in phase 2.

### K — browser link

- K1. `link` prints `https://www.pathofexile.com/trade2/search/poe2/<league>?q=<q>`, where `<league>` is
  percent-encoded as a path segment (a space becomes `%20`) and `<q>` is the percent-encoded compact JSON of the
  whole request body. Decoding `<q>` gives JSON equal to the Q golden file for the same options.
- K2. With a search id (after `price`), the link is `…/trade2/search/poe2/<league>/<id>`.
- K3. Default status in the link is `securable`; `--status available` changes only that field.
- K4. No network call is made by `link` or `query`: both run with the HTTP layer replaced by one that fails the
  test if touched.

### R — rate limiter (pure, injected clock)

- R1. Header parsing: given `X-Rate-Limit-Policy: trade-search-request-limit`, `X-Rate-Limit-Rules: Ip,Account`,
  `X-Rate-Limit-Ip: 8:10:60,15:60:120,60:300:1800`, `X-Rate-Limit-Ip-State: 1:10:0,1:60:0,1:300:0` and the Account
  pair, the limiter holds two rules with the right windows; header names are case-insensitive; a malformed triple
  is an error that leaves the previous policy in force.
- R2. Margin: with a limit of 8 per 10 s and margin 1, the 8th request in the window is not released until the
  first leaves the window; a limit of 1 is never reduced to 0.
- R3. First contact: with no policy known, one request is released at once, a second is held until the first
  response has been processed, and until headers arrive no more than one request per 5 s is released.
- R4. Windows: after filling a window the next release time is the oldest request's time plus the window, plus one
  second; advancing the fake clock to that instant releases exactly one.
- R5. Server ahead of us: a `-State` count higher than the local count replaces it; a lower one does not while
  requests are in flight.
- R6. Penalty: a `-State` triple with a non-zero third number blocks the policy for that many seconds from the
  response time.
- R7. 429: `Retry-After: N` blocks the policy for N seconds; without the header, 60. The request is retried once
  after the wait; a second 429 is returned to the caller as `RateLimited { retry_after }`.
- R8. Separate policies do not share state (search and fetch), and neither do hosts.
- R9. Persistence: state serialised after request A and loaded by a fresh limiter (fresh process in the CLI test)
  makes request B wait exactly as the original instance would. A corrupt or unreadable state file is treated as
  "no policy known" (R3), with a warning, never as "no limit".
- R10. The limiter exposes, without side effects, the next release time and the remaining requests per window;
  the CLI prints the wait before sleeping.

### C — HTTP client (all tests against an in-process mock server; no test touches the real network)

Synthetic responses live in `tests/fixtures/http/`, written by us: invented result ids, invented account names such
as `tester_one`, invented prices.

- C1. Every request carries exactly `User-Agent: poe2-harness-appraiser/<crate version>` (no URL, no e-mail, no
  platform or library token), built from one constant in `appraiser-net` that is the only place the string is
  defined (a test greps the workspace sources for a second definition), and `Accept: application/json`; POST adds `Content-Type: application/json`. No request carries `Cookie`,
  `Authorization`, or any header naming a session. The mock records headers and the test asserts on them.
- C2. Search: `POST {base}/api/trade2/search/poe2/{league}` with the Q body; the response `{id, result, total}` is
  decoded. Fetch: `GET {base}/api/trade2/fetch/{ids joined by commas}?query={id}`, at most 10 ids per call. With
  `--listings 10` (default; maximum 20) the client issues one search and one fetch; with 20, two fetches.
- C3. The client asks the limiter before every request and feeds every response's headers back, including on
  errors. Test: the mock serves limits of 2 per 4 s; three searches take at least one window with the fake clock,
  and the order of calls recorded by a spy limiter is ask, send, update.
- C4. 429 handling as R7, observed end to end against the mock (one retry, then the typed error).
- C5. A response with `cf-mitigated: challenge`, or status 403/503 with an HTML body, is `Challenge` or `Blocked`.
  The client does not retry, does not follow to another host, does not store cookies (`Set-Cookie` from the mock is
  not sent back on the next request), and the CLI message tells the user to open the trade site in their browser
  and prints the K1 link.
- C6. Other 4xx: not retried; the site's `error.message` is shown. Three within ten minutes (fake clock) make the
  client refuse further requests with a clear message.
- C7. Timeouts: connect and total timeouts are set; a mock that never answers yields a typed timeout error within
  the configured time.
- C8. Zero results (`result: []`) is a normal outcome, not an error, and triggers no fetch.
- C9. The base URL is injectable for tests through a constructor argument. The CLI accepts an override only through
  a hidden option whose value must be a loopback address; any other host is refused. Production hosts are constants.
- C10. A second identical search within five minutes in the same process is served from memory (the mock sees one
  POST).
- C11. Redirects are never followed. The HTTP client is built with redirects disabled; any 3xx is returned as a
  typed `Redirect { status, location }` error, shown to the user, and not retried. Tests: the mock answers a search
  with 302 to (a) another path on itself and (b) a second mock on another port; in both cases the second location
  receives no request. This closes the gap where a host check on the first URL only would let a redirect carry a
  request to a host outside the allow-list.
- C12. Host allow-list: the client refuses, before sending, any URL whose scheme is not `https` or whose host is not
  one of the production constants (`www.pathofexile.com` in phase 1), except the loopback override of C9, for which
  `http` is allowed. The check runs on every request the client makes, not once per session.
- C13. No cookie store exists: `reqwest` is used without its `cookies` feature (`cargo tree -p appraiser-net -e
  features` shows it absent), no code reads `Set-Cookie`, and the C5 test's second request carries no `Cookie`.

### S — listing summary

- S1. From fetched listings: per currency, the count, the lowest price, and the median of the cheapest N; fewer
  than 3 in a currency gives no median and the label `few`. No currency conversion in phase 1; the output says
  prices are per listing currency.
- S2. Listings without a price are counted separately and excluded.
- S3. Output never contains an account name: the summary and the JSON carry price, currency, and listing age only.

### X — CLI

- X1. `appraiser parse [FILE|-] [--json]`, `appraiser query [FILE|-] --league L [options] `, `appraiser link …`,
  `appraiser price … [--listings N] [--dry-run]`, `appraiser leagues`. Input from a file or standard input.
  `--help` documents each. Exit codes: 0 success, 2 usage, 3 parse error, 4 network or rate-limit error,
  5 challenge or block.
- X2. `price --dry-run` prints the request and the link and makes no network call (same guard as K4).
- X3. `price` prints, in order: the item header, the selected filters with their ranges, the unmatched lines, the
  limiter wait if any, the summary, and the link with the search id.
- X4. `--json` output of each command is one JSON document on standard output; diagnostics go to standard error.
- X5. End-to-end against the mock: `price` on `rare_ring` with the hidden base-URL option prints a summary matching
  the synthetic listings and exits 0; against a mock that answers with a challenge page it exits 5 with the browser
  message.
- X6. The limiter state file lives under the user cache directory (`dirs`-style location, overridable with
  `APPRAISER_CACHE_DIR`); tests use a temporary directory and leave nothing behind.

### Z — review checks (by the reviewer, not automated)

- Z1. No code or data lifted from the reference repo or its upstreams: the reviewer compares structure and naming
  of the parser, limiter and query builder against them by reading, and greps the diff for their distinctive
  identifiers.
- Z2. One live smoke run after green, **by the implementer**, at most three requests in total: `leagues` (one GET),
  then `price` on one synthetic rare with two filters (one search, one fetch). It is run once; a failure is reported,
  not retried. The implementer saves a log in the hand-off: the command lines, each request's method, path and
  status, the rate-limit headers received, and the limiter state file afterwards. The reviewer checks the log
  against C1 and R1–R6 and does not repeat the run. Not part of the test suite.
- Z3. The diff contains no change under `vendor/`, `harness/`, `tests/` (the Python tests), or `data/`.

#### Category ids (trade2 `data/filters`, `type_filters.category`, read once on 2026-12-01 during the design)

`weapon`, `weapon.onemelee`, `weapon.unarmed`, `weapon.claw`, `weapon.dagger`, `weapon.onesword`, `weapon.oneaxe`,
`weapon.onemace`, `weapon.spear`, `weapon.flail`, `weapon.twomelee`, `weapon.twosword`, `weapon.twoaxe`,
`weapon.twomace`, `weapon.warstaff`, `weapon.talisman`, `weapon.ranged`, `weapon.bow`, `weapon.crossbow`,
`weapon.caster`, `weapon.wand`, `weapon.sceptre`, `weapon.staff`, `weapon.rod`, `armour`, `armour.helmet`,
`armour.chest`, `armour.gloves`, `armour.boots`, `armour.quiver`, `armour.shield`, `armour.focus`, `armour.buckler`,
`accessory`, `accessory.amulet`, `accessory.belt`, `accessory.ring`, `gem`, `gem.activegem`, `gem.supportgem`,
`gem.metagem`, `jewel`, `flask`, `flask.life`, `flask.mana`, `flask.charm`, `map`, `map.waystone`, `map.fragment`,
`map.logbook`, `map.breachstone`, `map.barya`, `map.bosskey`, `map.ultimatum`, `map.tablet`, `card`,
`sanctum.relic`, `currency`, `currency.omen`, `currency.socketable`, `currency.rune`, `currency.soulcore`,
`currency.idol`.

Rarity options from the same response: `normal`, `magic`, `rare`, `unique`, `uniquefoil`, `nonunique`.

### Fable gate edit 2026-12-01

Made before any implementation, after the implementer's prototype against PoB 601768b showed D7 could not be met
as written (68.8%, with a ceiling of 75.8%). Verified by rerunning the prototype. Edits, all in place above:

1. D7 rewritten: scope (rune mods out), denominator (hash present in `stats.json`, no `Radius` keys, at least
   5,000 mods), outcome classes, and three thresholds (hit + ambiguous ≥ 95%, hit ≥ 92%, wrong ≤ 1%). The original
   single 95% stays as the headline figure; the two extra bounds stop it being met through ambiguity or wrong ids.
2. D2: duplicate ids merge into one entry with `alt_texts`.
3. M9 added (stat texts with literal numbers), which the prototype needed to reach the figures; M6a added (a
   tie-break on PoB's trade hashes for texts the stat list repeats under several ids).
4. Q2: the validation list is embedded in this document; no live request. PoB's category function is a reference
   for the pairs only.
5. Q6: explicit rounding, with floors at 1 / 0.01 and −1 / −0.01, presence-only filters at 100% and for zero, and
   a table of required cases. The earlier text contradicted itself for a value of 1.
6. C1, L5, R4, owner decisions and (f)1, (f)4: the User-Agent is `poe2-harness-appraiser/<version>` only, one
   constant, no repo URL.
7. C11–C13 added: redirects never followed, the host allow-list checked on every request, no cookie store.
   Section (b) changed to match ("redirects are not followed").
8. L3: the vendor check looks at tracked files and ignores `__pycache__/`.
9. Z2: the implementer performs the single live smoke run (three requests at most) and logs it; the reviewer
   checks the log.

Out of phase 1, deliberately: poe.ninja, pseudo stats, weapon/defence property filters, bulk exchange, tier
inference, TW realm and Traditional Chinese, PoE1, any GUI or Windows API. A phase-1 result that needs one of these
to pass a gate is a gate problem and comes back for an edit.

---

## (f) Questions for the owner, with the defaults taken

None of these blocks phase 1.

1. **Directory and names.** Default: directory `appraiser/`, binary `appraiser`, User-Agent
   `poe2-harness-appraiser/<version>`.
2. **Screen reading on a timer.** The original scans periodically; GGG's policy says one screen read per manual key
   press. Default: hotkey-triggered scans only, and no automatic trade lookups from scans. Say so if you want the
   original's automatic behaviour despite the policy risk.
3. **Cloudflare.** The original solves a challenge in an embedded browser and reuses the cookie. Default, per your
   rule: no cookies, the tool stops and points to the browser. Pricing may become unavailable on days GGG challenges
   API clients.
4. **User-Agent.** GGG's documented format is for registered OAuth clients. Default: the plain product/version form,
   with no repo URL until you approve sending it (a URL would let GGG identify and contact the project; say so if
   you want it added). Registering an OAuth application with GGG would be the fully compliant route, but they do not
   register the trade API for third parties, so it would not cover this tool's main use.
5. **Game data in git.** Default: none committed; the pack is generated from `vendor/` and refreshed from the
   official endpoints. Release binaries, if you publish them, would embed the pack as PoB's own releases do.
6. **Realm and language priority.** Default: international realm and English first (phase 1), TW realm and
   Traditional Chinese in phase 2. If you play on TW, phase 2 is where the tool becomes useful to you; say so and
   it can be split so that TW comes first.
7. **zh-TW names on the international realm.** No official endpoint links Chinese and English item names. Default:
   take the name table from Exiled Exchange 2's data (MIT, cited) at phase 2 if it has one; otherwise support
   zh-TW only on the TW realm.
8. **PoE1.** Default: last feature phase (7), since this repo is PoE2-centred and PoE1 needs a second PoB checkout.
9. **Windows testing.** Default: a Windows CI runner for build and unit tests, plus a manual checklist you run with
   the game. Phases 3, 4 and 6 cannot be accepted on CI alone.
10. **GUI framework.** Default: Tauri 2 on WebView2 with a hand-written front end and no npm; `egui` if the phase-3
    spike fails.
11. **Binaries and signing.** Default: build from source, no published binaries until you ask; then CI-built with
    checksums and attestations, unsigned unless a certificate is arranged. No auto-update in any case.
12. **Dust values and stash layout (PoE1).** Default: the MIT community sources the original credits
    (poe-disenchant-tool, Exile UI), re-derived by our own generator and cited, verified at phase 7.
13. **Out of scope unless requested:** the Syndicate cheat sheet image, the run timer, the hand-off from the
    original author's other tool, the start-up toast.

---

## (g) Phase 2 gates (registered 2026-12-01, before implementation; phase 1 is cb9ea4f)

Phase 2 is pricing depth, realms and languages, still a command-line tool with no Windows-specific code:
poe.ninja prices, a converted estimate, pseudo stats, property filters, a mechanism per modifier, bulk exchange,
inferred tiers, unidentified-unique candidates, related items, the TW realm and Traditional Chinese item text.
The owner has approved poe.ninja for this tool. Out of phase 2: any GUI, hotkeys, OCR, PoE1, release binaries.

**Red and green** as in phase 1: stubs that return typed "unimplemented" results, every new test compiles and
fails by assertion (failing through `expect`/`unwrap`/indexing on a stub result in test code is accepted; a compile
error or `todo!()` is not), the red summary is kept, then green. "Red on old" means the new test fails on cb9ea4f
plus stubs. The 97 phase-1 tests stay green and unedited, except the deliberate updates named in a gate below
(G2-1, PS6, DR1). Commands: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`, in `appraiser/`. No test touches the real network; every HTTP test uses the in-process
mock.

**Sources the implementer may use, and how.**
- The scratch copies of the official data endpoints saved during the design (`www.pathofexile.com_*.json`,
  `pathofexile.tw_*.json`, `ninja_api.json` in the session scratchpad) may be read to hand-write mini packs and
  synthetic fixtures. They are never copied into the repo.
- Traditional Chinese client strings and item-class names are facts of the game client that no official endpoint
  publishes. The implementer may take **only** the strings the parser needs (at most 60 client strings and 45
  item-class names) from Exiled Exchange 2's `cmn-Hant` data (MIT), reading it through the reference clone or
  upstream, and writes our own table with our own keys. `NOTICE.md` cites the source and says what was taken. This
  is the one narrow exception to rule (c)2; nothing else is taken from there.
- No game-data dump is committed. Mini packs stay within the size limits stated below.

### G2 — carried-forward and general

- G2-1. Pack schema version becomes 2 (new files below). A schema-1 pack is refused with the message that names the
  datagen command; the phase-1 loader test for a mismatch is updated to the new number. Deliberate update.
- G2-2. Hygiene tests of phase 1 (L2, L6, C1, C13) hold unchanged: core still has no I/O dependency, one
  User-Agent constant, no cookie feature, no images, fonts, e-mails or session ids.
- G2-3. `ALLOWED_HOSTS` becomes exactly `www.pathofexile.com`, `pathofexile.tw`, `poe.ninja`. The allow-list test
  asserts these three and nothing else, that `www.pathofexile.tw` and `api.poe.ninja` are refused, and that each
  client can only reach its own host (the trade client built for `intl` refuses a `pathofexile.tw` URL, the ninja
  client refuses both trade hosts).
- G2-4. Every new network path goes through the same transport: the User-Agent constant, no cookies, no
  redirects, typed challenge/block errors that are never retried, persistence before every sleep, and the
  60-second sleep cap. A test per new client (ninja, exchange, data refresh) asserts the recorded headers and that a
  challenge page stops it with exit code 5.
- G2-5. `--base-url` stays loopback-only; a second hidden option `--ninja-url` follows the same rule. No
  environment variable can redirect either client.

### DR — reference data from the official endpoints

- DR1. `appraiser data refresh --realm intl|tw` performs exactly three GETs, `…/api/trade2/data/stats`, `/items`,
  `/static`, and writes them under `<cache>/data/<realm>/` with a `fetched_at` time. Each GET goes through the
  limiter under its own policy label. Nothing is written outside the cache directory. `--realm` now accepts `tw`
  (the phase-1 test that `tw` is refused is updated; deliberate).
- DR2. Stat-list resolution for matching, per realm: the refreshed `stats` of that realm if present, else for
  `intl` the PoB pack's `stats.json`, else for `tw` an error naming `appraiser data refresh --realm tw`. The same
  merge of duplicate ids into `alt_texts` (D2) applies to a refreshed list. A refreshed list older than 7 days
  prints one note on standard error with its age; it is still used. No command refreshes implicitly.
- DR3. A filter is only built from an id the target realm's list contains (TW's list is a subset). A modifier whose
  id the realm lacks is reported as "not searchable on this realm" and is off, never sent.
- DR4. Refreshed files that fail to parse are ignored with a warning and the fallback of DR2 applies; a partial
  write cannot be read (write to a temporary name, then rename).

### RL — realms and languages

- RL1. Realm table: `intl` → `https://www.pathofexile.com`, `tw` → `https://pathofexile.tw` (bare host). API paths
  and link shapes are identical; K1/K2 links use the realm's host. League ids are passed as given (TW's are
  Chinese) and percent-encoded as UTF-8; test with `標準模式`.
- RL2. The text language is detected from the text: the `Rarity:` key in English or its Traditional Chinese
  counterpart. A text with neither is `MissingRarity` as before.
- RL3. Supported combinations and what happens otherwise:
  - `intl` + English: everything.
  - `tw` + Traditional Chinese: everything except poe.ninja prices (N7). Names and base types are sent in Chinese.
  - `intl` + Traditional Chinese: rare and magic equipment only, through stat ids and category; `--base`, uniques,
    currency, gems and unidentified uniques are refused with a message that the English name is unknown and that
    the TW realm or an English client is needed. Exit code 2.
  - `tw` + English: refused, exit code 2 (whether the TW site accepts English names is unverified).
- RL4. Limiter state, invalid-request times and the search cache are keyed by host, so the realms never share a
  budget (extends R8). Test: a block on `intl` does not delay a `tw` request.

### ZH — Traditional Chinese item text

Fixtures: `tests/fixtures/items/zh/*.txt` with hand-written `*.expected.json`, synthetic, each the twin of an
English phase-1 fixture with the same rolled values: `rare_ring`, `rare_body_armour`, `rare_weapon`, `magic_wand`,
`unique_amulet`, `unique_unidentified`, `currency_stack`, `advanced_rare`. A zh mini stat list
(`testpack` addition, at most 70 entries, ids and texts as the TW list publishes them) serves them.

- ZH1. Every zh fixture parses to its expected file. The model is language-neutral: `item_class` is the canonical
  English class (through the class table) with the copied string kept in `item_class_text`; rarity is the canonical
  English word; `name` and `base_type` keep the copied Chinese text; `language` is `zh-TW`.
- ZH2. For each twin pair, the list of (stat id, value) is identical to the English fixture's. Red on old.
- ZH3. Lookup keys for Chinese text ignore all whitespace (ASCII and full-width) on both sides, and `+#` equals
  `#`. Test: the same modifier written with and without spaces around the number matches the same id.
- ZH4. M2 in Chinese: the increased/reduced and more/less word pairs are swapped as substrings (first occurrence);
  the direct entry wins when both exist. The four words are constants in the zh string table. Tested on the mini
  list in both directions.
- ZH5. Local entries are identified by id, not by suffix: an id is local when the English pack marks it
  `(Local)`. For such ids a trailing parenthesised note in the Chinese text is dropped before comparison. M3 then
  applies through the canonical class. Test: the zh weapon and body-armour twins pick the same local ids as the
  English ones, and the same lines on the zh ring pick the global ids.
- ZH6. Markers (implicit, rune, enchant, fractured, desecrated, crafted), flags (corrupted, unidentified, mirrored),
  data keys and the advanced-copy header words come from the zh string table; a zh marker that the table lacks
  leaves the line unmatched rather than guessed. An unknown zh item class gives `item_class: null`, a query without
  category, and a note.
- ZH7. The M6a tie-break, pseudo sums (PS), tiers (TI) and property filters (PF) work on zh items through ids and
  canonical classes; one test each on a zh fixture gives the same result as its English twin.
- ZH8. The P5 mutation test runs over the zh fixtures as well (2,000 further mutations, no panic), including
  truncation in the middle of a multi-byte character sequence at line level.

### N — poe.ninja

Endpoints, PoE2 only in this phase, and no others:
`GET https://poe.ninja/poe2/api/economy/exchange/current/overview?league=<L>&type=<T>` and
`GET https://poe.ninja/poe2/api/economy/stash/current/item/overview?league=<L>&type=<T>`.
Exchange types: `Currency`, `Fragments`, `Abyss`, `UncutGems`, `LineageSupportGems`, `Essences`, `SoulCores`,
`Idols`, `Runes`, `Ritual`, `Expedition`, `Delirium`, `Breach`, `Verisium`. Item types: `UniqueWeapons`,
`UniqueArmours`, `UniqueAccessories`, `UniqueFlasks`, `UniqueCharms`, `UniqueJewels`, `UniqueTablets`.
Synthetic fixtures in `tests/fixtures/http/ninja/` with invented prices (at most 12 lines each).

- N1. Exchange parsing: `core.primary`, `core.rates`, `items[]` (`id`, `name`, `category`), `lines[]` (`id`,
  `primaryValue`, `volumePrimaryValue`, `maxVolumeCurrency`, `maxVolumeRate`, `sparkline.totalChange`,
  `sparkline.data`). Lines and items are joined by `id`, which may be a string or a number. Any field may be null or
  absent: that line is skipped or the field left out, the category never fails as a whole. Image paths are ignored
  and no image is ever requested.
- N2. Item-overview parsing: per line a name, a base type when present, a price in the primary currency, a
  listing count and the 7-day trend when present. Field names are confirmed in the live run (LS); the parser reads
  them through one table of accepted key names so that a rename is a one-line change. Lines with a count from 1 to
  4 are labelled low confidence; several lines for one name and base keep the one with the highest count.
- N3. Fetching is lazy and per type: pricing one item requests at most the one type it belongs to (a table from
  item class to type, written by us); nothing is fetched at start-up or for other types. At least 300 ms pass
  between two poe.ninja requests in one process (fake clock test).
- N4. Cache: each response is stored under `<cache>/ninja/poe2/<league>/<type>.json` with its fetch time and
  reused for 30 minutes (constant; `--ninja-max-age <minutes>` may only raise it). A second `price` within that
  time sends no request (the mock sees one). On a failed refresh a cached copy up to 24 hours old is used and
  labelled stale with its age; older than that, the price is reported unavailable. The cache directory is the
  user cache only.
- N5. Errors: 429 is not retried in the same run and `Retry-After` (or 10 minutes) is persisted as a block for
  poe.ninja; a challenge or HTML page is exit code 5 with the message to open poe.ninja in a browser when ninja
  was the only source asked for, and a one-line note when trade listings are also shown; a 404 or empty `lines`
  for a league prints "no poe.ninja data for this league".
- N6. Output for a currency item: its rate in the primary currency and in exalted, the 7-day change in percent,
  the seven daily points, the volume, and the stack total (rate × stack size). For a unique: the poe.ninja price
  with its listing count and confidence label, before the trade listings.
- N7. Realm rule: poe.ninja is used on `intl` only. On `tw` no poe.ninja request is made (test: the ninja mock sees
  none) and the output says prices come from the TW trade site only.
- N8. `price --source auto|ninja|trade|both` (default `auto`): `auto` is poe.ninja only for stackable currency on
  `intl` (no trade request), poe.ninja plus trade for uniques on `intl`, trade only otherwise; on `tw`, bulk
  exchange (BX) for stackable currency and trade otherwise.
- N9. Converted estimate: when exchange `Currency` data is available (cached or fetched under N3/N4 for this
  purpose, one request at most), each listing price is converted to the primary currency through the line whose id
  equals the listing's currency id, and the summary adds the count, lowest and median over all convertible
  listings, shown in exalted and, from 1 divine up, in divine. Listings in a currency without a line are counted as
  skipped. The per-currency summary of S1 stays. Without data, or on `tw`, the phase-1 output is unchanged.
  Arithmetic test on synthetic rates, including the `few` rule (fewer than 3 convertible listings: no median).

### PS — pseudo stats

A hand-written table in `appraiser-core` maps contributing stats (identified by their English stat-list text,
resolved to ids when the pack loads) to pseudo ids with a weight:

| Pseudo id | Contributors |
|---|---|
| `pseudo.pseudo_total_fire_resistance`, `…_cold_…`, `…_lightning_…` | the element's own resistance; each two-element resistance stat that names it; "to all Elemental Resistances" |
| `pseudo.pseudo_total_elemental_resistance` | the sum of the three above |
| `pseudo.pseudo_total_chaos_resistance` | chaos resistance |
| `pseudo.pseudo_total_strength`, `…_dexterity`, `…_intelligence` | the attribute; each two-attribute stat that names it; "to all Attributes" |
| `pseudo.pseudo_total_life`, `pseudo.pseudo_total_mana` | "to maximum Life", "to maximum Mana" |

- PS1. Sums run over every modifier of the item whatever its kind (implicit, explicit, rune, enchant, fractured,
  desecrated, crafted), because the site's pseudo values count the whole item. Local stats never contribute.
  A contributor missing from the pack is skipped; the table never invents an id.
- PS2. Our sum is a lower bound of the site's value by construction (we add only what is listed above), so a
  `min` from it never excludes the item itself. The README says so.
- PS3. Default for rare and magic equipment and jewels: pseudo on. Emitted filters, in this order when their sum is
  non-zero: total elemental resistance (one filter, not three), chaos resistance, life, mana, then each attribute
  present. Each gets Q6 bounds on the sum with the same tolerance.
- PS4. A modifier that contributes to an emitted pseudo filter is *absorbed*: it is not sent as its own filter by
  default, and the output lists it under "absorbed into totals" with the pseudo id. Selecting it by index with
  `--mods` sends it as its own filter as well.
- PS5. Pseudo filters go in the same `and` group, before the individual filters. Uniques and basic queries never
  get pseudo filters.
- PS6. `--no-pseudo` gives, for every phase-1 fixture and option set, a body byte-identical to phase 1's. The
  phase-1 golden files are renamed to the `--no-pseudo` variants and stay unedited in content; new golden files
  hold the pseudo-on default. Deliberate update, and red on old for the new goldens.
- PS7. Tests: a ring with fire 31, cold 24 (implicit), lightning 18 and "all Elemental Resistances" 10 gives
  elemental total 103 and at 10% `min` 92; the four lines are absorbed; a two-element line counts once per element
  it names.

### PF — property and item filters

- PF1. `--props <list>` with names `dps`, `pdps`, `edps`, `aps`, `crit`, `ar`, `ev`, `es`, `block`, `spirit`
  adds `equipment_filters` with those ids. Default: none (phase-1 bodies unchanged). A name that the item has no
  property for is a note, not an error.
- PF2. Values from the parsed properties: `pdps` = mean of physical min and max × attacks per second; `edps` =
  the same over fire, cold and lightning damage; `dps` = `pdps` + `edps` + the chaos-damage term; `aps`, `crit`,
  `ar`, `ev`, `es`, `block`, `spirit` are the property values as copied (quality is not normalised; the README
  says so). Damage figures are rounded to one decimal before Q6 bounds are applied. Test on `rare_weapon`:
  physical 101–187 at 1.32 gives pdps 190.1.
- PF3. `--ilvl-min N` adds `type_filters.ilvl.min`; `--corrupted yes|no` adds `misc_filters.corrupted` with the
  option the site uses (`"true"`/`"false"`); default is no such filter. A waystone query adds
  `map_filters.map_tier` with min and max equal to its tier (extends Q4; the waystone golden changes, deliberate).
- PF4. Q8 still holds for every combination: no empty group, no null.

### ME — mechanism per modifier

- ME1. `--mechanism <index>=<m>` (repeatable) or `--mechanism <m>` for all selected modifiers, `m` one of
  `copied` (default, phase-1 behaviour), `explicit`, `fractured`, `desecrated`, `crafted`, `rune`, `any`.
- ME2. A named mechanism sends the id of that group with the same hash; if the realm's list has no such id, the
  modifier is reported as not searchable under that mechanism and is not sent.
- ME3. `any` sends one group `{"type":"count","value":{"min":1},"filters":[…]}` for that modifier, holding the
  ids with that hash in `explicit`, `fractured`, `desecrated`, `crafted` that the realm lists, each with the same
  value bounds. With a single available id it degrades to a plain filter in the `and` group. Count groups follow
  the `and` group in item order.
- ME4. Golden bodies for: one modifier as `fractured`; one as `any` with three available ids; `any` with one.

### BX — bulk exchange

- BX1. `POST {base}/api/trade2/exchange/poe2/{league}` with
  `{"query":{"status":{"option":S},"have":[…],"want":[…]},"sort":{"have":"asc"},"engine":"new"}`. `S` is
  `online` by default and may be `onlineleague` or `any`; `securable` and `available` are refused for exchange with
  a usage error (the site does not offer them there). Policy label `exchange`, with its own limiter state.
- BX2. `want` is the static id of the copied currency; `have` defaults to `exalted`, and to `divine` when the item
  is itself the exalted orb; `--have <id>` overrides. Ids come from the realm's `static` data (refreshed, DR1); a
  mini static table of at most 40 entries serves the tests. Name → id is an exact match on the realm's text; no
  match is an error naming the item and `data refresh`.
- BX3. Response parsing is tolerant: `result` as an object keyed by listing hash or as an array; per offer the
  pay amount and currency, the get amount, and the stock. Ratio = pay ÷ get. Summary: count, best ratio, median of
  the cheapest 10, total stock, with the `few` rule. No account names in any output (S3 test extended).
- BX4. One request per run; zero offers is a normal outcome. The browser link is
  `…/trade2/exchange/poe2/<league>?q=<encoded {"exchange":{…}}>`.
- BX5. Selection (N8): used by default for stackable currency on `tw`, and on `intl` only with `--source trade` or
  `both`.

### TI — tiers

- TI1. Datagen adds to `bases.json` nothing new; a table written by us maps PoB base `type` to the game's item
  class (e.g. `Two Hand Mace` → `Two Hand Maces`), and every base type present in `bases.json` has an entry or is
  listed in a short, tested "no class" list.
- TI2. Spawn rule: a mod can spawn on a base when, reading the mod's spawn tags in PoB's order, the first tag the
  base carries has a weight above zero. Tested with hand-built entries, including a first-match zero that blocks a
  later positive tag.
- TI3. Inference for a matched modifier on an item whose base is known: candidates are the mods whose trade hashes
  include the stat's hash, that can spawn on the base, whose required level is at most the item level when one is
  copied, and whose range for that line contains the rolled value. The result lists every candidate with its PoB
  key, affix type, affix name, required level, range, and two ranks within its mod group among the tiers that can
  spawn on that base: from the lowest and from the highest, with the group's tier count. It is labelled
  `inferred`. No candidate → `unknown`, never a guess.
- TI4. Which rank is called "Tier N" is one constant, `TIER_ONE_IS_LOWEST`, set to `true`. `parse --check-dir`
  additionally prints, over the advanced-copy files in the directory, how many stated tiers equal the inferred rank
  under each convention, so the owner's real copies settle the constant; no gate depends on that directory.
- TI5. Advanced copy: the stated tier is shown as stated and labelled `stated`; the inference is still computed
  and a disagreement is printed as a note, not hidden.
- TI6. Hybrid mods: lines that share a header in advanced copy, or two matched lines whose candidate sets share a
  PoB key in plain copy, are reported with that shared key first.
- TI7. Unknown base (magic item without a known base, or a zh base): the answer is limited to candidates common to
  every base of the item's class and carries `base_unknown: true`.
- TI8. Data-backed round trip: for every `ModItem` group with one stat line and a hash present in the stat list,
  and for one base on which it can spawn, a synthetic line at the middle of each tier's range (rounded into the
  range) yields a candidate list that contains that tier's key. At least 98% of tiers; the misses are printed.
- TI9. The D7 proxy, carried forward. A second cross-check, D8, replaces "the key contains Local" by the
  production rule: for each D7 mod that can spawn on at least one base, the local/global choice is made by M3 from
  that base's item class (TI1), over every class the mod can spawn on. D8 prints hit, ambiguous, wrong and none as
  D7 does, per class group (weapon, armour, other). Gate: D8's `wrong` rate is at most D7's plus one percentage
  point and its hit + ambiguous at least D7's minus two; a larger gap stops the work for a gate edit, because it
  means M3's class rule and PoB's data disagree. D7 itself stays and still passes.

### UU — unidentified uniques

- UU1. Datagen writes `uniques.json` from `Data/Uniques/*.lua` (and `Special/` where the entries have the same
  shape): name, base type, the `League:` and `Source:` lines when present. Deterministic like D1. At least 300
  entries; every entry has a non-empty name and base.
- UU2. `appraiser candidates <item>` lists, for an unidentified unique, every unique on that base, sorted by name.
  On `intl` each gets its poe.ninja price when the type's cache or one request (N3) provides it; missing prices
  print as unknown. No trade request is made.
- UU3. `price` on an unidentified unique prints the candidates and then the phase-1 type-plus-rarity search, unless
  `--name <unique name>` is given, which must be one of the candidates and turns the search into name + type.
- UU4. When refreshed `items` data for the realm is present, candidates found only there (unique entries with the
  same `type`) are added and marked as from the trade site; on `tw` the candidates come from that list alone.

### RI — related items

- RI1. A table written by us, at most 20 groups: a set of fragment or key names → the boss name exactly as PoB's
  `Source:` lines write it. Seed entries the implementer may rely on: the three Calamity Fragments (Primary,
  Secondary, Tertiary) → Arbiter of Ash. Further groups are added only when the implementer can tie the fragment
  name to an entry of the scratch `static` data and the boss to a PoB source line; an uncertain pair is left out.
- RI2. The drops of a group are derived, never typed in: every unique in `uniques.json` whose source line names
  that boss.
- RI3. `price` on an item of a group prints "Related" after the price: the other members of the set and the
  derived uniques, each with its poe.ninja price on `intl` (same fetch rules, at most the types involved, each one
  request at most and cached), or names only on `tw`.
- RI4. Tests on a synthetic table and synthetic `uniques.json`; a data-backed test asserts every boss named in
  the table occurs in at least one source line.

### X2 — command line

- X2-1. New commands and options are in `--help`; exit codes unchanged; `--json` stays one document per command
  and gains the new fields (`language`, `realm`, `pseudo`, `absorbed`, `tiers`, `ninja`, `converted`,
  `candidates`, `related`, `exchange`) only when they have content.
- X2-2. Order of `price` output: item header; filters (pseudo first) with ranges; absorbed lines; unmatched lines;
  tiers; poe.ninja price; limiter waits (standard error); listing summary; converted estimate; related; link.
- X2-3. `price --search-only` sends the search and no fetch, and prints the total and the link.
- X2-4. `APPRAISER_HTTP_LOG=2` adds, per response, the JSON key skeleton (key names to depth 3, no values). It
  exists so the live run can record shapes without saving data.
- X2-5. No command sends more requests than: `price` one search and two fetches on a trade host, plus two
  poe.ninja requests (one item or exchange type, one `Currency` for conversion), plus related-item types on
  explicit `price` of a group member (at most three). A test counts requests on the mocks for each case.

### LS — the single live run (by the implementer, after green, logged; not part of the test suite)

One run, no retries, at most 14 requests, with `APPRAISER_HTTP_LOG=2`, in this order. (Rule for every live run
from 2026-12-02: `appraiser/.cargo/config.toml` sets `APPRAISER_NO_NETWORK=1` for everything cargo starts, so the
test suite and `cargo run` cannot reach a real host; an authorised live run invokes the built binary directly,
`./target/debug/appraiser …`, never `cargo run`.) A failure is recorded and
the run continues with the next step unless it was a 429, a challenge or a block, which ends the run.

| Step | Requests | Purpose |
|---|---|---|
| 1. `data refresh --realm intl` | 3 | data endpoints through the tool |
| 2. `price` on a synthetic identified unique accessory, `--source both`, `--listings 10` | 1 search, 1 fetch, 1 poe.ninja item overview, 1 poe.ninja `Currency` | **does the site accept a request with no `stats` key** (carried forward); item-overview field names (N2); conversion |
| 3. `price --search-only` on a synthetic rare with pseudo on, one modifier as `--mechanism any`, `--props` with one name, `--corrupted no` | 1 search | are pseudo ids, a `count` group, `equipment_filters` and `misc_filters` accepted |
| 4. `price --source trade` on a stack of a common currency | 1 exchange | BX1 body and BX3 response shape |
| 5. `leagues --realm tw`, `data refresh --realm tw` | 4 | TW host through the tool |
| 6. `price --search-only --realm tw` on a zh synthetic rare, league from step 5 | 1 search | zh names, Chinese league id in the path |

- LS1. The hand-off holds the log: per request the method, host, path, status, rate-limit headers, key skeleton;
  the limiter state files afterwards; and a line per purpose saying what was learned.
- LS2. If step 2's search is refused for the missing `stats` key, the builder is changed to send
  `"stats":[{"type":"and","filters":[]}]` when there is no stat filter, Q8 is amended in a recorded gate edit, the
  goldens are updated, and the live run is **not** repeated; the reviewer decides whether one confirming request is
  warranted.
- LS3. If a live shape differs from a synthetic fixture (N2, BX3), the parser's key table and the fixture are
  corrected offline from the logged skeleton, the tests re-run, and the change is listed in the hand-off. The live
  run is not repeated.
- LS4. Nothing from the live responses is committed: no values, names or ids, only the key names that the parser's
  table needs.

### Z2 — review checks (by the reviewer)

- Z2-1. The zh string and class tables hold only what the parser reads, within the stated limits, with the source
  cited in `NOTICE.md`; nothing else resembles the reference repo or its upstreams.
- Z2-2. Mini packs and fixtures: sizes within limits, values invented, no account names, no poe.ninja or trade
  response saved.
- Z2-3. The live-run log matches LS: at most 14 requests, the order above, no retry, and the User-Agent constant.
- Z2-4. The diff touches only `appraiser/` and this document.

### Defaults chosen for phase 2 (owner may overrule)

1. Pseudo totals are on by default for rare and magic items; `--no-pseudo` restores phase-1 requests.
2. Property filters, item-level and corruption filters are opt-in.
3. Currency on `intl` is priced from poe.ninja alone unless a trade source is asked for; bulk exchange is the
   default only on `tw`.
4. Traditional Chinese on the international realm covers rare and magic equipment only; uniques and currency need
   an English name table, which is left for a later decision (section (f), question 7).
5. English text on the TW realm is refused until someone verifies the TW site accepts English names.
6. Tier numbering assumes tier 1 is the lowest; the owner's advanced copies through `parse --check-dir` confirm or
   overturn it.
7. poe.ninja data is cached for 30 minutes and never refreshed in the background.
8. The advanced-copy format remains our description; fixtures stay synthetic, and `parse --check-dir` on the
   owner's real copies is the check. A mismatch found there is a parser fix with a new synthetic fixture.

---

## (h) Phase 3 gates: the Windows shell (registered 2026-12-01, before implementation; phase 2 is 278e48c)

Phase 3 turns the command-line tool into a tray application for Windows: a capture hotkey, the clipboard round
trip, an overlay panel at the cursor, a manual paste window, Search / Trade / Report, and the rate-limit countdown.
PoE2 only. Out of phase 3: the locked panel, focus toggle, rebinding UI, themes, the localhost settings page (phase
4); macros and the regex builder (5); screen reading (6); PoE1 (7); installers and signing (8).

**The constraint that shapes this phase.** Development and review happen on macOS; nobody in the loop can run a
Windows program or the game. So the phase is cut so that almost all behaviour lives in platform-neutral crates
that are tested on macOS with a fake platform, the Windows-specific crate is a thin translation that is
type-checked locally for the Windows target, and what can only be seen on Windows is a separate, explicit list
for the owner (OW) and for CI (CI). A green phase 3 therefore means "logic proven, Windows layer type-checks", not
"seen working in game"; the README must say so until the owner's list is done.

**Framework: Tauri 2 (owner's decision, 2026-12-01).** The first version of this section proposed egui instead
of section (b)'s Tauri; the owner chose to keep Tauri. The interface is hand-written HTML, CSS and JavaScript with
no npm and no bundler, embedded in the binary, talking to Rust only through a fixed list of commands. Tauri also
builds and runs on macOS (system WKWebView), so `cargo build` of the app and the development platform still work
here. What cannot be tested here is how the page looks in WebView2 over the game; that is on the owner's list.
See "Fable gate edit 2026-12-01 (Tauri)" at the end of this section for what changes in the existing work.

**Red and green** as before: stubs with typed "unimplemented" results, every new test fails by assertion on
278e48c plus stubs, then green. The 183 phase-2 tests stay green and unedited except the deliberate updates named
below (CF2, CF3). Commands on macOS, in `appraiser/`: `cargo fmt --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. No test touches the real
network, opens a window, registers a hotkey, sends a key or reads the real clipboard.

### TC — toolchain and downloads (each one named; nothing else may be downloaded)

- TC1. Crates from crates.io, added to `Cargo.lock`: `tauri` 2.x with the features `tray-icon`, `image-png` and
  `image-ico` and nothing else beyond its defaults that the build needs; `tauri-build` 2.x as a build
  dependency; `png` as a build dependency of the app (to write the generated icon); `windows` (Microsoft's
  bindings, only in `appraiser-win`, only under `cfg(windows)`); and their transitive dependencies. **No Tauri
  plugin crate** (`tauri-plugin-*`) and no other new direct dependency without a recorded gate edit. `eframe`,
  `egui` and `tray-icon` as direct dependencies are removed, and the lock file must no longer contain `eframe` or
  `egui`.
  Licences: the allow-list of section (c) is expected to cover Tauri's tree on Windows and macOS. The hand-off
  lists every licence string in the lock file that is new since 278e48c. If one is outside the allow-list (the
  egui build needed `BSL-1.0` for `clipboard-win` and `error-code`; that need should disappear), it is not added
  by the implementer: it is reported with the crate that brings it and waits for a gate edit. Tauri's Linux-only
  dependencies are not built and are ignored for this check if `cargo metadata --filter-platform` for the two
  targets leaves them out.
- TC1a. No JavaScript package is downloaded. The JavaScript tests run with the `node` already installed on the
  development machine (v25) and its built-in test runner; `npm`, `npx` and `deno` are not used, and the repository
  has no `package.json`, lock file or `node_modules`.
- TC2. For the local Windows type-check only: the Homebrew formula `rustup` (source: Homebrew core; it is keg-only
  and does not replace the Homebrew `cargo` used for everything else), then through it the toolchain `1.95.0` with
  the minimal profile and the standard library for `x86_64-pc-windows-msvc` (source: `static.rust-lang.org`). No
  linker, no Windows SDK, no MSVC files, no `cargo-xwin`, no mingw.
- TC3. If TC2 cannot be installed, the implementer does not look for another route: WN1 moves to the CI list and
  the hand-off says so.
- TC4. To pin GitHub Actions by commit in CI1, the implementer may read tag-to-commit references of
  `actions/checkout` with `gh api` (read only).

### Crates

```
appraiser-shell   platform-neutral: traits, capture flow, key plan, overlay state, panel view-model, pricing job
                  model, report link, settings. No I/O beyond the settings file; no tauri, no windows, no reqwest.
appraiser-win     the Windows implementation of the traits. `windows` crate; all code under cfg(windows).
appraiser-app     the binary `appraiser-tray`: Tauri, tray, windows, the command bridge, the worker that owns the
                  network clients, and the embedded front end in `ui/`.
```

- CR1. Dependency rules, tested with `cargo tree`: `appraiser-shell` has none of `tauri`, `wry`, `windows`,
  `reqwest`; `appraiser-win` has none of `tauri`, `reqwest`; `appraiser-core` is unchanged (still no I/O
  dependency); the CLI crate does not depend on any of the three shell crates. The crate `appraiser-ui` no longer
  exists.
- CR2. `unsafe` appears only in `appraiser-win` (a test greps the other crates); every `unsafe` block there has a
  comment saying which API contract it relies on.
- CR3. On macOS the app builds and runs with a development platform (no global hotkey, no key sending; the manual
  paste window is the entry point). `cargo build -p appraiser-app` passes on the development machine.

### SH — platform traits and the capture flow (tested with a fake platform and a fake clock)

The traits, in `appraiser-shell`: foreground window (title, process image name), hotkeys (register, unregister,
events), key state, key sending, clipboard (sequence number, read text, write text), cursor position and monitor
work area, open a URL in the browser.

- SH1. Game detection: the foreground window counts as the game when its process image name is
  `PathOfExile.exe`, `PathOfExile_x64.exe`, `PathOfExileSteam.exe` or `PathOfExile_x64Steam.exe` (case-insensitive)
  and its title is `Path of Exile 2`. A PoE1 title is recognised only to say that PoE1 arrives in a later phase.
  The lists are constants; nothing else about the process is read.
- SH2. Hotkeys are registered only while the game is in front and unregistered when it is not, so the default
  `Ctrl+D` is never taken from other programs. The foreground window is checked every 250 ms. State-machine test:
  game in front → registered; other window → unregistered within one tick; the app's own panel in front does not
  unregister.
- SH3. One capture per key press, in this order: confirm the game is in front (else do nothing); remember the
  clipboard text and its sequence number; send the copy chord once (KP); wait until the sequence number changes,
  checking it every 10 ms for at most 300 ms; read the clipboard text **once**; put the remembered text back;
  hand the text to the parser. The fake platform counts calls: exactly one key-send call and exactly one text read
  per press, zero of either when the game is not in front or when a capture is already running (a second press
  during a capture is dropped, not queued).
- SH4. Timeout: if the sequence number does not change, nothing is read, the clipboard is left as it was, and the
  panel says no item was under the cursor. No retry, no second key send.
- SH5. The copied text is used only when it parses as an item (a `Rarity` line in either language); anything else
  is discarded without being shown or stored, since the clipboard may hold something private from a race.
- SH6. The remembered clipboard text is held in memory only for the capture and is never logged or written to
  disk. A test greps the shell and app sources for writes of clipboard content to a log call.
- SH7. Copy mode is a setting: `plain` (Ctrl+C, the default) or `advanced` (Ctrl+Alt+C).
- SH8. Nothing in the shell acts on a timer except: the 250 ms foreground check, the 10 ms sequence check during
  a capture, the key-state check while a panel is open (OV3), and countdown redraws. None of them sends a key,
  reads clipboard text or the screen, or makes a request. A test asserts that with no hotkey event the fake
  platform records zero key sends and zero clipboard text reads over 60 simulated seconds.

### KP — key plan (pure function, table-tested)

- KP1. Input: the modifiers physically held when the hotkey fired, and the wanted chord (Ctrl+C or Ctrl+Alt+C).
  Output: one ordered list of key events for a single send call: release held modifiers the chord does not want,
  press wanted modifiers that are not held, C down, C up, release the modifiers this plan pressed, press again the
  ones it released.
- KP2. Table cases, all tested: Ctrl held, plain → C down, C up. Ctrl held, advanced → Alt down, C down, C up, Alt
  up. Ctrl+Alt held, plain → Alt up, C down, C up, Alt down. Ctrl+Alt held, advanced → C down, C up. Ctrl+Shift
  held, plain → Shift up, C down, C up, Shift down. Nothing held (rebinding to a plain key later) → Ctrl down, C
  down, C up, Ctrl up.
- KP3. The plan never contains a key other than Ctrl, Alt, Shift and C, never more than one C press, and its
  length is at most 8 events. The capture sends exactly one plan.

### OV — overlay lifecycle (pure state machine)

- OV1. On a successful capture the panel opens at the cursor: its top-left corner 12 px right of and below the
  cursor, moved back inside the work area of the monitor that contains the cursor so that the whole panel is
  visible. Tested for the four screen corners and a second monitor with negative coordinates.
- OV2. The panel never takes keyboard focus from the game in this phase. Everything in it works by mouse.
- OV3. While the panel is open, the Ctrl key state and the cursor position are checked every 50 ms. It closes when
  Ctrl is up **and** the cursor is outside the panel, or when its close button is pressed, or when a new capture
  replaces it. While Ctrl is held or the cursor is inside, it stays. The checks stop when it closes.
- OV4. Closing drops pricing work that has not been sent; a request already on the wire is allowed to finish and
  its result is kept in the search cache, never aborted mid-flight.
- OV5. The manual paste window (from the tray menu) is an ordinary focusable window with a text box and a Parse
  button; it leads to the same panel content. It works on macOS, which is how the UI is exercised here.

### PM — panel model and pricing jobs

The view-model is plain data built in `appraiser-shell` from the core's results: header, pseudo filters,
modifier rows (checked, text, stat id, value, bounds, tier line), absorbed rows, unmatched rows, price blocks
(poe.ninja, listings, converted estimate, exchange), notes, the rate-limit state, and the two links.

- PM1. For each phase-1 and phase-2 fixture (English and zh) the view-model built with default settings carries
  the same filters, bounds and notes as the CLI's `price --dry-run --json` for that fixture. Test compares them.
- PM2. What happens on open, by item kind, with request ceilings tested on mocks: a unique → poe.ninja (if `intl`)
  and one trade search plus one fetch, at once; stackable currency → poe.ninja only on `intl`, one exchange request
  on `tw`; everything else → **no request** until Search is pressed. Opening the same item again within five
  minutes sends nothing new (search cache; poe.ninja cache).
- PM3. Toggling a modifier or changing a bound updates the request preview and the Trade link at once and sends
  nothing. Search sends one search and one fetch for the current selection.
- PM4. Bounds are changed by mouse (drag or step buttons); a changed bound is sent exactly as shown; the default
  bounds are Q6's.
- PM5. Requests run on a worker that owns the clients; the interface thread never sleeps or blocks on the network.
  Test: with a mock that delays 2 s, view-model updates keep being produced during the wait.
- PM6. Rate-limit state in the model: idle; waiting with a deadline (a countdown in whole seconds); blocked until a
  clock time when the wait exceeds 60 s (no automatic retry then; a Search press after the time has passed works).
  After a wait of 60 s or less the request is sent once, automatically. A 429 follows the client's rule (one retry).
  Tests drive the fake clock and assert the sequence of states and that the mock sees no request during a wait.
- PM7. Errors are states with text, never panics: no data pack (with the datagen command), unsupported
  realm/language combination, challenge or block (with the browser link and no retry), three invalid requests,
  network failure. One test per state.
- PM8. Start-up makes no request: constructing the application state and idling for 60 simulated seconds with a
  transport that fails the test if touched. League choice is a setting; the league list is fetched only when the
  user presses "Refresh leagues" in the tray menu's settings entry.

### RP — Trade and Report links

- RP1. Trade opens the K1 link for the current selection, or the K2 link once a search id exists.
- RP2. Report builds `https://github.com/liyoclaw1242/poe2-harness/issues/new?title=…&body=…` and opens it in the
  browser. It is a page the user reviews and submits; the tool sends nothing. Body: tool version, realm, language,
  the item text without its `Note:` section, and the request JSON.
- RP3. Before the request JSON goes into the body, every key matching account, session, token, cookie,
  authorization or password (case-insensitive) is removed at any depth; test with a planted `account` filter.
- RP4. The whole URL is at most 7,000 characters; a longer body is cut at a line boundary with a visible marker.
- RP5. The only URLs the app ever asks the system to open are `https` on `www.pathofexile.com`,
  `pathofexile.tw`, `poe.ninja` and the one GitHub issue path above. The opener refuses anything else; tested.

### ST — settings

- ST1. One JSON file under the user configuration folder (`%APPDATA%\poe2-harness-appraiser\settings.json`; a
  temporary directory in tests): realm, league per realm, status, tolerance, pseudo on/off, copy mode, the
  price-check hotkey, panel width, font size. Written through a temporary name and a rename.
- ST2. Defaults: `intl`, no league (the panel asks for one), `securable`, 10%, pseudo on, plain copy, `Ctrl+D`.
- ST3. A missing file gives defaults; an unreadable one gives defaults, a warning in the panel, and the bad file
  renamed aside, never silently overwritten. Unknown keys are kept on rewrite.
- ST4. A hotkey must have at least one of Ctrl, Alt, Shift and one other key, and may not be a chord on the
  reserved list (Ctrl+C, Ctrl+V, Ctrl+X, Ctrl+A, Ctrl+F, Ctrl+Alt+C, Alt+F4, Alt+Tab, Ctrl+Enter, and any chord
  that is only a modifier). An invalid one in the file falls back to the default with a note. Editing the file is
  the way to rebind in this phase.

### UI — the Tauri front end and bridge

Files: `crates/appraiser-app/ui/` holds `panel.html`, `paste.html`, `settings.html`, `style.css`, `render.js`
(pure functions from a view-model to a description of elements), `mount.js` (turns that description into DOM
nodes and wires clicks to actions) and `bridge.js` (the only file that calls the Tauri API). `tauri.conf.json`
sets `frontendDist` to that folder and `withGlobalTauri` so no JavaScript package is needed. There is no dev
server and no `devUrl`.

- UI1. The view-model is the interface. `render.js` contains no logic beyond presentation: it does not compute
  bounds, prices or selections. Rust tests of the view-model (PM1–PM8) are the tests of behaviour.
- UI2. JavaScript tests, run by a Rust test that starts `node --test` on `ui/tests/` (the test fails with a
  message naming Node 20 or later when `node` is missing; it is not skipped): for each fixture view-model exported
  by Rust as JSON into a temporary folder, `render` returns a description in which every filter row, absorbed row,
  note and price block text appears; a row's checkbox carries the action `toggle` with that row's index; the
  Search, Trade, Report and close controls carry exactly their action; item names containing `<script>` or
  `"><img onerror=…>` come out as text nodes with the same characters. `mount.js` is tested against a minimal
  hand-written DOM stand-in in the test folder (no package).
- UI3. No HTML injection, by construction and by test: the front-end files contain none of `innerHTML`,
  `outerHTML`, `insertAdjacentHTML`, `document.write`, `eval(`, `new Function`, `setTimeout(` with a string, or
  an inline `on…=` attribute; text reaches the page only through `textContent` or `createTextNode`. A Rust test
  greps `ui/` for the banned forms. This matters because names in listings and poe.ninja data come from outside.
- UI4. Content-Security-Policy in `tauri.conf.json`, tested by reading the file: `default-src 'none'`;
  `script-src 'self'`; `style-src 'self'`; `img-src 'self' data:`; `font-src 'none'`; `connect-src` only Tauri's
  own IPC origins; `object-src 'none'`; `base-uri 'none'`; `form-action 'none'`; `frame-src 'none'`. No
  `unsafe-inline`, no `unsafe-eval`, no remote origin anywhere in the file, and `dangerousDisableAssetCspModification`
  is not set. The HTML files have no inline script or style and reference only relative files of `ui/`.
- UI5. The webview never loads anything but the embedded pages: every window is created with an app-asset URL;
  a navigation handler refuses any URL outside the app's own origin, and requests for new windows are refused. A
  Rust unit test calls the handler's decision function with the app origin (allowed), `https://www.pathofexile.com/`
  and `https://example.com/` (refused), `file:///…` and `javascript:` (refused). External pages open in the
  system browser through RP5 only.
- UI6. The bridge is a fixed list of commands, and nothing else is callable from the page:
  `get_view`, `act`, `paste_parse`, `get_settings`, `refresh_leagues`. The Rust source has exactly these
  `#[tauri::command]` functions, the handler list registers exactly these, `bridge.js` invokes only these (each
  checked by a test that reads the sources), and the single capability file grants the windows the app's own
  commands and, from Tauri's core set, only event listening. No `shell`, `fs`, `http`, `dialog`, `opener`,
  `clipboard`, `global-shortcut` or `process` permission appears in any capability, and no remote domain is given
  IPC access.
- UI7. Commands treat the page as untrusted. `act` takes one tagged action (`toggle{index}`, `set_bound{index,
  min, max}`, `search`, `trade`, `report`, `close`); indices are range-checked, numbers must be finite, unknown
  tags are errors. `paste_parse` takes text of at most 64 KB. No command accepts a URL, a path, a host, a header
  or a league that is not in the stored league list. Trade and Report URLs are built in Rust (RP1–RP5) from the
  current state, never from the page. One test per rule calls the command functions directly.
- UI8. Updates flow one way: the worker produces a new view-model, Rust emits a `view` event, the page re-renders
  from it. The page keeps no state that Rust does not have.
- UI9. Windows. The panel is a borderless, always-on-top, skip-taskbar window that is created hidden and never
  focused (`focused(false)`, focus disabled), positioned by OV1 before it is shown; on Windows the extended style
  `WS_EX_NOACTIVATE` is added to its handle by `appraiser-win` (WN2). The paste and settings windows are ordinary
  focusable windows. The window definitions are data that a test reads back (labels, flags, URLs).
- UI10. Traditional Chinese needs no font work: the system webview falls back to system fonts. `style.css` names
  only generic and system font families and loads no font file. The font-selection code of the egui version is
  removed.
- UI11. Icon. The tray and window icon is one simple glyph drawn by our own code (a shape and a letter; no game
  art, nothing traced from the game or from another tool). The drawing function lives in one Rust file shared by
  `build.rs` and the app. `build.rs` writes `icons/icon.png` and `icons/icon.ico` into
  `crates/appraiser-app/icons/` before `tauri_build` runs; that folder is in the root `.gitignore`, the hygiene
  test asserts the ignore entry and that `git ls-files` lists nothing under it, and the walk of L6 skips only that
  folder. No image file is committed.
- UI12. Tray (Tauri's tray feature), menu: Paste an item…, Settings…, Refresh leagues, the version, Quit. Settings
  shows the current values and the path of the settings file; it does not edit them in this phase (ST4).
- UI13. `appraiser-tray --self-test` builds the application state without creating a window or a webview, loads
  settings from a temporary folder, builds the view-model for an embedded synthetic item, serialises it, runs the
  command functions `get_view` and one `act` against it, and exits 0 without touching the network. It runs in the
  test suite on macOS and on CI.
- UI14. The data pack is looked for in `--data-dir`, then `data` beside the executable, then `APPRAISER_DATA_DIR`,
  then the checkout default. Embedding it is phase 8.

### WN — the Windows crate

- WN1. `rustup run 1.95.0 cargo check -p appraiser-win -p appraiser-shell --target x86_64-pc-windows-msvc`
  passes on the development machine (TC2; the download is approved by the owner). The same for `appraiser-app` is
  attempted and its result reported; it is not a gate, because the TLS dependency compiles C for the target and
  `tauri-build` may need Windows resource tools.
- WN2. APIs used, and no others from the same families: `RegisterHotKey` / `UnregisterHotKey` with a message loop
  on its own thread; `SendInput`; `GetAsyncKeyState`; `GetForegroundWindow`, `GetWindowTextW`,
  `GetWindowThreadProcessId`, `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` only, and
  `QueryFullProcessImageNameW`; `GetClipboardSequenceNumber`, `OpenClipboard`, `GetClipboardData` /
  `SetClipboardData` for `CF_UNICODETEXT`, `EmptyClipboard`, `CloseClipboard`; `GetCursorPos`, `MonitorFromPoint`,
  `GetMonitorInfoW`; `ShellExecuteW` with the `open` verb for URLs that passed RP5; window-style calls on the app's
  own window (`GetWindowLongPtrW` / `SetWindowLongPtrW` for `WS_EX_NOACTIVATE` and `WS_EX_TOPMOST`, `SetWindowPos`).
- WN3. A test greps `appraiser-win` and fails on any of: `ReadProcessMemory`, `WriteProcessMemory`,
  `VirtualAllocEx`, `CreateRemoteThread`, `SetWindowsHookEx`, `NtQuery`, `DebugActiveProcess`, `PROCESS_ALL_ACCESS`,
  `PROCESS_VM_`, a screen-capture call (`BitBlt`, `PrintWindow`, `Windows.Graphics.Capture`), and any path
  containing the game's folder or file names other than the SH1 process-name constants. The tool never opens a
  game file and never reads game memory.
- WN4. Translation only: key plans, positions, lists and decisions come from `appraiser-shell`. The pure helpers
  in this crate (virtual-key codes for the plan, UTF-16 conversion, rectangle conversion) have unit tests that run
  on CI.
- WN5. The clipboard is opened with a bounded retry (5 tries, 10 ms apart) because another program may hold it; on
  failure the capture ends as SH4 does. The clipboard is always closed on every path.

### CF — carried-forward fixes (command line; verifiable on macOS)

- CF1. `APPRAISER_HTTP_LOG=2`: an object with more than 8 keys, or whose keys are all 16 or more hexadecimal
  characters, is printed as `{<N keys>: <skeleton of its first value>}`. The depth stays 3 by default and
  `APPRAISER_HTTP_LOG_DEPTH` (1–8) changes it; the variable joins the allowed list of the environment test. Test:
  a hash-keyed exchange fixture prints no hash.
- CF2. Datagen exports PoB's base sub-type as `sub_type` in `bases.json`; the pack schema becomes 3 (older packs
  are refused with the datagen command; deliberate update of the schema tests). `Staff` with sub-type `Warstaff`
  maps to the class `Quarterstaves`, other `Staff` to `Staves`; TI1, TI7 and D8 use it. Test: a quarterstaff of
  unknown base gets tier candidates common to quarterstaves only.
- CF3. Exchange summary that resists price fixing, replacing "median of the cheapest 10" (deliberate update of the
  BX3 tests and the README):
  - an offer is counted only when its pay and get amounts are positive and its stock, when given, is at least its
    get amount;
  - reference ratio: the poe.ninja rate for the pair when available (`intl`, cached or fetched under the existing
    rules), otherwise the unweighted median of all counted offers;
  - offers whose ratio is below half or above twice the reference are outliers: counted, never averaged;
  - output: offers counted, outliers set aside, the lowest and the median ratio of the rest, their total stock, the
    reference used, and `few` when fewer than 3 remain. Stock never weights the median.
  - tests: a book with ten 1:1 offers of huge stock and twenty near 500:1 gives a median near 500 with ten
    outliers, with and without a poe.ninja reference.
- CF4. The "unverified against live data" label on exchange output stays until LS3-1 below has been reviewed.

### LS3 — live requests (by the implementer, on macOS, logged)

Done so far in this phase: one exchange request with `--status online` (0 offers) and one poe.ninja `Currency`
request (about 517 exalted per divine). One further request is authorised, and no more:

1. `price --source trade --status any --league "Runes of Aldur" --json` on the synthetic stack of Divine Orbs,
   with `APPRAISER_HTTP_LOG=2` and depth 6: one exchange request. The poe.ninja data is read from the cache of the
   earlier run (same cache folder; if it has expired the reference falls back to the median, and no poe.ninja
   request is made: check on the mock first that the command sends exactly one request).

- LS3-1. For this the exchange `--json` output gains `offers_detail`: per offer the three numbers pay amount, get
  amount and stock, and the two currency ids. No account, no listing id, no whisper text (the S3 test is extended
  to this field). Market amounts are public and stay in the scratch log only; nothing from the response is
  committed.
- LS3-2. The hand-off reports, from that output: how many offers sit within a factor of two of the poe.ninja
  rate, how many are far below it, and whether the skeleton's offer fields are the ones the parser reads. See the
  BX3 note in the gate edit below for how the result is read.
- LS3-3. No other live request in this phase. The tray application is never pointed at a real host by the
  implementer; all its tests use mocks.

### CI — checks that run only after the owner pushes (not gates for the commit)

- CI1. `.github/workflows/appraiser.yml`, written in this phase: triggers on pushes and pull requests that touch
  `appraiser/**`; `permissions: contents: read`; no secrets, no tokens, no caches keyed on anything private, no
  artifact upload; actions pinned by full commit id; jobs on `windows-latest` and `macos-latest`: fmt check,
  clippy with warnings denied, `cargo build --workspace`, `cargo test --workspace` (the datagen tests are skipped
  there by a `--skip` of their names, because the runner has no `vendor/`; nothing else is skipped; the runners'
  preinstalled Node serves UI2), and `appraiser-tray --self-test`. No `npm` step. A local test checks the file for the permissions line, the absence of `secrets.`,
  and that every `uses:` is pinned to a 40-character commit id.
- CI2. Expected first results, for the owner to read after the first push: the Windows job compiles the whole
  workspace including the TLS dependency and `appraiser-win`, and WN4's unit tests pass. A red Windows job comes
  back to the implementer as a fix, not as a gate edit.

### OW — the owner's checks on Windows, with the game (not gates; the phase's README lists them)

Build: `cargo build --release -p appraiser-app` and a data pack beside the executable. Then, with PoE2 in
windowed or borderless mode:

1. The tray icon appears; no window opens; no network traffic at start.
2. `Ctrl+D` over an item opens the panel next to the cursor within about 150 ms (the app logs the time from
   hotkey to first frame; the log line is the measurement), and the game keeps keyboard focus.
3. The panel closes when Ctrl is released and the cursor has left it, and stays while either holds.
4. `Ctrl+D` in another program (a browser) does what that program does: the hotkey is not held outside the game.
5. The clipboard holds its previous text after a price check.
6. A rare waits for Search; a unique and a currency stack price at once; Trade and Report open the browser with
   the right page; the countdown shows when requests are made quickly.
7. Advanced copy mode on a few items, and the same items saved as text through `parse --check-dir`, including the
   tier-convention count of TI4.
8. A Traditional Chinese client, if used: text displays, and the class names match (ZH6's note does not appear
   for ordinary gear).
9. Exclusive fullscreen: the panel is expected not to show; this is a stated limit, not a bug.

10. The page looks right in WebView2: Chinese text displays, nothing is cut off at the panel's width, and the
    panel shows no white flash when it appears.

If item 2 or 3 fails in a way the webview cannot fix (too slow to appear, or it takes focus), the fallback is a
native panel; the platform-neutral crates and the view-model stay as they are, and the egui panel removed in this
revision is the starting point (it is in the phase's history only if the owner asks for it to be kept on a
branch).

### Z3 — review checks

- Z3-1. The diff touches only `appraiser/`, `.github/workflows/appraiser.yml` and this document.
- Z3-2. No game file, memory or screen access anywhere (WN3 by test, the rest by reading); one key plan per
  press; one clipboard text read per press.
- Z3-3. The live log shows at most 2 requests.
- Z3-4. New dependencies are the ones TC1 names; licences listed; nothing downloaded beyond TC1, TC2 and TC4; no
  Tauri plugin; no `package.json`.
- Z3-6. The front end is read line by line for UI3 and UI6: it is small enough, and it is the part no test here
  renders.
- Z3-5. The README states plainly what has and has not been verified on Windows.

### Defaults chosen for phase 3 (owner may overrule)

1. Tauri 2 with a hand-written front end and no npm (the owner's decision).
2. Plain copy by default; advanced copy is a setting until real copies confirm our reading of its format.
3. The hotkey exists only while the game is in front.
4. The panel does not take focus in this phase; bounds are edited by mouse.
5. Rebinding is done in the settings file until the phase-4 settings window.
6. A second `Ctrl+D` during a capture is dropped.
7. CI is written now but runs only once you push; nothing in the commit depends on it.

### Fable gate edit 2026-12-01 (Tauri)

The owner approved the rustup download (TC2) and chose Tauri over egui. Phase 3 had already been implemented with
egui (228 tests green) before that answer arrived. This edit rewrites the framework paragraph, TC1, the crate
list, the UI gates, WN1, LS3, one CI line, the fallback sentence, Z3 and default 1, in place above.

**Kept from the existing implementation, unchanged in behaviour:**
- `appraiser-shell` in full: traits, fake platform, capture flow, key plan, overlay state machine, view-model,
  pricing job model, report link, opener allow-list, settings, game detection, data-directory lookup. Its tests
  stay as they are. Only `fonts.rs` and its test go (UI10).
- `appraiser-win` in full. The handle for the panel window now comes from Tauri's window instead of eframe's; the
  style call is the same.
- The worker and the catalog in `appraiser-app`, the development platform, and `--self-test` (rewritten to UI13).
- CF1–CF3, the quarterstaff work, the CI workflow file, the README's verification statement.
- The implementer's choices that this edit accepts: a separate `remember_clipboard` trait method; the tray's own
  limiter state file, provided it lives in the same cache folder under the same lock so the tray and the CLI
  cannot both spend the same window (a test with the two state files must show a block set by one is seen by the
  other; if that is not so today, they share one file); Settings showing the folder path rather than opening it.

**Removed:**
- The crate `appraiser-ui` and every use of `egui`, `eframe` and the standalone `tray-icon`; the font lookup; the
  hidden-window repaint workaround; the `deny.toml` exception for egui's bundled fonts and any `BSL-1.0` entry
  added for the egui build; the corresponding lines of `NOTICE.md`.
- The egui headless tests. Their intent moves to UI2 (rendered text and actions) and stays in the Rust view-model
  tests.

**Version pins.** The egui build pinned older releases (egui 0.31, tray-icon 0.20, windows 0.58). For the Tauri
build: `tauri` and `tauri-build` at the newest 2.x release that builds with cargo 1.95; `windows` at whatever
single version Tauri's tree already uses, so the lock file holds one `windows` family where possible. The hand-off
names the versions.

**Red and green for this revision.** The new UI gates (UI2–UI9, UI11, UI13) get tests that fail on the egui
state of the tree, recorded as before; the kept tests must stay green throughout; the egui tests are deleted, not
edited to pass.

**BX3: the offer parser, reviewed offline.** `parse_exchange_response` reads, for each entry of `result`,
`listing.offers[]`, taking `exchange.amount` and `exchange.currency` as what the buyer pays and `item.amount`,
`item.currency` and `item.stock` as what the buyer receives, with ratio = pay ÷ get. That is the structure of
the PoE1 exchange as I know it, and the reference tool's PoE2 code describes the same fields with the same
meaning (it reads `exchange.amount`, `item.amount`, `item.stock`). The phase-2 skeleton matched it to the depth
it showed. I find no wrong field and no inverted side, so there is no parser fix to require.
What the evidence does and does not say: the phase-2 reading (94 offers under `--status any`, the ten cheapest all
at 1 exalted per divine) against a poe.ninja rate near 517 means either those ten are junk listings, which an
`any` search sorted cheapest-first puts on top and which the CF3 rule now sets aside, or the amounts mean
something else in this API. `--status online` returning nothing fits a book that is mostly stale. Only numbers
can separate the two, which is what LS3-1 collects with one request:
- a cluster of offers within a factor of two of 517 plus a cluster far below it → the parser is right, the old
  statistic was the fault, CF3 stands;
- no offer near 517, or every ratio near 1 → the fields do not mean what we assume; the parser is then changed
  offline from the logged skeleton and amounts, with a new synthetic fixture, and that change comes back for
  review.
Either way the "unverified against live data" label stays until a live run returns offers that the summary
prices within a factor of two of the poe.ninja rate, and the reviewer has seen that log.


---

## (i) Phase 4 gates: overlay parity (registered 2026-12-01, before implementation; phase 3 is 9561bc4)

Phase 4 adds what the original's overlay has beyond a transient panel: a locked panel, a focus toggle between game
and panel (which is also what makes typing into the bound fields possible), editable settings with hotkey
rebinding, a separate-window mode, appearance settings (themes, accent, font size, a custom background), a small
floating menu, a log window, and the optional settings page for a normal browser on localhost. Out of phase 4:
macros and the regex builder (5), screen reading (6), PoE1 (7), installers (8).

**Constraint carried from phase 3.** The Windows crate has still never been compiled: the local type-check (WN1)
waits on the owner's Homebrew permission and CI runs only after a push. So this phase is written to live in
`appraiser-shell` (state machines, validation, the localhost server) and in the hand-written front end, both
tested on macOS. The new Windows surface is two calls, listed in W4. If rustup becomes available during the
phase, WN1 is run first and its result reported; if not, it stays on the CI list.

The interface stays Tauri 2 with hand-written HTML, CSS and JavaScript, no npm, no plugin crates. All phase-3
lock-down gates (UI3–UI8: no HTML injection, the CSP string, the navigation lock, a closed command list, untrusted
page) keep holding and their tests keep passing; where this phase widens something, the gate says exactly how.

**Red and green** as before, against 9561bc4 plus stubs. The existing tests stay green and unedited except the
deliberate updates named below (E1, E2, N4-1, C4-1). macOS commands as before. No test touches the real network,
and none needs a window, a webview or a browser: the localhost server is tested with plain TCP clients on loopback.

**Downloads.** One new direct dependency: `getrandom` (MIT OR Apache-2.0, already in the lock file as a transitive
dependency), in `appraiser-shell`, for the localhost token. Nothing else: no HTTP server crate, no image crate, no
dialog or clipboard plugin, no JavaScript package.

### E — carried from phase 3 (command line and tray)

- E1. The "unverified against live data" label on exchange output is removed in the CLI, the tray and the README
  (the phase-3 live log settled it). Deliberate update of the tests that expect the label.
- E2. The default exchange status becomes `any` (CLI `--status` for an exchange request, and the tray), because
  the live book had no offers under `online` and the CF3 rule sets junk aside. `online` and `onlineleague` remain
  selectable; `securable` and `available` remain refused there. The output line names the status used. Deliberate
  update of the BX1 tests and goldens; the browser link carries the same status.
- E3. With `any`, the summary must not present junk as a price: when fewer than 3 offers remain after outliers
  are set aside, or when more than 80% of the offers are outliers, the line says the book is too thin to price
  and gives no median. Tests for both conditions.
- E4. `ui/tests/` moves out of the embedded folder (to `crates/appraiser-app/ui-tests/`), and a test asserts the
  embedded folder holds only `.html`, `.css` and `.js` files that a page references. The generated
  `permissions/autogenerated/` files are committed, and a test asserts they name exactly the commands of C4-1.

### N4 — navigation lock

- N4-1. The lock allows the app's own origin and exactly the URL `about:blank` (no query, no fragment), which
  some webviews visit while a window is created and which cannot load anything. Everything else stays refused.
  Deliberate update of the UI5 test; `about:blank#x`, `about:srcdoc`, `data:` and `blob:` URLs are refused.

### LK — locked panel and separate-window mode (state machines in `appraiser-shell`, fake platform)

- LK1. A second hotkey (default `Ctrl+Alt+D`) performs the same single capture as the price-check hotkey (SH3
  unchanged: one key plan, one clipboard read) and opens the panel **locked**: it does not close on Ctrl release
  or when the cursor leaves. It closes on its Close control, on Esc while it has focus, on the locked hotkey
  pressed again with no item under the cursor, or when a new capture replaces its content (the panel stays, the
  content changes).
- LK2. A transient panel becomes locked when the user clicks its pin control; a locked one never becomes
  transient again.
- LK3. While a locked panel is open, the 50 ms key-state and cursor checks of OV3 do not run (test: zero key-state
  reads over 10 simulated seconds).
- LK4. Position: a locked panel can be dragged by its header; the position is remembered per mode in the settings
  file and re-clamped to a visible work area at start (a monitor may be gone).
- LK5. Setting `panel_mode`: `overlay` (default, everything above) or `window`. In `window` mode the panel is an
  ordinary decorated, focusable, non-topmost window that stays open; captures replace its content; nothing closes
  it but the user; OV3's checks never run; the no-activate style is not applied. Changing the mode takes effect at
  the next start, and the settings page says so.
- LK6. All of SH1–SH8 and KP hold for the locked hotkey. KP gains no case: Ctrl+Alt held with plain copy and with
  advanced copy are already in the table.

### FT — focus toggle and typing

- FT1. A third hotkey (default `Shift+Space`), registered under the same rule as the others (only while the game
  or one of the app's own windows is in front), with this meaning: panel open and game focused → give the panel
  focus; panel focused → give the game focus back; no panel open → open the floating menu (FM).
- FT2. Focus state machine, tested with the fake platform: states `Game`, `Panel`, `Menu`. Entering `Panel` makes
  the panel focusable and focuses it; leaving it restores the no-activate state and asks the platform to bring the
  remembered game window to the front. The game window is the handle seen by the last foreground check that
  matched SH1; if it no longer exists, focus is simply released. Closing a focused panel returns focus to the
  game. Esc in a focused panel returns focus to the game and, for a transient panel, closes it.
- FT3. No key is ever sent to the game by the toggle: it is a window-focus change only. A test asserts zero
  key-send calls across every transition.
- FT4. Typing: with focus, the bound fields accept typed numbers; Enter in a field or on the panel triggers
  Search; Tab moves between fields. The value goes through the same `set_bound` validation as the step arrows.
  JavaScript tests cover: typed `85` then change → `set_bound` with that number; empty → null; `abc` → no action;
  Enter → one `search` action.
- FT5. Without focus nothing changes from phase 3: the panel still works by mouse and still never takes focus on
  its own (opening a panel never enters `Panel`).

### RB — settings that can be edited

One pure function in `appraiser-shell`, `apply_patch(current, patch) → new settings or a list of field errors`,
is the only way settings change, whatever the caller (settings window, localhost page). Unknown fields in a patch
are errors; nothing is partially applied.

- RB1. Fields and their validation: realm (`intl`, `tw`); league per realm (must be in the stored league list of
  that realm, or empty); status (the five); exchange status (the three); tolerance 0–100; pseudo on/off; copy mode;
  panel mode; the three hotkeys; theme (RA1); accent (`#rrggbb`); font size 10–24; panel width 320–720; background
  on/off, brightness 20–100, panel opacity 40–100; localhost page on/off (LH); log level (`errors`, `normal`,
  `verbose`).
- RB2. Hotkeys: each must pass ST4 (a modifier plus one other key, not on the reserved list); the three must
  differ from each other; the focus hotkey may be empty (disabled). The reserved list gains `Ctrl+Scroll` names for
  later phases and the game's own `Ctrl+Alt+C`. A chord is written as text (`Ctrl+Alt+D`); the parser and printer
  round-trip every valid chord (property test over the key table).
- RB3. Rebinding in the settings window: a "press keys" control records one chord from the page's key events
  while the settings window has focus and sends it as text; Rust validates it by RB2. The page's key names are
  mapped through one table shared with the chord parser (JavaScript test: the events for Ctrl+Alt+D, Shift+Space,
  F5 and a bare modifier give `Ctrl+Alt+D`, `Shift+Space`, `F5` and nothing).
- RB4. Applying: hotkey changes re-register at once (state-machine test: old chord unregistered, new one
  registered, in that order, only while the game is in front); appearance changes reach open windows as a new view;
  realm, panel mode and the localhost switch are marked "takes effect after restart" and do not half-apply.
- RB5. The file is written as in ST1/ST3 (temporary name, rename, unknown keys kept). A failed write leaves the
  old file and reports the error; the in-memory settings do not change.

### RA — appearance

- RA1. Four themes, named and drawn by us (`dark`, `light`, `slate`, `sand`), each a fixed set of colour values in
  `style.css` selected by one attribute on the root element. No colour, texture or artwork is taken from the game
  or from another tool.
- RA2. Accent, font size, panel width, background brightness and panel opacity reach the page as validated values
  in the view and are applied only through `style.setProperty` on fixed custom-property names. The front end still
  contains no inline style and no markup built from strings (UI3's scan is extended to `setAttribute("style"` and
  `cssText`). JavaScript test: a view with accent `#3a7bd5` and font size 16 sets exactly those properties.
- RA3. Custom background, without a file dialog and without the page naming a file: the user puts
  `background.png`, `background.jpg` or `background.webp` into the settings folder (the settings window has an
  "Open settings folder" button, W4-2) and turns the setting on. Rust reads the first that exists, accepts it
  only if it is at most 2 MB and its first bytes are that format's signature, and hands it to the page as a
  `data:` URL in the view (the CSP already allows `img-src data:`). The image is not decoded in Rust and never
  leaves the machine. A file that fails the checks gives a note and no background. Tests: each signature; a text
  file renamed `.png`; an oversized file; no file.
- RA4. No image is committed and none ships: with the setting off, or no file, the panel is the theme's plain
  colour.

### FM — floating menu

- FM1. Opens on the focus hotkey when no panel is open (FT1), as a small focused top-most window at its remembered
  position; closes on Esc, on the hotkey again, when it loses focus, or when a capture opens a panel. Closing
  returns focus to the game (FT2).
- FM2. Content, all from state the app already has: the league of the current realm with a chooser over the stored
  list; the rate-limit state (idle, waiting with countdown, blocked until a time); the divine-to-exalted rate and
  its 7-day change **from the poe.ninja cache only**; and entries for Paste an item, Settings, Log, Refresh leagues.
- FM3. Opening the menu makes no request (test with a transport that fails if touched, with and without a cache;
  without one the rate line says it appears after the first price check). Refresh leagues is the one entry that
  sends a request, and only when chosen.
- FM4. Choosing a league goes through `apply_patch`; an open panel is rebuilt for the new league without sending
  anything until Search or the PM2 rules apply.
- FM5. Keyboard: Up, Down, Enter and Esc work in the menu (JavaScript test of the selection logic as a pure
  function).

### LG — log

- LG1. One log, written by the app only: a ring of the last 2,000 lines in memory and the file `tray.log` in the
  settings folder, rotated at 1 MB (one previous file kept) and with lines older than 7 days dropped at start.
- LG2. Each line: time, category (`error`, `price`, `hotkey`, `net`, `settings`), text. What may appear: timings,
  state changes, request method, host, path and status, rate-limit headers, error texts, setting names that
  changed. What never appears, by construction of the logging function's callers and by test: item text,
  clipboard text, the copied item's name or mods, search bodies, account names, the localhost token, any URL that
  contains the token, the background file's content. A test drives a full price check of a fixture, a settings
  change and a localhost start, then asserts the log contains none of the fixture's lines, no token and no `q=`.
- LG3. The log window (ordinary window, from the tray and the menu): a category filter, a text filter, and a
  read-only text area the user can select and copy with the system shortcut. The app does not write the clipboard
  for this. It shows the ring; it does not tail the file.
- LG4. Log level `errors` writes only errors; `verbose` adds the per-request header line. Default `normal`.

### LH — the settings page on localhost (optional, off by default)

A tiny HTTP/1.1 server written by us on `std::net` in `appraiser-shell` (no server crate), started only when the
user asks (tray, menu or settings window) and the setting allows it.

- LH1. It binds `127.0.0.1` on a port chosen by the system, never `0.0.0.0`, never `::`, never a configured
  address; the test reads the listener's local address. It serves only: the settings page's static files
  (embedded, the same `settings` assets plus a `web-bridge.js` that uses `fetch` instead of the Tauri API), `GET`
  and `POST` of the settings as JSON, and nothing else: no log, no item, no price, no view.
- LH2. Token: 128 random bits from `getrandom`, new at every start of the server, hex-encoded, as the first path
  segment: `http://127.0.0.1:<port>/<token>/…`. A request whose first segment is not the token (compared in
  constant time) gets `404` with an empty body, whatever the rest of the path. Two starts give different tokens
  (test), and the token appears in no log line (LG2) and no settings file.
- LH3. `Host` must be exactly `127.0.0.1:<port>`. Anything else, including `localhost:<port>`, a missing header or
  a second `Host` header, is refused with `400`. This is the DNS-rebinding guard.
- LH4. `Origin`: when present it must be exactly `http://127.0.0.1:<port>`, otherwise `403`. A `POST` must carry
  it (a missing `Origin` on `POST` is `403`), must have `Content-Type: application/json` exactly (no form types,
  so a cross-site form cannot produce it), and a body of at most 16 KB. `GET` is the only other method; the rest
  get `405`. There is no `OPTIONS` handling and **no CORS header is ever sent** (test asserts no
  `Access-Control-*` header on any response, including errors).
- LH5. Every response carries `Cache-Control: no-store`, `X-Content-Type-Options: nosniff`,
  `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer` and a Content-Security-Policy of `default-src 'none';
  script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action
  'none'; frame-ancestors 'none'`.
- LH6. Paths are matched against a fixed table of the files it serves; there is no path-to-file mapping at all, so
  traversal has nothing to reach (tests: `/<token>/../x`, encoded dots, a double slash, an absolute URL in the
  request line, each `404`).
- LH7. Limits: request line and headers at most 8 KB, a 5-second read timeout, at most 8 connections at a time,
  one request per connection (`Connection: close`). A slow or oversized request is dropped without affecting the
  app (test with a client that sends one byte and waits).
- LH8. `POST` settings goes through `apply_patch` (RB) and returns the field errors or the new settings; hotkey
  capture in the browser page uses the same key table (RB3). The page shows which changes need a restart.
- LH9. Lifetime: the server stops when the user presses Stop, when the app quits, or after 10 minutes without a
  valid request (fake clock test). After a stop the port is closed (a connection attempt fails) and the old token
  is useless.
- LH10. Opening it: the app asks the system browser to open `http://127.0.0.1:<port>/<token>/`. The opener
  allow-list (RP5) gains exactly this: an `http` URL whose host is `127.0.0.1`, whose port is the running
  server's and whose first path segment is the current token. No other `http` URL is ever opened.
- LH11. The tray application's own windows never load the localhost page and the navigation lock is unchanged:
  the two worlds share the validation function and the static files, not a webview.
- LH12. The README says what the page is, that it is off by default, that anyone who can read the URL while it is
  running can change settings (not hotkeys' reserved rules, not anything outside settings), and that it cannot be
  reached from other machines.

### C4 — the command bridge after this phase

- C4-1. The command list becomes exactly: `get_view`, `act`, `paste_parse`, `get_settings`, `refresh_leagues`
  (phase 3), plus `set_settings` (a patch for `apply_patch`), `get_log` (category and text filter; returns lines),
  `menu_action` (a closed set: `open_paste`, `open_settings`, `open_log`, `set_league{league}`,
  `refresh_leagues`, `close`), and `localhost` (a closed set: `start`, `stop`, `status`; `start` opens the browser
  itself and never returns the token or the URL to the page). Deliberate update of the UI6 test, the capability
  file and the generated permission files.
- C4-2. `act` gains the tags `pin`, `focus_game` and `drag_to{x, y}` (finite, clamped by Rust to a visible work
  area); nothing else.
- C4-3. Capabilities are per window: the panel may call `get_view` and `act`; the paste window `paste_parse`; the
  settings window `get_settings`, `set_settings`, `refresh_leagues`, `localhost`; the log window `get_log`; the
  menu `get_view`, `menu_action`. A test reads the capability files and asserts each window has exactly its list.
- C4-4. UI7 still holds for every command: no URL, path, host or header from the page; indices range-checked;
  numbers finite; text lengths capped (a patch at most 16 KB, a log filter at most 200 characters); unknown tags
  and fields are errors. One test per new command calls the function directly with hostile input.

### W4 — the Windows surface added in this phase (the complete list)

- W4-1. `SetForegroundWindow` and `IsWindow`, used only to give focus back to the game window whose handle the
  foreground check already holds (FT2). Added to the WN2 list. No `AttachThreadInput`, no key sending, no hook.
- W4-2. `ShellExecuteW` with the `open` verb, already on the WN2 list, is additionally allowed for exactly one
  folder: the app's own settings folder. The opener's decision function (platform-neutral, tested) accepts that
  path only when it equals the configured settings folder after normalisation.
- W4-3. The existing window-style calls are reused to add and remove the no-activate style on the panel (FT2).
- W4-4. The WN3 scan still passes unchanged; the new calls sit behind new methods of the platform trait
  (`focus_window`, `window_exists`, `open_folder`) that the fake platform records, so every use is covered by a
  state-machine test here.
- W4-5. Making the panel focusable, focusing it, dragging it and showing the other windows use Tauri's own window
  functions, not new Windows calls.

### UI4x — front end

- UI4x-1. New pages `menu.html` and `log.html`, an editable `settings.html`, and `web-bridge.js`; `bridge.js`
  remains the only file that touches the Tauri API and `web-bridge.js` the only one that calls `fetch`, and it
  fetches only relative URLs under its own token path (test reads the file).
- UI4x-2. The scans of UI3 run over every file; JavaScript tests (Node's built-in runner, no package) cover the
  settings form (a changed field produces a patch with only that field), chord capture (RB3), bound typing (FT4),
  menu selection (FM5), appearance application (RA2), and that hostile strings in league names, notes and log
  lines come out as text.
- UI4x-3. `--self-test` additionally starts the localhost server on loopback, performs one valid `GET` and one
  refused request with a wrong token through a plain TCP client, stops it, and checks the port is closed. Still
  no window and no outside network.

### CI and the owner's list (not gates)

- CI unchanged in shape; the workflow needs no new step.
- Added to the owner's checks on Windows (OW), after phase 3's ten:
  11. If a window shows blank, check the tray log for a refused navigation first; N4-1 allows `about:blank`, and
      any other refused URL logged at start is a finding to report.
  12. The locked hotkey opens a panel that stays; the pin control locks a transient one; dragging works and the
      position is remembered.
  13. `Shift+Space` gives the panel keyboard focus, typing a bound and pressing Enter searches, and `Shift+Space`
      or Esc returns input to the game with the character still responding (no stuck modifier).
  14. `Shift+Space` with no panel opens the menu; it closes on Esc and the game has focus again.
  15. A rebound hotkey works immediately; a reserved chord is refused in the settings window.
  16. Each theme, an accent, a font size and a background file look right in WebView2.
  17. The localhost page opens in the browser, changes a setting, shows restart notes, and stops; the same URL
      from another device on the network does not connect.
  18. Window mode after a restart: an ordinary window that stays open and can be focused normally.

### Z4 — review checks

- Z4-1. The diff touches only `appraiser/` and this document.
- Z4-2. The localhost server is read line by line: bind address, token comparison, Host and Origin handling, the
  absence of CORS headers, limits.
- Z4-3. The Windows crate's diff is exactly W4; the front end is read line by line again for UI3 and the new pages.
- Z4-4. No new dependency but `getrandom`; no live request in this phase at all.
- Z4-5. The README's statement of what is unverified on Windows is still accurate, and lists phase 4's additions.

### Defaults chosen for phase 4 (owner may overrule)

1. Exchange requests default to status `any`, with a "too thin to price" outcome instead of a doubtful median.
2. `Shift+Space` is the focus toggle and, with no panel open, the menu key; it can be rebound or disabled.
3. A custom background is a file the user places in the settings folder; the app has no file picker.
4. The localhost page is off by default, covers settings only, and stops after 10 minutes idle.
5. `about:blank` is allowed by the navigation lock; nothing else is added.
6. PoE1 windows are still only recognised with a message; automatic game switching arrives with PoE1 in phase 7.
7. Panel mode, realm and the localhost switch take effect after a restart.
8. No live request is made in this phase.

---

## (j) Phase 4.1 gates: fixes from the first run on Windows (registered 2026-12-02, before implementation; base 5792e59)

The owner ran 5792e59 on Windows 11 with a Traditional Chinese client on the international realm. The data
generator, the self-test, the command-line price check of a zh-TW item and game detection with the hotkey all
worked. This round fixes what did not: seven bugs (B1–B7), six documentation gaps (D1–D6) and three review nits
from phase 4 (N1–N3). No new feature, no new dependency, no plugin, and **no new Windows API**: where a fix had a
choice, the default taken is the one that stays in platform-neutral code.

**Red and green** as before: each B and N gate has at least one test that fails on 5792e59 and passes after;
existing tests stay green and unedited except the deliberate updates named (B4, B5). macOS commands as before. The
Windows job of CI is now a working check: after the commit is pushed, both CI jobs must be green, and a red one
comes back as a fix. Compile and CI fixes may be pushed under the owner's standing permission; whether this
round's commit itself is pushed is the coordinator's call under the owner's rules. No live request is made by the
implementer in this round.

### B1 — no request without a league (high)

- B1-1. The client refuses an empty or whitespace-only league before anything is sent, for search, exchange and
  both poe.ninja calls, with a typed `Refused` error that says a league is needed. Tests against the mocks: zero
  requests recorded.
- B1-2. The tray never plans a request while the current realm has no league, or has one that is not in that
  realm's stored league list: the open-time pricing of PM2 and the Search action both end in a state `NeedLeague`
  and the worker is not asked. The panel shows "Choose a league first" in place of the price blocks; filters,
  tiers and the Trade button's absence are otherwise as usual (no link can be built without a league either).
  Test with a transport that fails if touched: a unique, a currency stack and a rare with Search pressed, all on
  fresh settings.
- B1-3. The `NeedLeague` state carries what the user can do from the panel itself: "Get the league list" (the
  existing `refresh_leagues`, one request, only when pressed) and, once a list is stored, a chooser. Choosing goes
  through `apply_patch`, as in the menu, by a new `act` tag `set_league{league}` that accepts only a league of
  the stored list for the current realm. After a choice the item is priced by the PM2 rules as if just opened.
- B1-4. First launch (no settings file): the settings window opens once, showing the hotkeys and the league
  step. Nothing is requested until the user presses a button (PM8 still holds; its test runs on fresh settings).
- B1-5. Command line: `--league ""` (or only spaces) is a usage error, exit code 2, no request.
- B1-6. The 302 that revealed this stays a typed redirect error; nothing about redirects changes.

### B2 — Traditional Chinese text on any realm needs the zh stat list (high)

- B2-1. The catalog chooses the matching list by the **language of the text**, not by the realm: zh-TW text is
  matched against the refreshed TW list on both realms, and the ids are then filtered to the ones the target
  realm lists (DR3, unchanged). Test: the zh ring fixture on `intl` with a zh list present gives the same ids as on
  `tw`.
- B2-2. zh-TW text without a zh list is a state of its own, `NeedZhData`, on both realms: the panel says the
  Traditional Chinese lists are missing, gives the command
  `appraiser data refresh --realm tw`, and offers "Download them now". No modifier is shown as "not matched" in
  this state, because none was tried. Red on old: on `intl` today every line is unmatched with no reason.
- B2-3. "Download them now" performs exactly the three GETs of DR1 for `tw` through the tray's own worker and
  limiter (new closed-set tag `refresh_data{realm}` on `act` and on `menu_action`; realm must be `intl` or `tw`).
  It runs only when pressed. On success the item is parsed again; on failure the state shows the error and stays.
  Request-count test on the mock: three GETs, none before the press.
- B2-4. The command line gives the same message and exit code 2 for zh-TW text without the list on either realm
  (it already warns; this makes the wording and the code the same on both realms).

### B3 — refreshed lists are picked up without a restart (medium)

- B3-1. After an in-app refresh (B2-3) the catalog is rebuilt before the next parse.
- B3-2. A refresh done by the command line while the tray runs is picked up at the next capture or paste: before
  parsing, the catalog compares the stored fetch time of each list file it uses with the one it loaded, and
  rebuilds when one changed. This is a check at a user action, not a timer. Test: load, rewrite a list file with a
  later fetch time and one changed text, parse again, and the new text matches.
- B3-3. The tray menu gains "Reload data", which rebuilds the catalog and re-parses an open panel's item. No
  request.

### B4 — tier 1 is the best tier (medium)

The owner's client shows tier numbers counted from the top. That settles the open question of TI4.

- B4-1. `TIER_ONE_IS_LOWEST` becomes `false`: the inferred "Tier N" is `rank_from_highest`. Both ranks stay in the
  JSON. Deliberate update of the TI3–TI5 tests, of the text "tier 1 = lowest" (now "tier 1 = best") in the CLI,
  the tray and the README, and of design-doc default 6 of phase 2, which this gate supersedes.
- B4-2. A stated tier is compared with `rank_from_highest` of each candidate. Test from the report: a group of 11
  tiers, stated tier 10, candidate at `rank_from_lowest` 2 → no disagreement note. And a real disagreement
  (stated 3 against the same candidate) still gives the note.
- B4-3. The count may differ between the game and our table (we count the tiers that can spawn on the base). When
  the stated tier is larger than our tier count, the note says the counts differ rather than claiming a
  disagreement.
- B4-4. `parse --check-dir` keeps printing the agreement count under both conventions, so later copies can still
  contradict this.

### B5 — default hotkeys that do not collide with movement (medium)

- B5-1. New defaults: price check `Ctrl+F2`, locked panel `Ctrl+F3`, focus toggle and menu `Ctrl+F1`. They keep
  Ctrl, because the transient panel closes on Ctrl release (OV3), and they use keys that are neither movement nor
  skill keys. Deliberate update of the tests that name the old defaults. KP's table already covers Ctrl held.
- B5-2. An existing settings file keeps whatever it holds; nothing is migrated. The README says the defaults
  changed and how to rebind.
- B5-3. The settings validation gains a **warning**, not a refusal, for a chord whose key is W, A, S, D, Q, E, R,
  F, T, Space or a digit: "this key is often bound in the game". The settings window and the localhost page show
  it next to the field. Test: `Ctrl+D` is accepted with the warning; `Ctrl+F2` has none.
- B5-4. The first-launch settings window (B1-4) names the three hotkeys.

### B6 — a blocked key send is not "no item" (low)

- B6-1. `CaptureOutcome` gains `InputBlocked(reason)`: returned when the platform's key send fails. The clipboard
  is not read and is left as it was. Test with a fake platform whose send fails: outcome `InputBlocked`, zero
  clipboard text reads.
- B6-2. The Windows key send reports failure when `SendInput` inserts fewer events than it was given (it returns
  the number inserted; this is how a block by another program or by privilege shows). Same API as before, no new
  one. The pure check "inserted == planned" has a unit test.
- B6-3. The panel shows: "The copy key could not be sent. Security software or a game running as administrator
  can block it." The log gets one `hotkey` error line with the reason. `NoItem` keeps its own text.

### B7 — one instance (low)

- B7-1. Chosen: a lock file, not the single-instance plugin and not a named mutex. At start the tray takes an
  exclusive, non-blocking lock on `tray.lock` in the settings folder with the standard library's file locking
  (already used for the limiter) and holds it until exit. Reasons: no plugin crate (TC1 stands), no new Windows
  API (W4 stands), the same code runs and is tested on macOS, and the system releases the lock if the app dies.
- B7-2. A second start that cannot take the lock creates no tray icon, registers no hotkey, opens no window,
  appends "already running" to nothing but its own exit path (it does not write the first instance's log), and
  exits with code 0. Test: with the lock held by one handle, the start-up function returns `AlreadyRunning`
  before any platform call (the fake platform records none).
- B7-3. `--self-test` does not take the lock, so it can run beside the app.

### N — review nits from phase 4

- N1. The localhost server enforces a total deadline of 10 seconds per request, from accept to the end of the
  body, in addition to the per-read timeout. Test: a client that sends one byte every second is dropped by the
  deadline and a normal request served meanwhile succeeds.
- N2. `token_for_test` is no longer public API: the token is reachable in tests only through a `cfg(test)` or
  test-feature path, and a test of the public surface (a grep of `pub fn` in the module) shows no function
  returning the token except `page()`, whose only caller is the opener allow-list.
- N3. The app's record of opened URLs keeps the scheme and host only (`http://127.0.0.1` for the local page, with
  no port, token or path). Tests that needed the full URL read it from the fake platform's own record instead.

### D — documentation and repository

- D1. README, Windows build steps: `rustup update stable` first; the workspace needs Rust 1.89 or later; the error
  text an older compiler prints is quoted so it can be recognised.
- D2. README: with a Traditional Chinese client, on either realm, the Chinese lists are needed once, either from
  the panel's "Download them now" or with `.\\target\\release\\appraiser.exe data refresh --realm tw`.
- D3. README: first use, in order: start the tray, the settings window opens, get the league list, choose a
  league, then price check. The same from the settings file for those who prefer it.
- D4. README, antivirus: a freshly built, unsigned `appraiser-datagen` executable was flagged by one product's
  heuristic and removed, which stops the data step. The README says so plainly, explains what that program does
  (it loads PoB's Lua data files with an embedded Lua interpreter restricted to table, string and maths
  functions, reads PoB's `.git/HEAD` to record the commit, and writes four JSON files; it makes no network
  request and reads nothing else), and gives the remedy of excluding the `appraiser\\target\\` folder, not
  disabling protection. Reviewed for this gate: the datagen crate has no build script and nothing in it is
  unusual beyond embedding an interpreter and being unsigned; no code change is made to chase a heuristic. A
  hygiene test asserts the datagen crate still has no `build.rs`, no network dependency, and no file access outside
  its `--pob` and `--out` arguments' trees (by reading its sources for path construction).
- D5. `appraiser-tray.exe` is a windowed program and prints nothing in a terminal. `--self-test` therefore also
  writes its result line and exit status to `self-test.txt` in the settings folder (overwritten each run), and
  the README shows both ways to read it: that file, and `Start-Process -Wait -PassThru
  -RedirectStandardOutput`. No console-attaching API is added. Test: after `--self-test` with a temporary settings
  folder the file exists and holds the result line.
- D6. `appraiser/.gitattributes` gains `* text=auto eol=lf` ahead of the existing rule for the CRLF fixture (which
  stays `-text`), so generated permission files and everything else keep LF on every checkout. A test asserts
  the two rules and their order, and that no tracked text file under `appraiser/` other than that fixture
  contains a carriage return.
- D7. The README's statement of what has been verified on Windows is updated from the owner's report: what
  worked, what this round fixes, and what is still unseen (the overlay's timing and focus items of the OW list
  that the report does not mention).

### Z — review checks

- Z1. The diff touches only `appraiser/` and this document; the Windows crate's diff is B6-2 alone.
- Z2. No new dependency, no plugin, no new entry in the WN2 list.
- Z3. The command list is unchanged (nine); the new tags are exactly `set_league` on `act`, and `refresh_data` on
  `act` and `menu_action`, each validated as C4-4 requires, with the per-window capability files unchanged.
- Z4. After the push, both CI jobs are green on the commit.

### Defaults chosen for this round (owner may overrule)

1. Without a league the tool asks; it never guesses one and never fetches the list on its own.
2. Missing Chinese lists can be downloaded from the panel with one press (three requests to the TW site), as well
   as from the command line.
3. Refreshed lists are noticed at the next capture or paste, plus a "Reload data" menu entry; there is no file
   watcher.
4. Tier 1 is the best tier.
5. Hotkeys default to `Ctrl+F2`, `Ctrl+F3`, `Ctrl+F1`; game-bound keys are warned about, not forbidden; existing
   settings files are left alone.
6. Single instance by a lock file; a second start exits quietly and does not bring the first to the front.
7. The self-test writes `self-test.txt`; no console attachment.
8. The antivirus finding is documented with a folder exclusion; the code is not changed for it.

---

## (k) Phase 4.2 gates: second Windows retest, and the interface language (registered 2026-12-02, before implementation; base 163b365)

The owner retested 163b365 on Windows: B1–B7 and D6 are confirmed fixed. This round fixes four new bugs
(B8–B11), two notes (N1, N2), three review nits (R1–R3), and adds one feature: the interface in English or
Traditional Chinese (F1). No new dependency, no plugin, no new Windows API, no live request.

**Red and green** as before, against 163b365 plus stubs; deliberate test updates are named in the gates (B11 for
Q6 and every golden it moves, N1 for the D6 test, F1 for texts that become table entries). After the push both CI
jobs must be green.

### B8 — a configured league must survive the settings window (high)

- B8-1. The league chooser's options are: the empty choice, the stored list of the realm, and the configured
  league when it is not in that list, shown with a marker ("not in the stored list") and selected. No request is
  made to build the options.
- B8-2. Save sends only fields the user changed (the existing patch rule); opening the window and pressing Save
  without touching the league leaves the file's league as it was. JavaScript tests: settings
  `{"realm":"intl","leagues":{"intl":"Forbidden Rites"}}` with no stored list → the options contain `Forbidden
  Rites`, it is selected, and the patch after an untouched Save has no `leagues` key; after changing only the font
  size the patch has only that.
- B8-3. `apply_patch` accepts a league equal to the one already configured for that realm even when a stored list
  exists without it (unchanged is never an error); a different league must still be in the stored list when one is
  stored. Rust tests for both.
- B8-4. The same holds for the menu's chooser and the localhost page (they share the code; one test each asserts
  the option is present).

### B9 — the JavaScript tests run on Node 20 (medium)

- B9-1. The Rust test lists `ui-tests/*.test.js` itself (sorted), fails if it finds none, and passes each file to
  `node --test` as its own argument; no pattern is handed to Node. It asserts Node's summary reports every listed
  file's tests and zero failures.
- B9-2. The README keeps "Node 20 or later".

### B10 — the panel must not break at 420 px (high)

- B10-1. A modifier row is two lines by structure, not by luck: line one holds the checkbox, the modifier text and
  the two bound fields; line two, full width, holds the tier information. `render.js` produces them as two child
  blocks of the row.
- B10-2. The tier line shows a short label (`T4 / 4`, with the affix name and range when known); the PoB mod key
  is not shown inline: it goes into the element's `title`. The view-model carries these as separate fields
  (`tier_label`, `tier_title`); Rust builds them.
- B10-3. Styles, asserted by reading `style.css`: the panel container has `overflow-x: hidden`; the modifier text
  has a minimum width of at least `8em` and normal wrapping; the bound fields have a fixed width; the tier line,
  notes, unmatched lines and price lines use `overflow-wrap: anywhere`; no rule sets `white-space: nowrap` on
  text that can come from data.
- B10-4. JavaScript test with a hostile row: zh modifier text, a 60-character unbroken mod key, bounds on both
  sides. Asserts the structure of B10-1/2 and that the key appears only in a `title`.
- B10-5. A real layout check on this Mac, since nothing above measures pixels. Behind a cargo feature
  `layout-check` that is off by default and in CI and release builds, `appraiser-tray --layout-check` opens the
  panel window at 420 px on macOS's system webview with an embedded fixture view (zh text, long key, every block
  present, both languages of F1), measures in the page that the document's scroll width does not exceed its client
  width and that no bound field's box intersects a text box, and prints the numbers. The measuring script is
  injected from Rust in that feature only; it adds no command, no asset in `ui/`, and no capability. The
  implementer runs it and puts the output in the hand-off. If the measurement cannot be read back on macOS, that
  is reported and the check moves to the owner's list; it does not block the round. A test asserts the injection
  call exists only under that feature.
- B10-6. Owner's list gains: at width 420 with the zh client, no horizontal scrollbar and no overlapping fields
  on an item with a long-key modifier.

### B11 — tolerance that does not cross a tier on small values (medium); Q6 revised

The old rule rounded the bound down; `+4` at 10% became 3, a different tier. The new rule rounds the
**allowance** down, so a tolerance worth less than one step allows nothing.

- B11-1. Q6 becomes, for tolerance `t` (a fraction) and value `v`:
  - integer stats: allowance `a = floor(|v|·t)`; `v > 0` → `min = v − a`; `v < 0` → `max = v + a`;
  - fractional stats: `a = floor(|v|·t·100)/100`, same formulas;
  - `v = 0` or `t = 1` → presence only, as before; `t = 0` → the value itself;
  - arithmetic in integer hundredths, as before.
- B11-2. Required cases (replacing Q6's table): 4 @10% → min 4; 80 @10% → 72; 52 @10% → 47; 31 @10% → 28;
  19 @10% → 18; 10 @10% → 9; 1 @10% → 1; 3 @50% → 2; 1.5 @10% → 1.35; 0.05 @90% → 0.01; −12 @10% → max −11;
  −1 @50% → −1; −1.5 @10% → −1.35; 80 @0% → 80; 80 @100% → no value; 0 → no value.
- B11-3. Fixed-value tiers: when tier candidates are known for a modifier and every candidate's range for that
  line is a single value, the bound is the value itself whatever the tolerance.
- B11-4. Pseudo sums use the same rule (PS7's example becomes 103 → 93).
- B11-5. Deliberate updates: the Q6 tests, PS7, every golden request whose bound moves (the `nopseudo` set is no
  longer byte-identical to phase 1; this gate supersedes PS6 on that point), the tray view tests, the README's
  description of tolerance. The hand-off lists each changed golden with old and new bound.
- B11-6. A user-edited bound is still sent exactly as typed.

### N1 — line endings on existing Windows clones

- N1-1. The D6 test judges what is committed, not the working copy: it reads `git ls-files --eol` for
  `appraiser/` and requires the index side to be `lf` (or no text) for every file but the CRLF fixture. When git or
  the repository is unavailable (a source archive), it falls back to scanning files and says so.
- N1-2. README, updating an existing Windows clone: first make sure `git status` shows nothing to commit (commit
  or stash otherwise), then `git rm --cached -r -q .` followed by `git reset --hard`, which rewrites the working
  files with the new line endings. The README states that the second command discards uncommitted changes, which
  is why the first step matters.

### N2 — the converted estimate's "lowest"

- N2-1. The converted block names what the lowest is: its converted value **and** the listing's own price
  (`lowest 0.0115 exalted (1 aug)`).
- N2-2. When the lowest listing's currency has fewer than 3 listings and another currency has at least 3, the
  block adds the lowest among currencies with at least 3 listings (`lowest among common currencies: …`). The
  median is unchanged. Arithmetic test with the report's case (one cheap `aug`, nine `regal`).
- N2-3. The same wording in the CLI and the tray.

### R — review nits from phase 4.1

- R1. Start-up has three outcomes: running, already running (exit 0), and **lock unavailable** when `tray.lock`
  cannot be created or opened (exit code 3, a message on standard error, and the same line written to
  `startup-error.txt` in the system temporary folder since the settings folder is the thing that failed). Test
  with an unwritable settings folder.
- R2. README: "first launch" means "no settings file yet"; the settings window opens at every start until
  something is saved.
- R3. The CLI test for "tier 1 = best" asserts on a command that always prints the tier section for a rare with
  inferred tiers (the implementer names it; if no command does, `parse` prints tiers and the test uses it). The
  assertion is unconditional.

### F1 — interface language: English or Traditional Chinese

**Design.** One set of string tables, owned by Rust: `crates/appraiser-app/i18n/en.json` and `zh-TW.json`, flat
maps from a key to a text with named placeholders (`{count}`). Rust renders every message that carries data
(notes, errors, tier lines, price summaries, countdowns) in the active language before it reaches a view, and
builds the native tray menu from the same tables. Pages get the active table for their fixed labels through one
new command. So there is one translation set and one renderer; the pages only look labels up. The tables are
written by us; the Chinese uses the terms of the TW client and trade site where one exists (league, rarity words,
"tier") and is otherwise plain Traditional Chinese.

- F1-1. Setting `ui_language`: `auto` (default), `en`, `zh-TW`, through `apply_patch`. `auto` means the language
  of the most recently parsed item text, remembered in the settings file so the next start begins in it; before
  any item it is English. An explicit choice is never overridden by detection.
- F1-2. Switching (settings window, localhost page, and a language entry in the floating menu through a new
  `menu_action` tag `set_ui_language{language}`) takes effect at once: open windows receive a new view and table,
  and the tray menu is rebuilt. No restart. State-machine test: after the switch the next view and the menu
  labels are in the new language.
- F1-3. The bridge gains exactly one command, `get_strings`, returning the active language code and its table;
  every window's capability gains it and nothing else. The command list is now ten (deliberate update of the C4
  tests and generated permission files). The localhost page gets the same through a fixed `GET` path under its
  token. The CSP is unchanged: no file is fetched by the page, no JSON module is imported.
- F1-4. Messages are values, not sentences: Rust code that produces user-visible tray text builds a message
  (a key and parameters) and one function renders it with a table. A test greps the tray's Rust sources
  (`appraiser-app`, and the view-building parts of `appraiser-shell`) for string literals passed to the note,
  error and price-line constructors and fails on a literal that is not a key of the table.
- F1-5. Table integrity tests: both files have exactly the same keys; for each key the same placeholder names;
  no empty text; every key is used by Rust or by a page (no dead keys), and every key used exists. A render with
  a missing key or parameter is an error in tests and, in the app, falls back to the English text and logs one
  line.
- F1-6. Nothing renders raw: for every fixture flow already tested (rare, unique, currency, zh item,
  `NeedLeague`, `NeedZhData`, blocked input, challenge, rate-limit wait, too-thin exchange, settings, menu, log
  window, paste window), in each language, the view and the rendered element tree contain no table key and no
  unreplaced `{…}`.
- F1-7. No leftover English in Chinese, as a test: in `zh-TW`, every presentation string of those views and every
  text node of the rendered trees, after removing the allowed material, contains no run of three or more ASCII
  letters. Allowed material, as an explicit list in the test: the copied item's own lines, stat ids, PoB mod keys
  (now only in titles), currency ids, league names, hotkey chords, file paths and commands, URLs, and the proper
  names `poe.ninja`, `PoB`, `Cloudflare`, `GitHub`, `Windows`. The same test over the tray menu's labels.
- F1-8. Not translated, by decision: modifier text (the game's own), ids and keys, currency ids (no Chinese
  currency names in this round), the log's lines (they stay English so reports read the same; the log window's own
  labels are translated), the Report issue body, and the command-line tool, which stays English.
- F1-9. First-use guide, settings field help, the antivirus-free parts of the panel's hints, and the warnings of
  B5-3 are table entries like everything else.
- F1-10. Layout: the B10 checks (B10-3's style rules, B10-4's hostile row, B10-5's measurement) are run in both
  languages; Chinese labels must not push the buttons row or the settings form past 420 px.
- F1-11. JavaScript tests use the two JSON files from disk; a page never contains a user-visible literal: a test
  scans `ui/*.js` and `ui/*.html` for text nodes and `textContent` assignments that are not table lookups
  (allowing punctuation, numbers and the app's name).
- F1-12. Owner's list gains: with the Chinese interface, the panel, menu, settings, log and tray menu show no
  English interface text and nothing is cut off; switching language in the menu changes everything at once.

### Z — review checks

- Z1. The diff touches only `appraiser/` and this document; the Windows crate is unchanged.
- Z2. No new dependency; the `layout-check` feature is off by default and absent from CI and release commands.
- Z3. The command list is exactly ten; the new tags are `set_ui_language` on `menu_action` only.
- Z4. The reviewer reads both string tables in full, the Chinese for sense and tone as well as for keys.
- Z5. After the push, both CI jobs are green.

### Defaults chosen for this round (owner may overrule)

1. A configured league not in the stored list stays selectable and is marked; nothing is fetched on opening.
2. The tier line shows a short label; the mod key moves to a hover title.
3. Tolerance rounds the allowance down, and fixed-value tiers get none. Bounds get slightly tighter in general
   (52 at 10% is 47, not 46).
4. Existing clones are renormalised with the two commands above, on a clean working copy.
5. The converted estimate names the lowest listing's own price and adds a "common currencies" lowest when the
   cheapest is a stray.
6. Interface language defaults to `auto`: it follows the language of the items you check, and an explicit choice
   wins.
7. Log lines, the Report body and the command line stay English; currency ids stay as they are.
8. A layout measurement is attempted on the Mac's system webview; WebView2 is still for the owner to see.

### Owner addition to phase 4.2 (2026-12-01)
- SH1. Every option in the settings window and on the localhost settings page has a short help line under it
  (what it changes, when it takes effect, any caution such as a hotkey on a game key). The strings come from
  the i18n tables (en and zh-TW, same keys, covered by the identical-keys and no-leftover-English tests),
  styled as small muted text that wraps within the page. A test asserts every rendered field has a non-empty
  help line.
- SH2. Owner decision: `ui_language` defaults to `zh-TW` (fresh settings or missing field). `en` and `auto` remain
  selectable; `auto` behaves as F1 describes when chosen. First launch shows the settings window and tray menu in
  Chinese.
- SH3. Owner decision: the background image can be set from the settings window. A file input reads the image in the
  page and sends its bytes (base64) through one new command `set_background` (closed set: data or remove), granted to
  the settings window only (commands 10 -> 11). Rust enforces the 2 MB limit and PNG/JPEG/WebP signature, chooses the
  file name, writes `background.<ext>` via temp+rename (removing other `background.*`), and re-applies it at once. No
  path or file name crosses the bridge; rejected input writes nothing and shows an i18n error. The localhost page does
  not accept uploads (16 KB POST cap) and says so in its help line.
- SH4. Owner decision: converted prices in chaos / exalted / divine (混沌石 / 崇高石 / 神聖石) with a toggle. Setting
  `display_currency` (closed set), switched from the panel (act tag `set_display_currency`), settings window and
  localhost page; immediate, no request, remembered. Converts the estimate, each listing row (original price kept)
  and the menu rate line from the cached poe.ninja rates, with source and age shown once. Without a rate (TW, no
  cache) only original currencies are shown with an i18n note; no guessed rate and no extra trade requests. Defined
  precision per unit; zh names verified against the TW static list. Panel stays within 420 px with the control.

---

## (l) Improvement loop, round 1 gates: search correctness and control (registered 2026-12-02, before implementation; base f18acd8)

Source: `docs/research/2026-12-01-appraiser-user-needs.md` (needs N1–N21, failure modes F1–F15, backlog ranks,
design warnings W1–W12 = its section (e)). Each gate names the evidence it answers. An independent reviewer
reviews the implementation; this section is the specification they review against.

**Scope, and why.** Backlog ranks 1, 2, 3, 4, 10 and 13: rarity-aware search, "Query is too complex", a
listing-type switch with an empty-result hint, a buyout-currency filter, select all / clear all, and copy link.
They belong together: all six change what a search sends or how the user steers it, and the design warning that
tops the research (W1, silent constraints) can only be met for all of them at once, by one rule (V below). Rank 4
is included because the trade site's own filter list already has the option needed (`price.option`, including
`exalted_divine`), so it is one field and one control, not a design problem. Ranks 5–9 (patch-day degradation,
property filters in the panel, hover detail, hotkey and overlay verification) are larger or need Windows
measurements and are left for later rounds.

**Rules of the round.** No new dependency, no plugin, no new Windows API (copy link uses the clipboard write the
capture already has). The command list stays at eleven; new behaviour arrives as closed-set `act` tags, listed
in C. Every new user-visible string is a key in both i18n tables and passes the F1 tests; every new setting has an
SH1 help line. Red and green as before, against f18acd8 plus stubs, with deliberate test updates named in the
gates. After the push both CI jobs are green.

### V — everything sent is visible (W1; EE2#1060, EE2#1053, EE2#914, APT#1971)

- V1. The panel gains a "Search options" block above the modifiers that always shows, for the current check: the
  listing type, the rarity being searched, the category or base type, the buyout currency, and any item-level or
  tier filter. Each is a control or a plain line; none is hidden behind a default.
- V2. A test walks the request body of every fixture, under default settings and under each new option, and for
  every leaf the request contains (status, each `type_filters`, `misc_filters`, `map_filters` and `trade_filters`
  entry, each stat filter with its bounds) finds the view-model field that states it. A request leaf with no
  visible counterpart fails the test. The same walk runs on the CLI's printed filter list.
- V3. Nothing in the request changes without a user action or a visible default: a test asserts that two builds
  of the same item with the same settings and the same panel state give byte-identical bodies, and that changing
  one control changes only that control's leaves.

### RR — rarity-aware search (backlog 1; N3: EE2#827, EE2#592, EE2#923, SK#949 and eleven more)

Today rare and magic both send `rarity: nonunique`, so a two-modifier magic item is priced against rares.

- RR1. Default rarity by the copied item: Magic → `magic`; Normal → `normal`; Rare → `nonunique` (unchanged, since
  a rare's modifiers on any non-unique item are a fair comparison); Unique and unidentified unique unchanged.
  Deliberate update of the magic goldens; red on old with the magic wand fixture.
- RR2. Normal equipment is no longer a bare base-type search: it sends the base type, `rarity: normal` and an
  item-level filter with `min` equal to the item's level, because a white base is bought for its base and level.
  The item-level line is visible and has a checkbox (on by default for Normal items, absent for others in this
  round); unticking removes the filter. No level cap table in this round (N6 is a later item).
- RR3. The panel has a rarity control for non-unique items: as copied (the RR1 default), Normal, Magic, Rare, Any
  non-unique. It applies to the current check only and is never remembered, so a later item always starts from
  what it is (EE2#923 is the complaint about a forced rarity; EE2#914 about a choice that sticks silently). No
  request until Search, by the PM2 rules.
- RR4. CLI: `--rarity as-copied|normal|magic|rare|nonunique`, default `as-copied`; the filter list prints the
  rarity sent.
- RR5. Both realms and both languages: the option ids are the site's (`normal`, `magic`, `rare`, `nonunique`);
  one zh fixture test.

### QC — "Query is too complex" (backlog 2; F6: EE2#101 with 23 comments, EE2#165, EE2#333, EE2#344, EA#86)

An anonymous client meets this limit sooner than a logged-in one, and today it would count toward the
three-invalid-requests stop.

- QC1. A 4xx whose site error message contains "too complex" (case-insensitive; the exact wording is not
  verified, so the match is loose and the fixture synthetic) is the typed error `TooComplex`. It is never
  retried.
- QC2. It does not count toward the three-invalid stop, but it has its own guard so the tool cannot hammer the
  site with a request it knows is refused: the refused body is remembered for five minutes and pressing Search
  again without changing the selection sends nothing and shows the same state; and four `TooComplex` answers
  within ten minutes do trigger the general stop. Both are persisted like the invalid times. Tests on the mock:
  request counts for each rule.
- QC3. Panel state, in both languages: what happened, and what to do: untick some modifiers, prefer the totals
  (pseudo) to their separate lines, and set a modifier's mechanism back from "any" (each `any` adds a group).
  The filters stay as the user left them; nothing is unticked for them (W1).
- QC4. CLI: the same message, exit code 4.
- QC5. Fail soft: the Trade link for the same selection still works and is offered in that state, since the
  site's own page may accept what the anonymous API refused.

### LT — listing type per check, and an empty Instant Buyout result (backlog 3; N1: APT#1669 with 20 reactions and 23 comments, EE2#580, EE2#914, EE2#1007 and eight more)

The owner's standing default stays: `securable` (Instant Buyout) in fresh settings, saved, never changed by the
tool.

- LT1. The Search options block has the listing type as a control over the site's five options, starting from
  the saved setting at every new check. Changing it there affects this check only; the saved default changes
  only in the settings window (or its localhost page). The active type is always shown (V1), so a flip cannot be
  silent (EE2#914).
- LT2. When a search under `securable` returns no listing, the panel says so and offers one button: search again
  as "Instant Buyout and In Person" (`available`). Pressing it is one search by the user's action; the tool never
  falls back on its own (W7: the limit is shared with the browser), and the hint explains that some items cannot
  be listed for instant buyout (APT#1669 comments). Request-count test: zero requests until the press, one after.
- LT3. The result block names the listing type it was searched with.
- LT4. Bulk exchange keeps its own status rule (E2); the control is not shown for an exchange check.

### PC — buyout-currency filter (backlog 4; N2: EE2#1039, EE2#724, EE2#634, EE2#29, APT#1881, XT#132 and seven more)

- PC1. Setting `price_currency`: `any` (default, no filter), `exalted_divine`, `exalted`, `divine`, `chaos`, sent
  as `trade_filters.filters.price.option` with the site's ids (the list is in the site's `data/filters`). With
  `any` the key is absent and phase-4.2 bodies are unchanged for it.
- PC2. Remembered, because the evidence asks for that (N2), and therefore always shown: the Search options block
  shows the active choice at every check and can change it for the current check; the saved value changes only in
  settings, with an SH1 help line that says cheap listings in odd currencies are excluded and fewer listings may
  be found.
- PC3. It applies to item searches on both realms. It is not sent with a bulk-exchange request, and the control
  is not shown there (APT#1971 is the complaint about a currency setting that silently did not apply to some
  kinds: where it does not apply, it is not displayed).
- PC4. CLI: `--price-currency`, same values.
- PC5. The converted estimate and the N2-2 "common currencies" line keep working on the filtered result; with a
  single-currency filter the per-currency summary has one line.

### SA — select all, clear all (backlog 10; N4: EE2#246, EE2#973, APT#1940, APT#1723, SK#1150)

- SA1. Two controls above the modifier rows: tick every modifier that has a trade stat, and untick every one.
  Pseudo totals follow the existing absorption rule. Neither sends a request (PM3).
- SA2. After "all", the preview equals the CLI's `--mods all` body for the same item; after "none", `--mods none`.

### CL — copy the trade link (backlog 13; N11: EE2#451, EE2#983, EE2#508, APT#1141)

- CL1. A "Copy link" control beside Trade puts the same URL Trade would open (K2 with a search id, otherwise K1)
  on the clipboard as text and shows "copied" in the panel. The URL is built in Rust from the current state; the
  page sends only the action. Nothing is opened and no request is made.
- CL2. It uses the platform's existing clipboard write. It does not run during a capture (the capture's
  remember-and-restore owns the clipboard for those milliseconds): if one is in flight the action is refused with
  a message. The log records "link copied", not the URL.
- CL3. With no league (`NeedLeague`) there is no link and the control is absent, like Trade.

### C — bridge

- C1. The command list is unchanged (eleven). New `act` tags, each a closed set validated as C4-4 requires:
  `set_status{status}`, `set_rarity{rarity}`, `set_price_currency{currency}`, `set_ilvl_filter{on}`,
  `select_all`, `clear_all`, `copy_link`, `search_as{status}`. No tag takes free text.
- C2. The panel stays within 420 px with the new block in both languages: the B10-5 layout check is run again and
  its numbers go in the hand-off; the B10-3 style rules and the F1-7 no-leftover-English test cover the new
  elements.

### Nits carried from phase 4.2

- X1. No tray string mentions a command-line flag: the "no property" note names the property, not `--props`. A
  test scans both tables' tray-facing keys for `--`.
- X2. `--self-test` in tests writes `self-test.txt` to a temporary settings folder; a test asserts the suite
  leaves the real settings folder untouched.

### LS — one live request (by the implementer, logged)

- LS1. One `price --search-only` on a synthetic magic item with `--price-currency exalted_divine`, international
  realm: confirms the site accepts `rarity: magic` and the price option together. No retry. If it is refused, the
  body is corrected offline from the site's error text and that comes back to the reviewer; no second request
  without their word.
- LS2. "Query is too complex" is not provoked on purpose.

### Z — for the independent reviewer

- Z1. The diff touches only `appraiser/` and this document; the Windows crate is unchanged.
- Z2. V2's walk is the round's central test: read it first, then try to name a request leaf it would miss.
- Z3. Defaults that must not have moved: status `securable` on fresh settings; no automatic second search
  anywhere; rares still wait for Search.
- Z4. Both i18n tables read for the new keys; the Chinese uses the TW trade site's own words for the listing
  types and rarities (即刻購買, 即刻購買以及面對面交易, 一般, 魔法, 稀有, 非傳奇道具) where the site has them.

### Defaults chosen for this round (owner may overrule)

1. Rarity is never remembered; it follows the item, with a per-check override.
2. A Normal item searches its base, `normal` rarity and its own item level as a minimum, with the level filter
   removable.
3. The listing type in the panel is per check; the saved default changes only in settings and stays Instant
   Buyout.
4. An empty Instant Buyout result offers a wider search; it never runs one by itself.
5. The buyout-currency filter is remembered, defaults to off, and is always displayed.
6. "Query is too complex" does not count as an invalid request, but an unchanged refused search is not resent and
   four in ten minutes still stop the client.

### Recorded departure, loop round 1 (2026-12-01)
- QC3: the panel's "too complex" advice gives only "untick some modifiers" and "prefer the totals"; the panel has
  no mechanism control, so the mechanism clause is kept for the CLI and network error text only (independent
  review, accepted). The self dev-dependency `test-support` features in appraiser-app and appraiser-shell are
  test-only manifest changes, not new dependencies.

---

## (m) Improvement loop, round 2 gates: failing soft on patch day (registered 2026-12-02, before implementation; base d757828)

Source as in round 1: `docs/research/2026-12-01-appraiser-user-needs.md`.

**Scope, and why.** Backlog rank 5 alone, plus one reviewer nit. Rank 5 carries the largest evidence in the
research (N13 and F1: over 130 parser reports across four trackers; EE2#976, where every lookup failed after a
patch until a release; EE2#585, a user who uninstalled over slow updates) and F2 beside it (EE2#910, 35 comments:
"failed to load leagues", tool unusable). It is also the one item where appraiser's own rules cut against it:
there is no auto-update, so the tool has to keep working, degraded and honest about it, with what the user can
refresh at run time. Ranks 6, 7, 12 and 14 are panel features; each is a round of its own and none of them
matters on a day the tool cannot search. Mixing a robustness round with a feature round would also make the
review harder to keep honest, which is the lesson of round 1.

**Rules of the round.** No new dependency, no plugin, no new Windows API, no new command (eleven), no live
request. i18n in both tables; a help line for the one setting-like control (the typed league). Both CI jobs green
after the push.

**Test discipline, from round 1's review.**
- T1. Red against real stubs for every new behaviour. The hand-off has a table: gate → test name → the red
  line from the run on d757828 plus stubs. A behaviour whose test cannot be red (because the old code already
  satisfied it) is listed separately with the reason, and the independent reviewer decides whether that gate was
  needed.
- T2. Every new note, state, control and line is asserted **through the rendered view**: the test builds the
  view from the application state, renders it with `render.js` under Node, and finds the text or control in the
  element tree, in both languages. An assertion on the Rust model alone does not satisfy a gate that says
  "shown".
- T3. The round-1 visibility walk (V2) runs over every new request shape of this round, exchange checks
  included, and walks the rendered tree, not the fields that produced the request.
- T4. Chinese terms that the TW site itself uses are taken from the cached TW data files (stats, items, static,
  filters labels) and the test names the file and entry each was checked against; other wording is plain
  Traditional Chinese and listed for the reviewer.

### UC — an item class the tool does not know (N13: EE2#595, EE2#1019, EE2#980, EE2#975 and the class of about 27 EE2 issues in the window)

Today a rare or magic item of an unknown English class falls to a base-type-only search with no stat filters.

- UC1. A rare or magic item whose class is not in the category table is searched like any other: rarity by RR1
  and its matched modifiers as stat filters, with **no category** and no base type. The panel's Search options
  block shows "category: none (unknown item class '…')" and a note says results may include other item kinds.
  Both languages; the zh path already behaves this way and the two now share one rule. Red on old with a
  synthetic rare of class `Brand New Things`.
- UC2. The user may tick "search this base type" in the same block (the existing base option, now a panel
  control for every non-unique check), which adds the copied base line as `type`. Off by default. One closed-set
  tag, `set_base{on}`.
- UC3. A Normal item of an unknown class keeps the RR2 search (base, `normal`, item level); it needs no category.
- UC4. An unknown class never blocks tiers silently: the tier line says tiers are unknown for this class.
- UC5. CLI: the same request and the same note; `--base` unchanged.

### UL — unmatched lines and lists that may be out of date (N13; F1; EE2#585; SK#996, SK#997 for marking what was not understood)

- UL1. When an item has unmatched modifier-section lines, the panel says how many of how many lines were
  understood, above the existing list of unmatched lines.
- UL2. When at least two lines and at least half of an item's modifier-section lines are unmatched, the panel adds
  the patch-day note: the game may have changed since the lists were made, with the age of each list in use (the
  refreshed stat list's fetch time, or "from the data pack" with the pack's date) and one button, "Update the
  lists", which is the existing `refresh_data` for the current realm (three requests, only when pressed). After a
  successful update the item is parsed again (B3-1). Flavour text does not trigger it: the rule counts only lines
  of sections that contain at least one matched modifier, or sections of a rare or magic item after the item-level
  line. Tests for a unique with four flavour lines (no note) and a rare with three of four lines unknown (note).
- UL3. The settings window and the floating menu show one "Data" line: the pack's date and PoB commit (first
  eight characters), and per realm the fetch time of the refreshed lists or "not refreshed". No request.
- UL4. A refreshed stat list replaces the pack's list for matching (DR2, unchanged); what this round adds is that
  the international realm's lists can be refreshed from the tray like the TW ones (the menu entry "Update the
  lists" for the current realm), so a new stat wording can work on patch day without a new build.
- UL5. Guard against a broken refresh: a downloaded list is used only if it parses and has at least half as many
  usable entries as the list it would replace (the previous refresh, or the pack's). Otherwise it is kept beside
  the old one under a `.rejected` name, the old list stays in use, and the panel and log say so. Test with a
  truncated and with an empty-but-valid response.
- UL6. README, "after a game patch": press Update the lists; if modifiers still do not match, regenerate the data
  pack (the two commands), and what still works meanwhile (search by the modifiers that did match, Trade link,
  Report).

### TD — decoding that tolerates change (F1: EE2#976 with 10 comments and a 15-reaction maintainer note, EE2#997 with 14 comments, SK#1143, SK#1145)

- TD1. For each response the tool reads (search, fetch, exchange, leagues, the three data lists, both poe.ninja
  overviews) the code states, in one table per response, which fields are **required** and which are optional.
  Required are only: search `id`; fetch `result` as a list; leagues `result` as a list with an `id` per entry;
  data lists `result` as a list of groups. Everything else is optional.
- TD2. Unknown extra fields anywhere are ignored. A missing or wrongly typed optional field loses only that
  field (a listing without a readable price counts as unpriced; an entry that is not an object is skipped). A
  number sent as a numeric string is read as that number for prices, amounts, counts and totals. An `id` sent as a
  number is read as text.
- TD3. One bad entry never discards the rest of a response, and the result says how many entries were skipped;
  the panel shows that count when it is not zero ("3 of 10 listings could not be read").
- TD4. A missing required field is the typed outcome `SiteChanged { what, field }`, never a panic and never a
  generic network error.
- TD5. A 200 response whose body is `{"error": …}` is treated as that error, by the existing 4xx rules for its
  message (including "too complex"), without counting as an invalid request unless the status was 4xx.
- TD6. Mutation test, seeded, over every synthetic HTTP fixture: 2,000 mutations each that delete a key, set it
  to null, change its type (string, number, list, object), rename it, or add unknown keys at random depth. The
  decoder must never panic, and every outcome is either a successful result or `SiteChanged` (or, for data
  lists, UL5's rejection). The test prints how many of each.
- TD7. The same tolerance for the three data lists' entries: a stat entry without `id` or `text` is skipped, new
  group ids and new `type` values are accepted, an `option` sub-object is ignored.

### SC — the "site changed" state (F1, W8 no interruptions, W5 no project server)

- SC1. `SiteChanged` is a panel state in both languages: the trade site answered in a form this version does not
  understand; what was being read; what still works: the Trade link (the browser is unaffected), Copy link, and
  Report. No retry is made; the user's filters stay as they are.
- SC2. The Report body for this state includes the response's key skeleton (key names only, hash-keyed maps
  collapsed, the CF1 code) so a fix can be written from a report without anyone sending data. No values, ids or
  account fields. Test: the body of a report made from a mutated fetch fixture contains key names and none of the
  fixture's values.
- SC3. The skeleton is also written to the log (category `net`), once per distinct skeleton per run.
- SC4. `SiteChanged` on a poe.ninja response does not hide trade listings, and the reverse: each price block
  fails on its own (the existing rule), now with this state's wording.
- SC5. It does not count toward the invalid-request stop (the request was valid). Three `SiteChanged` in a row
  for the same kind of response add one line telling the user a newer version may be needed, with the releases
  page as a link the opener allows only if it is the project's GitHub path (RP5's list gains that one path).
- SC6. CLI: the same message, exit code 4, and `--json` carries `site_changed` with the skeleton.

### LG — leagues, failing soft (F2: EE2#910 with 35 comments and reopened, EE2#911, EE2#1024, EE2#897, EE2#569, APT#1840)

- LG1. The league list is never needed to start, to parse or to show a panel (already so). This gate pins it:
  with the leagues endpoint answering 500, `SiteChanged` or a challenge, every non-network function of the tray
  works and the settings window says the list could not be fetched, with the reason.
- LG2. A league can be typed by hand in the settings window when no list is stored or the last fetch failed:
  a text field (1 to 64 characters, no control characters, trimmed), through `apply_patch`, with an SH1 help line
  saying it must be the league's name exactly as the trade site shows it. Once a list is stored the chooser
  returns and B8's rules apply. This is the one free-text setting; it reaches the site only percent-encoded in
  the URL path, as any league does. Tests: accepted; refused when too long or with control characters; the
  request path for a typed league with spaces and non-ASCII characters.
- LG3. A stored league list is kept when a later fetch fails; it is never emptied by an error.
- LG4. A league that the site answers with "unknown league" (a 4xx with that message, matched loosely) is the
  state "this league is not known to the trade site; check its spelling or refresh the list", and is not retried.

### JS — the reviewer's nit: a result is labelled with the status it was searched with

- JS1. A search job carries its status, rarity and currency filter; the result block's "searched as …" line is
  built from what the job sent, not from the panel's current controls. Test, through the rendered view: start a
  search as Instant Buyout against a slow mock, change the control to Any before the answer arrives, and the
  result still says Instant Buyout; a second press then searches as Any and says so.
- JS2. The same for the exchange block's status and the converted block's display unit at the time of the
  search (the unit toggle re-renders by design and is stated as "shown in").

### C — bridge and layout

- C1. Commands unchanged (eleven). New `act` tags: `set_base{on}`; the typed league travels in the existing
  `set_settings` patch. `refresh_data` is unchanged and now also offered from UL2 and the menu for `intl`.
- C2. The panel stays within 420 px with the new notes in both languages (the layout check's numbers in the
  hand-off).

### Z — for the independent reviewer

- Z1. The diff touches only `appraiser/` and this document; the Windows crate is unchanged.
- Z2. Start with T1's table and TD6's printed counts; then try to write a response the decoder mishandles.
- Z3. No request is sent that the user did not press for: Update the lists, Refresh leagues and Search remain the
  only senders, and PM8 (nothing at start-up) still passes.
- Z4. No new place where a value from a response reaches the page except as text.

### Defaults chosen for this round (owner may overrule)

1. An unknown item class searches by modifiers without a category, and says so; the base type is an opt-in tick.
2. "Half or more of the lines unmatched" is the trigger for the patch-day note.
3. A refreshed list with under half the entries of the one it replaces is rejected and kept aside.
4. `SiteChanged` puts key names (never values) into the Report body and the log.
5. A league may be typed by hand only while no list is stored or the last fetch failed.
6. No live request this round; the fixtures and their mutations stand in for a changed site.

---

## (n) Improvement loop, round 3 gates: item filters in the panel (registered 2026-12-02, before implementation; base 9154be0)

Source as before: `docs/research/2026-12-01-appraiser-user-needs.md`.

**Scope, and why.** Backlog rank 6: property, item-level, corrupted, quality and socket filters in the panel, with
an item-level cap; plus one small piece of rank 7, the listing's age on each row (N10), because the value is
already computed and only needs showing. Reasons:
- Rank 6 has the evidence (N5: 7; N6: 26) and the least risk: the core and the CLI already build most of these
  filters, and the trade site accepted the shapes in phase 2's live run. The work is exposing them under the
  round-1 visibility rule.
- Rank 7's hover detail is left for its own round. It changes what a fetched listing keeps (item fields, still no
  account data) and adds a new kind of interface (a tooltip on a panel that does not take focus); paired with
  rank 6 it would make two rounds of review in one. Ranks 12 and 14 follow.

**Rules of the round.** No new dependency, plugin, Windows API or command (eleven). i18n in both tables; SH1
help lines for anything that becomes a setting (none is planned: these are per-check controls). Both CI jobs
green after the push.

**Test discipline (rounds 1 and 2).**
- T1. The red table: gate → test → the red line from the run on 9154be0 plus real stubs; behaviours that could
  not be red are listed apart with the reason.
- T2. "Shown" means found in the element tree rendered by `render.js` from the application state, in both
  languages.
- T3. The visibility walk covers every new request leaf of this round and reads the rendered tree.
- T4. **Production paths.** A gate about what is sent is tested through the function the tray's worker and the
  CLI actually call, and at least once per filter on the wire: the mock records the body and the test reads the
  leaf there. A test that calls a helper production does not call does not satisfy a gate. The hand-off names,
  for each new function, its production caller.
- T5. Chinese terms the TW site has are taken from the cached TW data (`data/filters` labels for these
  filters), and the test names the entry.
- T6. No free text reaches a URL in this round: every new input is a number or a closed choice. A test asserts
  the new `act` tags accept nothing else.

### PF — property filters in the panel (N5: EE2#1064, EE2#363, EE2#310, EE2#368, EE2#773 and two more)

- PF1. A "Properties" block lists a row for each property the copied item has, from the set the core already
  computes: total, physical and elemental damage per second, attacks per second, critical hit chance (weapons);
  armour, evasion, energy shield, block (armour pieces); spirit. Each row: a checkbox, the name, the item's value,
  and a minimum field. Rows the item has no value for are not shown.
- PF2. All are **off** by default: nothing is added to a search the user did not tick (W1, W7). Ticking one sends
  the `equipment_filters` entry the CLI's `--props` sends, with the minimum given by the tolerance rule (B11) on
  the item's value, editable like a modifier bound. The preview and link update at once; nothing is requested
  until Search.
- PF3. The block states once, in its heading line, that values are as copied and quality is not normalised.
- PF4. The panel's request for a set of ticked properties equals the CLI's body for `--props` with the same
  names on the same item (golden comparison through the production builders).

### IL — item level, with a cap (N6: EE2#850, EE2#994, EE2#1009, EE2#736, EE2#706, SK#1045)

- IL1. Every equipment check has an item-level row (it exists today only for Normal items): a checkbox and a
  minimum. Default on for Normal items (RR2), off otherwise.
- IL2. The default minimum is the smaller of the item's level and the base's **cap**: the highest required level
  of any prefix or suffix that can spawn on that base (the TI2 spawn rule over the pack's item and jewel
  modifiers). Above the cap an item level buys nothing, so searching for it only hides comparable items. With an
  unknown base the cap is the highest among the class's bases; with an unknown class there is no cap.
- IL3. The row says what it did: "item level ≥ 81 (the item is 84; no modifier on this base needs more than 81)".
  The user can type any level from 1 to 100; the typed value is sent as typed.
- IL4. Data-backed test: for every base in the pack, the cap equals the maximum level over the modifiers that
  can spawn on it and lies between 1 and 100; the hand-off prints the distinct caps per item class. A fixture
  test: an item above its base's cap gets the cap, one below gets its own level.
- IL5. CLI: `--ilvl-min auto` uses the same rule and prints the same explanation; a number stays a number.

### CQ — corrupted, quality, sockets (N6: EE2#252 with 9 comments, EE2#804, EE2#970, EE2#967, EE2#223)

- CQ1. Corrupted: a three-way control, any (default) / corrupted / not corrupted, sending `misc_filters.corrupted`
  as the CLI does. Shown for every equipment check; the default is "any" whatever the item is.
- CQ2. Quality: a row when the item has quality, off by default; ticked, it sends `type_filters.quality.min` with
  the item's quality, editable 0 to 100.
- CQ3. Sockets: a row when the item has sockets, off by default; ticked, it sends
  `equipment_filters.total_augment_sockets.min` with the item's socket count, editable 0 to 10. The site has two
  socket filters; the item's copied `Sockets:` line counts all of its sockets, filled or not, which is the
  site's "total" filter (TW label 總增幅插槽), not `rune_sockets` (可增幅插槽, the ones still open).
- CQ4. On a corrupted item the sockets row carries a hint that sockets cannot be added to a corrupted item, so
  the count matters. It is a hint; the row stays off until the user ticks it (EE2#1053 and EE2#1054 are the
  complaints about filters added for the user).
- CQ5. No fractured filter is sent in any case (the default users settled on, EE2#797, EE2#802, EE2#776); a test
  pins that.
- CQ6. CLI: `--quality-min N`, `--sockets-min N`, `--corrupted` unchanged.

### AG — listing age (N10: EE2#286 with 12 comments, EE2#1050, EE2#742; W12 stale prices shown with confidence)

- AG1. Each listing row shows how long ago it was listed, from the time the site sends, in one coarse unit
  (minutes, hours, days, weeks). A listing without a readable time shows nothing rather than a guess.
- AG2. The listings block's summary adds the age of the oldest and the newest of the fetched listings.
- AG3. No request, no stored history, no account data: the row still holds price, currency and age only (S3's
  test is extended to the rendered rows).

### V — visibility, extended

- V1. Every leaf this round can send (`equipment_filters.*`, `type_filters.ilvl`, `type_filters.quality`,
  `misc_filters.corrupted`, `equipment_filters.total_augment_sockets`) has its row or control in the rendered tree
  whenever it is in the request, and is absent from the request whenever its row is unticked or absent. The walk
  runs over every fixture with each control alone and with all of them on.
- V2. These controls are per check and never remembered; a new item starts from the defaults above. A test
  checks two consecutive items.
- V3. They are not shown, and nothing of them is sent, on exchange checks, basic checks (currency, gems) and
  uniques searched by name; the walk includes those kinds to prove absence.
- V4. "Query is too complex" (round 1) covers these filters too: its advice now names the Properties block among
  the things to untick.

### C — bridge and layout

- C1. Commands unchanged (eleven). New `act` tags, all closed sets with numeric fields range-checked:
  `set_filter{name, on}` and `set_filter_bound{name, min}` for `name` in the property names plus `ilvl`,
  `quality`, `sockets`; `set_corrupted{any|yes|no}`. `set_ilvl_filter` of round 1 becomes an alias of
  `set_filter{ilvl}` or is removed with its tests updated (deliberate).
- C2. The panel stays within 420 px with every row present, in both languages (layout-check numbers in the
  hand-off). The Properties and item filters sit in the Search options block, collapsed to one summary line when
  nothing in them is ticked, so the panel does not grow for users who never use them.

### LS — one live request (by the implementer, logged)

- LS1. One `price --search-only` on a synthetic rare weapon with a damage-per-second filter, `--ilvl-min auto`,
  `--quality-min` and `--sockets-min`, international realm: confirms the site accepts `quality` and
  `total_augment_sockets` (the other shapes were accepted in phase 2), and its result total is noted beside the
  item's socket count as a sanity check that the filter means what CQ3 assumes. No retry; a refusal is corrected offline from the
  error text and goes back to the reviewer.

### Z — for the independent reviewer

- Z1. The diff touches only `appraiser/` and this document; the Windows crate is unchanged.
- Z2. Start with T1's table and T4's caller list; pick two filters and follow each from the click to the body on
  the mock.
- Z3. Defaults that must not have moved: every new filter off (item level on only for Normal items), listing
  type Instant Buyout, no request before Search for rares.
- Z4. The cap rule is read against a few bases by hand from the pack.

### Defaults chosen for this round (owner may overrule)

1. Every property, quality and socket filter is off until ticked; corrupted defaults to "any".
2. The item-level filter defaults to the capped level and is on only for Normal items.
3. The cap is derived from the data pack (highest spawnable modifier level on the base), not from a hand-written
   table.
4. Quality is not normalised; the panel says so.
5. Listing age is shown per row and as oldest/newest in the summary; hover detail waits for the next round.
6. One live request, to confirm the two filter shapes not yet seen accepted.

---

## (o) Improvement loop, round 4 gates: what a listing is (registered 2026-12-02, before implementation; base a82ccc0)

Source as before: `docs/research/2026-12-01-appraiser-user-needs.md`.

**Scope, and why.** Backlog rank 7: the detail of a listed item (its modifiers, tiers where the site sends them,
corruption, sockets, item level, age), opened from its row, from the fetch response the tool already has.
Reasons: it is next in rank (N8: 10 issues; N10: 5), it costs no request and no rate limit, and it answers the
question every price list raises ("why is this one cheaper?") without leaving the panel. Ranks 12 and 14 are
specific to item kinds and follow.

**The interaction is a click, not a hover.** The panel never takes focus and closes on Ctrl release with the
cursor outside it. A tooltip that depends on hover would fight both: it would appear and vanish as the cursor
crosses rows, and it could extend past the panel's edge, which is what decides whether the panel stays open. So a
row expands in place when clicked and collapses when clicked again; mouse clicks already work on the
non-activating panel (the checkboxes rely on it). Hover only highlights the row.

**Rules of the round.** No new dependency, plugin, Windows API or command (eleven). No setting, so no help line;
i18n in both tables. Both CI jobs green after the push.

**Test discipline (standing).** T1 red table against a82ccc0 plus real stubs, with the not-red list apart. T2
"shown" means found in the tree rendered by `render.js`, in both languages. T3 no raw API id or key appears in
the rendered tree (the round-3 check, extended to this round's elements). T4 production paths: the detail is
tested through the fetch decoder and the view builder the worker calls, from a body served by the mock. T5 no
free text: the new tags take an index only. T6 Chinese terms the TW site has are taken from the cached TW data,
the entry named in the test.

### KD — what is kept from a fetched listing, and what never is (N8: APT#1908, EE2#293, EE2#984, EE2#925, EE2#380 and five more; W11 storing data about the user)

- KD1. Kept, by an allow-list in one place: price amount and currency; listed time; and from the item: name and
  base type as the site sends them, rarity, item level, the corrupted, identified and mirrored flags, the socket
  count, the property lines (name and displayed value), and the modifier lines grouped by kind (implicit, rune,
  enchant, fractured, explicit, desecrated, crafted), each with its tier tag and required level when the site
  sends them.
- KD2. Never kept, read or rendered: account name, character name, online status, whisper text and token, stash
  name and position, the listing id and the item id, the seller's price note, the icon URL, and any field not on
  the allow-list. The decoder builds its result from named fields; it does not copy objects.
- KD3. The canary test: a synthetic fetch body with a distinct marker string in every forbidden field, and in
  ten unknown extra fields at different depths, is decoded through the production path, every listing is
  expanded, and no marker appears in the kept structures (serialised), the view JSON, the rendered tree in either
  language, the Report body, the log, or any file under the temporary cache and settings folders.
- KD4. Bounds: at most 20 listings (unchanged), at most 60 lines per listing and 300 characters per line; longer
  input is cut with a visible mark. The detail lives in memory for the open check only; it is dropped when the
  panel closes or another item is checked, and is never written to disk.
- KD5. Tolerance (round 2's rules): every detail field is optional; a listing whose item part is missing or
  malformed still shows its price row and says "no detail"; the mutation test of TD6 runs over the new fetch
  fixture with the detail fields and must end only in a result or `SiteChanged`.

### TX — the site's text, shown as text

- TX1. Modifier and property lines are the site's own text in the site's language and are not translated (F1-8);
  the headings around them are i18n keys.
- TX2. The trade site marks game terms inside text as `[Key|Shown words]` or `[Key]`. Before display these become
  the shown words (`Shown words`, or `Key` when there is no bar). Unbalanced or nested brackets are left as they
  are. Tests: both forms, several in one line, an unbalanced one. Whether the fetch response uses this markup is
  confirmed in the live run (LS); the rule is harmless if it does not.
- TX3. Every line reaches the page through a text node (UI3's scan covers the new code); a line containing
  `<img src=x onerror=…>` is rendered as those characters (JavaScript test).

### XR — the expanded row (N8; N10: EE2#286 with 12 comments)

- XR1. Each listing row has an expand control. Clicking it shows that listing's detail directly under the row;
  clicking again, expanding another row, a new search or a new item collapses it. One row is open at a time. No
  request is sent by any of this (request-count test with a transport that fails if touched).
- XR2. The detail block shows, in order: the item's name and base, rarity, item level, corrupted / unidentified /
  mirrored when true, sockets; properties; then modifiers under kind headings, one line each, with the tier tag
  (as the site gives it, e.g. `P1`, `S3`) and "needs level N" when sent; the listing's age.
- XR3. Lines that share a trade stat with a filter the user has ticked are marked, when the response carries the
  stat ids for its lines; without them nothing is marked and nothing is guessed. The mark is a class and a short
  i18n label ("in your search"), not a colour alone.
- XR4. The view sent to the page carries the detail of the expanded listing only.
- XR5. Layout: the expanded block wraps inside 420 px in both languages with a 60-line listing (the B10-5 layout
  check is run with one row expanded; numbers in the hand-off); the listings block scrolls vertically inside the
  panel, never sideways.
- XR6. The panel's close rule is unchanged: expanding a row does not lock the panel. The hint line under the
  listings says a locked panel (the pin, or the locked hotkey) is the comfortable way to read details.
- XR7. CLI: `price --detail N` prints the same block for the N-th listing as text, and `--json` carries the kept
  structure (KD1) for every listing; the canary test covers the CLI output too.

### V — standing visibility checks

- V1. The round-1 walk still passes unchanged: this round sends nothing new.
- V2. No raw id in the rendered tree: stat ids, listing or item ids, filter keys and i18n keys do not appear in
  the detail block (XR3's mark is derived from ids but shows none).

### C — bridge

- C1. Commands unchanged (eleven). New `act` tags: `expand_listing{index}` (range-checked against the fetched
  listings) and `collapse_listing`. Nothing else.

### LS — live requests (by the implementer, logged; four at most)

- LS1. Before the fixtures are written: one `price` on a synthetic rare (one search, one fetch) with
  `APPRAISER_HTTP_LOG=2` and depth 8, to record the key skeleton of the fetch response's item part, in particular
  where tiers, required levels and per-line stat ids sit. Key names only, as always. The synthetic fixture is
  then written to that shape, with invented content.
- LS2. After green: one `price --detail 1` (one search, one fetch) to see that a real listing renders, that
  TX2's markup rule matches what the site sends, and that tier tags appear. Its output stays in the scratch
  folder; it contains public listing content and no forbidden field (the canary rule is checked by eye on it and
  stated in the hand-off).
- LS3. No retry. If LS1's shape contradicts KD1 (for example no tiers in the response), the gate that depends on
  it is reported for an edit rather than worked around.

### Z — for the independent reviewer

- Z1. The diff touches only `appraiser/` and this document; the Windows crate is unchanged.
- Z2. Start with KD2's allow-list code and KD3's canary; then try to name a field of a real fetch response that
  could carry something personal and is not on either list.
- Z3. Follow one click from the page to the view and back: the page sends an index, never content.
- Z4. Nothing new is persisted: compare the cache and settings folders before and after a check with an expanded
  row.

### Defaults chosen for this round (owner may overrule)

1. Click to expand, one row at a time; no hover tooltip.
2. The seller's price note and stash name are excluded along with the account fields, since both are text the
   seller typed.
3. Modifier text is shown in the site's language as sent, with term markup reduced to its shown words.
4. Marking lines "in your search" only when the response gives stat ids for them.
5. Four live requests at most, two of them before any fixture is written, because a fixture guessed wrong would
   make every test in the round meaningless.

### Fable gate edit 2026-12-02 (round 4, after LS1)

LS1 was run (one search, one fetch, both 200) and did not answer its question: the key log collapses any map
with more than 8 keys, and the fetched `item` object has 21, so where tiers, required levels and per-line stat
ids sit is still unknown. The implementer stopped, as LS3 requires. Decision: the implementer's option 1, with
the budget stated exactly.

- LS (replaces the "four at most"): **six requests in total.** Two are spent. Two more before the fixtures are
  written: the same synthetic `price` command (one search, one fetch) with the log change of KL below. Two after
  green, as LS2 (one search, one fetch with `--detail 1`). No retry of any of them; poe.ninja stays pointed at a
  closed local port for the pre-fixture run, as it was. Before the second pre-fixture run, the exact command is
  run once against the mock to confirm it sends two requests and that the log now shows the wide map's keys.
- KL (new gate, with its own test, red on a82ccc0): the key skeleton of `APPRAISER_HTTP_LOG=2` collapses a map
  only when it looks keyed by data: every key is 16 or more hexadecimal characters (unchanged), or the map has
  more than 64 keys, or any key is longer than 40 characters or contains a character outside letters, digits,
  `_` and `-`. A map of ordinary field names is listed in full whatever its width. This supersedes CF1's "more
  than 8 keys" rule, which was mine and was wrong for this purpose. Still key names only, never values. Tests:
  the 21-key item object of a synthetic fetch fixture lists all 21 names; a hash-keyed result map stays
  collapsed; a map with a key that looks like text someone typed (spaces, non-ASCII) is collapsed.
- KL2. The log line for a fetch prints the path as `/api/trade2/fetch/<N ids>` and no longer the ids themselves.
  Test on the mock.
- IX (new gate): the search response's new `inexact` key is read as an optional field. When it is exactly
  `true`, the listings block shows one i18n note, "the trade site marked this result as inexact", in the panel
  and the CLI, and `--json` carries the flag; any other value or its absence shows nothing. Nothing else changes:
  what the site means by it is not known, so the tool reports it and does not act on it. Test through the
  rendered view with a synthetic search response, both values.
- The listing part seen in LS1 (`account`, `fee`, `indexed`, `method`, `price`, `stash`) confirms KD2's list;
  `fee` and `method` stay off the allow-list.
- LS3 stands for the new run: if the item part has no tiers or no per-line stat ids, XR2's tier tags or XR3's
  marks are reported for an edit, not approximated.

---

## (p) Phase 4.3 gates: Chinese client on the international realm (registered 2026-12-02, before implementation; base aaa270b)

The owner's log of 33 price checks with a Traditional Chinese client on the international realm: 14 panels
opened, 13 refused as "a unique needs the English name", 6 refused as "this kind of item needs the English
name", and one search sent. About 60% of checks fail. This round removes the two refusals where it can be done
from data we already hold, makes what remains fail soft, and fixes the reason only one search was sent (B13).

**What was checked before writing.** The owner's claim that the trade site's `data/static` lists of the two
realms share their ids holds on the cached copies of 2026-12-01: 771 ids on each side, all 771 shared, the same
group for every id, and no text repeated within either list (the owner counted 772 on a newer copy). So a
Chinese name maps to an id, and the id to an English name, with no table of ours. Also checked: poe.ninja's
exchange ids are the static ids for 34 of 47 `Currency` lines and its own slugs for the other 13, so the id alone
is not always enough for poe.ninja (B12a-4).

**Rules of the round.** No new dependency, plugin, Windows API or command (eleven). No name table from any
third party is added: everything is derived from the official endpoints' lists already cached and from the PoB
pack. i18n in both tables, a help line for the one new setting. Standing test discipline: the T1 red table
against aaa270b plus real stubs; "shown" asserted through the tree rendered by `render.js` in both languages; no
raw id in the rendered tree; production-path tests with the body read on the mock; no free text in new tags;
Chinese terms from the cached TW data with the entry named. Both CI jobs green after the push.

### B12a — stackable items by id (high; 6 of 33 checks)

- A1. For zh-TW text on the international realm, a stackable item (currency, fragments, runes, essences, uncut
  gems, lineage support gems, waystones and the other groups of the static list) is resolved by exact match of its
  copied name against the **TW** static list's texts, giving its id and group. The refusal "needs the English
  name" no longer applies to anything the static list holds. Red on old with the zh currency fixture on `intl`.
- A2. The id is used as is for the bulk exchange request on the international site (the ids are shared). Before
  sending, the id is confirmed present in the international static list when that list is cached; if the
  international list is cached and lacks the id, the state is "not tradable on this realm's exchange" and nothing
  is sent. If it is not cached, the id is sent and the note says the international list has not been refreshed.
- A3. The TW static list is part of the lists `NeedZhData` already asks for; without it the existing state and
  its "Download them now" apply. No new request path.
- A4. poe.ninja: looked up by the id first; when poe.ninja has no line under that id, by the English name taken
  from the international static list (same id), when cached; otherwise the block says no poe.ninja price and why.
  The price block shows the item's Chinese name as copied; the English name appears only in the Trade link.
- A5. Display: the Search options block shows the item's name as copied and "matched in the trade site's list";
  no id is shown (the no-raw-id check covers it).
- A6. Tests through production paths: exchange body on the mock carries `want` = the id; poe.ninja lookup by id,
  by English name, and neither; the three A2 cases; a zh name that is not in the list falls to C below.
- A7. Data check, as a test on synthetic lists and as a printed check on the cached real lists in the hand-off:
  same id set, same group per id, no repeated text. If a refreshed pair ever disagrees, A2's confirmation is what
  protects the user; the test documents the assumption.

### B12b — uniques by their modifiers (high; 13 of 33 checks)

A unique copied in Chinese has a Chinese name and base, which the international site cannot search. Its
modifiers, though, match to stat ids like any item's, and the pack knows every unique's modifiers.

- U1. Datagen adds each unique's modifier lines to `uniques.json` (all variants, implicit and explicit), and the
  loader resolves each line to stat hashes with the production matcher. Pack schema is bumped; older packs are
  refused with the datagen command (deliberate test update).
- U2. Identification (tightened 2026-12-02, see the note at the end of this section): among the pack's uniques
  of the item's canonical class, each candidate gets two figures from the item's matched modifier hashes `I` and
  the candidate's own hashes `U` (all its variants together): **explained** = |I ∩ U| / |I| and **covered** =
  |I ∩ U| / |U|. A unique is **identified** only when all of these hold: it alone has the highest explained
  share; explained is at least 0.8; covered is at least 0.8; at least **three** hashes agree; and the runner-up's
  explained share is at least 0.2 lower. Never from one or two modifiers, whatever the item. Otherwise the top
  candidates (at most five, explained at least 0.4) are **offered** and nothing is searched until the user picks.
- U3. Identified: the search is by the English name and base from the pack, exactly as for an English client,
  with poe.ninja by that name. The Search options block shows the Chinese name as copied, "identified as
  <English name> by N of M modifiers", and a control to change it (the candidate list of U4). The user can always
  see and undo the tool's conclusion (W1). The line states the evidence in the interface language as well:
  "identified from N of its M modifiers", so a reader who cannot judge the English name can judge the match.
- U4. Offered or changed: the panel lists the candidates by English name with "N of M modifiers"; choosing one
  goes through the existing closed-set choice used for unidentified uniques (the name must be one of the
  candidates). Nothing is searched until one is chosen.
- U5. None: the fallback search is `rarity: unique`, the category of the class, and the item's matched modifiers
  as stat filters (all ticked, bounds by the tolerance rule), with the note "this unique was not recognised;
  searching by its modifiers". No name, no base. The same visible-request walk applies.
- U6. Unidentified uniques in Chinese stay refused for now with a clear text (their candidates come from the
  base type, which needs C's work); the Trade fallback of C2 applies.
- U7. Data-backed tests, on stat hashes through the production matcher and identification function, printing
  every count below; the hand-off carries the output.
  - In the pack: an item made of exactly a unique's own hashes. Required: identified as itself for at least 95%
    of uniques; identified or offered with itself among the candidates for at least 99%; identified as a
    different unique: **zero**.
  - Leave one out, all lines: the same item with that unique removed from the candidates (a unique the pack does
    not know, every line matched). Required: identified as anything: **zero**.
  - Leave one out, shared lines only: the item reduced to the hashes that some other unique of its class also
    has (the pessimistic case for a new unique). Required: identified as anything: at most 2 of the pack, each
    printed with its figures.
  - Uniques with one or two modifiers are never identified in any of the three; the test asserts it.
  A miss on the zero conditions, or more than 2 on the last, stops the work for a gate edit; the thresholds are
  not tuned by the implementer.
- U8. Fixture: the zh unique amulet twin of phase 2, on `intl`, resolves to the English fixture's name through
  the production path, and the request on the mock carries that name and base.
- U9. The identification runs for zh text on `intl` only. English text keeps using the copied name; the TW realm
  keeps using Chinese names. A test pins both.

### B12c — what still needs a name (gems, and base-type searches)

- C1. Decision for this round: no Chinese-to-English name table is added. After A, the items left are cut skill
  and support gems, tablets and relics, Normal items (whose search is their base type), the "search this base
  type" tick, and unidentified uniques.
- C2. For those, the refusal becomes a usable state: the text says what cannot be done and why ("the
  international site needs this item's English name, which a Chinese client does not show"), and offers "Open
  the trade site" for the league, which opens the international search page (no query), plus "Copy name" is
  **not** offered since the Chinese name is useless there. Rare and magic items are unaffected; the base-type
  tick is disabled with a one-line reason instead of failing after a click.
- C3. Measurement for the next decision, with no behaviour attached: datagen also exports each base's attribute
  requirements, implicit lines and base weapon speed and critical chance, and a data-backed test prints, per item
  class, how many bases are told apart by the signature a copied item could show (class, implicit stat hashes,
  which attributes it requires and their values, base attack time, base critical chance). The hand-off carries the
  table. If most bases are unique by signature, a later round can identify a Chinese base without any name
  table; if not, the name table is the only route.
- C4. Owner decision needed, not taken here: whether to use Exiled Exchange 2's MIT data for Chinese base and
  gem names. It would widen the phase-2 exception (at most 60 client strings) to a table of some thousands of
  names from a third party, generated into the local pack rather than committed. This round does not depend on
  it.

### B13 — a rare that waits looks like nothing happened (low; 14 panels, 1 search)

- S1. An item that waits for Search shows, as the first line under the header, "Press Search to see prices",
  and the price area shows the same line where results will appear instead of being empty.
- S2. The Search control moves to the top of the panel beside the header, styled as the primary action, and
  stays visible while the modifier list scrolls. Trade, Copy link, Report and Close keep their place. The layout
  check is run again at 420 px in both languages.
- S3. Setting `auto_search` (off by default): when on, opening a rare or magic item sends one search and one
  fetch at once, as uniques do. Help line, both languages: every check then costs two requests against a limit
  shared with your browser, and waiting may follow quick checks in a row. Request-count tests for both values.
  Editing a filter after an automatic search still needs Search.
- S4. With `auto_search` on, the "Query is too complex", `NeedLeague` and rate-limit states behave as after a
  manual Search; nothing is retried automatically.

### LS — one live request (by the implementer, after green, logged)

- LS1. One bulk-exchange check of a zh currency fixture on the international realm (`--status any`), to see the
  id route end to end. The cached TW and international static lists from the scratch folder are copied into a
  temporary cache first; no list is downloaded. No unique search is made live: U is proven on the mock and by U7.

### Z — for the independent reviewer

- Z1. The diff touches only `appraiser/` and this document; the Windows crate is unchanged.
- Z2. Start with U7's printed counts and U2's thresholds: try to construct two uniques of one class that the
  rule would confuse, and check what the panel shows then.
- Z3. Every conclusion the tool draws for the user (identified unique, matched currency) is visible and
  reversible in the rendered panel.
- Z4. No name table entered the repository or the pack beyond PoB's and the official lists.

### Defaults chosen for this round (owner may overrule)

1. Stackable items are resolved through the two official static lists; no table of ours.
2. A unique is identified from its modifiers only when one candidate clearly leads; otherwise the user picks,
   and when nothing fits the search is by modifiers with `unique` rarity.
3. Gems, tablets, Normal bases and unidentified uniques in Chinese on the international realm get a clear state
   and a link to the trade site this round, not a guess.
4. Whether to take Chinese names from Exiled Exchange 2 is left to the owner (C4); the base-signature measurement
   (C3) is gathered to inform it.
5. "Press Search" is stated at the top, Search becomes the primary control, and automatic search for rares is
   an opt-in setting that is off.
6. One live request.

### Fable gate edit 2026-12-02 (phase 4.3, U2)

The independent reviewer showed the first U2 was safe only for uniques the pack knows: with a unique missing from
the pack (patch day), it could be identified as a different one from a single shared modifier, and the panel would
then price the wrong item under the Chinese name. I reran that simulation on the 434 uniques of the vendored PoB
data, with line templates standing in for stat hashes and the item class taken from PoB's file:

| Rule | In pack: identified | offered | wrong | Leave one out, all lines: identified | shared lines only: identified |
|---|---|---|---|---|---|
| first U2 (explained ≥ 0.7, two agree, one allowed for one-line items) | 434 | 0 | 0 | 4 | 107 of 409 |
| explained ≥ 0.7, covered ≥ 0.6, three agree | 423 | 11 | 0 | 1 | 7 |
| explained ≥ 0.8, covered ≥ 0.8, two agree | 429 | 5 | 0 | 0 | 0 |
| **explained ≥ 0.8, covered ≥ 0.8, three agree (chosen)** | 423 (97.5%) | 11 | 0 | 0 | 0 |

The coverage condition does the work: a different unique that merely shares a line or two with the item is not
covered by it. Three agreeing modifiers is kept on top although two gave the same figures here, because the
simulation uses templates, not hashes, and because the 11 uniques with one or two modifiers lose nothing by
being offered instead. Known cost: a unique with several variants has all their lines in `U`, so a real item of
one variant may fall under 0.8 covered and be offered rather than identified. That is the fail-soft side and is
accepted. U2, U3 and U7 are edited in place above; U4 to U6 and U8, U9 are unchanged.


---

## (q) Improvement loop, round 5 gates: waystones, tablets, unrevealed modifiers, tier levels (registered 2026-12-02, before implementation; base 381b9ca)

Source as before: `docs/research/2026-12-01-appraiser-user-needs.md`.

**Scope, and why both.** Backlog ranks 12 and 14 together. Rank 14 is small and well grounded: unrevealed
desecrated lines have a fixed text that PoB's parser also reads, the trade site has pseudo stats for them, and
the required level of a tier is already in the pack. Rank 12 (20 issues) is the larger half, and it is taken
here only as far as the official data supports it: category, rarity, tier, modifiers and uses remaining are all
ids the site publishes; the waystone's own property lines are the one part that depends on what the game writes
in the copied text, which nobody here has seen, so that part is table-driven and fails soft (WP below). Neither
half depends on Chinese base or gem names, which stay an open owner decision.

**Standing network rule (after the phase 4.3 incident).**
- NET1. No test needs the network. Every cargo-driven run has `APPRAISER_NO_NETWORK=1` forced by
  `appraiser/.cargo/config.toml`; a test asserts that file's content, and another that the real transport
  refuses a non-loopback request under that variable before a socket opens. The hand-off states in one line that
  no test needed the network and that the mocks saw every request the tests made.
- NET2. An authorised live run starts the built binary directly (`./target/debug/appraiser …` or
  `./target/release/appraiser …`), never `cargo run` and never a test. The hand-off gives the exact command
  lines and the request count from the log.
- NET3. A new test that builds a real transport must point it at loopback; the round-4 flows that reached
  poe.ninja are the example the reviewer checks against.

**Rules of the round.** No new dependency, plugin, Windows API or command (eleven). No setting, so no help line.
i18n in both tables. Standing discipline: T1 red table against 381b9ca plus real stubs; "shown" through the tree
rendered by `render.js`, both languages; the visible-request walk over every new leaf; no raw id in the rendered
tree; production-path tests with the body read on the mock; no free text in new tags; Chinese terms from the
cached TW data with the entry named. Both CI jobs green after the push.

### UD — unrevealed desecrated modifiers (backlog 14; N15: EE2#608 with 14 comments, EE2#626, EE2#633, EE2#963, EE2#1060 "filter applied but not shown")

- UD1. The lines `Desecrated Prefix` and `Desecrated Suffix` in a modifier section are recognised as unrevealed
  modifiers: counted per kind, never listed as unmatched, never matched as a stat. The Traditional Chinese forms
  are two more client strings under the phase-2 exception (51 of at most 60), from the same source and cited the
  same way. Fixtures: an English and a zh rare with one unrevealed prefix and one unrevealed suffix.
- UD2. The panel shows a row for each kind present, "1 unrevealed desecrated prefix", with a checkbox that is
  **off** by default. Ticked, it sends the site's pseudo stat for that kind with `min` equal to the count
  (`…unrevealed_prefix_mods`, `…unrevealed_suffix_mods`), in the `and` group. The row and the request leaf appear
  and disappear together (the walk proves it); EE2#1060 is exactly a filter sent without a row.
- UD3. If the realm's stat list lacks the pseudo id, the row is shown disabled with the DR3 wording and nothing
  is sent.
- UD4. An item with unrevealed lines keeps its tier inference for the revealed lines; the unrevealed ones have no
  tier line.
- UD5. CLI: `--unrevealed` adds the same filters; the filter list prints them.

### TL — the item level a tier needs (backlog 14; N9: EE2#1063, EE2#630, EE2#385, SK#943, XT#91)

- TL1. Each tier line names the required item level of that tier when a candidate is known: "T3 / 8 (31–35),
  needs item level 60". With several candidates the levels are listed in the same order as the candidates. No
  level is shown for an unknown tier.
- TL2. When the copied item's level is below a candidate's required level, that candidate is already excluded
  (TI3); a test pins that the line never claims a level above the item's own.
- TL3. CLI: the tier section prints the same.

### WT — waystones and tablets as searchable items (backlog 12; N14: EE2#1070, EE2#1068, EE2#1067, EE2#1011, EE2#941, EE2#936, SK#1276, SK#1125 and twelve more)

- WT1. Categories: Waystones → `map.waystone`, Tablets → `map.tablet` (both in the site's category list of
  section (e)). Rarity by RR1 (Normal, Magic, Rare → `nonunique`), with the per-check control.
- WT2. Their modifiers match through the stat list like any item's, including the texts the list gives in two
  forms ("… in Area" and "… in Map", merged in D2). Fixtures: a magic and a rare waystone, a magic and a rare
  tablet, in English, and a zh twin of one of each; the expected files name the stat ids.
- WT3. Defaults, by what the evidence says each is priced on:
  - Waystone: the tier filter on (`map_tier`, min and max the tier, a visible row with a checkbox, replacing the
    fixed filter of PF3), modifiers shown and **unticked**, because a waystone is first of all its tier.
  - Tablet: modifiers ticked by the usual rule (explicit, matched), since a tablet is its modifiers.
- WT4. Tablet uses: when the copied text states the remaining uses, a row "uses remaining ≥ N", on by default,
  sends `pseudo.pseudo_number_of_uses_remaining` with `min` N. The text is recognised in two forms and no other:
  a line that matches the pseudo stat's own text with a number, or a `Key: N` line whose key is in the table of
  WP1. A tablet without such a line has no row.
- WT5. A unique tablet or waystone follows the unique rules (name and base; on a Chinese client on `intl`, phase
  4.3's identification applies only if the pack knows it, else its fallback).
- WT6. The CLI builds the same requests; goldens for the four English fixtures under defaults.

### WP — waystone property lines, table-driven and failing soft (N14: "implicit totals")

Nobody in this loop has a copied waystone to read. The site's filters are known (`map_packsize`,
`map_magic_monsters`, `map_rare_monsters`, `map_iir`, `map_bonus`, `map_revives`, `map_gold`, `map_experience`,
with their labels in both languages in the cached `data/filters`); what the game calls the matching lines in the
copied text is an assumption.

- WP1. One table per language maps a copied property name to a filter id. English entries: the site's own filter
  labels, plus these names the game is believed to use: `Waystone Drop Chance` → `map_bonus`, `Revives Available`
  → `map_revives`, `Monster Pack Size` → `map_packsize`, `Item Rarity` → `map_iir`, `Monster Rarity` and `Rare
  Monsters` → `map_rare_monsters`, `Monster Effectiveness` and `Magic Monsters` → `map_magic_monsters`. Chinese
  entries: the TW site's filter labels only. The hand-off marks each English name as "from the site's labels" or
  "assumed".
- WP2. A property line whose name is in the table becomes a row with its value and a checkbox, **off** by
  default; ticked, it sends that `map_filters` entry with `min` from the tolerance rule.
- WP3. A property line whose name is not in the table is shown under "not used in the search", with its text.
  It is never guessed into a filter and never dropped silently.
- WP4. `parse --check-dir` prints, per waystone or tablet file, each property line and whether it was bound,
  so the owner's real copies settle the assumed names. No gate depends on that directory.
- WP5. The visible-request walk covers a waystone with every table row ticked, and proves that an unbound line
  produces no request leaf.

### C — bridge and layout

- C1. Commands unchanged (eleven). The new rows reuse round 3's closed-set tags `set_filter{name, on}` and
  `set_filter_bound{name, min}` with new names: `map_tier`, the eight waystone properties, `uses_remaining`,
  `unrevealed_prefix`, `unrevealed_suffix`. The set of accepted names is closed and tested.
- C2. 420 px in both languages with a waystone that has every row (layout-check numbers in the hand-off).

### LS — three live requests (by the implementer, after green, through the built binary, logged)

All `--search-only`, international realm, synthetic items, no retry:
1. a waystone with the tier filter and one property filter ticked: is `map.waystone` with `map_filters` accepted;
2. a tablet with the uses-remaining row: is `map.tablet` with that pseudo stat accepted;
3. a rare with one unrevealed prefix ticked: is the unrevealed pseudo stat accepted.

- LS1. Each is first run against the mock to confirm it sends exactly one request. A refusal is recorded with the
  site's message and corrected offline; no second request without the reviewer's word.

### Z — for the independent reviewer

- Z1. The diff touches only `appraiser/` and this document; the Windows crate is unchanged.
- Z2. NET1–NET3 first: read the test list for any real transport that is not on loopback.
- Z3. WP is the part built on assumption: check that an unknown property line can only ever be displayed, and
  that the hand-off's "assumed" marks match the table.
- Z4. The two new Chinese client strings keep the total within the phase-2 limit and are cited.

### Defaults chosen for this round (owner may overrule)

1. Unrevealed-modifier filters are shown and off until ticked.
2. A waystone searches by tier with its modifiers unticked; a tablet by its modifiers and its remaining uses.
3. Waystone property names are a table with assumed entries marked; anything unrecognised is shown and unused.
4. Tier lines always say the item level the tier needs.
5. Three live requests, search only, through the built binary.

## (r) Size and memory round (registered 2026-12-02, before implementation; base cf3d5b4)

Owner question: how large is the exe and how much memory does it use; then "start on the improvements".
Measured on macOS (release build, offline via `APPRAISER_NO_NETWORK=1`, 15 s idle):

| | before |
|---|---|
| `appraiser-tray` | 15.0 MB (11.8 MB stripped) |
| `appraiser` (CLI) | 6.1 MB |
| tray footprint, idle / peak | 35 MB / 99 MB |
| WebKit content processes | 4, about 13–14 MB each |
| CLI `parse` with the whole pack loaded, peak footprint | 24 MB |

Five windows (panel, paste, settings, log, menu) are built at start-up, hidden.

### RS — release profile

- RS1. The workspace gets a `[profile.release]` with `strip = "symbols"`, `lto = "fat"`, `codegen-units = 1`.
  `opt-level` stays 3 and `panic` stays `unwind` (a panic inside a command keeps its current behaviour).
- RS2. `appraiser-tray` release on macOS is at most 10 MB; the before/after sizes of both binaries are in the
  hand-off, measured on one architecture named there. If over 10 MB, report the number; `opt-level` and
  `panic` are not changed without the owner. No CI change (CI builds debug; the owner reads the Windows size).
- RS3. The debug and test profiles are unchanged.

### LW — windows built when needed

- LW1. `winspec` marks each window eager or lazy. Eager: `panel` and `menu` (the hotkey paths, whose latency
  is logged). Lazy: `paste`, `settings`, `log`. A unit test pins the split for both panel modes.
- LW2. Showing a lazy window that does not exist builds it from the same `WindowDef` through the same
  `build_window` (navigation lock, new-window deny unchanged), with its title already in the current language.
  No window is built inside an event handler or a synchronous command: the tray-menu entries queue a
  `WindowRequest::Show`, and the timer thread builds with no state lock held. A failed build is logged under
  `LogCategory::Error`.
- LW3. Closing a lazy window destroys it (its web content process ends); closing an eager window still hides
  it. The app still lives in the tray after every window is closed (exit is prevented as before).
- LW4. Rust-held state survives a rebuild: saved settings, localhost server running, background image, log
  lines. Page-only state is discarded on close, and this is accepted: unsaved settings edits and hotkey
  capture, the paste textarea, the log category and text filters, and the settings status message. A unit
  test pins that `get_settings` reports the localhost running state, or the hand-off states that it does not.
- LW5. On macOS the paste window is still shown at start-up (development entry point).
- LW6. After closing the start-up paste window and waiting 30 s, the WebKit content-process count is 2. Open
  and close settings, wait 30 s, and it is 2 again. If WebKit keeps a prewarmed process, report the observed
  count and do not adjust the gate. Windows is not measured, since WebView2 shares processes differently.
  Idle and peak footprints before/after are in the hand-off.

### PK — data pack: no change this round

- PK1. The CLI loads the whole pack at a 24 MB peak, so the 99 MB peak is not the pack. The pack's format
  stays JSON; whether to ship it minified or compressed is decided with distribution (phase 8), where its
  size on disk matters.

### Z — for the independent reviewer

- Z1. The diff touches only `appraiser/` and this document; the Windows crate is unchanged.
- Z2. Every path that showed a window by label now shows-or-builds (tray menu, `WindowRequest::Show`,
  `OpenMenu`, the start-up paste window); none can silently do nothing because the window is missing.
- Z3. The language-switch retitle loop tolerates missing windows.
- Z4. Windows-only risk, for the owner's next report: building a window from the timer thread, and the settings page's localhost toggle after the window was destroyed and rebuilt.
- Z5. `ui9_window_definitions` and `phase4_app.rs` still pass (one asserts `main.rs` contains `window_defs()`
  and the five-label order).
- Z6. A lazy window's close handler does not call `prevent_close`; an eager window's still does, including the
  panel in window mode.
- Z7. Showing a window during its own teardown (label still registered) either shows it or logs; a second
  show succeeds.

Fable gate review 2026-12-02: CHANGES applied (LW2 no build in handlers, LW4 rewritten, LW6, RS2, Z5–Z7).

### Hand-off (round (r), measured on macOS arm64, release, offline)

| | before | after |
|---|---|---|
| `appraiser-tray` | 15.0 MB | 9.1 MB (RS2 met) |
| `appraiser` (CLI) | 6.1 MB | 3.8 MB |
| tray footprint idle / peak | 35 / 99 MB | 35 / 98 MB |
| WebKit content processes, paste open | 4 | 4 (panel, menu, paste, one more) |
| after closing paste, 30 s | — | 3 (observed; reported per LW6, not adjusted) |

- The 98 MB start-up peak is neither the pack (PK1) nor the lazy windows: it is Tauri/WebKit start-up in the main
  process and falls back within seconds. Not pursued this round.
- On Windows the start-up count drops from five webviews to two (paste is not shown there at start-up).
- LW4: `get_settings` does not report whether the localhost page is running; a rebuilt settings window shows it
  only after the next start/stop click (pre-existing; unchanged).
- Settings open/close was not driven on macOS (tray menu only); paste open/close was.
- Red on old: `round_r.rs` does not compile on cf3d5b4 (no `lazy`, no `window_def`, no release profile).

## (s) Release round: a versioned download, update checks, product wrap-up (registered 2026-12-02, before implementation; base: round (r))

Owner: "put an artifact on GitHub that others can download and run, with a version number; check the repo for
new versions and ask the user whether to update"; "close this version out as a product, and think about later
updates and other problems".

### Defaults chosen (owner may overrule)

1. A portable zip for Windows x64, no installer. Settings and cache stay in the user's AppData folder, so
   replacing the folder keeps them.
2. One version source: `[workspace.package] version`. The first public release is `0.1.0`, tag `appraiser-v0.1.0`
   (the prefix keeps the harness free to tag its own releases in the same repo).
3. The update check is on by default, can be switched off in settings, runs at start-up and then at most once
   per 24 h, plus a tray entry "check for updates".
4. On a newer version the app asks; "update" opens that release's page, where the user downloads the zip.
   "Skip this version" and "later" are offered. In-place download and swap is round (t), after the owner has run
   a released zip on Windows (Fable gate review: too much for one round while nothing has run there yet).
5. The exe is not code-signed (cost); the README says what SmartScreen shows and how to proceed.

### VR — version

- VR1. Every binary reports the workspace version (`--version`, tray "version" entry, settings footer, the
  User-Agent already does). A test pins that the tray and CLI print the same string as `Cargo.toml`.
- VR2. The release workflow refuses a tag whose version differs from `Cargo.toml` (`appraiser-v{version}`).
- VR3. `appraiser/CHANGELOG.md` (Traditional Chinese first, English below) with a `0.1.0` entry summarising
  phases 1–4.3 and rounds 1–5 and (r). The release notes are that entry.

### RL — release workflow (`.github/workflows/appraiser-release.yml`)

- RL1. Triggered only by pushing a tag `appraiser-v*` (and `workflow_dispatch` that builds without publishing).
  `permissions: contents: write` on the publishing job only; no third-party actions beyond the pinned
  `actions/checkout`; `gh release create` with the built-in token. No other secrets. The publish job has
  `if: github.event_name == 'push' && startsWith(github.ref, 'refs/tags/appraiser-v')` and fails unless the
  tagged commit is an ancestor of `origin/main`. The release is created with `--draft`; the owner publishes by
  hand. Checkout uses `persist-credentials: false`. A dispatch run uploads the zip only as a workflow artifact.
- RL2. windows-latest builds `appraiser-tray.exe` and `appraiser.exe` in release, runs the same fmt/clippy/test
  steps as CI first, and fails the release on any failure. `cargo build --release --locked`.
- RL3. The data pack is generated in the workflow from PathOfBuilding-PoE2 at a commit pinned in the workflow
  file (`601768bd105869618c3d6581b883e5d7aeec91b2`, the commit the local pack came from), cloned read-only. The
  datagen tests that were skipped in CI run here against that clone. PoB is cloned to
  `vendor/PathOfBuilding-PoE2` (the path the tests read), fetched by SHA; `git rev-parse HEAD` must equal the
  pin. The zip's `data/meta.json` `pob_commit` equals the pin and `schema_version` equals `SCHEMA_VERSION`; both
  are checked in the workflow.
- RL4. The zip `appraiser-{version}-windows-x64.zip` holds: the two exes, `data/` (the pack), `README.txt`
  (zh-TW then English: run, SmartScreen, WebView2 requirement, where settings live, how to uninstall, what the
  app connects to), `CHANGELOG.md`, `LICENSE`, `THIRD-PARTY-NOTICES.txt` (Path of Building's MIT notice for the
  pack; the Rust crates' names, versions and license identifiers from `cargo metadata`, followed by the full
  text of each distinct license, MIT and Apache-2.0 included). Nothing else: no PDB, no `.d` files. Release
  builds remap paths (`--remap-path-prefix` for workspace and cargo home) and the checkout fallback is compiled
  out of release builds. RL6 greps both exes and all text files for `D:\a\`, `C:\Users\`, `/Users/`,
  `/home/` and fails on a hit.
- RL5. `SHA256SUMS.txt` is published beside the zip; the release body is the CHANGELOG entry plus the hash.
- RL6. A script check in the workflow lists the zip and fails on any unexpected entry.

### UP — update check

- UP1. One endpoint: `https://api.github.com/repos/liyoclaw1242/poe2-harness/releases?per_page=20`, GET, the
  app's existing honest User-Agent, `Accept: application/vnd.github+json`, no token, no cookie. It goes through
  the existing transport and its limiter, and through `APPRAISER_NO_NETWORK` like everything else. Its own
  limiter key, response capped at 1 MB, 10 s timeout. Sends `If-None-Match` with the stored ETag; 304 means no
  change. 403/429 is a failed check with no retry, and the next attempt is not before
  `x-ratelimit-reset`/`retry-after`.
- UP2. A pure function picks the newest release whose tag is `appraiser-v{semver}`, not a draft, not a
  prerelease, greater than the running version, and that has both the zip asset for this platform and
  `SHA256SUMS.txt`. Malformed entries are skipped, never fatal (tolerant decoding as in round 2).
- UP3. When newer: the panel and the tray show "版本 X 可以更新" with three buttons: open the release page
  (`…/releases/tag/appraiser-v{semver}`, URL built from the parsed version, never from the response), skip this
  version, later. Skip is stored in settings; later hides it until the next check. Release notes (the body,
  text only, length-capped) can be expanded. A failed check is logged and shown nowhere else.
- UP4. Setting `update_check` (on/off) with a help line, and the tray entry "check for updates" that also
  reports "already up to date".
- UP5. The check runs at most once per 24 h unattended (timestamp in the cache folder); the tray entry may run
  it at once. The timestamp is written on every attempt, success or failure. The start-up check runs off the
  hotkey path, at least 30 s after start. The tray entry is limited to once per 60 s.
- UP6. The opener allows exactly `/liyoclaw1242/poe2-harness/releases` and `/releases/tag/appraiser-v{semver}`
  on github.com; a test rejects other github.com paths.

### PD — product wrap-up

- PD1. The settings page footer shows version, data pack date and PoB commit, and links to the release page
  and the issue page (existing opener rules).
- PD2. A missing WebView2 runtime is not detectable from inside the webview; README documents it with
  Microsoft's download page name (no link to anything else).
- PD3. A missing or mismatched data pack beside the exe shows the existing "no data pack" state with text that
  says "re-download the zip" when running from a release folder (no `cargo` hint there). A schema mismatch
  names both versions.
- PD4. Privacy: README lists the four hosts the app contacts (trade sites, poe.ninja, api.github.com and the
  GitHub download hosts) and that it never sends account data.
- PD5. Pack and app ship together only. A game patch gets a patch release with a new PoB pin; no separate pack
  download. Rollback: older zips stay on the releases page (README says so). Withdrawing a bad release means
  marking it prerelease, which UP2 ignores; a test pins this.

### Z — for the independent reviewer

- Z1. The diff touches only `appraiser/`, `.github/workflows/appraiser-release.yml`, the existing CI workflow
  (only if needed) and this document.
- Z2. The release workflow cannot publish from a branch push or a pull request; `contents: write` exists in
  one job only.
- Z3. NET: every new request path is behind the kill switch; tests use the mock.
- Z4. The update flow only opens a page built from the parsed version; it downloads nothing.
- Z5. A `workflow_dispatch` dry run is green before the first tag is pushed; the zip from that run is listed in
  the hand-off. The owner runs the dry-run zip on Windows from a fresh folder before the first tag.

Fable gate review 2026-12-02: CHANGES applied (split: UD moves to (t); RL1–RL4, UP1, UP3, UP5, UP6, PD3, PD5, Z5).

### Hand-off (round (s))

Built per gate (base e9bebc7; nothing committed, tagged or pushed):

- VR1. `appraiser_core::version` (strict `MAJOR.MINOR.PATCH`, tags `appraiser-v…`, zip names) from
  `CARGO_PKG_VERSION` (the workspace version). `appraiser-tray --version` prints `appraiser-tray 0.1.0`
  (before anything else starts), the CLI prints `appraiser 0.1.0` (clap); tray "version" entry and the
  settings footer use the same constant. Tests run both binaries and compare with `Cargo.toml`.
- VR2. `release/release.py tag-check` (workflow step in `publish`); tested with good and bad tags.
- VR3. `appraiser/CHANGELOG.md` 0.1.0, zh-TW then English inside the entry; `release.py notes` prints that entry,
  which is the release body (plus the hashes).
- RL1/RL2/RL3/RL5/Z2. `.github/workflows/appraiser-release.yml`: two jobs sharing their steps by YAML anchors —
  `build` (workflow_dispatch only, `contents: read`) and `publish` (tag push only, the exact `if:` of RL1,
  `contents: write`, ancestry check against `main`, `gh release create --draft`, token in that step only). Only
  the pinned `actions/checkout`, `persist-credentials: false`. PoB fetched by SHA into `vendor/PathOfBuilding-PoE2`,
  `rev-parse HEAD` compared with the pin; fmt, clippy, pack generation, the full test suite (no `--skip`),
  self-test, then release builds. Signing: a placeholder step runs only when `vars.SIGNING_ENABLED == 'true'`
  and then fails with "signing not configured"; otherwise a step logs "unsigned build"; `SHA256SUMS.txt` is made
  after it. A test pins this shape.
- RL4/RL6. `release.py assemble|check|notices|sums` (stdlib Python). The zip holds exactly the two exes, `data/`
  (5 files), `README.txt`, `CHANGELOG.md`, `LICENSE`, `PRIVACY.md` (added to the allowed set at the owner's
  request), `THIRD-PARTY-NOTICES.txt`. `check` fails on any other entry, unsafe names, `meta.json` off the pin or
  schema, and any of `D:\a\`, `C:\Users\`, `/Users/`, `/home/` (UTF-8 and UTF-16LE, Windows forms
  case-insensitive) in any entry. Notices: PoB's MIT notice, the 296 crates linked into the two binaries for
  `x86_64-pc-windows-msvc` (normal dependencies only, from `cargo metadata --offline`), then every distinct licence
  file text shipped by those crates with the crates using it (185 texts, ~690 KB; identifiers 0BSD, Apache-2.0,
  BSD-3-Clause, BSL-1.0, CC0-1.0, ISC, MIT, MIT-0, MPL-2.0, Unicode-3.0, Unlicense, Zlib); it fails if an
  identifier has no full text. Checkout fallback: `checkout_default_dir` and the tray's checkout path are
  `#[cfg(debug_assertions)]` (test pins it); RUSTFLAGS remaps workspace and cargo home.
- UP1. `appraiser_net::update::fetch_releases`: one GET of
  `/repos/liyoclaw1242/poe2-harness/releases?per_page=20` on `https://api.github.com` (or loopback in tests),
  honest UA, `Accept: application/vnd.github+json`, no token or cookie, `If-None-Match` with the stored ETag, key
  `api.github.com|releases` in the worker's shared limiter, 10 s per-request timeout and a 1 MB cap enforced while
  reading (`Transport::send_limited`, new default method; the real transport reads at most cap+1 bytes). 403/429:
  one failure, key blocked until `retry-after`, else `x-ratelimit-reset`, else 1 h; never retried. Sent by the
  worker through the counted, logged transport; under the kill switch like everything else.
- UP2/PD5. `pick_update`: array required, entries tolerant; tag `appraiser-v{X.Y.Z}` only, `draft` and `prerelease`
  exactly false, assets include the platform zip and `SHA256SUMS.txt`, greater than the running version.
- UP3. Panel (with or without an item) and settings show "版本 X 可以更新" with open page / skip / later and the
  notes (text only, 4000 characters, collapsed). The tray entry relabels to the same line and opens the settings
  window. Actions are closed tags (`act`: `update_open|update_skip|update_later`; `menu_action`: the same plus
  `check_updates`, `open_releases`, `open_issues`); the page URL is built from the parsed version. Skip is the
  setting `update_skip`; later hides until the next check. Failed checks: log only.
- UP4/UP5. Setting `update_check` (default on) with its help line and the privacy line beneath it; tray entry
  "檢查更新" (reports "已是最新版本"). Unattended: ≥30 s after start, ≤ once per 24 h, stamp
  `update-check.json` in the cache folder written on every attempt (also keeps ETag and the last list, read on a 304).
  Tray entry: once per 60 s. Unattended checks are on only in the binary (`ReleaseConfig::unattended`), so tests
  never send one by accident.
- UP6. Opener: github.com allows exactly `/issues/new`, `/releases`, `/releases/tag/appraiser-v{X.Y.Z}`.
- PD1. Settings footer: version, pack date, PoB commit; buttons check / all versions / report a problem (app only;
  the localhost page shows the line without buttons). Settings capability gains `allow-menu-action` (deliberate
  update of C4-3's table).
- PD2/PD4/PD5. `release/README.txt` (zh-TW then English; run, SmartScreen, WebView2 by Microsoft's product name, no
  links, folders, uninstall, hosts, rollback, links PRIVACY.md); `appraiser/PRIVACY.md` (per host what it receives,
  no account data/cookies/telemetry, local files, how to switch the check off).
- PD3. Release folder (release build, or `README.txt` beside the exe): missing/damaged pack → "re-download the
  zip"; schema mismatch names both versions (with the `cargo` command only in a checkout). The CLI also finds
  `data/` beside the exe when there is no checkout, with the same wording.
- `release/CHECKLIST.md` (zh-TW then English): dry run, fresh-folder Windows run, VirusTotal for both exes and
  false positives reported to the vendor (Defender through Microsoft's submission portal), tag, publish the draft.

Owner decisions recorded: stay unsigned for now (no CODE_SIGNING.md; the guarded placeholder stays); PRIVACY.md and
the settings privacy line kept as product practice. Windows version info: the tray's resource comes from
tauri-build (productName "appraiser", version from the workspace); the CLI has none and none was added (it would
need a resource-compiler build dependency) — reported, not fixed.

Deviations:
- No workflow artifact for the dry run: uploading one needs `actions/upload-artifact`, outside the "only the pinned
  checkout" rule, so the dispatch run shows the listing and hashes in its log only. Z5's "owner runs the dry-run
  zip" needs that action (owner decision) or a zip assembled locally with `release.py`.
- The tray is built with tauri's `custom-protocol` feature in the workflow (new crate feature, no new crate):
  without it tauri's dev context embeds the config folder path, which the RL6 check caught on the local build.
  Windows behaviour of a production context is untested until the dry run.
- A tray "check for updates" also shows a skipped version (the user asked); unattended checks honour the skip.
- PD3 "release folder" = release build or `README.txt` beside the exe.

Untested and why: the workflow itself (no runner locally; YAML anchors need GitHub's anchor support, which is
recent — the dry run will tell); Windows build, remapping on `D:\a\` paths, version resource and SmartScreen;
the real api.github.com (kill switch; all tests use the loopback mock).

Local zip (macOS arm64 release build standing in for the exes, `RUSTFLAGS` remapping as in the workflow, tray with
`custom-protocol`; `release.py check` passed; the tray's `--self-test` passed from the unpacked folder, and the CLI
read `data/` beside it and gave the re-download message with `data/` removed):

```
appraiser-0.1.0-macos-arm64-standin.zip:
     9141680  appraiser-0.1.0-macos-arm64-standin/appraiser-tray
     3799280  appraiser-0.1.0-macos-arm64-standin/appraiser
        6367  appraiser-0.1.0-macos-arm64-standin/README.txt
        3560  appraiser-0.1.0-macos-arm64-standin/CHANGELOG.md
        1069  appraiser-0.1.0-macos-arm64-standin/LICENSE
        4293  appraiser-0.1.0-macos-arm64-standin/PRIVACY.md
      693073  appraiser-0.1.0-macos-arm64-standin/THIRD-PARTY-NOTICES.txt
      568575  appraiser-0.1.0-macos-arm64-standin/data/bases.json
         128  appraiser-0.1.0-macos-arm64-standin/data/meta.json
     5065059  appraiser-0.1.0-macos-arm64-standin/data/mods.json
     1047137  appraiser-0.1.0-macos-arm64-standin/data/stats.json
      184267  appraiser-0.1.0-macos-arm64-standin/data/uniques.json
ok: 12 entries, meta pinned to 601768bd1058, schema 4, no build-machine paths
```

The same check failed the first build (no `custom-protocol`) on `/Users/` in the tray, which is how the deviation
above was found. Red on old: the new tests do not compile on e9bebc7 (no `version`, `update`, `ReleaseConfig`,
`send_limited`, `update_check`), and the workflow/release files do not exist there.

### Review and lead fixes (round (s), 2026-12-02)

- Fable review: PASS with Z5 open. Lead fixes after it: the notices check credits a licence text only to the
  identifier it recognisably is (marker phrases), and a crate passes when every AND identifier or one OR
  alternative has a text (the old check let an MIT file cover Apache-2.0; the new one first caught `dunce`'s
  MIT-0, which is an OR alternative); the zip-check test now also proves an extra entry, an unsafe name and
  each forbidden prefix fail; `gh release create --verify-tag`; `timeout-minutes: 60` on both jobs.
- Owner decision (Z5): no `actions/upload-artifact`. The dry run keeps no zip; the owner tests the zip of the
  draft release created by the tag, and deletes draft and tag if it fails. CHECKLIST.md reordered to match.
- Recommended to the owner, not done: a tag ruleset on `appraiser-v*` (the ancestry check lives in the tagged
  commit's own workflow).

## (t) In-place update (registered 2026-12-02; starts only after the owner has run a released zip on Windows)

- UD1. Download only from the asset's `browser_download_url`, host `github.com`, through a separate
  byte-streaming download path with manual redirects (at most 3 hops, each checked against `github.com`,
  `objects.githubusercontent.com`, `release-assets.githubusercontent.com`, https only, before it is followed),
  its own timeout (connect 10 s, total 5 min), and a 50 MB cap enforced while streaming. `SHA256SUMS.txt`
  follows the same rules. Saved under the cache folder.
- UD2. The SHA-256 must equal the zip's line in that release's `SHA256SUMS.txt`; otherwise the file is deleted
  and the user is told. (This protects against a broken download, not a compromised repository; README says so.)
- UD3. Extract to a staging folder beside the exe; entry names checked (no absolute paths, no `..`, only the
  RL4 set). No helper exe and no script (.bat or PowerShell). The running tray renames its own files to `*.old`
  (allowed on Windows; deleting is not), moves the new ones in, replaces `data/`, starts the new exe with
  `--after-update`, releases `tray.lock` and exits. With that flag the new instance waits up to 10 s for the lock
  instead of exiting as already running. `*.old` deletion is retried and tolerant. Any failure restores the old
  files and logs.
- UD5. Tests offline with the mock: host allow-list including redirects, hash mismatch, hostile zip entries, the
  swap plan as data (renames and moves in order, and the rollback).
- UD6. Before offering in-place update, a write probe in the exe folder; on failure (Program Files, read-only,
  a running `appraiser.exe`) the release page is opened instead.
- UD7. ZIP crate: `zip` with default features off and `deflate` only, passing `deny.toml`; uncompressed total
  capped at 100 MB.
- Z. Plan-as-data tests plus an owner Windows checklist: kill mid-swap, read-only folder, Defender on.
