---
phase: 06-m5-macos
plan: 42
subsystem: infra
tags: [macos, avfoundation, avplayerlooper, coremedia, objc2, video, engine, mp4, webm]

# Dependency graph
requires:
  - phase: 06-m5-macos
    provides: "06-30 and 06-31: MakeVideo.swift and the probe keys c_avf_plays, c_avf_loop, c_capture_avf; the macOS desktop surface and its engine view"
provides:
  - "Crate sucrose-engine-avf: the built-in video player of macOS (NebulaLive) behind Engine, EngineClock and SurfacePump"
  - "sucrose_engine::fit::layer_rect: the rectangle of a layer in points for the four stretch modes"
  - "sucrose_engine_avf::refusal: what the player cannot play, read from a file's bytes"
  - "Test program macos_player (play, fit, loop, pause, refusal and file checks; runs on a Mac with --ignored)"
affects: [06-43, 06-45, 06-46, 06-51]

# Actuals (chars/4 over the realized diff of the four task commits)
actuals:
  tokens: 45000
  tasks: 2
  commits: 4
commits: 4
plan_head_before: ca0c36476e7238360cf77aea8708d69921f7f199
plan_head_after: b4c89a34a8d84b49d041ea41647687bae3711fec

# Tech tracking
tech-stack:
  added: [objc2-av-foundation 0.3.2, objc2-core-media 0.3.2]
  patterns:
    - "A player bound to the main thread publishes its state behind a mutex; the handle reads it and the clock from the item's CoreMedia timebase"
    - "Where a binding's crate feature would add lock entries, the few messages are declared with msg_send and their type encodings"

key-files:
  created:
    - crates/sucrose-engine-avf/Cargo.toml
    - crates/sucrose-engine-avf/src/lib.rs
    - crates/sucrose-engine-avf/src/engine.rs
    - crates/sucrose-engine-avf/src/player.rs
    - crates/sucrose-engine-avf/src/player/macos.rs
    - crates/sucrose-engine-avf/src/refusal.rs
    - crates/sucrose-engine-avf/tests/macos_player.rs
  modified:
    - Cargo.toml
    - Cargo.lock
    - crates/sucrose-engine/src/fit.rs
    - docs/ARCHITECTURE.md
    - CLAUDE.md

key-decisions:
  - "Loop Mode uses AVPlayerLooper: its longest gap over the four images was 363 ms, the seek's 688 ms; both are over 100 ms, so no wrap is claimed gapless"
  - "objc2-av-foundation is built without its objc2-core-media feature; timebase, duration and seek are declared by hand, so Cargo.lock holds exactly the two named packages"
  - "The player's state is polled on the pump's turns; block observers only wake it, and nothing is observed by key"
  - "A seek is sent only to a player and item that are ready, because AVFoundation raises an exception otherwise"

requirements-completed: []

coverage:
  - id: D1
    description: "The four stretch modes give a layer the rectangles of sucrose_engine::fit in points, also at 2x and for a rotated picture"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine/src/fit.rs#none_is_one_video_pixel_to_one_display_pixel_at_2x"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-avf/src/player.rs#a_rotated_picture_is_fitted_after_its_rotation"
        status: pass
    human_judgment: false
  - id: D2
    description: "The loop, end and Heavy pause rules, the published state and the engine handle"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-engine-avf (19 tests on Windows)"
        status: pass
    human_judgment: false
  - id: D3
    description: "A WebM, Matroska, VP8, VP9 or unsupported AV1 file is refused from its bytes, whatever its name; a cut or nested file is read within bounds"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-avf/src/refusal.rs#a_cut_or_nested_file_is_read_within_its_bounds"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-avf/src/refusal.rs#a_vp9_track_in_an_mp4_is_refused"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-avf/src/refusal.rs#a_webm_is_refused_whatever_its_name_says"
        status: pass
    human_judgment: false
  - id: D4
    description: "AVFoundation plays a file in the desktop surface with its clock, stretch, loop, pause, speed and new-file rules"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "crates/sucrose-engine-avf/tests/macos_player.rs: not run yet, its CI step is 06-46's (push 4)"
        status: unknown
    human_judgment: true
    rationale: "The player has never run: macOS code of this plan was only type-checked and linted for both Apple targets"
  - id: D5
    description: "Hardware decoding, HDR, the smoothness of a variable frame rate, and sleep and wake with a playing file"
    verification: []
    human_judgment: true
    rationale: "Backstop truth of the plan: a real Mac"

