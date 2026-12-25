---
phase: 06-m5-macos
plan: 37
subsystem: infra
tags: [macos, cef, app-bundle, codesign, github-actions, engine-tests, devtools-protocol, keychain, local-network]

requires:
  - phase: 06-m5-macos
    provides: "06-36: the CEF host on macOS; 06-35: the framework loader and SucroseApplication; 06-33: the pinned dist and the side bundle; 06-34: CEF on the macOS CI legs; 06-31: the Round C probe verdict (c_cef_layout: copy)"
provides:
  - "CEF offered by the macOS service (files only) and carried by Sucrose.app with one helper app, signed inside out"
  - "apps/sucrose/tests/macos_engines.rs: the pattern file of Round C's engine tests, with engine-neutral helpers in tests/common"
  - "rust.yml step \"macOS engine tests (Round C)\" that counts every test by name, and the app step's the_app_ array"
  - "CEF played on macos-latest, macos-15-intel and macos-26-intel (CI run 51703266066)"
affects: [06-39, 06-41, 06-44, 06-46, 06-47, 06-48, 06-51]

actuals:
  tokens: 85000
  tasks: 3
  commits: 19
commits: 19
plan_head_before: 79d27cd8dad2bd8c3d9791bebe630fd5f5d9dfc7
plan_head_after: 5cb9042d4e65d0d00ed800e162c6ddf0de2f6ba7

tech-stack:
  added: []
  patterns:
    - "An engine test proves itself with flat colour blocks checked in sRGB and a page state read through the developer port, and ends with one of three lines the CI step counts by name"
    - "A macOS framework goes into a signed bundle in the versioned layout, its maker's flat tree under Versions/A"

key-files:
  created:
    - apps/sucrose/tests/macos_engines.rs
  modified:
    - xtask/src/app_bundle.rs
    - apps/sucrose/src/engines.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/tests/common/macos.rs
    - apps/sucrose/tests/common/mod.rs
    - crates/sucrose-platform/examples/macos_fixture.rs
    - .github/workflows/rust.yml
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
    - docs/MEASUREMENTS.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md
    - .planning/phases/06-m5-macos/06-PROBE.md
    - .planning/phases/06-m5-macos/deferred-items.md

key-decisions:
  - "D-083: CEF on macOS is a child view of the surface with one helper app and the mock keychain; dated addendum after review and push 2"
  - "Sucrose.app carries the framework versioned (Versions/A and links); CEF's archive and the side bundle stay flat"
  - "A CEF helper program without an execute bit counts as missing, in the service's report and in the engine"

requirements-completed: []

coverage:
  - id: D1
    description: "The macOS service reports CEF from files only: ready with its version, or missing when the framework, its data or the helper is not there or cannot run"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/engines.rs#cef_on_macos_needs_its_framework_its_data_and_its_helper_and_code_for_this_mac"
        status: pass
      - kind: e2e
        ref: "CI run 51703266066: a_damaged_cef_is_reported_and_not_a_crash passed on three images"
        status: pass
    human_judgment: false
  - id: D2
    description: "Sucrose.app holds the CEF framework and Sucrose Helper.app, verifies strictly and plays a Web theme"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "xtask/src/app_bundle.rs#the_bundle_holds_cef_with_one_helper_app"
        status: pass
      - kind: e2e
        ref: "CI run 51703266066: the_app_plays_a_web_theme_with_cef passed on three images (codesign --verify --deep --strict: true)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Web, Gif, Video (a WebM CEF records) and Url themes play on CEF with their pictures"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "CI run 51703266066: cef_is_reported_ready_and_plays_a_web_theme, cef_plays_every_type_it_supports passed on three images"
        status: pass
    human_judgment: false
  - id: D4
    description: "CEF draws at twice the points on a 2x display, shows its part of a Span, and runs twice with one persistent and one ephemeral profile"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "CI run 51703266066: the two full-set tests passed on macos-latest and macos-15-intel; not tested on macos-26-intel (short set)"
        status: pass
    human_judgment: false
  - id: D5
    description: "A renderer killed with SIGKILL leaves no helper; one ended with SIGTERM is started again"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "CI run 51703266066: a_killed_cef_renderer_leaves_no_helper passed on three images"
        status: pass
    human_judgment: false
  - id: D6
    description: "A page is refused the screen, shows no dialog, no helper has a Dock icon, no keychain or local network question appears"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "CI run 51703266066: cef_asks_the_person_nothing passed on three images (microphone and camera answered without asking anybody where no device exists)"
        status: pass
    human_judgment: false
  - id: D7
    description: "A YouTube theme plays with CEF"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "CI run 51703266066: cef_plays_a_youtube_theme: page and player load, YouTube refuses with error 150 on three images"
        status: unknown
    human_judgment: true
    rationale: "Real Mac only (RM-66): the runners get YouTube's bot check"
  - id: D8
    description: "The maintainer looks at the CEF pictures of one arm64 and one Intel leg at the end of the round"
    verification: []
    human_judgment: true
    rationale: "Backstop truth of the plan (06-CONTEXT D-01)"
  - id: D9
    description: "WebGL on a real GPU, the helpers in Activity Monitor, the keychain silence on a user's Mac, sound and release memory"
    verification: []
    human_judgment: true
    rationale: "Real Mac only: 06-REAL-MAC.md RM-64, RM-69..RM-73"

