---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 65
subsystem: performance-rules
tags: [heavy-pause, held-frame, printwindow, mpv, gif, tone-video, round-d, perf-01, play-05]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "the Light pause on every engine, SetPauseLevel and the governor (04-58, 04-59), the renderer's surface loop with LoopTimers and LoopProxy, the mpv Player and the GIF pump"
provides:
  - "DesktopSurface::hold_frame (PrintWindow copy of the surface, kept and painted by the surface when at least 1 % of the pixels are lit) and release_frame, with an unsupported stub"
  - "render/heavy.rs: the two-step Heavy pause (Light, a 300 ms timer on the surface thread, hold_frame, then Engine::set_paused(true, Heavy) on a short thread), serialised with the resume by an epoch gate"
  - "mpv Heavy: stop the file and load it again at the saved position (start=<s>,hr-seek=yes) with the player options it had; GIF Heavy: the decode thread and its frames go, the next frame follows on the resume"
  - "xtask media::tone_video and the tone-video fixture (5 s AVI, MJPEG counter frames and a 440 Hz PCM track at gain 0.05)"
  - "D-044 and the Pause / resume row of docs/FEATURES.md"
affects: [04-66, 04-67, 04-71]
requirements-completed: []
commits: 3
plan_head_before: cac2ee18c8d16f9b06cbc4b32e6973b1093fef48
plan_head_after: bf5eb093a2875443632be14f5396c232e98be347
actuals:
  tokens: 16500
  tasks: 3
  commits: 3
tech-stack:
  added: []
  patterns: ["a frame held by the surface while the engine lets go of its resources", "an epoch gate that serialises pause calls into an engine from two threads", "a per-file mpv start option cleared at the first playback restart so a loop does not return to it"]
key-files:
  created:
    - apps/sucrose/src/render/heavy.rs
  modified:
    - crates/sucrose-platform/src/os_windows/surface.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/Cargo.toml
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/portal.rs
    - crates/sucrose-engine/src/engine.rs
    - crates/sucrose-engine-mpv/src/engine.rs
    - crates/sucrose-engine-mpv/src/player.rs
    - crates/sucrose-engine-gif/src/engine.rs
    - xtask/src/media.rs
    - xtask/src/synth_library.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md
key-decisions:
  - "Heavy is two steps for every engine: Light first, the surface holds a PrintWindow copy of its picture, then the engine releases; no release without a frame (under 1 % lit pixels or a failed capture keeps the engine at Light and logs the accepted fallback). Recorded as D-044"
  - "The Heavy call into the engine runs on its own short thread (heavy-pause), not on the surface thread, because mpv's stop can wait on messages of that thread; every pause and resume call holds one gate lock with a pause number, so a resume that arrives meanwhile waits and a Heavy step that arrives after a resume is dropped"
  - "mpv resumes with loadfile ... start=<position>,hr-seek=yes and the event thread sets start back to none at the first playback restart, because mpv's loop-file returns to the start option and not to 0"
  - "A GIF pump holds a released state: no decoder is started while a Heavy pause holds it, whatever asks for one (a new size, a new source); the resume starts it at the next frame, or at the shown frame when a redraw for a new size was pending"
requirements: [PERF-01, PLAY-01, PLAY-05]
duration: 38 min
completed: 2026-11-29
status: complete
coverage:
  - id: D1
    description: "A Heavy pause on mpv holds the last picture on the desktop surface (frame fraction 1.0 on the tone video, 0.99999 on a 1080p clip) and stops the file; the resume plays on from the saved position with the loop it had"
    requirement: PERF-01
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#a_heavy_pause_keeps_the_picture_and_releases_mpv"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-mpv/src/player.rs#a_heavy_resume_starts_at_the_saved_position_and_touches_no_track_option"
        status: pass
    human_judgment: true
    rationale: "The run proves the capture is not black and the position and loop come back; that the desktop really keeps showing the picture to the eye while mpv has no window is not looked at yet (no screenshot of the desktop was kept) and is a maintainer check at 04-71"
  - id: D2
    description: "A Heavy pause of the built-in GIF renderer ends its decode thread and keeps the frame and the frame index; the resume goes on with the next frame"
    requirement: PLAY-05
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-gif/src/engine.rs#a_light_pause_keeps_the_decoder_and_a_heavy_one_after_it_ends_the_decode_thread, #a_heavy_resume_starts_the_decoder_again_and_goes_on_with_the_next_frame, #a_new_size_while_the_decoder_is_released_waits_for_the_resume"
        status: pass
    human_judgment: true
    rationale: "The pause on a real desktop was run once (frame 1.0, decoder released at frame 12); the resume on a real desktop was not run, only the unit tests"
  - id: D3
    description: "A tone-video fixture (an AVI with a sound track) exists for sound and resume checks and mpv plays it"
    verification:
      - kind: unit
        ref: "xtask/src/media.rs#media_tone_video_is_an_avi_of_jpeg_frames_and_a_pcm_tone"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#a_heavy_pause_keeps_the_picture_and_releases_mpv"
        status: pass
    human_judgment: false
  - id: D4
    description: "D-044 and the FEATURES row state the two-step Heavy pause and the Light fallback"
    verification:
      - kind: other
        ref: "grep -c '^## D-044' docs/DECISIONS.md; grep -c 'never turns black' docs/DECISIONS.md; grep -c 'heavy pause' docs/FEATURES.md"
        status: pass
    human_judgment: false
