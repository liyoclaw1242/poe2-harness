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

There is no GUI, no hotkey, no screen reading and no poe.ninja in phase 1.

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
appraiser leagues                     # league ids for --league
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
- Host: `https://www.pathofexile.com` only (the official trade2 API). The client refuses any
  other host or scheme before sending, on every request, and never follows redirects.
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
- Other 4xx answers are not retried; three of them within ten minutes stop the client, and that
  stop is kept in the cache folder (`invalid.json`) so it also holds for the next runs.
- Set `APPRAISER_HTTP_LOG=1` to print one line per request on standard error: method, path,
  status and the `X-Rate-Limit-*`, `Retry-After` and `cf-mitigated` headers. Bodies and other
  headers are never logged.
- On a Cloudflare challenge or block page the tool stops, does not retry and does not work around
  it, and prints the browser link so you can open the trade site in your browser instead.

## Data

The data pack (`data/generated/`) is generated locally from `vendor/PathOfBuilding-PoE2` and is
never committed. Game data belongs to Grinding Gear Games. Tests use a small hand-written mini pack
and synthetic item texts. See `NOTICE.md` for credits and licences.
