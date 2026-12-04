# Appraiser: Windows smoke test in CI (registered 2026-12-04, before implementation)

Why: owner decision 2026-12-04. Three rounds of the spirit (0.3.0 draft and fixes) passed every macOS test and the
Windows compile, then failed on the owner's machine (spirit never drawn, hidden by its own toolkit state, hangs, a
deleted function caught only by the Windows compile). The window behaviour exists only on Windows, so it must be
exercised on Windows before a build reaches the owner. This does not replace the owner's in-game checks; it catches
"not drawn / not shown / hangs / wrong styles / steals focus" before them.

## Facts
- CI already runs `check (windows-latest)` (fmt, clippy, tests) in `.github/workflows/appraiser.yml`; the release
  workflow builds the zip on windows-latest. GitHub's windows-latest runners have a desktop session and the WebView2
  runtime installed.
- The spirit is shown only while PoE2 is in front (`game::classify` on the foreground window's process image and
  title). There is no game on a runner.
- Rules: tests never use the network; nothing private in the repository; no screen reading in the product outside
  one capture per manual key press.

## Behaviour
- A cargo feature `smoke` on `appraiser-app` (off by default, **never** enabled by the release workflow) adds a hidden
  `appraiser-tray --smoke <out-dir>` mode. With the feature off the flag does not exist (the release binary is
  unchanged; a test checks the release workflow's build line has no `smoke` feature).
- Smoke mode starts the real application with the real `WinPlatform` and real windows, except:
  - the foreground classification is overridden to "PoE2 in front" (one injected flag in the shell, set only by
    smoke mode), so the spirit shows without a game;
  - no network: the worker gets no HTTP client; the bubble is opened from embedded synthetic items through the same
    path the paste window uses (one item that waits for Search, one compare-free unique priced from an embedded
    poe.ninja fixture, one that produces an error state);
  - settings in a temporary settings folder under `<out-dir>` (never `%APPDATA%`).
- A scripted sequence runs on the timer thread with fixed waits, each step bounded (a step that does not complete in
  2 s fails the run as "hang at <step>"):
  1. startup → spirit shown at the default anchor; 2. bubble opened (item 1); 3. Details expanded; 4. Details
  collapsed; 5. bubble replaced (item 2); 6. error bubble (item 3); 7. Close; 8. foreground override set to "other
  program" for 2 polls → spirit hidden; 9. back → shown; 10. each of the five anchors; 11. Ctrl+F1-equivalent focus
  action and its restore (through the same code path as the hotkey, not a key press); 12. quit.
- After each step it records, from Win32 on the spirit's HWND: `IsWindowVisible`; extended style flags (expected:
  NOACTIVATE, TOPMOST, TOOLWINDOW present; APPWINDOW absent; LAYERED/TRANSPARENT absent unless the design says so);
  `GetWindowRect` vs the Rust layout (±2 px); the window region's bounding box vs the layout (`GetWindowRgnBox`);
  `GetForegroundWindow` is not the spirit (except during step 11) and focus returned after it; and the state-lock /
  timer heartbeat (the timer kept ticking: no hang).
