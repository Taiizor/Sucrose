---
phase: 06-m5-macos
plan: 38
subsystem: ui
tags: [macos, wkwebview, objc2-web-kit, custom-scheme, web-wallpaper, youtube]

requires:
  - phase: 06-m5-macos
    provides: "06-31: the c_webkit_* keys of 06-PROBE.md and D-58 (go on with sucrose-wallpaper://); 06-34: the tone video fixture; 06-37: the engine test patterns"
provides:
  - "The shared web core on a second origin, sucrose-wallpaper://sucrose.wallpaper.engine/, beside the https one of CEF and WebView2"
  - "Crate sucrose-engine-webkit: a thread-safe handle and pump (tested on Windows) and the WKWebView host with its scheme handler (linted for both Apple targets, not yet run on macOS)"
  - "Test macos_page with the lines \"origin checks passed\" and \"call checks passed\""
affects: [06-39, 06-41, 06-48, 06-51]

actuals:
  tokens: 29100
  tasks: 2
  commits: 5
commits: 5
plan_head_before: 42ba9b6a1cdc3b3f8d7138468679989489377f03
plan_head_after: 98f37bf89dbd45c6fa72f405f91c6c224037be40

tech-stack:
  added: ["objc2-web-kit 0.3.2"]
  patterns:
    - "A WKURLSchemeTask is called only on the main thread, right after it was found in the list of waiting requests"
    - "A file is read on a queue of its own one piece at a time; the next piece is read only once the main thread handed over the one before"

key-files:
  created:
    - crates/sucrose-engine-webkit/Cargo.toml
    - crates/sucrose-engine-webkit/src/lib.rs
    - crates/sucrose-engine-webkit/src/engine.rs
    - crates/sucrose-engine-webkit/src/host.rs
    - crates/sucrose-engine-webkit/src/host/macos.rs
    - crates/sucrose-engine-webkit/tests/macos_page.rs
  modified:
    - Cargo.toml
    - Cargo.lock
    - crates/sucrose-engine-web/src/origin.rs
    - crates/sucrose-engine-web/src/serve.rs
    - crates/sucrose-engine-web/src/pages.rs
    - crates/sucrose-engine-web/tests/origin.rs
    - crates/sucrose-engine-web/tests/pages.rs
    - docs/ARCHITECTURE.md

key-decisions:
  - "YouTube route: simulated. 06-PROBE.md `c_webkit_youtube: macos-latest=scheme:error153+simulated:error150 macos-15=scheme:error153+simulated:error150 macos-15-intel=scheme:error153+simulated:error150 macos-26-intel=scheme:error153+simulated:error150`, so Sucrose's own YouTube page is loaded with loadSimulatedRequest under its https address (06-CONTEXT D-57 (4))"
  - "A reload of the YouTube page's https address is cancelled and the document loaded again, so nothing asks the network for sucrose.wallpaper.engine"
  - "The web view is transparent over the black surface until the first finished (or failed) load, at the latest 2 s after its content begins to arrive"
  - "The web view keeps nothing (non-persistent data store) until 06-39 brings the store with its identifier"

requirements-completed: []

coverage:
  - id: D1
    description: "The web core answers a second origin: addresses, escaping, every traversal refusal, the YouTube document; CEF and WebView2 call the same functions as before"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-web/tests/origin.rs#a_webkit_address_is_only_read_by_the_webkit_origin, a_webkit_page_address_is_escaped_like_the_https_one, a_refused_path_is_refused_on_both_origins"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-web/tests/pages.rs#a_webkit_youtube_address_carries_the_ids_on_the_scheme_origin, the_youtube_document_carries_its_ids_and_its_https_address"
        status: pass
    human_judgment: false
  - id: D2
    description: "The WebKit engine handle: queue, state, data pushes, property changes and input coalescing"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-engine-webkit (20 passed on Windows)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The WKWebView host and the macos_page test compile without warnings for both Apple targets"
    requirement: "MAC-02"
    verification:
      - kind: other
        ref: "cargo clippy -p sucrose-engine-webkit and -p sucrose-engine-web --all-targets --locked --target aarch64-apple-darwin and x86_64-apple-darwin -- -D warnings (rust container)"
        status: pass
    human_judgment: false
  - id: D4
    description: "A theme page loads in WKWebView through the scheme, plays a video by ranges and gets the calls in the order of the other engines"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "crates/sucrose-engine-webkit/tests/macos_page.rs -- --ignored (not run: needs a Mac)"
        status: unknown
    human_judgment: true
    rationale: "Runs only on a macOS runner; 06-41 adds the CI step and push 3 runs it"

