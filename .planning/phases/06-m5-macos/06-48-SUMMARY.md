---
phase: 06-m5-macos
plan: 48
subsystem: testing
tags: [macos, ci, cef, wkwebview, libvlc, mpv, gif, service-tests, devtools, app-nap, measurements]

requires:
  - phase: 06-m5-macos
    provides: "06-41 to 06-46: the six engines through the service; 06-47: covering, pauses and two displays (D-087), first run here"
provides:
  - "22 service tests of apps/sucrose running on macOS by name (19 on the short-set leg), in the step macOS service tests on the new engines (Round C)"
  - "Green run 51877372415 of 06-47 and 06-48 on the three hosted Macs, with its numbers in docs/MEASUREMENTS.md"
  - "Product fixes for macOS: mpv stops its file before the close, Loop Mode after the end in WKWebView, the held frame of mpv, DevTools closed before the CEF browser (the last not run on a Mac)"
affects: [06-51]

actuals:
  tokens: 80952
  tasks: 3
  commits: 37
plan_head_before: c5355381eb82b729f8de8379a9822d3fc2af9570
plan_head_after: 6ee8b15732f97fd279291450682f28d9e4588f10
commits: 37

tech-stack:
  added: []
  patterns:
    - "A macOS CI leg fails on any crash report of Sucrose or CEF's helper, because a renderer that crashes while it closes changes no test"
    - "An engine that draws in software on the hosted images is judged by its clock; pictures are judged only loosely there"

key-files:
  created: []
  modified:
    - apps/sucrose/tests/portal.rs
    - apps/sucrose/tests/engines.rs
    - apps/sucrose/tests/common/macos.rs
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose/tests/macos_engines.rs
    - crates/sucrose-engine-mpv/src/player.rs
    - crates/sucrose-engine-cef/src/browser.rs
    - .github/workflows/rust.yml
    - docs/FEATURES.md
    - docs/MEASUREMENTS.md
    - docs/DECISIONS.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md
    - .planning/phases/06-m5-macos/deferred-items.md

key-decisions:
  - "The NSProcessInfo activity of D-087 stays until the real-Mac session measures it (maintainer, 2026-12-26); it goes then if it changes nothing (RM-91)"
  - "On the hosted Macs, mpv and libVLC draw in software and are judged by their clocks (D-043 limit of half a second), not by equal pictures"

requirements-completed: []

coverage:
  - id: D1
    description: "The 22 service tests run on macOS by name and none skips: 22 of 22 on macos-latest and macos-15-intel, 19 of 19 on macos-26-intel"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "run 51877372415, step macOS service tests on the new engines (Round C)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Covering, both pauses and two displays over the six engines (06-47) pass on the hosted Macs; two displays not on macos-26-intel"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "run 51877372415, apps/sucrose/tests/macos_engines.rs"
        status: pass
    human_judgment: false
  - id: D3
    description: "A closing mpv renderer on macOS logs no playback error"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-mpv/src/player.rs#an_end_after_the_close_began_is_no_playback_error"
        status: pass
      - kind: other
        ref: "no job log or artifact log of run 51877372415 holds the error line"
        status: pass
    human_judgment: true
    rationale: "The 1 s wait of the close ran out twice on macos-latest (deferred-items.md); whether that matters needs a judgment"
  - id: D4
    description: "A CEF wallpaper with DevTools open closes without a crash"
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/portal.rs#open_devtools_reaches_the_web_renderer and the step No crash report of Sucrose (macOS)"
        status: unknown
    human_judgment: true
    rationale: "Fixed after the last run of this plan (cd219aab, a74731e6); not run on a Mac. Push 6 shows it"
  - id: D5
    description: "Numbers of the pauses, two displays and the covered case, labelled CI runner, debug build"
    verification:
      - kind: other
        ref: "Task 3 verify over target/vlog/06-48-ci.txt, docs and 06-REAL-MAC.md (exit 0)"
        status: pass
    human_judgment: false
  - id: D6
    description: "What a paused or covered engine costs on a real GPU and on battery"
    verification: []
    human_judgment: true
    rationale: "Real Mac only: 06-REAL-MAC RM-91, RM-92, RM-96 to RM-98"

duration: 9h 16m
completed: 2026-12-26
status: complete
---