duration: 2h 9min
completed: 2026-12-25
status: complete
---

# Phase 6 Plan 37: CEF on the hosted Macs Summary

**CEF 156 plays Web, Gif, Video and Url themes from the macOS service and a Web theme from Sucrose.app on all three hosted Macs (CI run 51703266066); YouTube loads and is refused by YouTube itself.**

## Performance

- **Duration:** about 2 h 9 min of wall time (2026-12-25 00:18Z to 02:27Z), the waits for the push and the CI runs included
- **Tasks:** 3
- **Commits:** 19 (measured from 79d27cd8), 15 of them the post-execution review's fixes
- **Files:** 26 in the diff from the plan's base

## Accomplishments

- `cef_files_state` reports CEF on macOS from the loader's four files and the framework's Mach-O header; on a fresh install Web, Url and YouTube themes get CEF.
- `cargo xtask app-bundle` puts the framework (versioned) and `Sucrose Helper.app` into `Contents/Frameworks`, adds CEF's license and credits and signs inside out.
- A CEF theme page takes its volume in the page where the OS has no volume per process.
- `macos_engines.rs` (eight tests for the engine step, one for the app step, unit tests of its helpers) and the CI step that counts them.

## Task Commits

1. **Task 1 (tracer): CEF offered on macOS and carried by Sucrose.app** - `98551f24` (feat), `681fdb14` (style: rustfmt only)
2. **Task 2: the engine tests, their helpers and the CI steps** - `91dcccd4` (test)
3. **Task 3: push 2 recorded, docs from the record** - `5cb9042d` (docs)

The tracer gate ran the Task 1 check again after its commit (exit 0) before Task 2.

## Post-execution review

Two reviews read the CEF host (06-35, 06-36) and this plan's tests before push 2 (eight and seven findings); a fixer committed `b402bf3d..24dbf69e`:

| Commit | Fix |
|---|---|
| `b402bf3d` | `alternate_error_pages.enabled` is really switched off (CEF refused the call without an error string) |
| `60342270` | a CEF renderer still ends as a signal on SIGTERM (`sucrose_platform::keep_termination_signals`) |
| `724955ca` | a page's `alert`, `confirm`, `prompt` and `beforeunload` show no dialog on macOS |
| `d9673cc5` | the engine refuses a helper without an execute bit too (`loader::{present, helper_can_start}`) |
| `3162d898` | the macOS loop is woken only after CEF has started |
| `3fc80706` | no `disable-gpu` switch for CEF on macOS |
| `7bd869d6` | `MacAppCodeSignClone` off, so renderers do not clone Sucrose.app |
| `39793cd8` | the main thread test checks the application object by kind |
| `120fa059` | the app test waits for the Portal's window before it ends the Portal |
| `6dc14d35` | `shows` counts the window copy only when a question or its shadow hides the points; displays are read when needed |
| `dc9818db` | YouTube's refusal is told from a fault of Sucrose (errors 2, 5 and 153 fail) |
| `97b6593f` | the refusing handler is proven through the screen request |
| `ba4d62f0` | a crashed or badly closed renderer fails its test |
| `d98ab970` | only questions raised since the first engine are blamed on CEF |
| `24dbf69e` | further ways to pass without a proof closed |

Push 2 was green at the first try on all ten jobs, so no fix round followed. The D-083 addendum, ARCHITECTURE and FEATURES say what the code does after these commits.

## CI record (push 2)

Run **51703266066**, head `24dbf69ec55a416c4091a2873e5fc0587003760e`, workflow "Rust", success. The record is `target/vlog/06-37-ci.txt` (not committed); its job minutes are rounded because the plan's check reads whole numbers.

| Job | Minutes |
|---|---|
| fmt / deny | 0.5 / 1.7 |
| check (macos-latest, aarch64) | 18.7 |
| check (macos-15-intel, x86_64) | 35.9 |
| check (macos-26-intel, x86_64) | 40.0 |
| check (windows-latest, x86_64 / i686), windows-11-arm | 9.7 / 8.6 / 9.8 |
| check (ubuntu-latest), ubuntu-24.04-arm | 4.4 / 3.7 |

