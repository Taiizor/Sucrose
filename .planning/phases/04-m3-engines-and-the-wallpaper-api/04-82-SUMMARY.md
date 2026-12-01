---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 82
subsystem: engines-built-in-video-player
tags: [media-foundation, frame-server, direct3d11, dxgi, direct2d, stretch-fill, desk-05, heavy-pause, round-e]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-76/04-77/04-81: the built-in player in HWND mode, the D-044 Heavy pause held frame, the D-030 follower sync, the F1 debug session (mf-stretch-placement-wrong) and the stretch test"
provides:
  - "The built-in video player draws every frame itself in Media Foundation's frame-server mode: Fill stretches over the whole surface, None, Uniform and Uniform to Fill keep their 81c5f300 placement"
  - "crates/sucrose-engine-mf/src/output.rs: VideoOutput (D3D11 device + DXGI device manager, DISCARD swap chain, frame texture, Direct2D draw with sucrose_engine::fit) and the pure draw_rects, frame_texture_size, pace, OutputFault and Losses"
  - "A Heavy pause releases the output's GPU objects, a lost device rebuilds them (ResetDevice), a paused or ended player idles on its command channel"
  - "D-048 amendment (04-82) and the Round E (04-82) sentences of the FEATURES rows Video and Stretch modes"
affects: [04-83, DESK-05, ENG-05]

actuals:
  tokens: 38400
  tasks: 3
  commits: 4

tech-stack:
  added: ["windows feature flags only (Direct2D, Direct2D_Common, Direct3D, Direct3D11, Dxgi, Dxgi_Common); no crate, Cargo.lock unchanged"]
  patterns:
    - "GPU objects are created, used and dropped on the player's worker thread only; the IPC and clock threads send commands (Command::Refresh) and read shared state (Fit, Events)"
    - "Events::generation: a frame taken before a new source was loaded is not the new media's first frame"

key-files:
  created:
    - crates/sucrose-engine-mf/src/output.rs
  modified:
    - crates/sucrose-engine-mf/src/player.rs
    - crates/sucrose-engine-mf/src/engine.rs
    - crates/sucrose-engine-mf/src/lib.rs
    - crates/sucrose-engine-mf/Cargo.toml
    - crates/sucrose-engine-mf/tests/stretch.rs
    - apps/sucrose/tests/engines.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md

key-decisions:
  - "DISCARD (bitblt model) swap chain: PrintWindow read it in the nested layout on the first try, so SEQUENTIAL and FLIP_SEQUENTIAL were not needed"
  - "has_started is the first frame Sucrose presented for the current media, guarded by a media generation"
  - "OnVideoStreamTick is called through the vtable and compared with S_OK, because the generated wrapper maps S_FALSE to Ok"

requirements-completed: []  # DESK-05 is marked only by plan 04-83, after the maintainer's eye check (the plan's complete rule)

coverage:
  - id: D1
    description: "Fill stretches over the whole surface on the built-in player; None, Uniform and Uniform to Fill keep their placement"
    requirement: DESK-05
    verification:
      - kind: e2e
        ref: "crates/sucrose-engine-mf/tests/stretch.rs#each_stretch_mode_shows_the_video_where_the_fit_rectangles_put_it"
        status: pass
    human_judgment: false
  - id: D2
    description: "Stretch edges: a mode set before the first frame, during a Light pause, while released at Heavy, and a resize are drawn"
    requirement: DESK-05
    verification:
      - kind: e2e
        ref: "crates/sucrose-engine-mf/tests/stretch.rs#a_stretch_change_before_the_first_frame_while_paused_or_released_and_a_resize_are_drawn"
        status: pass
    human_judgment: false
  - id: D3
    description: "The Heavy pause keeps a held frame and releases Media Foundation and the output's GPU objects; the resume is within 0.3 s"
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#a_heavy_pause_keeps_the_picture_and_releases_media_foundation"
        status: pass
    human_judgment: false
  - id: D4
    description: "Duplicate stays in step on two monitors, loop, Use in place and cargo xtask ci"
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#a_video_on_media_foundation_plays_in_step_on_two_monitors"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#loop_mode_turned_on_after_the_end_plays_a_media_foundation_video_again"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#a_video_plays_on_media_foundation"
        status: pass
      - kind: integration
        ref: "cargo xtask ci (2504 passed, 0 failed)"
        status: pass
    human_judgment: false
  - id: D5
    description: "Pure helpers: draw rectangles, frame texture size, pace, device-loss classification and the loss count"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-mf/src/output.rs tests (8 tests)"
        status: pass
    human_judgment: false
  - id: D6
    description: "Rebuild after a real device loss"
    verification: []
    human_judgment: true
    rationale: "No device loss was provoked on the machine; only the classification and the count are unit-tested, the rebuild path itself ran in no test"
  - id: D7
    description: "On the maintainer's DISPLAY1 stretch-square shows the four modes like libVLC and the Heavy pause keeps a frozen, not black, picture"
    requirement: DESK-05
    verification: []
    human_judgment: true
    rationale: "The eye check is 04-83 (K1, K2)"