---

# Phase 4 Plan 65: Heavy pause for mpv and the built-in GIF renderer Summary

**A Heavy pause now holds a PrintWindow copy of the wallpaper on the desktop surface and then makes mpv stop its file (decoder, cache and video output gone) or the GIF renderer end its decode thread, and the resume plays on from the same position: the renderer's private bytes fall from 410.6 MB at Light to 47.4 MB at Heavy on a 1080p clip.**

## Performance

- **Duration:** 38 min
- **Started:** 2026-11-29T15:10:00Z
- **Completed:** 2026-11-29T15:48:00Z
- **Tasks:** 3
- **Files modified:** 15

## Accomplishments

- `DesktopSurface::hold_frame` copies the surface with `PrintWindow` (PW_RENDERFULLCONTENT) into a 32-bit DIB, returns the share of non-black pixels and keeps the copy when it is at least 0.01; the surface paints it on WM_ERASEBKGND and WM_PAINT until `release_frame`. The capture path that is used is the first one the plan named: PrintWindow on the surface. It caught the mpv child's picture and the GIF presenter's picture, so `hold_pixels` and mpv's `screenshot-raw` were not needed.
- Frame fractions measured: 1.0 (tone video, mpv, debug build), 0.999992 (1080p clip, mpv, release build), 1.0 (GIF animation, built-in renderer).
- `render/heavy.rs`: Pause(true) at Heavy does the Light step, the surface thread arms a 300 ms timer (after the first frame when the wallpaper has not reported one), captures, and only with a frame starts the engine's Heavy step; without a frame it logs `heavy pause keeps the picture: no frame captured` and stays at Light. A resume before the timer cancels it; the held frame is released 1 s after a resume.
- mpv: `Player::release` (`stop`) and `Player::restore` (`loadfile <source> replace -1 start=<s>,hr-seek=yes`, counted as a new source so the clock waits for the first frame); the end of the stopped file is not an error, a start failure on the reload goes the normal renderer restart path. The log lines are `heavy pause position=`, `heavy resume position= loop_file="inf"` and, from the event thread, `playback started on the new source position=`.
- GIF: `released` state in the pump; Heavy after Light drops the decoder and the peeked frame, keeps `shown`; the resume restarts at the next frame.
- xtask: `media::tone_video` (AVI, MJPEG from the image crate's encoder, PCM mono 48 kHz, no crate added) and the `tone-video` fixture of `--media-fixtures`.
- Measured (step 6, release build, one 1080p H.264 clip, loop on, MemoryPerformance Pause at MemoryUsage 1, every other rule Resume, `cargo xtask measure --side rust --warmup 2 --duration 20`): renderer private bytes 410.6 MB at Light, 47.4 MB at Heavy (service 6.5 and 6.4 MB; totals 417.1 and 53.8 MB); working set 194.3 and 64.4 MB; GPU memory 201.4 MB and 0. Heavy is 363 MB below Light, far above the 20 MB the plan asks for. The warm-up was 2 s, not the 10 s of the plan, because the rule acts after about 5 s and the service was started 14 s before the sampling; the pause had been in force for 9 s or more.
- The ignored test `a_heavy_pause_keeps_the_picture_and_releases_mpv` passes (three runs): `heavy pause engine="Mpv" frame=1.0`, released at 3.27 / 3.73 / 3.53 s, `heavy resume` with `loop_file="inf"`, resumed at exactly the released position.

## Task Commits

1. **Task 1: A Heavy pause holds the picture and releases mpv's video** - `c8db66a1` (feat)
2. **Task 2: Heavy pause of the built-in GIF renderer and the Engine contract** - `50605f4f` (feat)
3. **Task 3: D-044 and FEATURES** - `bf5eb093` (docs)

**Plan metadata:** the commit that carries this file (docs: complete plan)

## Files Created/Modified

- `apps/sucrose/src/render/heavy.rs` - the two-step Heavy pause: shared request and gate, the surface thread's step, the release thread
- `apps/sucrose/src/render.rs` - wires it in (SyncState.heavy, first-frame signals, Wake and Timer arms, the Pause arm)
- `crates/sucrose-platform/src/os_windows/surface.rs` - hold_frame, release_frame, holds_frame, the held-frame registry and painting; the Win32_Storage_Xps feature in `Cargo.toml`
- `crates/sucrose-engine-mpv/src/player.rs`, `engine.rs` - release, restore, the cleared start option, the Heavy state of the engine
- `crates/sucrose-engine-gif/src/engine.rs` - the released decoder state and three tests
- `crates/sucrose-engine/src/engine.rs`, `apps/sucrose/src/service.rs` - the contract doc and the removed "handled like Light" log
- `xtask/src/media.rs`, `xtask/src/synth_library.rs` - the tone video and its fixture
- `apps/sucrose/tests/portal.rs` - the ignored mpv Heavy test and its helpers
- `docs/DECISIONS.md`, `docs/FEATURES.md` - D-044 and the row

## Decisions Made

See key-decisions above; D-044 holds the first. The decisions of 2026-11-29 the plan names (the Light fallback, no checkpoint) were followed as written.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The loop would have returned to the saved position after a Heavy resume**
- **Found during:** Task 1 (the resume design)
- **Issue:** mpv's `loop-file` seeks back to the `start` option of the file, so a file loaded with `start=<position>` would loop from there and not from 0.
- **Fix:** the event thread clears `start` at the first playback restart after a restore (a flag set by `Player::restore`).
- **Files modified:** crates/sucrose-engine-mpv/src/player.rs
- **Verification:** the integration test resumes with the loop on; the loop-back after the resume itself was not watched in a run (the clip is 5 s and the test ends at the resume). This follows mpv's documented behaviour and is flagged below.
- **Committed in:** c8db66a1

**2. [Rule 3 - Blocking] The Heavy call cannot run on the surface thread**
- **Found during:** Task 1 (render.rs design)
- **Issue:** the plan runs the 300 ms timer on the surface thread; calling mpv's blocking `stop` from that thread risks a wait on the messages of that same thread.
- **Fix:** the surface thread captures the frame and starts a short `heavy-pause` thread for the engine call; a gate lock with a pause number orders it against the resume.
- **Files modified:** apps/sucrose/src/render/heavy.rs, apps/sucrose/src/render.rs
- **Committed in:** c8db66a1

**3. [Rule 2 - Missing critical] A GIF decoder must not start while a Heavy pause holds it**
- **Found during:** Task 2
- **Issue:** a new size or a new source while released would have started a decoder (and its two frame buffers) again.
- **Fix:** the `released` state makes `restart` only remember the frame index; a test covers it.
- **Committed in:** 50605f4f

### Smaller departures

- The log field is `loop_file` (tracing has no dash in a field name) and prints `loop_file="inf"`; the test checks that text.
- The GIF tests (the plan's TDD flag) were run failing first (two of the three failed on the decoder assertions) but committed together with the change, not as a separate test commit.
- The 1080p clip for the measurement does not exist in the maintainer's library (it holds 4K and 1440p clips and a square one), so a 1080p H.264 clip was encoded from a 4K library clip with ffmpeg (the library file only read) into `target/heavy-measure`; nothing was written to H:\\Sucrose.
- The measurement warm-up was 2 s (see Accomplishments).

---

**Total deviations:** 3 auto-fixed (1 bug, 1 blocking, 1 missing critical), 4 smaller departures
**Impact on plan:** all needed for correctness; no scope change.

## Issues Encountered

- My first measurement run set the data folder with a wrongly quoted path, so the service started with a relative folder (`MyProjectSucroseProSucrosetargetheavy-measure` in the repository root) and migrated the maintainer's legacy settings read-only, as an empty scratch folder does. It played the maintainer's selected wallpaper for about 40 s. I stopped it, deleted that stray folder (my own output) and repeated the runs with the scratch folder; nothing under `%APPDATA%\Sucrose` or `H:\Sucrose` was written.
- An attempt to look at the desktop with a screen capture showed the maintainer's browser in front of the wallpaper; I deleted that image at once and did not use it. So the held frame is proven by the capture fraction, the logs and the tests, not by an image of the desktop.
- `cargo xtask ci` passed (exit 0, 2247 tests, 0 failed) on a run whose exit code was read directly.

## Findings flagged for /gsd-verify-work and 04-71

- The desktop keeps showing the paused picture to the eye while mpv has no window (hold_frame is painted by WM_ERASEBKGND and WM_PAINT; not looked at, see above).
- The GIF resume on a real desktop and the loop-back after an mpv Heavy resume (should return to 0 because `start` is cleared) were not watched in a run.
- A Duplicate follower and a second monitor under Heavy were not run (two slots started in the test; only slot 0's line was read).
- CEF and WebView2 get the Light step and the held frame but no release yet (04-66); a held frame on those engines only costs one bitmap.

## Known Stubs

None.

## Threat Flags

None. The held frame is the wallpaper already on the desktop, in the renderer's memory only (T-04-142, accepted); no process is suspended and no debugger is attached (`grep -rlE 'NtSuspendProcess|DebugActiveProcess' crates apps` prints nothing).

## Next Phase Readiness

Ready for 04-66 (Heavy pause on CEF and WebView2 behind the same two steps). 04-71 marks PERF-01 and the PLAY requirements.

## Self-Check: PASSED

Files created and modified exist, commits c8db66a1, 50605f4f and bf5eb093 are ancestors of HEAD, `cargo xtask ci` exits 0.

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-29*
