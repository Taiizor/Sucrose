---
phase: 06-m5-macos
plan: 44
subsystem: infra
tags: [macos, libvlc, video, loader, app-bundle, codesign, volume, main-thread]

requires:
  - phase: 06-m5-macos
    provides: "06-33: the libVLC dmg pins, the vlc folder beside the programs, the set_nsobject binding; 06-31: c_vlc_draws, c_vlc_stop, c_capture_vlc; 06-43: VolumeAt::Engine"
provides:
  - "libVLC on macOS: search (two folders), VLC_PLUGIN_PATH, NSView output, own volume, safe end, start failure without a video output"
  - "Contents/Frameworks/vlc in Sucrose.app with every plugin, the GPL text and the source offer"
  - "Player test crates/sucrose-engine-vlc/tests/macos_player.rs (not yet run on a Mac)"
  - "D-047 amendment for macOS"
affects: [06-45, 06-46, 06-48, 06-51]

actuals:
  tokens: 35100
  tasks: 2
  commits: 4
plan_head_before: 0cad7c6e870374d1c7d39e5544b4c663a9fea3a7
plan_head_after: 76d765bef2efa545dd4a6426fa6582ea20c25aef
commits: 4

tech-stack:
  added: []
  patterns:
    - "A player dropped on the main thread ends on a helper thread while the main run loop turns, with a time limit; the library is leaked, not unloaded, when the limit passes"
    - "A hosted-Mac test that needs OpenGL starts itself again with a test-only interposer (DYLD_INSERT_LIBRARIES on the child only)"

key-files:
  created:
    - crates/sucrose-engine-vlc/build.rs
    - crates/sucrose-engine-vlc/tests/macos_player.rs
    - xtask/licenses/libvlc-COPYING.txt
  modified:
    - crates/sucrose-engine-vlc/src/loader.rs
    - crates/sucrose-engine-vlc/src/options.rs
    - crates/sucrose-engine-vlc/src/player.rs
    - crates/sucrose-engine-vlc/src/engine.rs
    - crates/sucrose-engine-vlc/Cargo.toml
    - apps/sucrose/build.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/render/audio.rs
    - apps/sucrose/src/engines.rs
    - xtask/src/app_bundle.rs
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md
    - Cargo.lock

key-decisions:
  - "D-047 amended (no new decision number): on macOS the player's own volume gets the cube root of the level, because libVLC cubes it"
  - "A libVLC picture counts on macOS only with a video output; 8 s without one is a failed start"
  - "app-bundle keeps VideoLAN's signature on every libVLC file where it verifies and signs only the others"

requirements-completed: []

coverage:
  - id: D1
    description: "On macOS libVLC is searched in <program>/vlc and <program>/../Frameworks/vlc only, with hints that name macOS's folders"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-vlc/src/loader.rs#the_macos_search_is_the_vlc_folder_and_the_bundle_frameworks_never_path"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-vlc/src/loader.rs#the_hints_of_macos_name_its_folders_and_the_others_stay"
        status: pass
    human_judgment: false
  - id: D2
    description: "libVLC plays in the surface's view on macOS, with the run paths and the plugin folder it needs, and the Windows controls"
    requirement: "MAC-02"
    verification:
      - kind: integration
        ref: "crates/sucrose-engine-vlc/tests/macos_player.rs (play, end and control checks; runs on a Mac with --ignored)"
        status: unknown
    human_judgment: true
    rationale: "Nothing ran on a Mac; 06-46's CI step at push 4 runs the test, on the hosted images with a software renderer only"
  - id: D3
    description: "Without a video output the first frame is not announced and the start fails after 8 s"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-vlc/src/player.rs#where_a_picture_needs_the_video_output_the_running_time_alone_announces_nothing"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-vlc/src/player.rs#an_input_that_stays_without_its_video_output_fails_after_the_limit"
        status: pass
    human_judgment: true
    rationale: "What libVLC reports on a Mac without accelerated OpenGL is shown by the test's first run at push 4"
  - id: D4
    description: "Ending a player never holds the main thread for more than 5 s"
    requirement: "MAC-02"
    verification: []
    human_judgment: true
    rationale: "The helper thread and the run loop exist on macOS only; type-checked and linted for both Apple targets, never run"
  - id: D5
    description: "The player's own volume is the cube root of the level where no session carries it"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-vlc/src/player.rs#a_volume_reaches_the_player_where_no_session_carries_it"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/render/audio.rs#an_engine_that_carries_its_volume_is_told_what_the_person_hears"
        status: pass
    human_judgment: true
    rationale: "What reaches the audio device is read in VLC's source only; 06-46 writes the real-Mac row"
  - id: D6
    description: "Sucrose.app carries libvlc, libvlccore and every plugin with its licence texts"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "xtask/src/app_bundle.rs#the_bundle_holds_libvlc_with_every_plugin"
        status: pass
    human_judgment: true
    rationale: "codesign and the deep verification of VideoLAN's signatures inside the app run on a Mac only"
  - id: D7
    description: "Windows libVLC playback is unchanged by the refactor of the player"
    verification:
      - kind: integration
        ref: "cargo test -p sucrose-engine-vlc --test player --test load -- --ignored (13 and 1 passed, dummy outputs)"
        status: pass
    human_judgment: false
  - id: D8
    description: "Seconds of the first start without a plugin cache, and VideoToolbox decoding (backstop truths)"
    verification: []
    human_judgment: true
    rationale: "Push 4 measures the first start; hardware decoding needs a real Mac"