duration: 33min
completed: 2026-12-25
status: complete
---

# Phase 6 Plan 38: A theme page in WKWebView Summary

**The web core now answers `sucrose-wallpaper://` beside its https origin, and the new crate `sucrose-engine-webkit` shows theme pages in WKWebView through it; the macOS half is linted for both Apple targets and has not run on a Mac.**

## Performance

- **Duration:** about 33 min
- **Started:** 2026-12-25T02:36:55Z
- **Completed:** 2026-12-25T03:10Z
- **Tasks:** 2
- **Files modified:** 19

## Accomplishments

- `origin::Origin`, `url_path_on`, `page_url_on`, `serve::plan_on`, `pages::{generated_url_on, prepare_on, youtube_document}`: one resolver, MIME table and reply planner for both origins.
- New crate with objc2-web-kit 0.3.2 (Cargo.lock 977 to 979 entries: that package and the crate). A WKURLSchemeHandler on the planner, the web view as a child of the surface's engine view, the navigation delegate, and a refusing stub on Windows and Linux.
- `WebKitEngine` and `WebKitPump` in the shape of the WebView2 engine for Web, Gif, Video, Url and YouTube. The renderer and the service do not use it yet (06-41).

## Task Commits

1. **Task 1: the page from the scheme end to end**
   - `7bb4c9e6` (test): failing tests for the WebKit origin
   - `839e21e4` (feat): the second origin of the web core
   - `ff173e14` (feat): the crate, the scheme handler, the web view, macos_page
2. **Task 2: the engine handle, its pump and every page type**
   - `7fb2db81` (test): failing tests for the handle and the YouTube document
   - `98f37bf8` (feat): engine, YouTube document, call checks

## What was run and what was only read

