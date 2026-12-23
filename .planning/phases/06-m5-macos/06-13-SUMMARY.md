---
phase: 06-m5-macos
plan: 13
subsystem: testing
tags: [macos, ci, github-actions, desktop-tests, virtual-display, fullscreen, screen-lock, screen-saver, heavy-pause, libmpv]

requires:
  - phase: 06-08
    provides: "tests/macos_tracer.rs, the libmpv and tone fixture steps of rust.yml and the evidence upload"
  - phase: 06-09
    provides: "06-PROBE Round B verdict (run 51208480858): virtual displays, native fullscreen, the screen saver"
  - phase: 06-10
    provides: "display, session, power, screen saver and quit events on macOS"
  - phase: 06-11
    provides: "the surface put back, the held frame and examples/macos_fixture.rs"
  - phase: 06-12
    provides: "foreground_window() on macOS and the fullscreen rule"
provides:
  - "apps/sucrose/tests/macos_desktop.rs: eight end-to-end desktop tests of Round B"
  - "apps/sucrose/tests/common/macos.rs: the waits, screenshot and fixture driver the macOS tests share"
  - "rust.yml: the Round B desktop step and the screen saver step on every macOS leg, with evidence"
  - "the first runner proof of the code of 06-10 to 06-12, and fixes to all three"
affects: [06-14, 06-17, 06-22, 06-25, 06-26, 06-29, Round D, real-Mac session]

actuals:
  tokens: 22956
  tasks: 3
  commits: 18

commits: 18
plan_head_before: 75bc49655f5b2531bd1adc57dee04ab6eb0df3d0
plan_head_after: 658a541eb83bc538a7019b41937256431c5f567a

tech-stack:
  added: []
  patterns:
    - "A test finds a built example by walking up from its own binary, since the toolchain decides how deep test binaries lie"
    - "A helper module of tests/common carries its own lint allow: every test target that includes common compiles it"
    - "A test that leaves the runner's session unusable runs alone in the last desktop step"

key-files:
  created:
    - apps/sucrose/tests/macos_desktop.rs
    - apps/sucrose/tests/common/macos.rs
  modified:
    - .github/workflows/rust.yml
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose/tests/macos_tracer.rs
    - apps/sucrose/src/service.rs
    - crates/sucrose-platform/examples/macos_fixture.rs
    - crates/sucrose-platform/src/foreground_mac.rs
    - crates/sucrose-platform/src/os_macos/event_loop.rs
    - crates/sucrose-platform/src/os_macos/observers.rs
    - crates/sucrose-platform/src/os_macos/session.rs
    - crates/sucrose-platform/src/os_macos/surface.rs
    - crates/sucrose-platform/src/os_windows/event_loop.rs
    - crates/sucrose-platform/src/session_mac.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/tests/macos_main_thread.rs
    - docs/FEATURES.md
    - docs/MEASUREMENTS.md
    - docs/ARCHITECTURE.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md
    - .planning/phases/06-m5-macos/deferred-items.md

key-decisions:
  - "SIGTERM becomes Quit only for a loop that asks (EventLoop::quit_on_termination, the service); a macOS renderer keeps the default action, so the service starts it again"
  - "A covering window of the frontmost application counts as fullscreen at level 0 or above; the fallback window and the Finder rule stay on level 0"
  - "The power-off notice is believed for 60 s, so a cancelled log out does not make a later quit skip the orderly close"
  - "A lock is also checked against the session dictionary every 5 s, from a delivered lock or from a watch that starts while locked"
  - "The screen saver test is a CI step of its own, the last that needs the desktop, because a started screen saver leaves the session locked"

requirements-completed: []

