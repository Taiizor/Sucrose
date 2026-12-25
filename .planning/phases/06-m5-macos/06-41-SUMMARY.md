---
phase: 06-m5-macos
plan: 41
subsystem: infra
tags: [macos, wkwebview, webkit, engine-tests, app-transport-security, github-actions, youtube, portal]

requires:
  - phase: 06-m5-macos
    provides: "06-37: CEF on macOS and macos_engines.rs; 06-38 and 06-39: the sucrose-engine-webkit crate and macos_page; 06-40: the Portal's words for a Mac's web engines"
provides:
  - "WKWebView in the macOS service and renderer: the stored engine WebViewLive plays Web, Gif, Video, Url and YouTube themes"
  - "Sucrose.app loads http addresses in web content only"
  - "Nine WKWebView tests in apps/sucrose/tests/macos_engines.rs and the CI step 'macOS page test (Round C)'"
  - "Runner record of run 51744907037: FEATURES, MEASUREMENTS, ARCHITECTURE, D-084, 06-REAL-MAC RM-74 to RM-81"
affects: [06-42, 06-43, 06-46, 06-47, 06-48, 06-50, 06-51]

actuals:
  tokens: 101000
  tasks: 3
  commits: 18
commits: 18
plan_head_before: 7757d9180493928a0ab892aa3b885a7ebf3c6b53
plan_head_after: a2466f9f54b0889eaddfd3dd8d6d26b6b35f6207

tech-stack:
  added: []
  patterns:
    - "A web engine without a developer port is proven by what its page draws, what it posts to the test's server and the renderer's log"
    - "A test that pictures a part of the Portal below the window's edge scrolls with posted events from macos_fixture, which refuses without CI=true"

key-files:
  created: []
  modified:
    - apps/sucrose/src/engines.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/render/audio.rs
    - xtask/src/app_bundle.rs
    - apps/sucrose/tests/macos_engines.rs
    - crates/sucrose-platform/examples/macos_fixture.rs
    - .github/workflows/rust.yml
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
    - docs/MEASUREMENTS.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md
    - .planning/phases/06-m5-macos/deferred-items.md

key-decisions:
  - "D-084: WKWebView on macOS: a custom scheme, a store per data folder, mute inside the page (with a dated addendum after the run)"
  - "A YouTube picture counts 'one colour' within 40 per channel: the bot check lies on a gradient, so the plan's rule would have failed every leg"
  - "The Portal picture of the Web Engine Settings group is scrolled 1760 points (2080 passed the WKWebView row in the counting run)"

requirements-completed: []