duration: 26min
completed: 2026-12-25
status: complete
---

# Phase 6 Plan 44: libVLC on macOS Summary

**libVLC 3.0.24 is wired into the macOS desktop surface with its own volume, a timed stop off the main thread, a failed start where there is no accelerated OpenGL, and a place in Sucrose.app; all of its macOS code is type-checked and linted only, and first runs at push 4.**

## Performance

- **Duration:** 26 min
- **Started:** 2026-12-25T10:26:44Z
- **Completed:** 2026-12-25T10:52:30Z
- **Tasks:** 2
- **Files modified:** 16

## Accomplishments

- The empty macOS search of 06-33 is gone: `<program>/vlc`, then `<program>/../Frameworks/vlc`, never `PATH`, never VLC.app. The service now reports libVLC as installed where those files are. A file without code for the processor is `WrongArchitecture`.
- The renderer names the plugins in `VLC_PLUGIN_PATH` before it attaches its surface, gives libVLC the surface's `NSView`, and `sucrose` and the crate's tests carry the two run paths.
- A player dropped on the main thread stops and releases on a helper thread while the run loop turns, at most 5 s.
- Where no audio session exists, the player's volume is the cube root of the level (30 % is 67). The formula `volume * volume * volume` was read in VLC 3.0.24's `auhal.c`.
- `held_frame_above` is true on macOS too.
- `app-bundle` puts both libraries and every plugin into `Contents/Frameworks/vlc`, with `libVLC-COPYING.txt` and the source offer. No plugin cache is copied.
- D-047 has a dated amendment for macOS; ARCHITECTURE describes the engine paragraph, the Frameworks folder, the run path and the signing.

## Task Commits

1. **Task 1 (tracer): a video plays with libVLC in the surface** - `e538c17e` (feat)
2. **Task 2: volume, bundle, decision** - `1cb6fb0f` (test), `b697ada0` (feat)