coverage:
  - id: D1
    description: "A second (virtual) display gets its own renderer and surface and loses them when it goes, the first renderer keeping its process; Duplicate and Per display"
    requirement: MAC-01
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_desktop.rs#a_second_display_gets_its_own_renderer_and_loses_it (CI run 51236971579, three macOS legs)"
        status: pass
    human_judgment: false
  - id: D2
    description: "A virtual 2x display gets a surface at its backing scale and mpv draws twice the points"
    requirement: MAC-01
    verification:
      - kind: e2e
        ref: "macos_desktop.rs#a_retina_display_gets_a_surface_at_its_backing_scale (run 51236971579)"
        status: pass
    human_judgment: false
  - id: D3
    description: "A killed service leaves no renderer, and a new service on the same folder plays again"
    requirement: MAC-01
    verification:
      - kind: e2e
        ref: "macos_desktop.rs#a_killed_service_leaves_no_renderer (run 51236971579)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The fullscreen rule pauses for another application's borderless and native fullscreen window and resumes, and with the affected-monitor scope only the covered display pauses"
    requirement: MAC-01
    verification:
      - kind: e2e
        ref: "macos_desktop.rs#a_fullscreen_app_pauses_the_wallpaper_and_its_end_resumes_it and #the_affected_monitor_scope_pauses_only_the_covered_display (run 51236971579; native fullscreen not tested on macos-26-intel)"
        status: pass
    human_judgment: true
    rationale: "Native fullscreen was not reached on macos-26-intel (the rule is not tested there); a verifier decides whether two legs are enough"
  - id: D5
    description: "A posted lock pauses and the posted unlock resumes; a Heavy pause holds the picture and releases it; the real screen saver pauses the wallpaper and its ended process resumes it"
    requirement: MAC-01
    verification:
      - kind: e2e
        ref: "macos_desktop.rs#a_posted_lock_pauses_and_the_unlock_resumes, #a_heavy_pause_holds_the_picture_and_releases_it, #the_screen_saver_pauses_the_wallpaper (run 51236971579)"
        status: pass
    human_judgment: false
  - id: D6
    description: "The review fixes to 06-10, 06-11 and 06-12"
    requirement: MAC-01
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-platform (session_mac and foreground_mac tests; 450 passed, 0 failed)"
        status: pass
      - kind: e2e
        ref: "crates/sucrose-platform/tests/macos_main_thread.rs on the three legs of run 51236971579 (SIGTERM, power-off, second display 1x and 2x, held frame and foreground checks)"
        status: pass
    human_judgment: true
    rationale: "The lost-unlock look, the 60 s expiry of the power-off notice and a covering window above level 0 are unit-tested only; none of them ran on a Mac"
  - id: D7
    description: "FEATURES, MEASUREMENTS, ARCHITECTURE and the real-Mac list say what run 51236971579 showed"
    verification:
      - kind: other
        ref: "06-13-PLAN.md Task 3 automated verify command (exit 0)"
        status: pass
    human_judgment: false
  - id: D8
    description: "The pictures of the two displays"
    requirement: MAC-01
    verification:
      - kind: automated_ui
        ref: "target/macos-ci/51236971579/macos-desktop-<os>/two-displays-1.png and two-displays-2.png"
        status: unknown
    human_judgment: true
    rationale: "No assertion reads the pixels; the maintainer looks at them at the end of the round (D-01)"
  - id: D9
    description: "What macOS itself announces and draws on a real Mac: lock, sleep, wake, user switch, log out, notch, Mission Control, a fullscreen game, the capture without permission"
    requirement: MAC-01
    verification: []
    human_judgment: true
    rationale: "Only a real Mac can show this (06-REAL-MAC.md)"

duration: 2h 9m
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 13: macOS desktop behaviour of Round B Summary

**On the three hosted macOS legs the real service now provably follows a display that comes and goes, pauses for a fullscreen window, a posted lock and the screen saver, holds the picture of a Heavy pause and leaves no renderer behind when killed (CI run 51236971579; virtual second display, software OpenGL, debug build)**

## Performance

- **Duration:** 2h 9m wall clock, most of it waiting for CI runs
- **Started:** 2026-12-23T02:22:04Z
- **Completed:** 2026-12-23T04:30:54Z
- **Tasks:** 3 of 3
- **Files:** 21 (2 created) in 18 commits

## Accomplishments

- `macos_desktop.rs` has eight tests that drive the real service, the tone video and `macos_fixture`; all eight passed on all three legs, one of them with its native-fullscreen part not tested on macos-26-intel.
- The macOS code of 06-09 to 06-12 ran on runners; the `macos_main_thread` checks for a second display at 1x and 2x, the held frame and the window in front ran and passed for the first time.
- Six findings in 06-10, two in 06-11 and one in 06-12 from the orchestrator's reviews are fixed.
- FEATURES has a Round B sentence on ten rows and the macOS cell of "Monitor changes" is now supported; no Status cell changed. MEASUREMENTS, ARCHITECTURE and the real-Mac list (RM-15 to RM-26 new, RM-14 sharpened) are updated.

## Task Commits

