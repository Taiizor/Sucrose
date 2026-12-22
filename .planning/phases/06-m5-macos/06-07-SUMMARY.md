---
phase: 06-m5-macos
plan: 07
subsystem: infra
tags: [macos, libmpv, render-api, opengl, nsopengl, render-thread, objc2, appkit, retina]

requires:
  - phase: 06-05
    provides: "DesktopSurface on macOS: native_handle() is the content NSView with exposed provenance; set_rect"
  - phase: 06-06
    provides: "the render API bindings, the macOS loader, the test binaries' run paths, vo=libmpv"
  - phase: 06-01
    provides: "06-PROBE.md gl_context: software on all four hosted images"
provides:
  - "macos::Presenter: an NSOpenGL context on the surface's view and an mpv-render thread that draws mpv's frames into it"
  - "PlayerError::RenderContext; Player::rendered_frames and rendered_size (macOS, test-support)"
  - "tests/macos_render.rs, the engine-level render test for the macOS runners"
  - "D-074 (render API, NSOpenGL, frame timing)"
affects: [06-08, Round B, Round C engines, real-Mac session]

actuals:
  tokens: 10924
  tasks: 3
  commits: 3

commits: 3
plan_head_before: ffafab7422dbee3ee57ddd6109d2101e14f9b2f5
plan_head_after: b9a02bd6f32fe694cf37787712d9696b35c31a01

tech-stack:
  added: [block2 0.6.2 (direct use; already in Cargo.lock)]
  patterns:
    - "A GL context shared with the main thread is guarded by a draw mutex plus a turnstile, so the render thread cannot starve the main thread"
    - "An AppKit selector whose binding needs an unlocked crate is sent with msg_send, not by adding the crate"

key-files:
  created:
    - crates/sucrose-engine-mpv/src/macos.rs
    - crates/sucrose-engine-mpv/tests/macos_render.rs
  modified:
    - crates/sucrose-engine-mpv/src/player.rs
    - crates/sucrose-engine-mpv/src/lib.rs
    - crates/sucrose-engine-mpv/Cargo.toml
    - Cargo.toml
    - Cargo.lock
    - docs/ARCHITECTURE.md
    - docs/DECISIONS.md

key-decisions:
  - "mpv draws on macOS through the render API into an NSOpenGL context on its own render thread; BLOCK_FOR_TARGET_TIME is off and the player sets video-timing-offset=0, so the draw lock is never held across mpv's wait (D-074)"
  - "No CPU (software render API) path: every hosted image has an OpenGL context; the hosted runners run the software OpenGL renderer only, so the accelerated path is proven by nobody before the real-Mac session"

patterns-established:
  - "mpv's update callback only sets a flag and notifies; every mpv_render_* call runs on the render thread with its GL context current"

requirements-completed: []

coverage:
  - id: D1
    description: "A macOS player draws a file into the surface's view through the render API: GL context, render thread, first-frame log"
    requirement: MAC-02
    verification:
      - kind: other
        ref: "cargo clippy -p sucrose-engine-mpv --all-targets -- -D warnings for aarch64-apple-darwin and x86_64-apple-darwin in the rust container"
        status: pass
      - kind: integration
        ref: "crates/sucrose-engine-mpv/tests/macos_render.rs (--ignored, first run on a macOS runner at 06-08's push)"
        status: unknown
    human_judgment: true
    rationale: "Linted for both Apple targets, never run; the test counts drawn frames and does not read pixels, so a visible picture needs the 06-08 screenshot or a real Mac"
  - id: D2
    description: "The picture follows the surface's size, and teardown frees the render context on its thread before the handle"
    requirement: MAC-02
    verification:
      - kind: integration
        ref: "crates/sucrose-engine-mpv/tests/macos_render.rs (--ignored, first run at 06-08's push)"
        status: unknown
    human_judgment: true
    rationale: "Not run on a Mac"
  - id: D3
    description: "Without an OpenGL context open fails with PlayerError::RenderContext naming both pixel formats"
    requirement: MAC-02
    verification: []
    human_judgment: true
    rationale: "No hosted image lacks OpenGL, so no runner reaches this error path; it was only read"
  - id: D4
    description: "Windows keeps its wid path and behavior"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-engine-mpv: 46 and 67 passed, 0 failed"
        status: pass
      - kind: integration
        ref: "cargo test -p sucrose-engine-mpv -- --ignored: load 1, options 15, deny_list 1 passed, 0 failed"
        status: pass
    human_judgment: false
  - id: D5
    description: "No software render path was added, as 06-PROBE.md found OpenGL on every image"
    verification:
      - kind: other
        ref: "grep -c MPV_RENDER_API_TYPE_SW crates/sucrose-engine-mpv/src/macos.rs == 0"
        status: pass
    human_judgment: false