coverage:
  - id: D1
    description: "The macOS service reports WKWebView ready with the system's version and the renderer plays WebViewLive with it"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/engines.rs#the_os_web_view_of_macos_is_ready_with_the_system_version"
        status: pass
      - kind: e2e
        ref: "CI run 51744907037: wkwebview_is_reported_ready_and_plays_a_web_theme passed on three images"
        status: pass
    human_judgment: false
  - id: D2
    description: "Web, Gif, Url and H.264 Video themes play in WKWebView through the service, and Sucrose.app loads an http address"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "xtask/src/app_bundle.rs#only_web_content_may_load_http"
        status: pass
      - kind: e2e
        ref: "CI run 51744907037: wkwebview_plays_every_type_it_supports and the_app_opens_an_http_address_in_wkwebview passed on three images"
        status: pass
    human_judgment: false
  - id: D3
    description: "CEF missing: a Web theme plays in WKWebView for this run, the setting stays and the Portal is told"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "CI run 51744907037: a_missing_cef_falls_back_to_wkwebview_for_this_run passed on three images"
        status: pass
    human_judgment: false
  - id: D4
    description: "WKWebView draws at 2x, shows its part of a Span and runs twice with one lasting and one empty store"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "CI run 51744907037: the two full-set tests passed on macos-latest and macos-15-intel; not tested on macos-26-intel (short set)"
        status: pass
    human_judgment: false
  - id: D5
    description: "A killed WKWebView renderer leaves no WebKit process; no audio level thread or 'not available' line where the page carries the volume"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/render/audio.rs#without_session_volumes_a_page_that_applies_its_level_starts_no_worker"
        status: pass
      - kind: e2e
        ref: "CI run 51744907037: a_killed_wkwebview_renderer_leaves_no_process and the two web theme tests passed on three images"
        status: pass
    human_judgment: false
  - id: D6
    description: "A YouTube theme in WKWebView"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "CI run 51744907037: wkwebview_plays_a_youtube_theme: page and player load, YouTube shows its bot check (real Mac only: youtube error 0)"
        status: unknown
    human_judgment: true
    rationale: "Real Mac only (RM-66, RM-77); the page cannot hide YouTube's own controls in WKWebView"
  - id: D7
    description: "The Portal's Wallpaper page shows WKWebView, its note and the disabled SmartScreen row, as pictures (evidence V5)"
    requirement: "MAC-02"
    verification:
      - kind: automated_ui
        ref: "CI run 51744907037: portal-wallpaper-1.png and -2.png show WKWebView in the engine selects and the disabled SmartScreen row; the WKWebView row with its note is in neither"
        status: fail
    human_judgment: true
    rationale: "The scroll distance is fixed in 6e21d26d and has not run; the maintainer looks at the pictures of the next macOS run"
  - id: D8
    description: "The maintainer looks at the pictures of this round, and an http panel in the local network raises macOS's question"
    verification: []
    human_judgment: true
    rationale: "Backstop truths of the plan (06-CONTEXT D-01, D-18; RM-76)"

duration: 3h 36min
completed: 2026-12-25
status: complete
---

# Phase 6 Plan 41: WKWebView through the service Summary

**WKWebView plays Web, Gif, Video and Url themes from the macOS service on all three hosted Macs and takes over when CEF is missing (CI run 51744907037, all ten jobs green); YouTube loads and answers with its bot check, and one of the Portal pictures missed the WKWebView row.**

## Performance

- **Duration:** about 3 h 36 min of wall time (2026-12-25 04:39Z to 08:15Z), the review, the fixer and two CI runs included
- **Tasks:** 3
- **Commits:** 18 from 7757d918: 5 of this executor, 13 of the fixer

## Accomplishments

- The service reports WKWebView ready with the macOS version, the renderer plays it, and a page's volume is set in the page without an audio level thread.
- `Sucrose.app` allows http for web content only.
- Nine WKWebView tests; the CEF tests share their bodies where the proof is the same.
- The record of the run is in FEATURES, MEASUREMENTS, ARCHITECTURE, a D-084 addendum, 06-REAL-MAC (RM-74 to RM-81) and deferred-items.

## Task Commits

1. **Task 1 (tracer): WebViewLive plays on macOS** - `8a2b0aaa` (feat). The tracer gate ran the Task 1 check again after the commit: exit 0.
2. **Task 2: the tests, their CI steps** - `1bdac8bf` (test)
3. **Task 3: the record and the docs** - `6e21d26d` (fix: the scroll distance), `a2466f9f` (docs)

## Unchecked step, for /gsd-verify-work

Complete rule case 2: the run finished, and one step of it was not checked. Verbatim: "The Wallpaper page of the Portal on a runner shows WKWebView, its note and the disabled SmartScreen row (evidence V5), as a picture for the end of the round". The pictures of run 51744907037 show WKWebView chosen in the Web and YouTube engine selects (`portal-wallpaper-1.png`) and the disabled SmartScreen row with "Not available on macOS." (`portal-wallpaper-2.png`). The WKWebView row with its note lies between them: 2080 points had scrolled past it. `6e21d26d` scrolls 1760 instead, a value read from those pictures; it is linted and has not run. The next macOS push of the round takes the picture. MAC-02 stays out of `requirements-completed` in any case (06-51 decides it).

## Post-execution review

Two reviews read the code before push 3 (`review-06-39-findings.md` for 06-38 and 06-39, `review-06-41-findings.md` for this plan), and push 3's first run (51733164595, commit 2ce61b2e) was red. A fixer committed `1bdac8bf..4e32954c`; this executor read the commits and did not run them before the push.