# Metrics
duration: 43min
completed: 2026-12-25
status: complete
---

# Phase 6 Plan 42: The built-in video player of macOS Summary

**New crate sucrose-engine-avf: AVQueuePlayer and AVPlayerLayer in the desktop surface with the Windows built-in player's loop, stretch, pause and clock rules, and a byte reader for the files it cannot play; built and tested on Windows, linted for both Apple targets, never run on a Mac yet.**

## Performance

- **Duration:** about 43 min (with one session restart during Task 2)
- **Started:** 2026-12-25T08:23:32Z
- **Completed:** 2026-12-25T09:06:08Z
- **Tasks:** 2
- **Files:** 12 (7 new)

## Accomplishments

- The engine handle (any thread) queues commands; the pump on the main thread carries them out; the position is read from the item's timebase.
- Loop Mode through AVPlayerLooper, changed during a pass counted from its end; Light and Heavy pause; speed; a new file in the same player (D-26).
- `refusal()` reads an EBML DocType, or the codec of the first enabled video track of an MP4 or MOV, within 64 boxes a level and 1 MiB.
- `macos_player` with the six `... checks passed` lines and a 300 s watchdog.

## Task Commits

1. **Task 1: a file plays in the surface and its clock can be read (tracer)** - `5e069134` (feat). The tracer gate reran Task 1's verify command after the commit: passed.
2. **Task 2: loops, pauses, speed, a new file, the refusal (tdd)** - `858f0a43` (test), `2183822d` (feat), `b4c89a34` (fix)

TDD: the `test` commit's 8 failing tests failed on their assertions against compiling placeholders; the negative test `an_h264_mp4_is_not_refused` passed against them, as it must. GSD's RED classifier has no libtest adapter, so this was judged from the output. No refactor commit.

## What was run and what was only read