| What | Commit |
|---|---|
| fix(06-10): power-off notice taken inside the post | `bf324cf8` |
| fix(06-10): SIGTERM becomes Quit for the service only | `8a879bbc` |
| fix(06-10): look for a lost unlock notification | `4b7b0506` |
| fix(06-10): own time limit of the power-off child | `dbd83a0c` |
| fix(06-11): surface stays below a held frame when put back | `9b0332dd` |
| fix(06-11): fixture leaves native fullscreen before closing | `b3fe0e41` |
| docs: real-Mac rows asked by 06-10 and 06-12 | `a9b74e71` |
| **Task 1 (tracer):** displays and a killed service | `6542ae1d` |
| **Task 2:** rules, Heavy pause, screen saver, CI steps | `d83b3b7e` |
| fix(06-13): find the fixture above the test binary | `92bd5971` |
| fix(06-13): allow prints in the shared test helpers | `1d5b2574` |
| fix(06-13): wait 30 s for the fixture | `82cfb02e` |
| fix(06-12): a fullscreen game window above the ordinary level | `72f0de53` |
| fix(06-10): look also when the watch starts locked | `973cde00` |
| fix(06-10): power-off notice believed for 60 s | `db03720c` |
| docs: two more real-Mac rows | `df6b5721` |
| docs: the i686 test timeouts | `f2f9b340` |
| **Task 3:** the record in the docs | `658a541e` |

Tracer feedback gate (`end-of-phase`, automated verify only): Task 1's verify command was run again after its commit, exit 0, then Task 2 started. The orchestrator pushed; this executor pushed nothing.

## CI runs

Round B push 2 took one push and one of its two repeats. Records: `target/vlog/06-13-ci-<run id>.txt` (not committed).

**Run 51231648717** (push 2, `d83b3b7e`): red. fmt, deny, ubuntu x86_64 and aarch64, windows x86_64 and arm64 = success; check (windows-latest, i686), check (macos-latest, aarch64), check (macos-15-intel, x86_64) = failure; macos-26-intel was not waited for. macOS causes, both in this plan's test code: the fixture was looked for two folders above the test binary (`cannot start .../target/debug/build/<pkg>/<hash>/examples/macos_fixture`), and clippy's `print_stdout` failed `store`, `foundation`, `themes`, `portal` and `engines`. The i686 failures are two pre-existing tests (deferred-items.md). `the_screen_saver_pauses_the_wallpaper` passed on macos-latest.

**Run 51236971579** (first repeat, `f2f9b340`): success. fmt = success; deny = success; check (ubuntu-latest, x86_64) = success; check (ubuntu-24.04-arm, aarch64) = success; check (windows-latest, x86_64) = success; check (windows-latest, i686) = success; check (windows-11-arm, aarch64) = success; check (macos-latest, aarch64) = success; check (macos-15-intel, x86_64) = success; check (macos-26-intel, x86_64) = success. Each macOS leg: 4358 passed, 0 failed, 104 ignored over the whole log.

Extra evidence, not one of this plan's pushes: run 51222493368 (the maintainer's own push of `85346530`) was green on every leg.

**Lines of run 51236971579:**

| Line | macos-latest | macos-15-intel | macos-26-intel |
|---|---|---|---|
| `SIGTERM is taken only on request`, `notification checks passed`, `power-off check passed`, `surface checks passed` | yes | yes | yes |
| `windows before the cycles 1, after 1` | yes | yes | yes |
| `second display at 1x checked`, `at 2x checked`, `display checks passed` | yes | yes | yes |
| `held frame checks passed share=1` | yes | yes | yes |
| `foreground checks passed` | yes | yes | yes |
| `foreground read avg_us=` | 549 | 1088 | 717 |
| `macos desktop: <name> passed`, eight names | yes | yes | yes |
| second display had renderer and surface after | 2.9 s | 2.9 s | 3.0 s |
| second renderer ended after the display went | 3.1 s | 3.2 s | 3.5 s |
| renderers ended after the service was killed | 1.3 s | 1.0, 1.2 s | 0.7 s |
| Heavy pause holds the picture, share | 1.0 | 1.0 | 0.9999990 |
| `held frame released after_ms=` | 1140 | 1109 | 1092 |
| screen saver: rule recovered after the process ended | 4.0 s | 3.8 s | 5.3 s |
| `service_cpu_idle` / `service_cpu_fullscreen_rule` (%) | 0.27 / 0.19 | 0.09 / 0.28 | 0.09 / 0.28 |

The CPU values are one to three 10 ms ticks in about 10 s: they are at the resolution of the reading, so the difference between the two states is not measured.

**Not run, with its reason:**

- macos-26-intel, inside `a_fullscreen_app_pauses_the_wallpaper_and_its_end_resumes_it`: `macos desktop: native fullscreen not reached on this image, its rule is not tested` (the fixture said `entered fullscreen: false`). Flagged for /gsd-verify-work; RM-25.

No test printed `not tested` otherwise.

**Pictures:** the orchestrator looked at `two-displays-1.png` and `two-displays-2.png` of macos-latest and at `-2` of both Intel legs, this executor at `-1` of both Intel legs: the counter video fills the display under the menu bar. The maintainer's look at the end of the round is still open.