duration: 32min
completed: 2026-12-22
status: complete
---

# Phase 6 Plan 07: libmpv render-API player on macOS Summary

**On macOS the mpv player now puts an NSOpenGL context on the desktop surface's view and draws mpv's frames there from a render thread of its own, following the view's size; the code is linted for both Apple targets and has not run on a Mac**

## Performance

- **Duration:** 32 min
- **Started:** 2026-12-22T16:41:31Z
- **Completed:** 2026-12-22T17:11:10Z
- **Tasks:** 3 of 3 (Task 3 adds no code)
- **Files modified:** 11 in the three commits

## Accomplishments

- `Player::open` keeps its signature. On macOS `wid` is the content `NSView`; after `mpv_initialize` the player creates `macos::Presenter`: a 3.2 core context (accelerated, else Apple's software renderer), swap interval 1, and the "mpv-render" thread, which creates, uses and frees mpv's render context and logs `mpv rendered first frame` once per file.
- A new frame of the view, a new backing scale of its window and a change of the window's visibility update the context on the main thread and draw the last frame again at the size in backing pixels, also while paused.
- Without an OpenGL context, or when mpv refuses the render context, `open` returns `PlayerError::RenderContext`, which the engine reports as a start failure. No thread or context stays behind.
- Dropping the player removes the observers, ends the render thread (which frees the render context with the GL context current) and only then destroys the handle.

sw render path: not needed (gl_context: macos-latest=software macos-15=software macos-15-intel=software macos-26-intel=software)

**What the runners will prove and what they will not:** every hosted image has no accelerated OpenGL pixel format, so on every runner the fallback (Apple Software Renderer) is what runs. The accelerated path, hardware decoding and frame pacing are proven by nobody before the real-Mac session.

## Task Commits

1. **Task 1: a file is drawn into the surface's view through the render API** (tracer) - `d2e2db24` (feat)
2. **Task 2: the picture follows the surface, the runner test, the docs** - `000c5f6d` (feat)
3. **Task 3: software render path** - no commit: the probe found OpenGL, so no code

After the tasks, on reading the module a second time: `b9a02bd6` (fix, the visibility observer).

Tracer feedback gate (`end-of-phase`, automated verify only): Task 1's verify command was run again on the committed tree, exit 0, then Task 2 started.

## Threading and lifetime (checked against render.h, render_gl.h and the locked crate sources)

- The update callback sets a flag and notifies a Condvar. No mpv function is called from it.
- The render thread calls nothing of libmpv but `mpv_render_*` (and `mpv_error_string`, which takes no handle). It holds no lock while it waits.
- `draw` guards the GL context; the observers on the main thread take it through a turnstile. They run on the main thread only and call no mpv function, so `stop`, which joins the thread, cannot wait on them.
- `mpv_render_context_render` would block until the frame's time while `draw` is held, so `MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME` is 0 and the player sets `video-timing-offset=0` (the option name is in all three pinned binaries).
- Every iteration of the render thread has an autorelease pool.
- `hwdec` is `auto-safe` when hardware decoding is on; mpv falls back to software decoding by itself. Not run on a Mac.

## What was run

On the Windows host:

- All three task verify commands, exit 0. `cargo test -p sucrose-engine-mpv`: 46 and 67 passed, 0 failed, `macos_render: skipped, macOS only`.
- `cargo test -p sucrose-engine-mpv -- --ignored` (headless, `vo=null`): load 1, options 15, deny_list 1 passed, 0 failed.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings`: clean. Cargo.lock has 976 packages.

In the Linux container (`rustc 1.100.1`): clippy `-D warnings` of the engine crate, all targets, for Linux and both Apple targets; and the library alone (without `test-support`) for both Apple targets: clean.

`SAFETY:` comments in `macos.rs`: 22; `unsafe {` blocks: 18.

Not run: `cargo test --workspace` (the orchestrator's gate) and any macOS code, so also not the context setup, the notifications, the swap-interval message, the run paths, the picture or the teardown.

## Decisions Made

D-074 (render API, NSOpenGL, render thread, frame timing).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The binding of the swap interval needs a crate that is not locked**
- **Found during:** Task 1
- **Issue:** `NSOpenGLContext::setValues_forParameter` is behind the `objc2-open-gl` feature; that crate is not in Cargo.lock.
- **Fix:** the same selector is sent with `msg_send!` and an `i32`.
- **Committed in:** d2e2db24

**2. [Rule 3 - Blocking] Cargo features and one manifest outside the plan's list**
- **Found during:** Tasks 1 and 2
- **Fix:** `NSOpenGLView` (it holds `setWantsBestResolutionOpenGLSurface`, found by the container lint) and `NSWindow`; `block2` added to the root `[workspace.dependencies]`, as versions live there.
- **Committed in:** d2e2db24, 000c5f6d

**3. [Rule 2 - Missing Critical] The main thread could stall or starve on the draw lock**
- **Found during:** Tasks 1 and 2
- **Fix:** no blocking inside mpv (`video-timing-offset=0`), and the turnstile mutex.
- **Committed in:** d2e2db24, 000c5f6d

**4. [Rule 2 - Missing Critical] A new backing scale does not change the view's frame**
- **Found during:** Task 2
- **Fix:** `NSWindowDidChangeBackingPropertiesNotification` is observed besides the frame notification.
- **Committed in:** 000c5f6d

**5. [Rule 2] The context is put on the view before the run loop has shown the window**
- **Found during:** the second read of `macos.rs`
- **Fix:** `NSWindowDidChangeOcclusionStateNotification` updates the context and draws again. A precaution from how AppKit drawables attach; no run has shown that it is needed.
- **Committed in:** b9a02bd6

**6. [Rule 2 - Missing Critical] The approach was not in docs/DECISIONS.md**
- **Fix:** D-074. The comments of `engine::start` and `config::embedding_options` that became incomplete were corrected.
- **Committed in:** d2e2db24, 000c5f6d

**7. [Rule 2] The runner test uses the engine's options and logs**
- **Found during:** Task 2
- **Fix:** besides the embedding options the plan names, the test gives the generated options (they loop the 5 s video and set `hwdec=auto-safe`) and `aid=no`; `tracing-subscriber` (a macOS dev-dependency, already locked) puts the player's and libmpv's lines into the CI log. The test's dev-dependencies are macOS only.
- **Committed in:** 000c5f6d

**Total deviations:** 7 auto-fixed (2 Rule 3, 5 Rule 2). **Impact:** no change of scope.

## Issues Encountered

- One run of Task 2's verify command failed because Windows could not start `rustc` for the `trash` crate (os error 267, "the directory name is invalid"), a crate this plan does not touch. The same command passed on the next run without a change.

Out of scope, noticed and left as it is: the comment on `Player::mpv` in `player.rs` says the field declared first is dropped last; Rust drops fields in declaration order. No harm follows, because `Drop for Player` destroys the handle before any field is dropped and the presenter holds its own `Arc` of the library.

## Names later plans rely on

No plan name was renamed.

- `cargo test -p sucrose-engine-mpv --test macos_render -- --ignored`, after `cargo xtask fetch-engines --engine libmpv` and `cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures --select tone-video --force` (or `SUCROSE_TEST_TONE_VIDEO`). It writes to stderr: `macos_render: render checks passed frames=<n> size=<w>x<h>`, or `macos_render: timed out` after 60 s.
- Renderer log line `mpv rendered first frame` (target `sucrose_engine_mpv::macos`, fields `width`, `height`, `renderer` = `hardware` or `software`); on the runners `renderer="software"`.
- `PlayerError::RenderContext { message }`, `Player::rendered_frames()`, `Player::rendered_size()`, the thread `mpv-render`, `macos::Presenter::{create, stop}` (crate-private; `create` also takes the count of loaded files).
- D-074.

## Next Phase Readiness

- 06-08 can run the tracer: the renderer's mpv engine draws into the surface on macOS.
- Unproven until a macOS runner or a Mac, for /gsd-verify-work: everything in `macos.rs` at run time; whether the picture is visible in the window (06-08's screenshot); the accelerated renderer, VideoToolbox decoding and frame pacing (real-Mac session).
- MAC-02 stays partial (Round A); it completes in Round C. The held frame of a Heavy pause is not built on macOS.

## User Setup Required

None - no external service configuration required.

## Known Stubs

None.

## Threat Flags

None. The one new load is Apple's OpenGL framework by its absolute system path, for the function addresses mpv asks for.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-22*

## Self-Check: PASSED

The two created files exist and the commits d2e2db24, 000c5f6d and b9a02bd6 are ancestors of HEAD.