Fix after the tasks: `76d765be` (test: the service's engine test had a macOS answer of 06-33 that is stale now).

The tracer gate ran the Task 1 verify command again after its commit (exit 0) before Task 2.

## TDD (Task 2)

RED (`1cb6fb0f`), against a linear volume and a `vlc_parts` that found nothing: `a_volume_reaches_the_player_where_no_session_carries_it` failed on "level 50: 50, expected 79", and `the_bundle_holds_libvlc_with_every_plugin` on "nothing placed: []". Both records (libtest JUnit of the built test binaries) got `RED_EVIDENCE_OK`. Semantic assessment: each target ran and failed on its planned assertion, with no load, compile or fixture fault. The records are in the ignored folder `.gsd/tdd-evidence/06-44/`. GREEN: `b697ada0`. No refactor commit.

## What was run and what was only read

Run here:
- both `<automated>` commands of the plan (exit 0). The first one failed once because a "Running" line of stderr split a "... ok" line in the log; the unchanged command passed on the next run.
- on Windows: `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, the crate's tests (49 and 12 passed), `cargo test -p xtask` (306 passed, 2 ignored), the `render::` tests (65 passed), `engines::` (39 passed).
- on Windows with the fetched libVLC: the ignored `player.rs` (13 passed) and `load.rs` (1 passed) tests on dummy outputs, no window and no sound.
- in the Linux container (rustc 1.100.1): clippy of the workspace natively and of `sucrose-engine-vlc` with all targets for `aarch64-apple-darwin` and `x86_64-apple-darwin`.

Only read, or not run at all:
- **nothing ran on a Mac**: not the player, the player test, the clang build of the interposer, `app-bundle` or `codesign`.
- VLC's sources (tag 3.0.24) were read for the volume, the vout's main-thread dispatches, the vout event of a new input and the screen saver option.
- the ignored Windows window test (`tests/window.rs`) was not run: it opens a desktop window.
- the whole workspace test suite is left to the orchestrator's gate.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] A Mac without accelerated OpenGL would have "played" a black wallpaper**
- **Found during:** Task 1
- **Issue:** the player announces its first frame from the running time too, so without a video output the service would have taken the wallpaper as playing.
- **Fix:** on macOS a frame counts only with a video output; after `FIRST_FRAME_LIMIT` (8 s, as the built-in player and the GIF renderer) without one, `start_failure` reports it. A resume starts the wait again.
- **Files modified:** crates/sucrose-engine-vlc/src/player.rs
- **Committed in:** `e538c17e`

**2. [Rule 3 - Blocking] The bundle had no licence text to copy**
- **Issue:** VideoLAN's dmgs hold none, and a Mac does not fetch the Windows archive whose `COPYING.txt` D-082 names.
- **Fix:** that file (GPL 2), with LF, is committed as `xtask/licenses/libvlc-COPYING.txt`.
- **Committed in:** `b697ada0`

### Differences from the plan's text

- `VLC_PLUGIN_PATH` is set earlier than "engine start": `engine::prepare_process` runs in `render.rs` before the message loop and the surface, so before AppKit can have threads (orchestrator note).
- Signing: the plan signs each libVLC file; the orchestrator's note says not to re-sign a vendor file whose signature verifies. Every file is in the signing order, `codesign --verify` runs 50 paths at a time, and only those that fail are signed. The app as a whole is still verified with `--deep --strict`. With `--sign identity`, VideoLAN's signature stays on those files.
- The player test starts itself twice: as the Mac is ("no video output checks passed": a picture or a start failure, and both ends under 5 s), and with `xtask/data/macos-probe/RoundCSoftGl.c`, built by clang into a per-process scratch folder, which prints "the pictures were drawn by ...". No product code knows of it.
- `loader::load_default` no longer warns "from a PATH folder" on macOS, where both folders are the program's own.
- Outside the plan's file list: `apps/sucrose/src/engines.rs` (its libVLC test), `apps/sucrose/src/render/audio.rs` (comments that became false) and the new licence file.
- Task 1 added `own_volume` passing the level through, so the test could read a volume back; Task 2 replaced the curve.

**Total deviations:** 2 auto-fixed (1 missing critical, 1 blocking).
**Impact on plan:** none on its scope.

## Threat Model

- T-06-91: two fixed folders, no `PATH`; `VLC_PLUGIN_PATH` is overwritten before any libVLC instance.
- T-06-92: helper thread, turning run loop, 5 s limit; tested on a Mac only from push 4.
- T-06-SC: no new package; `Cargo.lock` still has 982.

## Issues Encountered

- One narrow case is not handled: a display change (`set_size`, main thread) takes the player's lock. If another thread holds it for a new source while libVLC's video output is still opening, each waits for the other. It needs a resize within the first moment of a new source; not observed (it cannot be, without a Mac).

## Names later plans rely on

No name was renamed.
- `loader::macos_folders` (private), `loader::set_plugin_folder(library)`, `engine::prepare_process`, `Player::{set_volume, volume, loop_control_available}`, `player::{FIRST_FRAME_LIMIT, STOP_LIMIT}`, `options::{instance_args_for, NOT_ON_MACOS}`, `player_volume_at` in `render.rs`, `vlc_parts` in `app_bundle.rs`.
- Test `macos_player` of `sucrose-engine-vlc` (the AVFoundation crate has a test of the same name, so `cargo test --workspace --test macos_player -- --ignored` runs both). It needs `target/debug/vlc/`, `target/macos-video/tone.mp4` and `target/tone-video/Library/tone-video/tone.avi`, and `clang`.
- Its lines: `vlc_player: play checks passed`, `end checks passed`, `control checks passed`, `no video output checks passed`, `the pictures were drawn by ...`, `timed out`.
- `xtask/licenses/libvlc-COPYING.txt`. `app-bundle` now fails without `target/<profile>/vlc`.
- For 06-46: `apps/sucrose/tests/common/mod.rs` still says "libVLC is not in the macOS build yet" (06-46 rewrites it).

## Next

Not proven yet, and the runner line that will prove it (push 4, 06-46's step):
- The dylibs load through the run paths, the plugins are found and a picture reaches the surface: `first picture after N ms`, `surface copy held=...`.
- A Mac without accelerated OpenGL gives a failure and ends: `as this Mac is, a start failure after N ms`, the two `ended ... in N ms` lines, `no video output checks passed`.
- The stop on the helper thread stays under 5 s on all images: the `ended` lines.
- Loop through libvlccore, stretch, brightness, speed, pauses, volume 79 and 67, mute: `control checks passed`.
- Whether `app-bundle`'s deep verification accepts VideoLAN's signatures inside the ad hoc signed app: its "libVLC: N files keep a signature that verifies" line and "built ...". If it does not, sign every file as for libmpv.
- What the audio device gets (cubic or linear), the held frame on real hardware and VideoToolbox: a real Mac (06-46 writes the rows).

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

## Self-Check: PASSED

The three created files and the four commits were found (checked after writing).

---
*Phase: 06-m5-macos*
*Completed: 2026-12-25*
