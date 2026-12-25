---
phase: 06-m5-macos
plan: 47
subsystem: platform
tags: [macos, app-nap, nsprocessinfo, occlusion, sync, pause, ci-tests]

requires:
  - phase: 06-m5-macos
    provides: "06-31: the covered and App Nap keys of 06-PROBE.md; 06-41 to 06-46: the six engines through the service and macos_engines.rs"
provides:
  - "D-087: covered web pages rest by themselves; a process holds an NSProcessInfo activity while its wallpaper moves"
  - "Platform::set_playing_activity (os_macos/activity.rs) used by the renderer and the service"
  - "Three tests over the six engines (cover, both pauses, two displays in Duplicate), steps.mp4 and its GIF and WebM twins, step_seen"
  - "FEATURES row Pause / resume and 06-REAL-MAC RM-91..RM-94"
affects: [06-48, 06-51]

actuals:
  tokens: 28600
  tasks: 2
  commits: 2
plan_head_before: f5633a3f0249c326770582366b30555008cc5f3e
plan_head_after: 271e10d0f375eb622da8d9a9f142ecdc042bda7d
commits: 2

tech-stack:
  added: [objc2-foundation feature NSProcessInfo (no new package, Cargo.lock unchanged)]
  patterns:
    - "A test reads which step of a flat-colour video, GIF or page a capture shows, so frozen, drifting and black pictures fail"
    - "A renderer's video position is read from the debug line 'clock published' of the master"

key-files:
  created:
    - crates/sucrose-platform/src/os_macos/activity.rs
  modified:
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/macos_engines.rs
    - apps/sucrose/tests/common/macos.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/tests/macos_main_thread.rs
    - xtask/data/macos-fixtures/MakeVideo.swift
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md

key-decisions:
  - "D-087: covered wallpapers on macOS: pages rest by themselves, an activity only where App Nap was measured; no effect is claimed for it"
  - "Push 5's timer line decides whether the activity stays: with no difference between covered with and without it, offer the maintainer to leave the call out or keep it for the real Mac"

requirements-completed: []

coverage:
  - id: D1
    description: "What covering does to a wallpaper is decided from the four probe keys and written down per engine (D-087, FEATURES)"
    requirement: "MAC-02"
    verification:
      - kind: other
        ref: "Task 1 verify: the key check over 06-PROBE.md, 06-CONTEXT.md, render.rs and DECISIONS.md (exit 0)"
        status: pass
    human_judgment: false
  - id: D2
    description: "A renderer holds the activity only while its wallpaper moves (pure rule)"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/render.rs#the_activity_is_held_only_while_a_wallpaper_moves"
        status: pass
    human_judgment: false
  - id: D3
    description: "The activity on macOS is held once and ended, and a covered process's 50 ms timer is measured with and without it"
    requirement: "MAC-02"
    verification:
      - kind: integration
        ref: "crates/sucrose-platform/tests/macos_main_thread.rs, line 'macos_main_thread: activity checks passed'"
        status: unknown
    human_judgment: true
    rationale: "macOS only, linted for both Apple targets and not run; push 5 (06-48) runs it"
  - id: D4
    description: "A wallpaper covered for 20 s keeps its time and moves again in each of the six engines"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#a_covered_wallpaper_keeps_its_time_and_comes_back"
        status: unknown
    human_judgment: true
    rationale: "Not run; push 5 runs it"
  - id: D5
    description: "Both pauses in each engine hold a picture that is not black, resume within 10 s and print memory and CPU"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#every_engine_rests_and_resumes_in_both_pauses"
        status: unknown
    human_judgment: true
    rationale: "Not run; push 5 runs it"
  - id: D6
    description: "Each engine shows the same step on two displays, and the loss of one display ends one renderer"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#every_engine_shares_one_time_base_over_two_displays"
        status: unknown
    human_judgment: true
    rationale: "Not run; push 5 runs it (full set only: not macos-26-intel)"
  - id: D7
    description: "App Nap and energy on battery, a covered page with sound, two real displays"
    verification: []
    human_judgment: true
    rationale: "Real Mac only: 06-REAL-MAC RM-91..RM-94"

duration: 25min
completed: 2026-12-25
status: complete
---