# Phase 06 Plan 48: Service tests on the new macOS engines, and push 5 Summary

**22 service tests of the Portal and service now run on macOS by name, and run 51877372415 of 06-47 and 06-48 was green on all ten jobs; the fixes made after that run, among them a CEF crash with DevTools open that no test had shown, have not run on a Mac yet.**

## Performance

- **Duration:** 9h 16m wall time, most of it waiting for CI
- **Started:** 2026-12-25T19:32:20Z
- **Completed:** 2026-12-26T04:48:40Z
- **Tasks:** 3 (Tasks 1 and 2 by the first executor, Task 3 by this continuation)
- **Commits:** 37 between plan_head_before and plan_head_after, 30 of them this plan's (with the fix(06-47) ones of the push rounds); the other 7 are 06-43, 06-49 and 06-50

## Accomplishments

- The step "macOS service tests on the new engines (Round C)": 8 tests on CEF, 5 on WKWebView, 4 on libVLC and 5 on the built-in GIF renderer, by exact name, the passes counted against the names, no skip and no crashed renderer allowed.
- `Need::OsWebView` (was `Need::WebView2`); `Need::BuiltInGif` is gone; a missing CEF or libVLC fails a test on macOS with the fetch command.
- A closing mpv renderer on macOS stops its file first and logs no playback error.
- Push 5 ran the tests of 06-47 and 06-48 on the three hosted Macs; MEASUREMENTS, FEATURES, the D-087 addendum, 06-REAL-MAC (RM-91 amended, RM-96 to RM-98 new) and deferred-items say what it showed.

## Task Commits

1. **Task 1 (tracer): CEF and GIF service tests on macOS** - `a061d3db` (test)
2. **Task 2: WKWebView and libVLC tests, quiet mpv close** - `f8484622` (test, RED), `f40731b9` (fix, GREEN), `86426faa` (test), `b2267f26` (fix)
3. **Task 3: push 5, its fixes and its record** - the fix commits listed under "Post-execution review", docs in `6ee8b157`

## Push 5: runs, jobs and lines

| Run | Head | Result |
|---|---|---|
| 51847276534 (push 5) | `fa3af794` | Windows and Linux green; macos-latest 5 and macos-15-intel 3 failures on the test side; macos-26-intel black screen and the job limit of 120 min |
| 51864882066 (repeat 1) | `632886ef` | macos-latest green; macos-15-intel only mpv's equal pictures in the sync test (3 of 10); macos-26-intel lost its runner while Clippy compiled |
| **51877372415 (repeat 2, the run that counts)** | `ff8ab337` | success on all ten jobs; macos-26-intel failed its first attempt (black screen) and passed the second attempt of the same run on the same commit |

The 22 service tests passed on both full legs (22 of 22) already in the first run.

Jobs of 51877372415 (minutes): check macos-latest aarch64 62, macos-15-intel x86_64 77, macos-26-intel x86_64 75, windows-latest x86_64 14, windows-latest i686 12, windows-11-arm aarch64 13, ubuntu-latest x86_64 3, ubuntu-24.04-arm aarch64 4, fmt 1, deny 2. No Intel leg was above 90 minutes, so no step was left out.

```
macos-latest   macos service tests (Round C): 22 of 22 passed, none skipped, no renderer crashed
macos-15-intel macos service tests (Round C): 22 of 22 passed, none skipped, no renderer crashed
macos-26-intel macos service tests (Round C): 19 of 19 passed, none skipped, no renderer crashed
each leg       macos service tests: 6 of 6 passed, none skipped
macos-latest   macos engine tests (Round C): 22 passed, 0 not tested on this leg, 2 real Mac only, of 24
macos-15-intel macos engine tests (Round C): 22 passed, 0 not tested on this leg, 2 real Mac only, of 24
macos-26-intel macos engine tests (Round C): 16 passed, 6 not tested on this leg, 2 real Mac only, of 24
macos-latest   macos_main_thread: activity, a 50 ms timer (wakes a second, longest gap ms): uncovered 7.1 272, covered without the activity 8.1 197, covered with it 7.9 195
macos-15-intel macos_main_thread: activity, a 50 ms timer (wakes a second, longest gap ms): uncovered 8.8 196, covered without the activity 9.6 196, covered with it 9.6 197
macos-26-intel macos_main_thread: activity, a 50 ms timer (wakes a second, longest gap ms): uncovered 10.1 193, covered without the activity 10.1 197, covered with it 10.3 198
```