## Decisions Made

See `key-decisions`. No entry was added to `docs/DECISIONS.md` (D-074 is still the last one): the choices are detail written where the code is, and the widened layer rule is recorded here as a change of a 06-12 truth.

## Deviations from Plan

### Directed by the orchestrator (reviews of 06-10, 06-11 and 06-12)

**1. [Rule 1 - Bug] The power-off notice could be taken too late (06-10).** Now observed with no queue (`Observer::on_posting_thread`), and the runner child posts it and calls `terminate:` in one block. The failure was not proven: Foundation is reported to run a main-queue block inline when posted on the main thread, but only the no-queue delivery is documented. `bf324cf8`

**2. [Rule 1 - Bug] A renderer ended by SIGTERM was never restarted (06-10).** `EventLoop::quit_on_termination` is called by the service only. `8a879bbc`

**3. [Rule 1 - Bug] A lost unlock notification kept the wallpaper closed (06-10).** The session dictionary is looked at every 5 s after a delivered lock, and since `973cde00` also after a watch that starts while locked; the look's unlock reaches the screen saver state too. `4b7b0506`, `973cde00`

**4. [Rule 1 - Bug] The power-off child and its parent shared one time limit (06-10).** The child has 30 s. The finding was partly wrong: the shared limit was 300 s, not 180 s, and the parent already printed the child's stderr once the child ended. `dbd83a0c`

**5. [Rule 1 - Bug] The power-off flag stayed set after a cancelled log out (06-10).** The notice is believed for 60 s. `db03720c`

**6. [Rule 1 - Bug] The fixture ordered a fullscreen window out (06-11).** It leaves fullscreen first. `b3fe0e41`

**7. [Rule 1 - Bug] The surface could flash above a held frame (06-11).** The held window is raised first and the surface ordered below it. The flash itself was not observed. `9b0332dd`

**8. [Rule 2 - Missing] A fullscreen game above the menu bar level was not seen (06-12).** This widens the 06-12 truth "windows of level 0": a covering window counts at level 0 or above; the fallback window and the Finder rule stay on level 0. `72f0de53`

### Found by this plan's first runner run

**9. [Rule 1 - Bug] The tests looked for the fixture in the wrong folder.** `92bd5971`
**10. [Rule 3 - Blocking] `print_stdout` in the shared helpers failed five other test targets on macOS.** `1d5b2574`
**11. [Rule 1 - Bug] The tests waited 20 s for a fixture that may take longer to answer an error.** `82cfb02e`

### Other differences from the plan

- `the_screen_saver_pauses_the_wallpaper` runs in a CI step of its own, last of the desktop steps, and the Round B step skips it (orchestrator note). After the saver's end the test prints what happened and does not require the resume.
- `macos_fixture` has two more commands, `display list` and `post lock` / `post unlock`: the tests need the display bounds as they are now and a way to post the lock.
- The renderer's exit on an ended connection needed no change: `render.rs` and `supervisor.rs` are untouched.
- The tests wait 60 s for a first frame, and the lock test waits 12 s to show that the look for a lost unlock leaves a posted lock alone.
- The crash report filter of the Round A evidence step also takes `macos_desktop` and `macos_fixture`.
- Files outside `files_modified`: the platform files and `service.rs` of the fixes, and the fixture.
- FEATURES has a tenth Round B sentence, on "Surface behind the desktop icons", whose Round A sentence said several displays were not observed.

**Total deviations:** 11 auto-fixed (9 Rule 1, 1 Rule 2, 1 Rule 3), 8 of them asked for by the orchestrator. **Impact:** the fixes change macOS behaviour of 06-10 to 06-12; Windows behaviour is unchanged.

## Issues Encountered

- The first runner run was red on the macOS legs for two faults of this plan's test code (above).
- Two desktop tests timed out on the i686 runner in run 51231648717 and passed in 51236971579; not this plan's, recorded in deferred-items.md.
- A closing macOS renderer logs `playback ended with an error error=video output initialization failed` (15 times in the desktop logs, each just before `the renderer stopped`). Not investigated; deferred-items.md.
- The widened layer rule may see a `loginwindow` or `ScreenSaverEngine` window as fullscreen. Read from the code, not run; deferred-items.md.

## What was run

Here, on Windows: both task verify commands, the Task 3 verify (exit 0), `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` on the final tree, `cargo test -p sucrose-platform` (450 passed, 0 failed) after the last code change, clippy on the seven test targets of `sucrose` with the macOS module enabled (the two macOS tests as temporary copies with `sucrose_platform::macos` stubbed). In the Linux container: clippy of `sucrose-platform` for both Apple targets and of the whole workspace natively on Linux.