- Pixels: before step 1 it captures the desktop area where the spirit will appear (BitBlt of the screen DC, smoke
  mode only, CI only); after steps 1, 2, 3 it captures the same area and checks (a) a sample of points inside the
  spirit's core differs from the desktop capture (the spirit is drawn), (b) points outside the region and inside the
  window rectangle equal the desktop capture within a small tolerance (transparent / not drawn), (c) no uniform
  opaque box around the window (border/shadow check on the rectangle's edge pixels). If the screen capture returns a
  uniform black image (no composition on the runner), pixel checks report "capture unavailable" and the job is marked
  with a warning annotation, not a pass; the style/visibility/geometry checks still gate.
- Output: `<out-dir>/smoke.json` (each step: checks, values, pass/fail, timings) and PNGs of the captures; exit code
  0 only if every gating check passed. Logs follow the normal log rules (no item text beyond the synthetic items).
- CI: a new job `smoke (windows-latest)` in `appraiser.yml` builds with `--features smoke` (release profile not
  required), runs `appraiser-tray --smoke out` with a 120 s timeout, uploads `out/` as an artifact on every run,
  and fails on a non-zero exit or timeout. The release workflow requires the smoke job of the same commit to have
  passed before it drafts a release (or runs the same step itself).

## Gates
- WS1. Feature isolation: `smoke` off → no `--smoke` flag, no screen-capture code compiled (cfg); the release workflow
  build line has no `smoke` feature (test reads the workflow file).
- WS2. The scripted sequence and its checks are pure Rust driven by a trait, unit-tested on macOS with the fake
  platform (step order, timeouts → "hang at <step>", JSON shape, pass/fail logic, the "capture unavailable" rule).
- WS3. Red on known-bad builds: the smoke run on Windows CI fails for (a) 0.3.0's raw-show/tao-hide bug, reproduced by
  a temporary local branch reverting the fix, and (b) a build with the DWM shadow left on (border check). Recorded in
  the commit message with the failing step; the temporary branches are not pushed (run via `workflow_dispatch` on a
  throwaway branch that is deleted after, or locally by the owner if the runner cannot).
- WS4. Green on HEAD after the round-4 fixes; artifact uploaded with smoke.json and PNGs.
- WS5. No network in smoke mode (the worker has no client; a test asserts it); temporary settings folder only.
- WS6. CI time: the smoke job finishes under 10 minutes; README "verification" section and CHANGELOG (developer note)
  updated.

## Out of scope
- Driving the real game, real hotkeys or real mouse clicks (no input is sent anywhere).
- Visual regression baselines (exact image comparison) — only drawn / not drawn / no box.
- macOS smoke runs.

## Open questions for review
- Whether GitHub's windows-latest desktop composes transparent layered/region windows so that BitBlt of the screen
  DC sees them; if not, pixel checks degrade to the warning described above.

## Review (Opus, 2026-12-04) — approve with edits; binding edits, which override the text above where they differ
1. **No artifacts** (owner decision Z5: only the pinned `actions/checkout`; no `upload-artifact`). `smoke.json` is
   printed to the job log; no PNGs; pixel statistics go into the JSON.
2. **Separate watchdog thread.** The sequence and its watchdog run on their own thread, using only Win32 calls that send
   no message (`IsWindowVisible`, `GetWindowRect`, `GetWindowRgnBox`, `GetWindowLongPtrW`; never `GetWindowTextW`). The
   timer bumps a heartbeat counter; on a hang the watchdog writes "hang at <step>" and `process::exit(1)`.
3. **Foreground override after the real call.** A `Platform` wrapper calls the inner `WinPlatform::front()` on every
   tick and only then rewrites the window classification to PoE2; `own` and `handle` stay real. Used only as a
   fallback (recorded `"foreground":"injected"`), see 4.
4. **Decoy game window.** The binary is copied to `<out>\PathOfExile_x64.exe` and started with `--smoke-decoy` (smoke
   feature only): a full-screen solid-colour window titled "Path of Exile 2". It exercises the real classification,
   gives step 11 a real foreground thread and the restore check a target, and is the known backdrop for pixel checks
   (one colour; replaces the "uniform black" heuristic). Smoke mode may set `SPI_SETFOREGROUNDLOCKTIMEOUT` to 0 on the
   runner.
5. **Poll with deadlines** (50 ms polls), not fixed waits: step 1 30 s (WebView2 first start, software rendering),
   others 3 s.
6. **"Drawn" gates**: the spirit page reports "painted" through the bridge after two animation frames; the WebView2
   child HWND exists and is visible; `DwmGetWindowAttribute(DWMWA_EXTENDED_FRAME_BOUNDS)` equals `GetWindowRect` (no
   frame/shadow offset). Pixel checks gate only when the backdrop check proves capture works. No PrintWindow /
   CapturePreview.
7. **0.3.0 failure coverage**: after every step `IsWindowVisible == frame.visible` (gating); tao's `is_visible()`
   recorded as a desync warning; a language switch while shown (tao `set_title`) and an anchor change while shown
   (`set_position`/`set_size`); resize-loop check (rect stable over 3 samples 250 ms apart, at most 1 "placed again"
   line per step); during step 11 the page sends a burst of bridge commands so the main thread competes for the lock.
8. **WS3 replaced by built-in faults**: `--smoke-fault {tao-flag, layered, hang}` (smoke only): a tao flag setter after
   show; WS_EX_LAYERED without layer attributes; the state lock held in `tick`. Every CI run checks each fault exits
   non-zero at its expected step. A shadow fault gates only once the frame-bounds/pixel check is shown to detect it.
9. **Release gating**: a `smoke` job in `appraiser-release.yml` (own `--target-dir`); `publish` `needs: smoke`. WS1's
   test asserts the release/zip steps contain no `smoke` token and no `--all-features`. No cross-workflow lookup.
10. **No-network claim narrowed**: "the app makes no request" — reuse `self_test`'s erroring transport factory, update
    check off, loopback local server allowed; WebView2's own traffic is outside the claim. WebView2 data folder, log
    and data pack (`testpack`, as `self_test` does) under `<out>`, never `%LOCALAPPDATA%`/`%APPDATA%`.
11. **Lint the feature**: the smoke job runs `cargo clippy -p appraiser-app --features smoke -- -D warnings` on Windows;
    on non-Windows the feature compiles to "not supported".
- Scope cuts: no poe.ninja fixture item (search-wait item, error item, Details expanded give the sizes); no PNGs;
  five anchors kept.
- Known gaps (stated, not gated): DPI (runners are 96 DPI), real-game fullscreen, click-through into the game. A
  deleted function is caught by `check (windows-latest)`; process rule: **no draft release before Windows CI and the
  smoke job are green**.