Run on this machine (Windows toolchain and the Linux container):
- `cargo test -p sucrose-engine-web` (213 passed, 0 failed) and `cargo test -p sucrose-engine-webkit` (20 passed; `macos_page: skipped, macOS only`).
- `cargo clippy --workspace --all-targets -- -D warnings` on Windows and natively on Linux, and clippy of both crates for aarch64- and x86_64-apple-darwin; `cargo fmt --all --check`.
- Both `<automated>` commands of the plan, again at the final state: exit 0.
- `cargo test --workspace` was not run by this executor (the orchestrator's gate).

Only linted and read, never run: everything in `host/macos.rs` and the macOS half of `tests/macos_page.rs`. No app, window or web view was started on this machine.

TDD: both `test` commits failed on assertions against compiling placeholders (first: the four new tests; second: the YouTube document test and 18 of the 20 crate tests, the two that passed being the BUILT test and the volume cap, which the default state already meets). The RED classifier of GSD has no libtest adapter, so this was judged from the output. The macOS host has no RED step: its test runs only on a Mac.

## Precondition of Task 1

`c_webkit_origin` is `ok` on all four images and `c_webkit_storage` `kept` on all four; `c_webkit_themes` is under 4of6 on three images (stop A), which 06-CONTEXT D-58 answers: go on with the custom scheme. `c_webkit_range` is `ranged` everywhere, so Task 2 had no reason to stop.

## Neo Matrix-1 and `SucroseAudioData`

Not a WebKit difference, as far as the code says. Read in the bundled copy of the theme (`src/Bundle/Sucrose.Bundle/Showcase/Neo Matrix-1/js/index.js`; the store copy was not fetched and nothing was run on Windows):
- The theme defines `window.SucroseAudioData` only when `navigator.userAgent` starts with `Sucrose` (the legacy default user agent does). Otherwise it draws its own settings panel and fetches `project.json`, which explains the other two lines of the probe (the 404 and the rejection).
- The probe used WebKit's own user agent and ran the `SystemAudio` template at load time with a sample. The engines (`js.rs`) never run that template at load: it runs only on a data push that has an Audio snapshot.
- On Windows the web engines get `General.UserAgent` from the service. WKWebView gets it with 06-39's `customUserAgent`; until then the theme behaves as in the probe.

## Decisions Made

See `key-decisions`. No entry of docs/DECISIONS.md was added (06-41 writes the WKWebView entry); no number was taken.

## Deviations from Plan

**1. [Rule 2 - Missing critical] No unnamed lasting data store**
- **Task:** 1
- **Issue:** a default configuration would keep page data in a store 06-39 replaces, orphaning it under `~/Library/WebKit`.
- **Fix:** `nonPersistentDataStore` until 06-39. **Commit:** `ff173e14`

**2. [Rule 2 - Missing critical] A reload of the simulated page would have gone to the network**
- **Task:** 2
- **Issue:** the YouTube page's own `location.reload` (player error 5), and WebKit's reload after its content process ends, ask for `https://sucrose.wallpaper.engine/`, where nothing of Sucrose answers (T-06-81).
- **Fix:** the navigation policy cancels such a load and loads the document again, at most 3 times without a finished load in between. Not tried on a Mac. **Commit:** `98f37bf8`

**3. [Rule 3 - Blocking] Two features the plan's list lacks**
- **Task:** 1
- **Fix:** `dispatch2/objc2` (for `MainThreadBound`) and `objc2-web-kit/objc2-core-foundation` (for `initWithFrame:configuration:`). No new package. **Commit:** `ff173e14`

**4. Files beyond `files_modified`**
- `docs/ARCHITECTURE.md` (the crate, the second origin, the YouTube exception) and comments in `args.rs`, `lib.rs`, `page.rs`, `pause.rs`, `youtube.rs` of the web core that said "both engines".

**Total deviations:** 3 auto-fixed (2 missing critical, 1 blocking), 1 documentation addition. **Impact:** no scope change.

## Issues Encountered

None that stayed open. Two compile errors of the macOS code were found and fixed with the container lint before the commits.

## Known Stubs

All intentional; none keeps this plan from its goal, and the renderer does not start the engine before 06-41.

| Where | What it does not do yet | Plan |
|---|---|---|
| `host/macos.rs` `Host::send_input` | nothing: no input reaches a page on macOS | Round D (as with CEF) |
| `host/macos.rs` `Host::hold` / `release` | only hides and shows the view; no media suspend, no two-frame wait, `held_frame_above` still false | 06-39 |
| `engine.rs` | no page mute (`set_page_mute` answers Unsupported); a volume change does not reach documents loaded after it | 06-39 |
| `host/macos.rs` | no user agent, developer mode, certificate option, lasting store, crash rule | 06-39 |
| `host/macos.rs` | no UI delegate: camera and microphone requests would raise macOS's own question; downloads and other schemes are not refused | 06-39 |

## Names later plans rely on

New, none renamed:
- `sucrose_engine_web::origin::{Origin, WEBKIT_ORIGIN, WEBKIT_SCHEME, url_path_on, page_url_on}`, `serve::plan_on`, `pages::{generated_url_on, prepare_on, youtube_document, YouTubeDocument}`.
- `sucrose_engine_webkit::{BUILT, engine::{start, WebKitEngine, WebKitPump}, host::{Host, HostStart, HostError, Page, LoadedHook, PageCallsHook}}`; engine name `"WebKit"`.
- `HostStart` fields: `roots`, `page`, `page_calls`, `on_loaded`, `document_start_script`, `page_volume_shim`. `Host`: `start`, `execute_script`, `fit`, `hold`, `release`, `send_input`, `close`.
- In `host/macos.rs`, `Delegate::load(web_view)` loads the wallpaper's page from its start. **06-39's crash rule must call it, not `reload`.** Without `webViewWebContentProcessDidTerminate` WebKit reloads by itself today.
- Test `macos_page`: `origin_checks`, `call_checks`, the helpers `desktop`, `wait_for`, `web_view_of`, `Scratch`, `Log`; `WATCHDOG` 180 s, `LIMIT` 40 s per wait.
- **The root `Cargo.toml` has no `sucrose-engine-webkit` entry in `[workspace.dependencies]`** (cargo warns about an unused one). 06-41 adds it when `apps/sucrose` uses the crate.
- The test `a_heavy_pause_follows_the_light_one_and_the_resume_comes_last_in_the_queue`, which 06-39 lists, already exists in `engine.rs`.

## User Setup Required

None.

## Next

Not proven yet, and what will prove it (push 3, the CI step of 06-41):
- A page loads through the scheme, its location, modules, WebAssembly, traversal refusals and ranged video: `macos_page: origin checks passed`.
- The order of the calls, a data push and a property change in a real page: `macos_page: call checks passed`.
- Two waits with a loop of their own in one process, and the video's range requests in the log: the same run prints the address, the title and the request lines.
- No runner line of this plan shows: the YouTube document and its reload rule (06-41's YouTube test reaches the load, not the reload), black before the first paint, and the wake of the handle through the loop (the test calls `on_wake` itself; 06-41's renderer run uses the wake).
- WebGL in WKWebView and YouTube playing stay real-Mac rows.

MAC-02 stays out of `requirements-completed`: only 06-51 decides it.

## Self-Check: PASSED

The six created files exist and the five task commits are ancestors of HEAD.