Read, not run here: the job logs, the artifacts and the screenshots of the CI runs. Not run here: `cargo test --workspace` (the orchestrator's gate) and any macOS code. No Sucrose app was started on the maintainer's machine outside `cargo test`.

## Names later plans rely on

No plan name was renamed. Changed: `session_mac::on_terminate` takes `Option<Duration>` (the age of the notice) instead of `bool`.

- Tests (`apps/sucrose/tests/macos_desktop.rs`): `a_second_display_gets_its_own_renderer_and_loses_it`, `a_retina_display_gets_a_surface_at_its_backing_scale`, `a_killed_service_leaves_no_renderer`, `a_fullscreen_app_pauses_the_wallpaper_and_its_end_resumes_it`, `the_affected_monitor_scope_pauses_only_the_covered_display`, `a_posted_lock_pauses_and_the_unlock_resumes`, `a_heavy_pause_holds_the_picture_and_releases_it`, `the_screen_saver_pauses_the_wallpaper`; scratch folders `macos-desktop-*`
- Run: `cargo test --workspace --test macos_desktop -- --ignored --test-threads=1 --nocapture --skip the_screen_saver_pauses_the_wallpaper`, after `cargo test --workspace --no-run`
- `tests/common/macos.rs`: `LogsOnFailure { folder, who }`, `wait_for`, `pid_of`, `connected_renderer`, `frame_size`, `screenshot_problem(who, display, path)`, `WAIT_SECONDS`, `virtual_displays`, `evidence_dir`, `Fixture` (`start`, `send`, `expect`, `add_display`, `displays`, `notes`), `FixtureDisplay`
- Fixture: `display list` answers `displays <id>:<x>,<y>,<w>,<h>,<scale> ...`; `post lock`, `post unlock`
- rust.yml: matrix fields `virtual_display`, `virtual_display_2x`, `screen_saver`; steps "macOS desktop tests (Round B)", "macOS screen saver test (Round B, last: it locks the session)", "Collect the macOS desktop logs (Round B)", "Upload the macOS desktop evidence" (artifacts `macos-desktop-<os>`). **06-17, 06-25 and 06-26 add their desktop steps before the screen saver step.**
- Variables read by tests only: `SUCROSE_TEST_VIRTUAL_DISPLAY` (also in the Test step), `SUCROSE_TEST_VIRTUAL_DISPLAY_2X`, `SUCROSE_TEST_SCREEN_SAVER`, `SUCROSE_DESKTOP_EVIDENCE` (absolute)
- Platform: `EventLoop::quit_on_termination` (all OSes), `Observer::on_posting_thread`, `session_mac::{LockLook, LockStep, lock_look_after, POWER_OFF_BELIEVED}`

## Requirements

MAC-01 and MAC-04 are not marked: only 06-29 decides them, from its table. `requirements-completed` is empty and REQUIREMENTS.md is unchanged.

## User Setup Required

None.

## Known Stubs

None.

## Threat Flags

None. The artifacts hold the runner's empty desktop and the logs of a synthetic theme (T-06-37). No new package; `Cargo.lock` has 976.

## Next: what is not proven yet

| Not proven | Where it will be |
|---|---|
| macOS posting lock, unlock, sleep, wake and user switch itself; a log out, restart and shutdown going through | RM-15, RM-20 to RM-22 |
| The lost-unlock look, the 60 s expiry and a covering window above level 0 on a Mac (unit tests only) | RM-19; no runner line |
| A renderer ended by SIGTERM being started again on a Mac (only the signal's disposition and the service's path are checked) | no runner line yet |
| Native fullscreen on macOS 26 Intel, a notched display, Mission Control, a visible menu bar in fullscreen, a mirrored pair | RM-17, RM-18, RM-23 to RM-25 |
| The Focus rule on a Mac | RM-26 |
| Two real displays, different themes per display, a real Retina screen, the capture without the Screen Recording permission | RM-05, RM-06, RM-10, RM-14 |
| A screen saver that starts by itself or is dismissed by a person | RM-13, RM-16 |
| Span across displays | 06-14 |

## Next Phase Readiness

06-14 can build on a proven two-display setup: `Fixture::add_display` and `displays` give it a second display and its bounds. On the arm64 image the first display changes to 1920 x 1080 while the virtual one exists.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-23*

## Self-Check: PASSED

`macos_desktop.rs`, `common/macos.rs` and this file exist, and the 18 commits from `bf324cf8` to `658a541e` are ancestors of HEAD. This covers files and commits only; what has not run is listed under "Next".
