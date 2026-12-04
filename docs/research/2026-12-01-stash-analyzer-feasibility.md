# Stash / character analyzer: feasibility study (2026-12-01)

Question: should this project add a "character/stash analyzer" that values a player's stash and tracks wealth over
time? This is research only. Nothing was implemented, no account was created, no login or OAuth flow was run, and no
binary was downloaded.

**Owner decision 2026-12-04: not building it for now.** This document is kept as the record of why and of what a
compliant version would look like if the question comes back.

## Summary

- **A stash tracker built on GGG's official API cannot be made for PoE2 today, by anyone.** GGG's API reference marks
  Account Stashes, Guild Stashes and Public Stashes as "PoE1 only". For PoE2 the documented account data is the
  character endpoints (equipment, inventory, passives) and nothing about the stash.
- **GGG is not registering new OAuth applications.** The developer docs say "We are currently unable to process new
  applications."
- **What remains for PoE2 is what the appraiser already does: read what the player shows it, one key press at a
  time.** A session id route is ruled out by our own rules.
- **If ever wanted:** the smallest useful form is a *tab tally* inside the appraiser: one hotkey press reads one open
  special stash tab (currency, essences, runes and the like), prices the stacks with the poe.ninja exchange data the
  appraiser already fetches, and keeps a local history. It values the liquid part of a stash only; rare gear cannot
  be valued in bulk by any honest method.

## Method and limits

- Read on 2026-12-01: GGG's developer docs (overview, authorization, API reference, changelog) and an archived 2024
  copy of the overview; the vendored Path of Building PoE2 source in `vendor/`.
- Not read: `poe.ninja/docs/api` returned HTTP 403 to a plain client and was not
  retried or worked around.
- Not probed: undocumented GGG endpoints (for example the legacy `character-window` routes). GGG's docs say that
  reverse-engineering endpoints outside the documentation is against the Terms of Use, so statements about those
  routes are not used here.

## 1. What GGG requires of an OAuth client

Sources: <https://www.pathofexile.com/developer/docs>, <https://www.pathofexile.com/developer/docs/authorization>,
<https://www.pathofexile.com/developer/docs/reference>.

