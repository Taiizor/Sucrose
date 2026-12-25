---
phase: 06-m5-macos
plan: 45
subsystem: infra
tags: [macos, gif, core-animation, calayer, cgimage, objc2, retina, engine]

requires:
  - phase: 06-m5-macos
    provides: "06-42: sucrose_engine::fit::layer_rect and the layer pattern of the AVFoundation player; 06-43: the built-in player's ready state with the macOS version; 06-14: Assignment.picture for a Span"
provides:
  - "present::LayerPresenter: the built-in GIF renderer on macOS, a Core Animation layer in the surface's engine view"
  - "Presenter::draw_size and GifPump::follow_size: frames are prepared for the view in backing pixels and follow a new scale"
  - "The service reports the built-in GIF renderer on macOS as ready with the version of macOS"
  - "Runner test crates/sucrose-engine-gif/tests/macos_present.rs (not yet run on a Mac)"
  - "D-086"
affects: [06-46, 06-48, 06-51]

actuals:
  tokens: 22016
  tasks: 2
  commits: 3
plan_head_before: 2518edd281cb8e67303b7b34932ba0bfcc07a065
plan_head_after: 00e062e56e1969f3b232bc1f42287920b9cec9ee
commits: 3

tech-stack:
  added: []
  patterns:
    - "A decoded buffer moves into a CGDataProvider whose release callback drops the box; the CGImage is the layer's contents"
    - "A presenter that knows its own size says it (draw_size); the pump asks at every wake, Windows presenters answer None"

key-files:
  created:
    - crates/sucrose-engine-gif/src/present/layer.rs
    - crates/sucrose-engine-gif/tests/macos_present.rs
  modified:
    - crates/sucrose-engine-gif/src/engine.rs
    - crates/sucrose-engine-gif/src/present.rs
    - crates/sucrose-engine-gif/src/lib.rs
    - crates/sucrose-engine-gif/Cargo.toml
    - apps/sucrose/src/engines.rs
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md
    - Cargo.lock

key-decisions:
  - "D-086: the built-in GIF renderer on macOS is a Core Animation layer over the shared decoder and pump"
  - "follow_size also calls the presenter's resize at every wake, so a view with the same pixels and other points is placed anew"
  - "The runner's memory check gives the presenter 300 frames of 1920x1080 directly, not through the decoder, whose scaling is unoptimized code of this crate in a debug build (about 0.1 s a frame on the development machine)"

requirements-completed: []

coverage:
  - id: D1
    description: "A GIF set to XavierLive or VexanaLive plays on macOS: the start through the layer presenter, two passes in order, one first-frame report, a picture on the desktop"
    requirement: "MAC-02"
    verification:
      - kind: integration
        ref: "crates/sucrose-engine-gif/tests/macos_present.rs (layer checks; runs on a Mac with --ignored)"
        status: unknown
    human_judgment: true
    rationale: "The macOS code is type-checked and linted only; its first run is push 4 (plan 06-46)"
  - id: D2
    description: "Stretch rectangles, 2x, a still picture that follows its view, pace, pauses, a rectangle change on resume and memory on the layer"
    requirement: "MAC-02"
    verification:
      - kind: integration
        ref: "crates/sucrose-engine-gif/tests/macos_present.rs (fit, pace, pause and memory checks; runs on a Mac with --ignored)"
        status: unknown
    human_judgment: true
    rationale: "Not run yet: push 4 (plan 06-46). Pace and energy on a ProMotion display need a real Mac"
  - id: D3
    description: "A new size of the presenter reopens the decoder at the frame on screen, an unchanged one changes nothing, and a one-frame GIF is drawn once more without a timer"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-gif/src/engine.rs#a_new_scale_reopens_the_decoder_at_the_frame_on_screen"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-gif/src/engine.rs#a_wake_without_a_new_size_changes_nothing"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-gif/src/engine.rs#a_single_frame_is_redrawn_once_for_a_new_size_and_still_starts_no_timer"
        status: pass
    human_judgment: false
  - id: D4
    description: "The bound of the frames is the presenter's own size where it names one, else the surface rectangle; Windows behaves as before"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-gif/src/engine.rs#the_surface_rectangle_is_the_bound_of_a_presenter_without_a_size_of_its_own"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-gif/src/engine.rs#a_presenter_with_a_size_of_its_own_decides_the_bound"
        status: pass
    human_judgment: false
  - id: D5
    description: "The service reports the built-in GIF renderer ready: with the macOS version on macOS, without one on Windows"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/engines.rs#the_built_in_gif_renderer_is_ready_with_the_system_version_on_macos (run on Windows; the macOS arm is linted only)"
        status: pass
    human_judgment: false

duration: 25min
completed: 2026-12-25
status: complete
---

# Phase 06 Plan 45: The built-in GIF renderer on macOS Summary

**A Core Animation presenter for the built-in GIF renderer: the decoded frame moves into a CGImage on a layer in the surface's view, the decoder and pump are the Windows ones, and frames follow the view's size in backing pixels. The macOS code is linted only and has not run.**

## Performance

- **Duration:** 25 min
- **Started:** 2026-12-25T11:04:14Z
- **Completed:** 2026-12-25T11:28:49Z
- **Tasks:** 2
- **Files modified:** 10

## Accomplishments

- `LayerPresenter`: a black host layer that follows the engine view and clips one picture layer; premultiplied BGRA in sRGB; the buffer is freed by the data provider's release callback; layer changes run in a `CATransaction` without actions.
- `engine::start_on` is the start Windows and macOS share; `BUILT` is true on both; `render.rs` needed no change.
- A new size of the presenter (a new backing scale, a resized view) prepares the frame on screen again at the next wake, also for a one-frame GIF. Windows presenters name no size, so nothing changes there.
- The service reports the renderer on macOS as ready with the version of macOS.

