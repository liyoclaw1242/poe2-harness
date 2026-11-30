# appraiser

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
  rare and magic equipment only, through stat ids and category. Uniques, currency, gems and
  `--base` need an English name there and are refused. English text on tw is refused.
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
  response shape is confirmed live, but which side of an offer is paid and which received is
  unverified against live data (the one live check gave implausible 1:1 ratios with
  `--status any`), so the output labels exchange ratios as unverified.
- **Tiers** inferred from PoB's mod tables, labelled `inferred` (tier 1 = lowest; a stated tier
  from advanced copy is shown as stated and a disagreement is noted).
- **Unidentified uniques**: `appraiser candidates <item>` lists every unique on the base;
  `price --name <unique>` searches one of them by name.
- **Related items**: pricing a Calamity Fragment lists the other fragments of the set and the
  uniques its boss drops (derived from PoB's source lines).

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
`--tolerance 0..100` (percent below each rolled value, default 10), `--mods all|none|2,3,5`,
`--base`, `--listings 1..20` (default 10), `--json` (one JSON document on standard output),
`--data-dir DIR` (else `APPRAISER_DATA_DIR`, else `data/generated` of this checkout).
`appraiser parse --check-dir local/items` parses every `*.txt` in a folder and prints the
matched and unmatched line counts per file. `appraiser <command> --help` documents each command.

Exit codes: 0 success, 2 usage, 3 parse error, 4 network or rate-limit error, 5 Cloudflare
challenge or block.

## Network behaviour

- Only `price` and `leagues` use the network. `parse`, `query`, `link` and `price --dry-run`
  never do.
- Hosts: `https://www.pathofexile.com` and `https://pathofexile.tw` (the official trade2 API) and
  `https://poe.ninja`, nothing else. Each client reaches only its own host; every request is
  checked before it is sent, and redirects are never followed. Commands that only parse or build
  requests (`parse`, `query`, `link`, `price --dry-run`) make no request at all, and nothing is
  fetched at start-up.
- Requests are anonymous: no login, no OAuth, and no cookies are sent or stored (no cookie store
  exists). The tool never uses POESESSID or any other session id.
- Every request carries exactly the User-Agent `poe2-harness-appraiser/0.1.0` (the crate version follows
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
  adds the response's JSON key names (to depth 3, no values). Bodies and other headers are never
  logged.
- On a Cloudflare challenge or block page the tool stops, does not retry and does not work around
  it, and prints the browser link so you can open the trade site in your browser instead.

## Data

The data pack (`data/generated/`) is generated locally from `vendor/PathOfBuilding-PoE2` and is
never committed. Game data belongs to Grinding Gear Games. Tests use a small hand-written mini pack
and synthetic item texts. See `NOTICE.md` for credits and licences.