- **Registration.** Applications are registered by GGG by hand. The current text is: "We are currently unable to
  process new applications." An archived copy from May 2024
  (<http://web.archive.org/web/20240519194441/http://www.pathofexile.com/developer/docs>) still described the old
  process: an email request stating the account name, application name, client type, grant types, each scope with a
  reason, and the redirect URI, handled at GGG's discretion and at low priority.
- **Confidential clients** have a server that keeps a secret. Any grant type; redirect URI must be HTTPS on a
  registered domain (no localhost, no IP address); access tokens last 28 days and refresh tokens 90 days; usually
  their own rate limits.
- **Public clients** (desktop apps). Authorization Code with PKCE only; a local redirect URI such as
  `http://127.0.0.1:8080/callback`; no `service:*` scopes; access tokens last 10 hours and refresh tokens 7 days;
  **one rate-limit pool shared by all public clients**; and GGG shows the user a warning that the request cannot be
  verified as authentic.
- **Executables.** "While not encouraged, these are permitted. They must use a public OAuth client if interacting
  with our APIs." Websites are the preferred form.
- **Guidelines.** No credentials in code or in a distributed binary; one product per registered application;
  User-Agent in the form `OAuth {clientId}/{version} (contact: {contact})`; the not-affiliated notice; rate-limit
  headers (`X-Rate-Limit-*`, `Retry-After`) must be parsed and obeyed, and limits change without notice; too many
  4xx responses in a short time get the application restricted.
- **Only documented resources.** "Requests for access to any other internal website APIs or in-game resources will
  be denied", and reverse-engineering undocumented endpoints is against the Terms of Use (section 7i).
- **Overlay and macro rules** (the ones the appraiser already follows): screen or clipboard may be read "once per
  manual key press" and only with the user aware of it; a macro is invoked manually and performs one action on the
  game.

## 2. PoE2 coverage of the official API

From the API reference, which states: "There are currently limited APIs that return PoE2 game information."

| Endpoint | Scope | PoE2 |
|---|---|---|
| `GET /character[/<realm>]`, `GET /character[/<realm>]/<name>` | `account:characters` | **Yes** (`realm` may be `poe2`): equipment, inventory, passives |
| `GET /account/leagues[/<realm>]` | `account:leagues` | Yes by the endpoint text (the section heading in the index says PoE1 only; the two disagree) |
| `GET /stash[/<realm>]/<league>` and by id | `account:stashes` | **No.** "Account Stashes (PoE1 only)"; realm is PoE1 PC, `xbox` or `sony` |
| `GET /guild[/<realm>]/stash/…` | `account:guild:stashes` | No (PoE1 only) |
| `GET /league-account…` | `account:league_accounts` | No (PoE1 only) |
| `GET /public-stash-tabs[/<realm>]` | `service:psapi` | No (PoE1 only; guest access was removed in 2022) |
| `GET /league`, ladders | `service:leagues…` | Yes; PoE2 ladders hold the top 1000 only |
| Currency Exchange (`web.poecdn.com/api/currency-exchange[/<realm>]`) | none, public | **Yes**: hourly aggregate trade history per currency pair |

Path of Building PoE2 confirms the picture from the client side: `vendor/PathOfBuilding-PoE2/src/Classes/PoEAPI.lua`
imports characters through OAuth as the registered public client `pob` (PKCE, a localhost redirect, scopes
`account:profile`, `account:leagues`, `account:characters`, and `account:trade`, the last of which is not in the
public scope list) and calls only `/character/poe2` and `/character/poe2/<name>`. It has no anonymous import path
for PoE2.

## 3. Feasibility under our rules

Standing rules, for reference: (1) no handling of POESESSID or OAuth tokens and no login automation; (2) no
poe.ninja internal APIs, with the appraiser's exception for the public economy endpoints and the anonymous trade2
API; (3) no timer-driven screen reading; (4) nothing private in the public repository.

### (a) Official OAuth, done properly

The design: a GGG-registered public client; the user logs in in their own browser; the app receives the code on a
`127.0.0.1` redirect, exchanges it with PKCE, and keeps the token only on the user's machine.

- **Blocked twice for our purpose.** GGG is not accepting new applications, and even a registered client gets no
  PoE2 stash data because the endpoint does not exist. With `account:characters` it would get PoE2 equipment and
  inventory only.
- **Does it violate rule 1?** Read literally, rule 1 is about the assistant: it must not enter or store a session id
  or token, and must not automate a login. In this design the assistant never sees a token: the user's browser does
  the login and the shipped program stores the token locally. So the rule as written is not broken by the design
  itself. Two things still are in tension with it:
  - the appraiser's own recorded owner decision is stricter: "Anonymous only (no POESESSID, login or OAuth)". Option
    (a) reverses that decision for the product, not just for the assistant;
  - development and testing need a real login at some point. The assistant could only work against mock servers;
    every live check would be done by the owner by hand, and no token may ever appear in a log, fixture or commit.
  **This is an owner decision.** Our default reading: keep "anonymous only".
- Other costs if it ever became possible: a public client shares its rate-limit pool with every other public client
  (PoB included); the consent screen carries GGG's "cannot verify" warning; tokens last 10 hours and refresh tokens
  7 days, so the user logs in again weekly; token storage needs the OS credential store; the User-Agent would have
  to carry a contact address, which the owner has so far declined to send to outside services.
- Borrowing another application's `client_id` (for example PoB's) is not an option: one product per registered
  application, and it would misrepresent who is asking.
- Effort: medium for the code (PKCE, loopback listener, token store, client, mocks), but the calendar time is
  unbounded because registration is closed.
- For PoE1 this option would give a full stash tracker. PoE1 is phase 7 of the appraiser at the earliest,
  so there is no reason to decide it now.

### (b) No-auth paths: what the player can hand us

| Path | PoE2 today | Notes |
|---|---|---|
| Ctrl+C / Ctrl+Alt+C on one item | **Works.** | Already the appraiser's input. One item per key press, includes the stack size. |
| PoB import, then a PoB code or XML | **Works for characters.** | PoB logs in with its own registered client; our tools never see a token. The harness already accepts the resulting code, file, `pobb.in` link or `poe.ninja/poe2/pob` link. Contains equipped items, jewels, flasks and charms. No stash, no inventory. |
| In-game Build Planner `.build` file | Format is documented (PoE2 only) | A build plan, not an inventory. No wealth data. |
| Legacy `character-window` routes for public profiles | Not available to us | Undocumented, so off limits under GGG's terms. PoB uses them for PoE1 only; PoB PoE2 does not. Not probed. |
| poe.ninja character pages | Exists for ladder characters | The data behind those pages is poe.ninja's builds API, which rule 2 forbids. Only a PoB link the user shares is usable, which is the row above. |
| Public stash tab stream | Not available | PoE1 only, and needs a confidential client with `service:psapi`. |
| Any stash export from the game or the website | None found | There is no documented export of a PoE2 stash. |