duration: 28min
completed: 2026-12-01
status: complete
plan_head_before: 9aaa92c8fec1a01a7681a6d47552337eb2d6c9ab
plan_head_after: 3584f41d2a37647ec4266db6ae89fddf21904c31
---

# Phase 4 Plan 82: Frame-server mode for the built-in player Summary

**The built-in video player now draws its own frames in Media Foundation's frame-server mode (shared D3D11 device and DXGI device manager, DISCARD swap chain, Direct2D with the sucrose_engine::fit rectangles), so Fill stretches while None, Uniform and Uniform to Fill, the Heavy held frame and the two-monitor sync keep working.**

## Performance

- **Duration:** 28 min
- **Started:** 2026-12-01T04:00:00Z
- **Completed:** 2026-12-01T04:28:00Z
- **Tasks:** 3 (Task 2 was a conditional decision and was not needed)
- **Files modified:** 9 (1 new)
- **Commits:** 4 task commits

## Accomplishments

- Fill stretches on the built-in player; the stretch test is red on HEAD and on a recorded mutant and green now.
- PrintWindow reads the frame-server picture in the nested layout, so the D-044 held frame still works.
- Heavy releases the output's GPU objects; a lost device rebuilds them; a paused, ended or released player waits up to 100 ms on commands.
- Existing behavior re-proved: first frame and Use in place, loop, Duplicate sync, Heavy pause, `cargo xtask ci`.

## Task Commits

1. **Task 1: tracer, the player draws its own frames** - `eabac75e` (feat)
2. **Task 3 RED: pace, OutputFault and Losses tests (stubs fail)** - `89eb339a` (test)
3. **Task 3 GREEN: release at Heavy, rebuild after a lost device, idle pacing, stretch edges, regression fix** - `598ef8bd` (feat)
4. **Task 3 docs: D-048 amendment and FEATURES rows** - `3584f41d` (docs)

**Task 2:** not needed (see below).

## Evidence

**Step 1, red on HEAD** (target/mf-frame-server/red-head.log): None [360,150,600,390] seen the same; **Fill wanted [0,0,960,540] seen Some([210,0,750,540])**; Uniform [210,0,750,540] same; UniformToFill [0,0,960,540] same; None again same. Result FAILED at Fill only.

**Step 6, green** (stretch.log): None seen Some([360,150,600,390]), Fill seen Some([0,0,960,540]), Uniform seen Some([210,0,750,540]), UniformToFill seen Some([0,0,960,540]), None seen Some([360,150,600,390]); `1 passed`.

**Swap effect:** `DXGI_SWAP_EFFECT_DISCARD`, one buffer, read back by PrintWindow on the first try. SEQUENTIAL and FLIP_SEQUENTIAL were not tried (no need).

