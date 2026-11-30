---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 79
subsystem: engines-application
tags: [round-e, application-wallpaper, type-06, desk-02, d-28, d-29, d-30, d-049, win-event, job-object, portal]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "AppProcess::{start, wait_for_window, embed, move_to}, choose, AppEngine, the test app, synth-library --app-fixtures, the Application gate (04-78)"
provides:
  - "sucrose_platform::app::{CorrectionBudget, MAX_CORRECTIONS, CORRECTION_WINDOW, WatchEvent} (pure, every OS) and Windows AppProcess::{watch_location, take_watch_event, screen_rect}"
  - "AppEngine lifecycle: a window that moves is put back (20 in 10 s), a destroyed main window is found and embedded again, a program that ends or keeps fighting ends the renderer as a failed start; Engine::runtime_failure"
  - "Log lines application window put back, application window embedded again, application launcher clicked; the embedded line carries rect= and renderer_pid="
  - "Ten ignored desktop tests in apps/sucrose/tests/engines.rs (per display, duplicate, span, kill, arguments, launcher, no window, mover, recreate, exit) and their helpers in tests/common/mod.rs"
  - "EngineRow::Application (the Application Engine row after YouTube Engine), the D-28 wording of TYPE-06, the FEATURES Application row and D-049"
affects: [04-80, 04-81]
plan_head_before: c7083023c4a7cb108471ec4ee4cd51dcd9ffb611
plan_head_after: f3cb0a9a7922b04f075f1844f931de5eb803c498
actuals:
  tokens: 27600
  tasks: 3
  commits: 5
tech-stack:
  added: []
  patterns:
    - "WinEvent hooks limited to the app's process (EVENT_OBJECT_LOCATIONCHANGE and EVENT_OBJECT_DESTROY) share a thread-local state with their callback; the callback corrects through a capped budget and wakes the renderer loop only when the pump has something to decide"
    - "A handle wait on a duplicated process handle (std OwnedHandle) on a thread of its own tells the loop the program ended, no polling"
    - "An engine that fails after it started hands the reason to the renderer through Engine::runtime_failure; the renderer reports it and exits with the failed-start code so the restart budget applies"
key-files:
  created: []
  modified:
    - crates/sucrose-platform/src/app.rs
    - crates/sucrose-platform/src/os_windows/app.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/examples/app_wallpaper.rs
    - crates/sucrose-engine/src/engine.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/render/app.rs
    - apps/sucrose/tests/engines.rs
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose-portal/src/settings/wallpaper.rs
    - apps/sucrose-portal/src/i18n.rs
    - .planning/REQUIREMENTS.md
    - docs/FEATURES.md
    - docs/DECISIONS.md
key-decisions:
  - "D-049 (Accepted, reversible): one app per renderer in a nested kill-on-close job, the D-29 window choice and timeout, a correction cap of 20 in 10 s, Arguments as one quoted argument (D-30), no GPU preference written for the app's exe"
  - "A failure after the program started reaches the renderer through a default method Engine::runtime_failure, not through a new SurfaceHooks field, so the CEF, WebView2 and GIF engines are untouched"
  - "The program's end is read from its process handle and from the destroyed-window event together; the renderer ends at once only when no process of the tree is left, else the window search runs again with the same timeout"
requirements-completed: []
duration: "41 min"
completed: 2026-11-30
status: complete
coverage:
  - id: D1
    description: "Per display runs one program per assigned monitor, each window filling exactly its own monitor (DISPLAY1 plain window, DISPLAY9 window of class Engine)"
    requirement: TYPE-06
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#an_application_theme_runs_one_process_per_assigned_monitor"
        status: pass
    human_judgment: false
  - id: D2
    description: "Duplicate runs one program per monitor and Span runs one program whose window covers the union rectangle [0, 0, 3840, 1080]"
    requirement: DESK-02
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#duplicate_runs_one_application_per_monitor"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#span_runs_one_application_over_the_union"
        status: pass
    human_judgment: false
  - id: D3
    description: "A launcher's Play! button is clicked and the window it opens is embedded"
    requirement: TYPE-06
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#the_play_button_of_a_launcher_is_clicked_and_its_window_embeds"
        status: pass
    human_judgment: false
  - id: D4
    description: "A program with no window is closed and reported within 15 s plus 5 s in the Service log (tray tooltip text); an app that exits ends its renderer as a failed start"
    requirement: TYPE-06
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#an_application_without_a_window_is_closed_and_reported"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#an_application_that_exits_ends_its_renderer_as_a_failed_start"
        status: pass
    human_judgment: false
  - id: D5
    description: "A window that keeps moving is put back at most 20 times then reported and ended; a recreated main window is embedded again"
    requirement: TYPE-06
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/app.rs#the_budget_allows_the_cap_within_the_window_and_refuses_the_next_correction"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#a_window_that_keeps_moving_is_put_back_until_the_cap"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#a_recreated_main_window_is_embedded_again"
        status: pass
    human_judgment: false
  - id: D6
    description: "Killing a renderer ends its program at once and the restart brings a new one; Arguments reaches the program as one quoted argument"
    requirement: TYPE-06
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#the_application_ends_with_its_renderer"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#arguments_reach_the_application_as_one_quoted_argument"
        status: pass
    human_judgment: false
  - id: D7
    description: "The Wallpaper page shows the Application Engine row after YouTube Engine with the application embedder as its only choice"
    requirement: TYPE-06
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/wallpaper.rs#wallpaper_the_application_row_lists_the_application_embedder_as_its_only_choice"
        status: pass
    human_judgment: true
    rationale: "The drawn row was not looked at; the Portal tests prove the row's data, order and keys, the picture is for the 04-81 checkpoint"
  - id: D8
    description: "Two app windows on DISPLAY1 and DISPLAY9 (Duplicate) and one across both (Span) look embedded behind the icons, without title bar or taskbar button"
    requirement: DESK-02
    verification: []
    human_judgment: true
    rationale: "Window rectangles and styles are measured; how it looks behind the desktop icons is 04-81 A2 and A3 (a backstop, not checked here)"