Lines, the same on every macOS leg unless said:

- `macos_main_thread: application checks passed`
- `macos engines: <name> passed` for `a_damaged_cef_is_reported_and_not_a_crash`, `a_killed_cef_renderer_leaves_no_helper`, `cef_asks_the_person_nothing`, `cef_is_reported_ready_and_plays_a_web_theme`, `cef_plays_every_type_it_supports`, `the_app_plays_a_web_theme_with_cef`
- `cef_draws_sharp_on_a_2x_display_and_its_part_of_a_span` and `cef_runs_on_two_displays_with_one_persistent_profile`: passed on macos-latest and macos-15-intel; **not run** on macos-26-intel (`not tested on this leg (short set)`)
- `macos engines: cef_plays_a_youtube_theme real Mac only: youtube error 150` on all three (the player says "Sign in to confirm you're not a bot"): neither passed nor failed
- `macos engine tests (Round C): 7 passed, 0 not tested on this leg, 1 real Mac only, of 8` (arm64 and macos-15-intel); `5 passed, 2 not tested on this leg, 1 real Mac only, of 8` (macos-26-intel)
- `macos engines measurement cef rss 513 MB cpu 1.9 %` (macos-latest), `316 MB`, `3.0 %` (macos-15-intel), `319 MB`, `3.8 %` (macos-26-intel), five processes, mean of 30 s; CI runner, debug build
- Free space of `/` before the build and at the end (job logs): 87 → 83 GiB (macos-latest), 97 → 92 (macos-15-intel), 120 → 117 (macos-26-intel)
- CEF wrapper build: the native builds took it from the Rust cache; the only build in the job logs is the x86_64 one of the arm64 leg's `cargo check`, about 77 s (read from the log's time stamps)

**Minutes and the engine set:** no Intel leg is above 90 minutes, so no leg changes its set.

**Pictures looked at** (artifacts `target/macos-ci/51703266066/`): 16 of them. The Web, Url and permission pages show the four colours and the green centre and the Gif and Video themes the four colours (macos-latest); the Web theme also from Sucrose.app (macos-latest, macos-15-intel) and from the build folder on both Intel images, the Video theme on macos-26-intel; the two Span parts show their own halves, the 2x one at 3840x2160 pixels; the second display of the profiles test shows the whole page. **The YouTube pictures are black** (macos-latest, macos-15-intel).

**Local network:** no `UserNotificationCenter` window on any image, from the side bundle or from Sucrose.app, with `AsyncDns` and `MediaRouter` off; the probe had the question on both arm64 images with `AsyncDns` on. This supports `AsyncDns` as the cause and does not prove it (06-PROBE.md addendum; RM-67 stays). The `log show` lines hold no "blocked notification".

## Decisions Made

- **D-083** taken in `docs/DECISIONS.md` ("CEF on macOS: a view of the surface, one helper app, no keychain"), with a dated addendum.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The framework in Sucrose.app is versioned**
- **Found during:** Task 1
- **Issue:** the plan copies the side bundle's tree as it is; it is flat, and `codesign --strict` is reported to refuse a flat framework (orchestrator's note, CEF's README for Xcode 26). The refusal itself was not reproduced.
- **Fix:** the tree goes to `Versions/A`, with `Versions/Current` and the links the README names; a versioned source would be copied as it is.
- **Files:** xtask/src/app_bundle.rs. **Commit:** `98551f24`

**2. [Rule 2 - Missing Critical] A helper without an execute bit is missing**
- **Found during:** Task 2
- **Issue:** a must-have asks for it, and detection only asked whether files exist.
- **Fix:** `present` in engines.rs (moved into the CEF loader by the review), with a unit test.
- **Commit:** `91dcccd4`, then `d9673cc5`

**3. [Rule 1 - Bug] The recording may carry its length already**
- **Found during:** Task 2
- **Issue:** the plan expects a WebM without `Duration`; headless Chromium, and then CEF 156 on the three runners (`length added=false`), wrote a finished file with one.
- **Fix:** `with_duration` keeps an existing length and adds one only to a live recording (that path is covered by a unit test only).
- **Commit:** `91dcccd4`

### Differences from the plan's text