**Step 7, recorded mutant:** the mutation was in `VideoOutput::draw`: `let stretch = if stretch == Stretch::Fill { Stretch::Uniform } else { stretch };` (HWND mode's picture). mutant.log: Fill wanted [0,0,960,540] seen Some([210,0,750,540]), FAILED; other boxes unchanged. The copy was restored and `cmp` printed IDENTICAL; after-mutant.log: all five boxes as in stretch.log, `1 passed`.

**Step 8, held frame and sync (Task 1, debug build):** heavy.log: `heavy pause engine="MediaFoundation" frame=1.0` (both pauses), `heavy resume position=2.9761639` (paused at 2.9761639), `held frame released after_ms=1006`. sync.log: `follower drift summary ticks=30 mean_drift_frames=0.78 max_drift_frames=4.74 seeks=0` and `mean 0.45 max 1.54 seeks=0`. Both passed on the first run (no repeat needed). **Task 2 not needed.**

**Task 3 mutant** (`Command::Refresh` draws nothing): mutant-3.log `Light pause Fill: wanted [0,0,960,540], seen Some([360,150,600,390])`, FAILED; restored (`cmp` IDENTICAL); after-mutant-3.log green. stretch-3.log (final code): `2 passed`; steps: before the first frame None [360,150,600,390]; Light pause Fill [0,0,960,540]; Heavy resume Uniform [210,0,750,540]; resized Fill [0,0,720,540]; resized None [240,150,480,390] (all seen exactly).

**Regression set (final code, each run alone):** `engine started engine="MediaFoundation"` on both slots in each; a_video_plays_on_media_foundation (12 of 12 in a loop, plus one run), loop_mode_turned_on_after_the_end..., a_heavy_pause... and the two-monitor test all `1 passed`. Heavy log: `media foundation output created` (04:23:49), `heavy pause position=3.4204769`, `frame=1.0`, `media foundation output released`, `media foundation output created` (04:23:56), `heavy resume position=3.4204769`, `held frame released after_ms=996`. Drift: mean 0.94 and 0.49 frames, max 4.09 and 1.78, 0 drift seeks (HWND mode D-048: mean 0.70/0.53, max 3.05/1.18; 04-81 E5: mean 3.73, max 9.62). `cargo xtask ci`: 2504 passed, 0 failed. No Rust Sucrose process left (tasklist). The screen saver was off at every run (`saver_running=False`); DISPLAY1 and DISPLAY9 were attached.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A frame of the previous media counted as the new media's first frame**
- **Found during:** Task 3 regression set (a_video_plays_on_media_foundation failed 3 of 4 runs: "the new file shows no first frame")
- **Issue:** with `has_started` meaning "first frame presented", a frame in flight when a new source was loaded set the flag for the new media, and the log line appeared once, not once per media.
- **Fix:** `Events` got a media generation (`reset_media` bumps it; the worker reads it before it takes a frame and gives it to `presented(generation)`); unit test `a_frame_taken_from_the_previous_media_is_not_the_new_medias_first_frame`. A frame taken between the reset and `SetSource` can still count; the window is microseconds.
- **Files modified:** crates/sucrose-engine-mf/src/player.rs
- **Commit:** 598ef8bd

**2. [Rule 1 - Test race] Use in place test used the second theme before every slot showed its first frame**
- **Found during:** the same runs
- **Issue:** the test waited for a first-frame line from any slot (renderer logs are combined) and then required two lines per slot; a slower follower had not presented its first frame yet, so it logged one line (HWND mode hid this with the engine's own first-frame event).
- **Fix:** it waits until every slot has logged a first frame before it uses the second theme. 12 of 12 loop runs passed afterwards.
- **Files modified:** apps/sucrose/tests/engines.rs (not in the plan's files_modified)
- **Commit:** 598ef8bd

**3. [Rule 2 - Verification] The Heavy test now asserts the output is released and created again**
- **Issue:** the plan's verify greps `media foundation output released` in the Heavy log, but the test printed only held-frame lines.
- **Fix:** it prints the `media foundation output` lines and asserts one release and at least two creations.
- **Files modified:** apps/sucrose/tests/engines.rs
- **Commit:** 598ef8bd

### Plan-order notes

- `Pace` and `IDLE` were needed by Task 1's render loop (an engine plays: vertical blank; no engine: 100 ms on commands), so the types came with Task 1. The functions `pace`, `OutputFault::of` and `Losses` were added as wrong-answer stubs with their three tests first (commit 89eb339a, RED: 3 failed), then implemented in 598ef8bd (24 and later 25 unit tests pass).
- Task 1 carried a temporary `#[allow(dead_code)]` on `VideoOutput` for the fields the rebuild reads; Task 3 removed it.

**Total deviations:** 3 auto-fixed (2 Rule 1, 1 Rule 2). **Impact:** all necessary for correctness of the new first-frame meaning and for the plan's own verification; no scope creep and no new crate.

## Line endings

All crate files and docs/DECISIONS.md were w/lf before and after; docs/FEATURES.md was w/crlf and stayed so (edited as bytes, no newline added at its end; CRLF was not touched elsewhere). `cargo fmt` through the wrapper rewrote nothing. No file needed a CRLF restore. .planning/STATE.md was already modified by the orchestrator before this run.

## Issues Encountered

- WaitForVBlank has no timeout in DXGI. Every stop and shutdown in the runs returned and no process was left, but if an output stopped delivering vertical blanks the worker would block in it; the join in `Player::shutdown` would wait with it. Not observed; recorded as a residual risk of T-04-179.
- The rebuild after a real lost device is untested by a run (see D6).

## Threat Flags

| Flag | File | Description |
|------|------|-------------|
| threat_flag: unbounded-wait | crates/sucrose-engine-mf/src/output.rs | `IDXGIOutput::WaitForVBlank` has no timeout; the plan's T-04-179 assumed every wait is bounded |

## Known Stubs

None.

## Next Phase Readiness

04-83 runs the maintainer's eye check (K1 the four modes on DISPLAY1, K2 the Heavy pause) and the measurement, and marks DESK-05 under the plan's complete rule. This plan marks nothing.

## Self-Check: PASSED

Created and modified files exist; commits eabac75e, 89eb339a, 598ef8bd and 3584f41d are ancestors of HEAD; Cargo.lock unchanged since e3f57bb9.