---

# Phase 4 Plan 79: Application wallpapers in every display mode Summary

**An Application wallpaper now runs one program per renderer in Per display, Duplicate and Span, clicks a launcher's Play!, reports a program that shows no window, puts back a window that moves (20 times in 10 s, then reports and ends), embeds a recreated main window again and ends as a failed start when the program ends; the Wallpaper page has the Application Engine row and D-049 records it.**

## Performance

- **Duration:** 41 min
- **Started:** 2026-11-30T18:30:00Z
- **Completed:** 2026-11-30T19:12:00Z
- **Tasks:** 3
- **Files modified:** 14

## Accomplishments

- Task 1 (tracer), measured on DISPLAY1 and DISPLAY9 (every window rectangle read back with GetWindowRect through `AppProcess::screen_rect`):
  - Per display: two programs (pids 4100 and 14576), DISPLAY1 `SucroseAppFixture` window [0, 0, 1920, 1080] and DISPLAY9 `Engine` window [1920, 0, 3840, 1080].
  - Duplicate: two programs, each window exactly its monitor ([0, 0, 1920, 1080] and [1920, 0, 3840, 1080], no gap and no overlap).
  - Span: one program, window [0, 0, 3840, 1080], the union.
  - Killing a renderer: its program was gone after 91.5 ms; the restart embedded a new program (other pid) on the same slot.
  - Arguments `engine-class sound`: the program's own log shows its command line ending with `"engine-class sound"`, class Engine.
- Task 2: launcher clicked ("application launcher clicked") and the main window (not the launcher) embedded; a program with no window reported 15.1 s after the start with "Application: app_wallpaper.exe didn't show a window in time." in the Service log and the program gone after 94 ms; the mover was put back 20 times and then "Application: app_wallpaper.exe keeps moving its window." ended the renderer (exit code 4); the recreated window was embedded again 3.1 s later (new handle, same program, old handle gone); a program that exits ended its renderer with "Application: app_wallpaper.exe has ended.".
- Task 3: `EngineRow::Application` (alert id `engine-alert-application`, install id `engine-install-application`), the two ApplicationPlayer keys in the used-keys list, TYPE-06 worded after D-28, the FEATURES Application row (🟨 until 04-81, Arguments a kept legacy quirk), D-049.
- The ten ignored desktop tests passed three times in a row (41 s each run), no app_wallpaper or sucrose process was left; `cargo xtask ci` passes.

## Task Commits

1. **Task 1: one app per monitor, per mode** - `9fc31427` (test; no product change beyond the log line and `screen_rect`: the service already placed one renderer per target)
2. **Task 2 RED: the correction budget** - `397997fa` (test; two cap tests fail on their assertions against an allow-all stub)
3. **Task 2 GREEN: launcher, no window, fighting and recreated windows, app exit** - `4bdb0348` (feat)
4. **Exit test and the test app's exits mode** - `2f2301af` (test)
5. **Task 3: Application Engine row, D-28 wording, FEATURES, D-049** - `f3cb0a9a` (feat)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md, ROADMAP.md and REQUIREMENTS.md.

## Files Created/Modified

See the front matter. Line endings kept: `engine.rs`, `unsupported.rs` and `docs/FEATURES.md` are CRLF and were restored after `cargo fmt` (FEATURES keeps no final newline); the other files are LF and were left alone.

## Decisions Made