## Task Commits

1. **Task 1: a GIF plays on a layer in the surface** - `16c1e9b9` (feat)
2. **Task 2: stretch, scale changes, pauses, memory, the decision** - `f8f6d0eb` (test, RED), `00e062e5` (feat, GREEN)

RED (`f8f6d0eb`): `a_new_scale_reopens_the_decoder_at_the_frame_on_screen` failed because no decoder was reopened on a wake (1 against 2), and the scale case added to the single-frame test never got a third frame. `a_wake_without_a_new_size_changes_nothing` passed already: it guards against reopening too often. No REFACTOR commit.

The tracer gate after Task 1 (interactive, end-of-phase, automated verify only): the verify passed on the committed tree, so Task 2 followed without a checkpoint.

## What was run and what was only read

- Run on Windows: `cargo test -p sucrose-engine-gif` (51 unit and 9 format tests pass, `macos_present` says it is macOS only), `cargo test -p sucrose -- engines::` (39 pass), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`.
- Run in the Linux container: the workspace clippy natively, clippy of `sucrose-engine-gif` with all targets for `aarch64-apple-darwin` and `x86_64-apple-darwin`, and the orchestrator's script that lints `apps/sucrose` with all targets for `aarch64-apple-darwin`. All without warnings.
- Cargo.lock keeps 982 packages; only the dependency list of `sucrose-engine-gif` grew.
- Not run: any macOS code. The workspace test suite as a whole was not run (the orchestrator's gate).

## Decisions Made

- D-086 (the next free number at write time).
- See `key-decisions` for the two implementation choices.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] A third macOS dev-dependency and more binding features**
- **Found during:** Task 1
- **Issue:** the job the runner test builds needs `ProfileKind` of `sucrose-engine-web`, which `sucrose-ipc` does not re-export; the plan named `sysinfo` and `tracing-subscriber` only. The bindings also need `objc2-app-kit`'s `objc2-quartz-core`, `objc2-foundation`'s `NSArray` and `NSGeometry`, `objc2-core-graphics`' `CGColor` and a direct `objc2-core-foundation`.
- **Fix:** added `sucrose-engine-web` to the macOS dev-dependencies and listed the features.
- **Files modified:** crates/sucrose-engine-gif/Cargo.toml, Cargo.lock
- **Verification:** package count 982; Apple clippy passes.
- **Committed in:** 16c1e9b9

---

**Total deviations:** 1 auto-fixed (blocking).
**Impact on plan:** no new package and no scope change.

## Issues Encountered

- The plan's truth "no held window is needed" holds for the engine: the layer keeps the last frame by itself. The renderer (`apps/sucrose/src/render/heavy.rs`) still captures and holds a copy in its two-step Heavy pause for every engine, this one included, so on macOS that copy (about 4 bytes a pixel of the display) exists during a Heavy pause. Not changed: the file is outside this plan. D-086 says it this way.
- Note (2026-12-25, review of this plan): the plan's truth "a pause before the first frame waits for it" is not what the pump does. While it is paused it shows nothing, also when no frame was shown yet: the first frame comes, and is reported, with the resume, which plays from the start. A Heavy step after such a pause ends the decode thread as after any other. The pump is shared with Windows and was not changed.

## Findings outside this plan

- `apps/sucrose/tests/common/mod.rs`: the macOS skip text of `Need::BuiltInGif` still says the renderer is not built for macOS. Plan 06-46 changes that text.
- `apps/sucrose/tests/portal.rs`, doc comment of `a_stretch_and_a_layout_change_reach_the_running_renderer_without_a_restart`: it says the built-in renderer "comes in Round C" on macOS. 06-48 edits that file.
- `docs/FEATURES.md` has no macOS sentence on the built-in GIF renderer yet; 06-46 writes it from the runner record.

## Names later plans rely on

No name of the plan was renamed. New public names and lines:

- `sucrose_engine_gif::present::LayerPresenter` (macOS), `open(parent, stretch, wake)`; `Presenter::draw_size`.
- `GifPump::decoding()` (new, not in the plan): whether a decode thread runs.
- `engine::start_on`, `engine::first_bound`, `GifPump::follow_size` (private).
- `BUILT` is true on macOS; `apps/sucrose/src/engines.rs` has `built_in_state(built, system)`, which replaces `built_in_video_state`; `built_in_gif_state(built, system)`.
- Test `-p sucrose-engine-gif --test macos_present -- --ignored`, no fixtures needed. Lines: `macos_present: layer checks passed`, `fit checks passed`, `pace checks passed`, `pause checks passed`, `memory checks passed`, `macos_present: timed out` (240 s).

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

## Next

Not proven until 06-46's step runs `macos_present` at push 4:

- layer: the start through `engine::start`, the frames read back from the layer's image in order, a picture in the window server's copy, the layers gone after close;
- fit: the layer rectangles of the four modes (and at 2x where there is a virtual display), and that the view's own notification wakes the pump for a still picture;
- pace: one pass of 20 frames at 50 ms and at 0 ms takes between its delays and twice them (printed);
- pause: Light, Heavy, Heavy twice, Heavy before the first frame, a resume with a smaller rectangle;
- memory: less than 64 MB growth between frame 10 and frame 300 (both printed);
- the objc2 message checks of a debug build on the layer, image and notification calls.

For a real Mac (06-REAL-MAC.md, rows are 06-46's): the pace on a ProMotion display and the energy of a playing GIF.

MAC-02 stays out of `requirements-completed`: only 06-51 decides it.

## Self-Check: PASSED

The two created files exist and the three task commits are ancestors of HEAD.