Run, on Windows: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p sucrose-engine -p sucrose-engine-avf` (73 and 19 passed; `macos_player` says it is macOS only). Run, in the Linux container (rustc 1.100.1): workspace clippy natively, and clippy of `sucrose-engine-avf --all-targets` for `aarch64-apple-darwin` and `x86_64-apple-darwin`. `cargo tree -d --target all` named the same packages before and after Task 1. Acceptance greps of both tasks pass.

Not run: anything of `player/macos.rs`, `av1_decoder` on macOS and the body of `macos_player`. The whole workspace test run is the orchestrator's gate.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] CoreMedia calls declared by hand, so that Cargo.lock stays at 982**
- **Found during:** Task 1
- **Issue:** with the plan's av-foundation feature `objc2-core-media`, Cargo.lock grew to 984: CoreMedia's `objc2` feature has weak features that record `objc2-core-audio` and `objc2-core-audio-types` in the lock file, although neither is compiled for any target. The plan's verify command wants 982, and T-06-SC stops at a blocking checkpoint for any other package.
- **Fix:** the feature is not enabled. `timebase`, `duration` and `seekToTime:toleranceBefore:toleranceAfter:completionHandler:` are `msg_send!` calls in `player/macos.rs` (`mod core_media`) with the encodings of objc2-core-media's own declarations.
- **For the maintainer (optional):** both crates are Approved in 06-RESEARCH's audit and planned for Round D. Once they are in the lock anyway, the typed calls can replace the module.
- **Committed in:** `5e069134`

**2. [Orchestrator note] No key-value observer**
- **Found during:** Task 1
- **Issue:** the plan names KVO through an NSObject subclass; the orchestrator's note asks for block observers and polling.
- **Fix:** the pump reads status, ready-for-display, current item and presentation size on its turns (20 ms while starting, 100 ms while playing, none while paused or ended); notifications of the view, its window and the item's end wake it.
- **Committed in:** `5e069134`, `2183822d`

**3. [Rule 1 - Bug] A seek before the player is ready would end the renderer**
- **Found during:** review after Task 2
- **Issue:** AVFoundation raises an exception for a seek with a completion handler before the player is ready to play; a follower's seek could arrive then.
- **Fix:** such a jump is dropped; a Heavy resume waits until it can seek. `macos_player` checks an early and an exact seek.
- **Committed in:** `b4c89a34`

**4. [Rule 2 - Correctness] A Heavy pause takes the first frame away in the handle**
- **Issue:** the renderer asks `shows_resumed_picture` from the surface thread, possibly before the pump took the queued pause and resume; the held frame could go too early.
- **Fix:** `Published::let_go` runs in `set_paused` itself; the pump takes queued commands before every look.
- **Committed in:** `2183822d`

### Smaller differences

- No seek-to-start route in the code: `c_avf_loop` chose the looper for this and every image, so the state machine drives only it. The comment at the route names both numbers.
- `sucrose-platform` is a normal dependency (the hooks' types), `sucrose-engine-web` a macOS dev-dependency (the test's job names a `ProfileKind`), `libloading` (already in the lock) a macOS dependency for VideoToolbox.
- No workspace dependency entry for `sucrose-engine-avf`: cargo warns about an entry nothing uses.
- Task 2's verify command, as written, failed on a line cargo's stderr cut into (`... Runningok`), in two runs out of two. It was run with stdout in `06-42-2.log` and stderr in `06-42-2.err`, with `FAILED` looked for in both; everything else of the command is unchanged.

---

**Total deviations:** 4 auto-fixed (1 blocking, 1 bug, 1 correctness, 1 orchestrator instruction) and the smaller differences.
**Impact on plan:** the plan's design and package list hold; no scope added.

## Issues Encountered

- Every clippy run on this machine now prints one warning about a corrupt incremental cache of `sucrose-portal` under `target/debug/incremental` (from the interrupted session). The compiler ignores the file; nothing under `target/` was deleted.

## Probe facts this plan used

- `c_avf_plays`: `h264:yes` and `avi:yes` on all four images, `webm:no` on all four. So no image would make the Portal's sentence about WebM too strict.
- `c_avf_loop`: looper 141, 168, 236, 363 ms; seek 170, 177, 235, 688 ms.
- `c_capture_avf`: `held` on all four, so a Heavy pause can hold the frame.

## Known Stubs

None. The service still reports the built-in video player as not in this build on macOS; 06-43 connects it, as planned.

## Names later plans rely on

- Crate `sucrose-engine-avf`: `BUILT`; `engine::{start, AvfEngine, AvfPump (macOS), local_file, NAME ("AVFoundation"), AVF_TIMER (102), Wake}`; `player::{Published, Command, Playback, LoopStep, TimeSource, presented_size, cannot_play, FIRST_FRAME_LIMIT}`; `refusal::{refusal, Refusal::{Matroska, Codec(String)}, av1_decoder, BOXES, READ_LIMIT}`.
- `engine::start(wid, &assignment, hooks: SurfaceHooks)` takes the hooks (Media Foundation's `start` does not). The engine reports its first frame and a failure through its clock and never calls `on_playing`.
- 06-43 adds `sucrose-engine-avf = { path = "crates/sucrose-engine-avf" }` to the workspace dependencies.
- `sucrose_engine::fit::layer_rect(stretch, picture, view_points, scale)` returns left, top, right, bottom in points (06-45).
- Test `-p sucrose-engine-avf --test macos_player -- --ignored`; it needs `target/macos-video` (MakeVideo.swift) and `target/tone-video` (`cargo xtask synth-library ... --select tone-video`). Lines: `macos_player: play|fit|loop|pause|refusal|file checks passed`, `macos_player: timed out`. A virtual 2x display, when there is one, adds the 2x play and fit checks.
- A failed start reads: `macOS's built-in player can't play this video: <reason>. Choose mpv in Wallpaper settings.`

## User Setup Required

None - no external service configuration required.

## Next

Not proven until 06-46's step runs `macos_player` at push 4:

- play: the clock runs as time does, and the hand-declared messages pass objc2's encoding check (a debug build);
- fit: the layer's rectangles and `videoRect`, the host layer's size, at 1x and at 2x;
- loop: the gap per file (printed), that `disableLooping` with a pausing queue keeps the last frame, and that the end is reported;
- pause: a paused item becomes ready for display, a Heavy resume seeks and shows, the early seek is dropped;
- refusal: what AVPlayerLooper does with the bare WebM header (a status, as expected, or an exception that ends the program), within 8 s;
- file: odd, rotated, variable frame rate, silent, short and a second file.

For 06-46: add rows to 06-REAL-MAC.md for the loop's gap with hardware decoding (both routes were over 100 ms on the images) and for hardware decoding, HDR, a variable frame rate's smoothness and sleep and wake with a playing file.

MAC-02 stays out of `requirements-completed`: only 06-51 decides it.

## Self-Check: PASSED

The seven created files exist and the four task commits are ancestors of HEAD.