The full record with every named line, the `... ok` line of each of the 22 tests and the `df -h` lines is `target/vlog/06-48-ci.txt` (scratch, not committed), written by a script from the three job logs; the two df lines per leg went from 87 to 82, 96 to 92 and 124 to 120 GiB free.

### What did not run, and why

| Test | Where | Why |
|---|---|---|
| `the_target_monitor_gets_the_use_and_remove_frees_it`, `a_display_mode_change_moves_the_wallpaper_to_the_union_and_back`, `a_video_on_libvlc_plays_in_step_on_two_monitors` | macos-26-intel | short set: two displays |
| `every_engine_shares_one_time_base_over_two_displays`, `cef_draws_sharp_on_a_2x_display_and_its_part_of_a_span`, `wkwebview_draws_sharp_on_a_2x_display_and_its_part_of_a_span`, `the_video_engines_draw_sharp_on_a_2x_display_and_their_part_of_a_span`, `cef_runs_on_two_displays_with_one_persistent_profile`, `wkwebview_runs_on_two_displays_with_one_persistent_profile` | macos-26-intel | short set |
| `cef_plays_a_youtube_theme` (error 150), `wkwebview_plays_a_youtube_theme` (error 0) | all three legs | YouTube refuses the runner; real Mac only |
| `the_webview2_smartscreen_setting_leaves_the_smartscreen_switch_out_of_the_renderer`, `webview2_smartscreen_saved_from_the_portal_restarts_only_the_webview2_wallpapers` | macOS | SmartScreen is WebView2's |
| `saved_webview2_arguments_reach_the_restarted_renderer`, `open_devtools_reaches_the_webview2_renderer` | macOS | WKWebView has no browser arguments and its tools open in Safari (06-CONTEXT D-22) |
| the audio session level in `a_brightness_change_reaches_the_running_libvlc_video` | macOS | waits for Round D (MAC-03); the rest of the test runs |

Media Foundation and Application wallpapers stay off as before; audio sessions and system data wait for Round D.

## Where macOS expects something else than Windows