Conclusion: without authentication, a PoE2 **character's equipped gear** can reach us (through PoB), and **stash
contents** can reach us only through the screen or the clipboard.

- Pros: no credentials, no new policy surface, works on both realms as far as the input goes.
- Cons: equipped gear is mostly rare items, which are the hardest thing to price (see d). A full-gear valuation
  means one trade search and one fetch per item, around a dozen request pairs, each of which must be a user action
  under the appraiser's rules, and the result is an asking-price estimate with wide error bars.
- Effort: medium. PoB's item text is close to, but not the same as, the game's copy format, so the parser needs a
  second input dialect.

### (c) Hotkey-driven per-tab valuation in the appraiser

One key press captures the game window once, finds the open stash tab, reads the stack count in each slot, and
multiplies by the poe.ninja exchange price. This is the appraiser design's feature 7 (PoE1 fragment-tab value) moved
to PoE2.

- **Policy.** One capture per manual key press is what GGG's overlay rule allows, and it is not timer-driven, so
  rule 3 holds. The appraiser design already requires a test proving that no capture happens without a trigger.
  It must not move the mouse, hover items or send Ctrl+C in a loop, and it must not queue trade searches from what
  it reads (the design's R2 already says a trade lookup needs a second explicit action).
- **What it can value.** Special tabs with fixed slots and stackable contents: currency, fragments, essences, runes
  and soul cores, breach, delirium, ritual, expedition, abyss. That is the liquid part of a stash, and for many
  players most of its tradeable value outside their gear.
- **What it cannot value.** Normal and quad tabs of rare or magic gear, waystones, relics, most gems. A unique could
  only be recognised with an extra Ctrl+C per item, which is the existing price check.
- **History.** Each tab's last result is stored locally (user data folder, never the repository), which gives a
  per-tab breakdown, a stash total, and a net-worth line over time made of the user's own presses. There is no
  background refresh: a tab is as fresh as the last time the user pressed the key on it.
- Pros: compliant; no credentials; reuses the poe.ninja client, cache, overlay and (planned) capture and OCR code;
  the only route that gives PoE2 stash value at all.
- Cons: Windows only and testable only by the owner in the game; slot maps per tab type and per patch; digit
  recognition errors on small stack numbers at low resolutions; client-language differences; the value is partial
  by construction and must say so. International realm only (see d).
- Effort: large. Slot maps for about nine tab types, panel detection across resolutions, digit reading, a snapshot
  store, panel UI, and a manual checklist per resolution. It sits naturally in phase 6.
- A much smaller first step with zero new policy surface: a **session tally**. Every stackable the user price-checks
  with the existing hotkey can be added to a running list (name, stack, value, time), with a total and an export.
  Effort: small. It is tedious for a whole stash, but it proves the store, the totals and the panel before any OCR
  exists.

### (d) Pricing source and its limits

The appraiser already uses poe.ninja's PoE2 exchange overview (currency-like stackables: rate, volume, 7-day trend)
and item overview (uniques by name), cached for 30 minutes and fetched per category.

- **Coverage.** Good for stackables. Uniques are priced by name and base only, so roll quality, corruption, sockets
  and variants are ignored. Rare and magic gear has no index price at all.
- **Realm.** poe.ninja covers the international realm only. On the Taiwan realm a tab valuation would need one bulk
  exchange request per currency type, which is too many requests for one key press. Default: international only.
- **League.** A league must exist on poe.ninja; in the first hours of a league there are no prices.
- **Confidence.** Low-volume lines are unreliable and should carry the appraiser's existing low-confidence label and
  be left out of headline totals, or shown separately.
- **Meaning.** An index price is neither a sale price nor a liquidation value. Totals should be shown in one
  currency with the rate and its time, and described as an estimate.
- **Request budget.** A whole-tab valuation needs every exchange category the tab can hold, a handful of requests
  at 300 ms spacing, usually served from cache. That stays inside the current limits. Valuing rares through the
  trade API instead would cost two rate-limited requests per item and must stay a per-item user action.
- GGG's public Currency Exchange endpoint supports PoE2 and is documented and anonymous. It is an hourly history of
  aggregate trades, not a current price list, so it is a possible cross-check or fallback, not a replacement.

### Options side by side

| Option | PoE2 stash | PoE2 character | Policy | Privacy | Effort | Verdict |
|---|---|---|---|---|---|---|
| (a) OAuth public client | No (no endpoint) | Yes, if registered | Allowed by GGG; registration closed; reverses "anonymous only" | Token on the user's disk | Medium, blocked | Not now |
| (b) PoB export | No | Equipped gear | Clean | Clean | Medium | Optional, later |
| (b) Ctrl+C per item | One item per press | One item per press | Clean | Clean | Exists | Basis for the tally |
| (c) Session tally | Items the user checks | n/a | Clean | Local file | Small | First step |
| (c) One-press tab read | Special tabs | n/a | Clean if one capture per press and no input automation | Local file | Large | The MVP, in phase 6 |
| POESESSID routes | Yes | Yes | Against rule 1; undocumented endpoints | Full account access | n/a | Never |

## 4. Product fit

### Where it would live

In **`appraiser/`**. The valuation, snapshot store and totals belong in `appraiser-core` (platform-neutral, tested
with synthetic data), capture and OCR in `appraiser-win`, the panel in `appraiser-app`, and a text interface in
`appraiser-cli`. It needs the item parser, poe.ninja client, cache, rate limiter, hotkeys and overlay that exist
only there.

Not in the Python harness: the harness is about builds computed by PoB, its stated data policy is that it only
produces trade links and never fetches listings, and its product spine up to 1.0 (2026-12-11) has no wealth
feature. A separate component would duplicate the appraiser's network and pricing code for no gain.

### A minimal useful version

1. **Session tally** (small): add a price-checked stackable to a running list; show the list, the total in exalted
   and divine, and the price time; export as CSV or JSON; clear on request. Works from the existing hotkey and from
   the CLI paste path.
2. **Tab read** (phase 6): one hotkey reads the open special tab from one screenshot; the panel shows each
   recognised stack with its value, anything it could not read, and the tab total; the result replaces that tab's
   previous snapshot.
3. **History** (with 2): per-tab last values, a stash total, and a simple value-over-time list built only from the
   user's own readings, stored in the user data folder with a "delete all" control.
4. Optional, later: **equipped-gear estimate from a PoB export**, one user-triggered search per item, with the
   uniques priced from poe.ninja and the rares shown as ranges with listing counts.

Every total is labelled as partial ("special tabs read so far") and as an estimate.

### What it should not do

- No OAuth, no POESESSID, no login of any kind, and no borrowing of another tool's client id.
- No server, accounts, groups, leaderboards or uploads. Snapshots never leave the machine and never enter the
  repository; fixtures stay synthetic.
- No timers, no background refresh, no reading the screen when a tab changes. One press, one capture.
- No mouse movement, hovering or looped Ctrl+C to walk a tab.
- No automatic trade searches from a tab reading, and no bulk pricing of rares.
- No "currency per hour" claims beyond the difference between two readings the user took.
- No bulk-trade board, carry listings or strategy marketplace; community features are outside this project.
- No poe.ninja builds or profile data, and no undocumented GGG endpoints.

## Owner decisions

- 2026-12-04: **not building** a stash analyzer for now (neither the session tally nor the tab read). Revisit after
  the spirit and the Remnant reward-list reading, which would share the capture and OCR code.
- Standing defaults if revisited: keep the appraiser's "anonymous only" decision (no OAuth, no session id); local
  history only, with a delete control; international realm only (poe.ninja has no Taiwan-realm prices); no gear
  estimate from a PoB export.

## Sources

- GGG developer docs: <https://www.pathofexile.com/developer/docs> (policy, registration, guidelines, rate limits),
  <https://www.pathofexile.com/developer/docs/authorization> (client types, scopes, PKCE),
  <https://www.pathofexile.com/developer/docs/reference> (endpoints and PoE1/PoE2 labels),
  <https://www.pathofexile.com/developer/docs/changelog>.
- Archived registration text: <http://web.archive.org/web/20240519194441/http://www.pathofexile.com/developer/docs>.
- Path of Building PoE2, `src/Classes/PoEAPI.lua` (vendored checkout of
  <https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2>).
- This repository: `README.md`, `docs/research/2026-12-01-appraiser-design.md`.

This document is not affiliated with or endorsed by Grinding Gear Games or poe.ninja.