# Phase 06 Plan 47: Covered, paused and doubled wallpapers on macOS Summary

**On macOS a process now holds an `NSProcessInfo` activity while its wallpaper moves (D-087), and three tests over the six engines check covering, both pauses and two displays; the macOS code is linted for both Apple targets and has not run yet.**

## Performance

- **Duration:** about 25 min
- **Started:** 2026-12-25T17:58:10Z
- **Completed:** 2026-12-25T18:23:00Z
- **Tasks:** 2
- **Files modified:** 13 (code, tests and docs, before this SUMMARY)

## The four keys and the branch each took

From 06-PROBE.md, "Round C verdict" (run 51661443686), in the order macos-latest, macos-15, macos-15-intel, macos-26-intel:

| Key | Values | Branch taken |
|---|---|---|
| `c_webkit_covered` | `0f+1t`, `0f+1t`, `0f+1t`, `0f+1t` | The page rests by itself: nothing is worked around; D-087 and FEATURES record the difference from Windows (D-57 (9)). No `uncovered-too`, so no stop. |
| `c_cef_covered` | `0f+1t`, `0f+1t`, `0f+0t`, `0f+0t` | The same rule as WKWebView. |
| `c_avf_covered` | `plays` on all four | No rule to bring the built-in player back. |
| `c_app_nap` | 210, 200, 196, 183 ms | Above 100 ms: the activity is built (D-57 (10)). The probe's own trial of the activity left the gaps at 204, 202, 197 and 237 ms, so no effect is claimed anywhere. |

## Accomplishments

- `Platform::set_playing_activity`: one activity per process, "user initiated, idle system sleep allowed"; it keeps neither the display nor the Mac awake. A renderer holds it from its first frame to its end except while paused; the service while a renderer plays with no rule holding it. It does nothing on Windows and Linux.
- `a_covered_wallpaper_keeps_its_time_and_comes_back`, `every_engine_rests_and_resumes_in_both_pauses` and `every_engine_shares_one_time_base_over_two_displays` in `macos_engines.rs`; `MakeVideo.swift` writes `steps.mp4`.
- DECISIONS D-087 (number taken at write time), the FEATURES row "Pause / resume", real-Mac rows RM-91 to RM-94.

## Task Commits

1. **Task 1 (tracer): a covered wallpaper keeps its time** - `5a0868c7` (feat). The tracer gate ran the verify command again after the commit and it passed.
2. **Task 2: two displays in step and both pauses** - `271e10d0` (test)

## What was run and what was only read

- Run and passing on this machine: the key check of Task 1; `cargo test -p sucrose --bin sucrose -- render:: service::` (414 passed, 1 ignored); `cargo test -p sucrose-platform --lib` (440 passed); `cargo test -p sucrose --test foundation` (7 passed, 1 ignored); `cargo test -p sucrose-engine sync::tests` (31 passed); `cargo clippy --workspace --all-targets -- -D warnings` (Task 1) and `-p sucrose --all-targets` (Task 2); `cargo fmt --all --check`; in the Linux container the workspace clippy, clippy of `sucrose-platform` and of `apps/sucrose` (tests included) for `aarch64-apple-darwin` and `x86_64-apple-darwin`; the real-Mac table check; a syntax check with bun of the two test pages' scripts.
- Not run: every macOS test of this plan, the activity on a Mac, `MakeVideo.swift` (no Swift here: read only) and the step recording with CEF.
- No Sucrose app was started outside the test processes of `cargo test`. No RAM or CPU number was written: no run printed one.

## Decisions Made

- D-087 (see the table above).
- The CPU assertion of the pause test has a floor: where a playing engine uses under 2 % of a core, a paused one only has to stay under 2 % too, because below that the process's own threads are what is measured.
- "Heavy again" is a second Heavy pause after a resume (it has to hold a picture like the first); during the Heavy pause before it a second lock notification is posted too and must change nothing.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] A clock position the test can read**
- **Found during:** Task 1
- **Issue:** the plan's cover test reads "the position from the renderer's clock", and nothing logged it.
- **Fix:** the master logs `clock published position_s= paused=` at debug level after each reading it sends (about once a second; the default log level is info).
- **Files modified:** `apps/sucrose/src/render.rs`
- **Committed in:** `5a0868c7`