| Test | macOS expectation | Why |
|---|---|---|
| `an_engine_change_restarts...`, the WKWebView tests | the engine is "WebKit" and a closed renderer logs "the renderer stopped" | 06-CONTEXT D-21 |
| `a_gif_engine_change...` | the last step plays on libVLC, no fallback, the setting stays | 06-CONTEXT D-54: libVLC is in the package |
| `a_display_mode_change...` | Span keeps one renderer per monitor with the union as its picture; Duplicate starts none | D-075 |
| `a_webview2_renderer_closed_right_after...` | the renderer is gone and no new WebKit process is left after 10 s | WKWebView reports no browser process exit (06-39) |
| `a_snoozed_fallback...` | CEF is configured and missing from a copy of the program; the quiet time is in `CefSharpTime` | WKWebView is never missing (D-21) |
| `a_loop_..._on_webview2` | the screen and an 8 s step clip instead of the developer port | 06-CONTEXT D-22 |
| `a_loop_..._on_cef` | a VP9 WebM and the tests' own developer port client | the official CEF has no H.264; the images have no Bun |
| libVLC tests | the software renderer of the tests; drift and seeks of two players are printed, not judged | no accelerated OpenGL on the images; RM-95 |
| `switching_web_themes...` | the raw input WARN is allowed | MAC-03 |
| time bounds | 90 s for an engine to start (Windows 60, CEF's first test 30); 10 s for a libVLC pass to end (Windows 6) | first load of a 300 MB framework on a virtual Mac; libVLC stands up to 3 s at the end of a file |

The Windows expectations are unchanged.

## Post-execution review

Defects found by the reviews and the runs, and the commits that fix them.

**In the product:**
- The held frame of a Heavy pause was a second window that covered the page, so CEF and WKWebView drew nothing for 30 s after a resume (review of 06-47; `a2062450`, the front view inside the surface's own window).
- Loop Mode turned on after the end of a video did nothing in WebKit (`28f10d9a`).
- mpv's held frame went before the reloaded file was drawn (`fa3af794`), and the 3 s limit meant for covered pages applied to the video players too (`0875411c`).
- A CEF renderer with DevTools open crashed inside `CefShutdown` on all eight macOS legs of the three runs, while every test was green (`cd219aab`, `a74731e6` for the DevTools windows of popups; the hand-back reports 28 of 48 closes crashing before and 0 of 48 after in a Linux harness, and a clean close on Windows).

**In the tests and the workflow, from the review before push 5:** the Round C step fails on a crashed renderer (`a3111862`); 3 s of a running renderer after DevTools opened (`ffc329bd`); log lines read after they were waited for (`4750d053`); libVLC's drift printed on macOS (`16d8028b`); mpv keeps its own OpenGL fallback under the test library (`6e7d3301`); the line that says mpv did not end its file (`eea76d98`).

**From push 5 and repeat 1:** mpv's software renderer takes about 230 ms a frame and drops none without sound, so it plays a 3 fps twin (`e684b625`); the engine loops go on after a failed engine (`7b27c888`); a 50 ms timer has gaps of about 200 ms covered or not (`047d79ca`); the Portal page was asked for while the test's own connection still counted as a Portal (`578389a4`); a second open of Sucrose.app (`e4796500`); the display stays on and the Intel legs get 150 min (`84132073`, `632886ef`); engines drawn in software are judged by their clocks (`ff8ab337`).

**After repeat 2, not in any run yet:** DevTools before the browser (`cd219aab`, `a74731e6`); a step that fails a macOS leg on every crash report of Sucrose and a log line for an opened DevTools window (`3277ec70`); the test's tolerance for a slow end with DevTools open (`0aa47acf`); evidence and recovery when an image shows no desktop (`c9636794`, `c9d8d27c`); no native full-screen window on macos-26-intel (`5ccd8037`), where it never finishes entering full screen and seems to leave an empty black Space, the likely and unproven cause of the black screen of two runs.

## Decisions Made

- The maintainer's answer to the open question of 06-47 (2026-12-26): the activity stays until the real-Mac session measures it (RM-91). No `checkpoint:decision` was returned. The hosted images cannot answer it: the timers were as late uncovered, the kernel reported "App Nap active 0" and no marks, and a plain 50 ms sleep at the process's start was as late.
- No new decision number: D-087 got a dated addendum (D-087 is still the last entry).

## Deviations from Plan

**1. [Rule 3 - Blocking] Helpers and files beyond the plan's list.** The software renderer, program copy and display helpers moved to `common/macos.rs` already in Task 1; `common/readings.rs`, `tests/readings.rs` and `MakeVideo.swift` (two clips, later a 3 fps one) changed; the two-display tests take the monitor list from a service; the step's environment gained `SUCROSE_DESKTOP_EVIDENCE`.

**2. [Rules 1-3] The fixes of the reviews and push rounds** listed above, several in files outside the plan's list (CEF, the web engine's video page, the held frame, the macOS fixture and test files).

**3. The mpv entry of deferred-items.md and the line the hand-back did not see.** The hand-back gave 0 hits of `mpv did not end the file before the close` for macos-latest and macos-15-intel. The renderer logs in the artifacts of the run hold it twice on macos-latest (the job logs, which hold no renderer logs, have none). The error line itself is in no log, so the entry about it is resolved as the plan says; its own earlier wording asked for neither line, so the wait that ran out is carried as a new open entry. Flagged for /gsd-verify-work.

**4. Artifacts downloaded here.** Only the failed attempt's artifacts of macos-26-intel were on disk, so this continuation downloaded the artifacts of the counting run for the three legs with `gh api` (read only) into `target/macos-ci/51877372415/final/`.

**5. Verification not repeated.** The tracer verify of Task 1 ran before its commit and was not run again after it (the maintainer's rule against re-running passing tests).

**Total deviations:** the reviews' and runs' fixes above (auto-fixed under Rules 1 to 3); no new package and no architectural change.

## TDD Gate Compliance

Task 2 (`tdd="true"`): RED `f8484622`, GREEN `f40731b9`. `check tdd-red-evidence` has no adapter for libtest output, so RED was judged by reading it (the assertion `!is_playback_error(true, failed)` failed).

## What was run and what was only read

- First executor, on Windows: `cargo clippy -p sucrose` and `--workspace` with `--all-targets`; the tests that are not ignored in `portal`, `themes`, `foundation`, `engines` and `readings`, and `sucrose-engine-mpv`; after the review fixes the tests of `sucrose-engine`, `-engine-mpv`, `-engine-web`, `render::heavy` and the CEF loop test once. In the Linux container: workspace clippy and clippy for both Apple targets of `apps/sucrose` and the changed crates.
- **Not run on Windows:** the other ignored tests of `portal.rs`, `engines.rs` and `themes.rs` (compiled only). The CI run's Windows legs ran the tests that are not ignored at `ff8ab337`; changes after it have not run in CI.
- This continuation: no cargo command, no test and no app. It read the job logs, the run and artifact data and the downloaded logs, wrote the record with a script, edited the docs and ran the Task 3 verify command (exit 0) and the acceptance greps of the three tasks. `Cargo.lock` still has 982 packages.
- Statements about the fixes after `ff8ab337` (the Linux harness, the Windows close) are the hand-back's and the commit messages'; they were not repeated here.

## Issues Encountered

- Added 2026-12-27, `b39361d29`: runs 51989343274 and 52031486178 were red in the two-display test on libVLC although the follower was right. libVLC draws every late picture there, and a seek empties the follower's queue only; the test compares the displays up to the first seek and judges the follower's picture after it by the place it was sent to.

- macos-26-intel showed a black screen twice (runs 51847276534 and 51877372415, first attempt). The cause is likely but not proven; the look before each test stays.
- One renderer crash report per macOS leg in the counting run itself (the DevTools crash above).

## Names later plans rely on

- Renamed: `Need::WebView2` is `Need::OsWebView`; `Need::BuiltInGif` is removed.
- Steps: "macOS service tests on the new engines (Round C)" (log `target/macos-app/service-tests-round-c.log`), "No crash report of Sucrose (macOS)".
- Variable `SUCROSE_DESKTOP_CHECK`; `desktop_in_front` (`common/macos.rs`); `devtools_end_problem` and `native_fullscreen_sticks` (`common/readings.rs`).
- `OS_WEB_VIEW_ENGINE`, `OS_WEB_VIEW_CLOSED`, `os_secs`, `start_for_libvlc`, `SecondDisplay`, `second_display`, `start_with_soft_gl`, `page_value_without_gesture`, `wait_for_line_on_every_slot`, `Player::shows_newest_file`, `release_limit`.
- `xtask/data/macos-fixtures/MakeVideo.swift` clips `steps-once.mp4`, `steps-long.mp4`, `steps-3fps.mp4`.
- Log lines: "mpv did not end the file before the close", "DevTools window opened", "DevTools is open and closes before the CEF browser", "DevTools closed", "DevTools did not close in time, the CEF browser closes before it", "the CEF browser closed".
- Real-Mac rows RM-95 to RM-98.

## Next: what push 6 has to show

Not proven on a Mac yet (everything after `ff8ab337`):

- "No crash report of Sucrose (macOS)" green on all three legs; the counting run had one report per leg.
- `open_devtools_reaches_the_web_renderer` ok with its end in order (DevTools, browser, renderer); a "not in time" line is printed and tolerated, a missing last step with a crash is not.
- "macos service tests (Round C): 22 of 22 passed" (19 of 19 on the short set) and the engine tests again with the changed CEF close and test helpers.
- macos-26-intel: both full-screen tests say that the window was left out, and whether the screen stays; a warning about a missing desktop says what helped.
- The count of "mpv did not end the file before the close" in the artifacts' renderer logs.

Open beyond push 6: a popup a CEF page opened is not closed before `CefShutdown` (deferred-items.md); the real-Mac rows RM-91 to RM-98.

MAC-02 stays out of `requirements-completed`: only 06-51 decides it. REQUIREMENTS.md is unchanged.

## Threat Model

- T-06-99: exact names counted against the passes, a search for ": skipped", missing engine files fail the test.
- T-06-100: the wait for mpv at the close is at most 1 s; it ran out twice and the close went on.
- T-06-SC: no new package (982 in `Cargo.lock`).

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

## Self-Check: PASSED

The commits named above are ancestors of HEAD, the changed docs exist, and the Task 3 verify command exited 0. No file was created by the plan, and no test or build was run by this continuation.