| Commit | Fix |
|---|---|
| `406023aa` | the page script also takes `getUserMedia` away, so no camera or microphone request reaches WebKit's main process |
| `75d1343a` | a `Store.id` that holds the number 1 is replaced |
| `ae550ef4` | the page volume is registered before the page hears of it |
| `22f1a12c` | a first load that a policy stopped is reported (`host::given_up`) |
| `76e0166a` | the comment and FEATURES say where a page can get the capture functions back |
| `b185ae8f` | the teardown check looks for every new WebKit process; `macos_page` loads the YouTube page |
| `6d9f64dc` | `end_problem` names a restarted web content process |
| `750b6133` | the YouTube test tells a playing video, the bot check and error 153 apart |
| `ae7eca6a` | the scroll is asked for only where macOS takes posted events |
| `fff132da` | what App Transport Security does with IP addresses; D-084's sentence corrected in place before it was pushed as final |
| `2ce61b2e` | the page checks wait for a slow image |
| `6ab0f37d` | WebKit's authentication challenge is a forwarding stand-in: a debug build panicked on it (the first run's red page test) |
| `ac78fddd` | `app-bundle` says what does not verify and makes the bundle once more |
| `4e32954c` | CI step "Place CEF with the tests just built (Windows)" (the i686 leg with a cold cache) |

`macos_page` now has **twelve** "checks passed" lines: origin, call, teardown, settings, store, refusal, certificate, crash, pause, volume, and the new **type** and **youtube**. 06-51 speaks of ten.

## CI record (push 3)

First run **51733164595** (commit 2ce61b2e): red on the three macOS legs (the certificate check's abort), on macos-15-intel also "Build Sucrose.app" (CEF's framework did not verify; cause not found) and on windows-latest i686 (CEF not placed on a cold cache); its engine tests had passed. Repeat 1, the counting run: **51744907037**, head `4e32954cbf08295132babde8c7f09834f817f7e3`, workflow "Rust", success. The orchestrator pushed and handed the results back; this executor wrote `target/vlog/06-41-ci.txt` (not committed) from `gh run view` and the job logs it downloaded, and checked the run's head and conclusion with `gh`. One of the two repeats of the plan is unused.

| Job | Minutes (rounded) |
|---|---|
| fmt / deny | 1 / 1 |
| check (macos-latest, aarch64) | 33 |
| check (macos-15-intel, x86_64) | 46 |
| check (macos-26-intel, x86_64) | 51 |
| check (windows-latest, x86_64 / i686), windows-11-arm | 11 / 14 / 13 |
| check (ubuntu-latest), ubuntu-24.04-arm | 16 / 5 |

Lines, the same on every macOS leg unless said:

- `macos_main_thread: application checks passed`
- `macos_page: <name> checks passed` for teardown, origin, call, settings, store, refusal, type, youtube, certificate, pause, volume, crash
- `macos engines: <name> passed` for `a_damaged_cef_is_reported_and_not_a_crash`, `a_killed_cef_renderer_leaves_no_helper`, `a_killed_wkwebview_renderer_leaves_no_process`, `a_missing_cef_falls_back_to_wkwebview_for_this_run`, `cef_asks_the_person_nothing`, `cef_is_reported_ready_and_plays_a_web_theme`, `cef_plays_every_type_it_supports`, `wkwebview_is_reported_ready_and_plays_a_web_theme`, `wkwebview_plays_every_type_it_supports`, `the_app_opens_an_http_address_in_wkwebview`, `the_app_plays_a_web_theme_with_cef`, `the_app_shows_the_engines_of_this_mac`
- `cef_draws_sharp_on_a_2x_display_and_its_part_of_a_span`, `cef_runs_on_two_displays_with_one_persistent_profile`, `wkwebview_draws_sharp_on_a_2x_display_and_its_part_of_a_span`, `wkwebview_runs_on_two_displays_with_one_persistent_profile`: passed on macos-latest and macos-15-intel; **not run** on macos-26-intel (`not tested on this leg (short set)`)
- `cef_plays_a_youtube_theme real Mac only: youtube error 150` and `wkwebview_plays_a_youtube_theme real Mac only: youtube error 0`: neither passed nor failed. 0 means the message was read from the screen; 06-31's probe (run 51661443686, `c_webkit_youtube`) got 153 from the scheme and 150 from the https address
- `macos engine tests (Round C): 13 passed, 0 not tested on this leg, 2 real Mac only, of 15` (arm64 and macos-15-intel); `9 passed, 4 not tested on this leg, 2 real Mac only, of 15` (macos-26-intel)
- `macos engines measurement cef rss 506 MB cpu 2.9 %` / `wkwebview rss 138 MB cpu 0.4 %` (macos-latest), `308 MB, 4.8 %` / `85 MB, 0.4 %` (macos-15-intel), `310 MB, 2.7 %` / `79 MB, 0.4 %` (macos-26-intel); CI runner, debug build
- `df -h /`, free before the build and at the end: 86 to 81 GiB (macos-latest), 95 to 91 (macos-15-intel), 123 to 120 (macos-26-intel)

No Intel leg is above 90 minutes, so no leg changes its engine set (a cold cache made macos-26-intel take 84 minutes in the first run).

**Pictures looked at** (artifacts `target/macos-ci/51744907037/`): on macos-latest the four Portal pictures, the WKWebView Web, fallback, Gif, Video, Span (both) and app Url pictures and both YouTube pictures; `portal-wallpaper-2.png` of both Intel legs and the Video picture of macos-26-intel. The WKWebView pages show their colours; the 2x part of the Span is 3840 pixels wide; the CEF YouTube picture is black and the WKWebView one shows "Sign in to confirm you're not a bot".

**Seen in the pictures, not planned:**
- WKWebView's page cannot reach into YouTube's frame, so YouTube's own controls, title and panels are not hidden there (CEF and WebView2 hide them with web security off). Recorded in FEATURES, the D-084 addendum, deferred-items and RM-77.
- A play-button item appears in the menu bar while the Video theme with sound plays (most likely Now Playing). deferred-items and RM-81.

## Decisions Made