- Files outside the plan's list: `xtask/src/fetch_engines.rs` (`macos_cef_dist`, for the license texts), `apps/sucrose/src/render/audio.rs` (comments made false by the volume rule), `06-PROBE.md` (the addendum, asked by the orchestrator); the review's fixes touched files of 06-35 and 06-36 and `sucrose-platform`.
- An extra commit `681fdb14`: Task 1 was committed unformatted.
- The Video theme is written as `clip.webm` by its own helper, not by `write_video_theme` (which names it `clip.mp4`).
- Unit tests the plan does not name, in engines.rs and macos_engines.rs.

**Total deviations:** 3 auto-fixed (2 bugs, 1 missing critical).
**Impact on plan:** none beyond its scope.

## What was run and what was only read

Run here:
- the three `<automated>` commands of the plan (exit 0; the third after the docs, on the record of push 2);
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` on Windows, `cargo test -p sucrose --bin sucrose engines::`;
- in the Linux container, on a copy with stubs for `sucrose_platform::macos`: clippy and the unit tests of `macos_engines.rs` (before push 2);
- in the same container with headless Chromium: the recorder page, the loopback server, the developer port client and the permission page script (a temporary test, not committed);
- the CI counting script with a fake `cargo`, passing and failing cases.

The review's commits were not run by this executor; push 2 ran them. Nothing ran on a real Mac. No Sucrose app was started outside the test processes `cargo test` starts.

## Issues Encountered

- The first run of 91dcccd4 (51698067987, started by a push and cancelled by push 2) was red on macos-15-intel in one Round B test, `the_temp_cleaning_leaves_the_service_reachable`: the answer to the close request was lost. It passed in push 2. Recorded in `deferred-items.md` as a race to look at; not fixed here.
- The three deferred entries that waited for this run have its id. Two of them are only partly proven: no test binary failed and no crash report appeared, so `--no-fail-fast` and the new report names were not exercised.

## Names later plans rely on

No planned name was renamed.
- xtask: `app_bundle::{BundlePlan trees/links/nested, CefParts, cef_parts, copy_tree_with_links}`, `fetch_engines::macos_cef_dist`.
- Product: `engines::{cef_files_state, present}`, `sucrose_engine_cef::loader::{present, helper_can_start}`, `sucrose_platform::keep_termination_signals`.
- `tests/common/mod.rs`: `TestService::start_program`, `renderer_logs_in`.
- `tests/common/macos.rs`: `QUADRANTS`, `WAITING`, `ARRIVED`, `WRONG`, `TOLERANCE`, `Block`, `quadrant_blocks`, `blocks_problem`, `wrong_blocks`, `WrongBlock`, `needle_theme`, `needle_page`, `write_needle_web_theme`, `write_needle_gif_theme`, `write_needle_picture_sequence` (APNG, unused so far), `write_needle_video_theme`, `needle_gif`, `needle_apng`, `WebServer`, `with_duration`, `free_developer_port`, `page_targets`, `page_value`, `page_value_at`, `process_table`, `program_name`, `helpers_of`, `webm_fixture` (writes `target/macos-video/vp9.webm`), `recorder_page`, `take_recording`, `last_run`, `end_problem`, `crashes`, `stop_service`.
- `macos_engines.rs`: `Engine`, `CEF`, `Stage` (`start`, `launch`, `killed`), `shows` (takes `&mut Fixture` first), `add_display`, `remove_display`, `questions_raised`, `span_blocks`, `full_set`, `passed`.
- Fixture command `responsible <pid>`; variable `SUCROSE_ENGINE_TESTS` (test process only); rust.yml step "macOS engine tests (Round C)", the array `engine_app_tests` in "macOS app tests (Round B)", artifacts `macos-engines-<os>`.

## Next

Not proven yet, and what will prove it:
- WebGL, an ordinary store theme, sound at two volumes, the keychain on a fresh install, the helpers in Activity Monitor, release memory and CPU, YouTube playing: the real-Mac rows RM-64, RM-66 and RM-69 to RM-73.
- A bad certificate, DevTools' window and a Heavy pause with a CEF page on a Mac: no runner test of this plan tried them (06-47 has the pauses).
- The universal framework and the packages: Round E.
- The close request race: `deferred-items.md`.

MAC-02 stays out of `requirements-completed`: only 06-51 decides it.

## Known Stubs

None. Input to a page on macOS does nothing until Round D, as 06-36 says.

## Threat Flags

None. The loopback web server and the undocumented `responsibility_get_pid_responsible_for_pid` are test code only.

## User Setup Required

None - no external service configuration required.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-25*

## Self-Check: PASSED

The created file `apps/sucrose/tests/macos_engines.rs`, this SUMMARY and the commits `98551f24`, `681fdb14`, `91dcccd4`, `5cb9042d`, `b402bf3d` and `24dbf69e` were found in HEAD (checked after writing).