**2. [Rule 3 - Blocking] Helpers of Task 2 in Task 1's commit**
- **Found during:** Task 1
- **Issue:** the cover test needs `STEPS`, `step_seen`, the step GIF and the web server's last post.
- **Fix:** added to `apps/sucrose/tests/common/macos.rs` with Task 1.
- **Committed in:** `5a0868c7`

**3. Smaller choices in the tests**
- The clock engines are covered while they play `silent.mp4` (a wallpaper is usually silent, and a 6 s loop wraps less often than the 4 s steps); the web engines play a Url page that counts frames and timer runs and draws the step of the wall clock; the GIF renderer plays the step GIF.
- The pause test's GIF has 25 frames of 20 ms to a step, so that its renderer has work a pause takes away.
- The cover test also requires the "playing activity began" line in the renderer's and the service's log.
- cargo ran with `-j 3` (memory), the unit tests with `--bin sucrose`, and the container also linted `apps/sucrose` for both Apple targets.

**Total deviations:** 2 auto-fixed (blocking). **Impact on plan:** no new package, no product behaviour beyond the plan's.

## Issues Encountered

- One `git diff` after a container run failed with "Unable to read current working directory" on the Windows drive; the next call worked. Nothing was lost.

## Names later plans rely on

No name of the plan was renamed. New:

- `Platform::set_playing_activity`, `sucrose_platform::macos::playing_activity`, `os_macos/activity.rs`.
- Log lines: "the playing activity began", "the playing activity ended", "clock published".
- Tests: the three above; `render::tests::the_activity_is_held_only_while_a_wallpaper_moves`.
- Run lines: `macos engines measurement covered <engine> clock <s> frames <n> timers <n>`, `… pause <engine> playing <MB>/<cpu>% light … heavy … resumed …`, `… sync <engine> same <n>/10 drift <mean frames|none>` (engines: mpv, libvlc, avfoundation, gif, cef, wkwebview); `macos_main_thread: activity, a 50 ms timer …` and `macos_main_thread: activity checks passed`.
- `common/macos.rs`: `STEPS`, `STEP_MS`, `step_seen`, `steps_video`, `steps_webm`, `write_steps_gif_theme`, `WebServer::latest_post`; `target/macos-video/steps.mp4` (MakeVideo) and `steps.webm` (recorded by CEF).
- D-087; real-Mac rows RM-91 to RM-94.

## Next

For 06-48 (push 5). Not proven yet, with the line that will prove it:

- **The effect of the activity:** `macos_main_thread: activity, a 50 ms timer (wakes a second, longest gap ms): uncovered …, covered without the activity …, covered with it …` on each macOS leg. If "with" again shows no difference from "without", raise a `checkpoint:decision` to the maintainer: leave the call out (code without a measured effect), or keep it for the real Mac (RM-91). The test asserts only that the timer goes on (at least 4 wakes a second with the activity, 10 uncovered).
- **The three engine tests:** `macos engines: <test> passed` for each, in "macOS engine tests (Round C)". They add several minutes to that step (six engines, each covered for 20 s, and five states in the pause test); its limit is 45 minutes and it took 5.8 to 8.9 minutes in run 51815984029.
- **Where a first run is most likely to need a fix** (none seen yet): the bounds of the video position over the cover (18 to 23 s), libVLC's and the built-in player's Heavy pause through the service (never run), the colours of the CEF step recording within 24, and the paused CPU of libVLC with the software renderer.
- After the run: FEATURES still says "built, first run at push 5" in this row, and the numbers of D-087's "Checked by" line and MEASUREMENTS follow it.
- MAC-02 stays out of `requirements-completed`: only 06-51 decides it. REQUIREMENTS.md is unchanged.

## Threat Model

- T-06-97: the activity exists because of the measured gap, is ended at every pause and with the process, never blocks idle sleep, and its rule is a tested pure function.
- T-06-98: the covering program is the existing `macos_fixture` example, ended with the test.
- T-06-SC: no new package.

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

## Self-Check: PASSED

The created file and the changed test exist, both task commits are ancestors of HEAD, and `Cargo.lock` is unchanged by them.