- **D-084** taken in `docs/DECISIONS.md`, with a dated addendum (IP address and domain name loaded; YouTube's frame; the expired certificate was served).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The plan's "one colour" rule would have failed every YouTube leg**
- **Found during:** Task 2, from the probe's pictures
- **Issue:** YouTube's bot check lies on a gradient: only 46 to 70 % of the middle is one colour within 8 levels, the rule asks 80 %, and the plan's truth says the leg stays green.
- **Fix:** one colour means within 40 per channel. **Commit:** `1bdac8bf` (refined by `750b6133`)

**2. [Rule 1 - Bug] The Gif square lies outside a 4:3 display**
- **Fix:** the WKWebView Gif test has its own GIF with a changing block at the top centre. **Commit:** `1bdac8bf`

**3. [Rule 1 - Bug] The scroll distance passed the WKWebView row**
- **Found during:** Task 3. See "Unchecked step". **Commit:** `6e21d26d`

**4. [Rule 3 - Blocking] A way to scroll the Portal**
- **Issue:** the plan asks for a picture at the Web Engine Settings group; the Portal offers no way there without input.
- **Fix:** `scroll <x> <y> <points>` in `macos_fixture`. It **posts pointer and scroll events**, refuses unless `CI=true` and exists on macOS only. The orchestrator agreed that it stays.
- **Files:** crates/sucrose-platform/examples/macos_fixture.rs, crates/sucrose-platform/Cargo.toml. **Commit:** `1bdac8bf`

### Differences from the plan's text

- Root `Cargo.toml` got the workspace entry of `sucrose-engine-webkit` (not in files_modified); `Cargo.lock` keeps 979 packages.
- The Span test of WKWebView uses a Url theme that posts its scale and size, because there is no developer port.
- The app test opens its http address under `needle.sucrose.test`, which the app step adds to the runner's `/etc/hosts` with `sudo` (on the runner only).
- Added: one unit test of the picture reading (`change_and_one_colour_are_read_from_pictures`), which runs on the macOS legs only.
- The orchestrator did not write the CI record; this executor did (above). Its job minutes are rounded because the plan's check reads whole numbers.

**Total deviations:** 4 auto-fixed (3 bugs, 1 blocking).
**Impact on plan:** none beyond its scope; the picture of evidence V5 waits for the next run.

## What was run and what was only read

Run here:
- the three `<automated>` commands of the plan as written (exit 0; the third on the record of the counting run);
- after the fixer's commits and on the tree of `a2466f9f`'s content: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` on Windows, `cargo test -p sucrose -- engines:: render::` (100), `cargo test -p xtask app_bundle` (15), `cargo test -p sucrose-engine-webkit` (34);
- clippy of `sucrose` and `sucrose-platform` for aarch64- and x86_64-apple-darwin in the Linux container after Task 2, and of `sucrose` for aarch64 after the scroll fix;
- a temporary Portal layout test on Windows for the scroll distances, removed again.

Not run: `cargo test --workspace` and `cargo xtask ci` (the orchestrator's gate); nothing on a real Mac. No Sucrose app was started outside the test processes `cargo test` starts. macOS code ran on the GitHub runners only.

## Issues Encountered

None open beyond deferred-items (YouTube's controls, the Now Playing item, the framework that did not verify once) and the picture above. `.planning/WINDOWS.md` took no entry for that picture: `gsd-tools windows append` refuses because the ledger's own frontmatter counts (12 open, 2 fixed) do not match its entries (11 open, 3 fixed). The ledger was left as it is.

## Threat Flags

None: the surface is what the plan's threat model lists (T-06-86, T-06-87). `scroll` is test code.

## Known Stubs

None added.

## Names later plans rely on

No planned name was renamed.
- Product: `engines::os_web_view_state`, `render::audio::no_session_is_needed`, `sucrose_engine_webkit::host::given_up`.
- `macos_engines.rs`: the nine tests of the plan; `Engine` (now with `engine_type`, `short`, `developer_port`), `CEF`, `WEBKIT`, `WEBKIT_PROGRAMS`, `HTTP_HOST`; `Stage::page_state`, `webkit_processes`, `new_webkit_processes`, `engine_processes`, `engine_state`, `reported_ready_and_plays_a_web_theme`, `shows_a_url_theme`, `runs_on_two_displays_with_one_persistent_profile`, `url_page`, `picture_change`, `changed_share`, `region`, `one_colour_and_other`, `longest_white_run`, `Look`, `open_and_end_the_portal`, `use_in_app`, `add_app_settings`, `close_the_app`, `open_portal_page`, `TO_ENGINE_ROWS`, `TO_WEB_ENGINE_GROUP`; `ProgramCopy::new(name)` and `frameworks()`.
- `macos_fixture` command `scroll <x> <y> <points>`, answered `scrolled access=<true|false>`.
- rust.yml: "macOS page test (Round C)", "Place CEF with the tests just built (Windows)"; the array `engine_app_tests` has three names.
- Pictures: `portal-wallpaper-{top,1,2,bottom}.png`.

## Next

Not proven yet, and what will prove it:
- The WKWebView row and its note in a picture: the next macOS run (`portal-wallpaper-2.png`).
- That the app's http load is blocked without the Info.plist key: nothing tries it.
- The wake of the engine's handle through the loop, black before the first paint and the held frame over a real WKWebView in the renderer: no line shows them (06-47 has the pauses).
- WebGL, a theme of the store, YouTube playing and its controls, Safari's menu, loudness, release memory, the local network question: RM-63, RM-66, RM-74 to RM-81.

MAC-02 stays out of `requirements-completed`: only 06-51 decides it.

## Self-Check: PASSED

The created and modified files exist, the 18 commits are ancestors of HEAD and the plan's three automated commands exited 0.