See key-decisions and D-049.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] A failure after the start needed a path to the renderer**
- **Found during:** Task 2
- **Issue:** the renderer reports a failure only when the engine fails to start; a program that ends or keeps fighting its window fails later, on the surface thread, and the connection had moved into the reader thread.
- **Fix:** `Engine::runtime_failure` (default `None`, `crates/sucrose-engine/src/engine.rs`) and a second connection handle in `render.rs` that reports after the loop and exits with the failed-start code. Not a new `SurfaceHooks` field, so the other engine crates stay untouched.
- **Files modified:** crates/sucrose-engine/src/engine.rs, apps/sucrose/src/render.rs (neither is in the plan's file list)
- **Committed in:** 4bdb0348

**2. [Rule 3 - Blocking] The non-Windows stubs and a way to read a window's real rectangle**
- **Found during:** Tasks 1 and 2
- **Issue:** `AppProcess` has a stub in `unsupported.rs` that must keep the same methods; a test of "each window inside its own monitor" needs the window's real rectangle, not the one the renderer logs.
- **Fix:** stubs for `watch_location`, `take_watch_event`, `screen_rect`; `AppProcess::screen_rect(hwnd)` is a read-only GetWindowRect.
- **Files modified:** crates/sucrose-platform/src/unsupported.rs, crates/sucrose-platform/src/os_windows/app.rs
- **Committed in:** 9fc31427, 4bdb0348

**3. [Rule 2 - Missing critical] No test existed for "a renderer whose app exits ends as a failed start"**
- **Found during:** Task 2 (must_haves)
- **Issue:** the plan's four Task 2 tests do not cover the exit path its truths name.
- **Fix:** an `exits` mode in the test app and `an_application_that_exits_ends_its_renderer_as_a_failed_start`.
- **Files modified:** crates/sucrose-platform/examples/app_wallpaper.rs, apps/sucrose/tests/engines.rs
- **Committed in:** 2f2301af

**4. [Rule 1 - Bug] Clippy failures of the Task 1 test helpers**
- **Found during:** Task 2 clippy run
- **Issue:** `.last()` on a double-ended iterator in `common/mod.rs` and an `eprintln!` without the allow in `engines.rs`; the Task 1 commit therefore did not pass `clippy -D warnings` on its own.
- **Fix:** `rfind` and the allow attribute, folded into the Task 2 feat commit.
- **Committed in:** 4bdb0348

### TDD notes

- Task 2 had a real RED (397997fa): with `CorrectionBudget::allow` stubbed to allow everything, `the_budget_allows_the_cap_within_the_window_and_refuses_the_next_correction` and `a_refused_correction_is_not_counted_and_the_budget_opens_when_the_oldest_leave_the_window` failed on their planned assertions and the other 10 app tests passed. The cargo test output is not a format `gsd_run check tdd-red-evidence` reads, so the classifier was not run; the semantic assessment above is the record.
- Task 3's tests were written before the code but their RED was a compile error (the variant did not exist), which is not a valid RED; tests and code went into one commit. The behavior is a table of data (order, kind, keys), proven by the new Portal tests.
- A pump test I first wrote for the failure path imitated the pump with a closure and tested nothing real; it was removed. The failure path is proven by the mover and exit desktop tests.

---

**Total deviations:** 4 auto-fixed (2 blocking, 1 missing critical, 1 bug) plus the TDD notes.
**Impact on plan:** all four were needed to meet the plan's own truths; none changes a stored format or the IPC protocol.

## Issues Encountered

- `cargo fmt` through the Windows wrapper rewrote the CRLF files to LF on every run; CRLF was restored on `engine.rs` and `unsupported.rs` before each commit. My own edit helper dropped the final newline of `.planning/REQUIREMENTS.md` once; it was put back before the commit.
- No screen saver, load or sharing-violation flake showed up; the ten desktop tests passed three runs in a row, the new unit tests are pure.

## Known Stubs

None. Pause, volume and input of an Application wallpaper still answer Unsupported until 04-80 (stated in 04-78, D-049 and FEATURES); that is planned work, not a stub of this plan.

## Threat Flags

None beyond the register: T-04-169 (capped corrections, hooks limited to the app's process) and T-04-170 (BM_CLICK only to a button of the started tree) are mitigated as planned; the exit-watch thread waits on a duplicate of the started process's own handle.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 04-80 can add pause, sound and input to `AppEngine` on the lifecycle built here; 04-81 holds the pictures (A2, A3) and the measurement.
- TYPE-06 and DESK-02 stay open until 04-81 (this plan marks nothing).

## Self-Check: PASSED

- Files: all 14 key files exist; commits 9fc31427, 397997fa, 4bdb0348, 2f2301af and f3cb0a9a are on the branch.
- Verification: `cargo xtask ci` exit 0; ten ignored desktop tests 10 passed x3; `cargo test -p sucrose-portal wallpaper` and `i18n` pass; `cargo clippy -p sucrose-portal --all-targets -- -D warnings` clean; greps (D-049 1, "one over the union in Span" 1, old wording 0 in REQUIREMENTS and FEATURES, EngineRow::Application 13).

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-30*
