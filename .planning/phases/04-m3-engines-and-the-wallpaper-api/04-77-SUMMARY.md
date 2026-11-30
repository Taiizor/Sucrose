---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 77
subsystem: engines-builtin-video
tags: [round-e, media-foundation, built-in-video, eng-05, desk-02, desk-05, play-01, play-02, play-05, d-044, d-048]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-76 Media Foundation tracer (MfEngine, Player, PlaybackWindow, Events); 04-74 libVLC pattern for the clock, the audio role, the volume owner measurement and the Heavy release; render.rs follow_clock, apply_role, AudioController; heavy.rs; audio-probe"
provides:
  - "sucrose_engine::fit::{fit, Rect, pixels} (moved from sucrose_engine_gif::fit, which re-exports them and keeps scaling)"
  - "MfEngine with the full EngineClock (position, duration, frame rate from MF_MT_FRAME_RATE, speed, exact seek, wraps), the audio role by audio-stream selection, stretch through UpdateVideoStream, loop, Light and Heavy pause and load_source"
  - "loads_in_place for the built-in video player"
  - "Ignored desktop tests a_video_on_media_foundation_plays_in_step_on_two_monitors, a_heavy_pause_keeps_the_picture_and_releases_media_foundation, loop_mode_turned_on_after_the_end_plays_a_media_foundation_video_again; a_video_plays_on_media_foundation now expects the in-place load"
  - "D-044 and D-048 amendment lines, FEATURES rows, ARCHITECTURE and CLAUDE.md crate lists for sucrose-engine-vlc and sucrose-engine-mf"
affects: [04-81]
plan_head_before: 6c6c5378a76542a3f594a051536ad63595a8d704
plan_head_after: 042dcf666e0ddad77b3af7076da05cad357c9b34
actuals:
  tokens: 45000
  tasks: 3
  commits: 4
tech-stack:
  added: []
  patterns:
    - "The player's own replay on ENDED, delayed by what the last position reading says was left, when an engine's own loop restarts early"
    - "An engine whose own volume and mute the audio probe cannot see keeps volume 1.0 and lets the audio controller carry the volume on the session level; silence is a deselected audio stream"
    - "A COM engine re-created on its worker thread (Release and Create commands) so a Heavy pause can free the decoder and a resume can bring it back"
key-files:
  created:
    - crates/sucrose-engine/src/fit.rs
  modified:
    - crates/sucrose-engine/src/lib.rs
    - crates/sucrose-engine-gif/src/fit.rs
    - crates/sucrose-engine-mf/Cargo.toml
    - crates/sucrose-engine-mf/src/engine.rs
    - crates/sucrose-engine-mf/src/player.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/engines.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
    - CLAUDE.md
key-decisions:
  - "D-048 amended: the player plays the file again itself on ENDED (SetLoop stays off) because Media Foundation ends a video with its audio stream deselected about 0.33 s early; the audio controller carries the volume on the session level and a mute also deselects the audio stream"
  - "D-044 amended: Heavy pause of Media Foundation is shutdown and re-create, the held frame stays above the window until the first frame"
requirements-completed: []
duration: "39 min"
completed: 2026-11-30
status: complete
coverage:
  - id: D1
    description: "In Duplicate on DISPLAY1 and DISPLAY9 an H.264 theme plays on two Media Foundation renderers; the follower follows the master clock and logs follower drift summary; only the master is audible (the follower's audio stream is deselected, the probe reads one audible session)"
    requirement: DESK-02
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/engines.rs#a_video_on_media_foundation_plays_in_step_on_two_monitors"
        status: pass
      - kind: other
        ref: "cargo xtask audio-probe --label mf-duplicate: sessions=2 audible_sessions=1 max_audible=0.006861 per_pid=27920:0.006861,35532:0.000000"
        status: pass
    human_judgment: true
    rationale: "The follower looks in step with the master on the second monitor: the eye check is 04-81 E3 (backstop)"
  - id: D2
    description: "Stretch on Media Foundation draws the four modes with the rectangles of the shared sucrose_engine::fit, through UpdateVideoStream, again after a surface resize"
    requirement: DESK-05
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-mf/src/player.rs#a_square_video_on_a_wide_surface_is_fitted_like_the_gif_renderer_does_in_all_four_modes"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine/src/fit.rs tests (moved), crates/sucrose-engine-gif scaling test through the re-export"
        status: pass
    human_judgment: true
    rationale: "That the four modes look right on a square clip is the eye check 04-81 E4 (backstop); the log line video fitted showed the four mappings on a 480x480 clip"
  - id: D3
    description: "Loop on Media Foundation is live; Loop Mode turned on after the end plays the file again from its start"
    requirement: PLAY-01
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/engines.rs#loop_mode_turned_on_after_the_end_plays_a_media_foundation_video_again"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-mf/src/player.rs#a_replay_waits_for_what_the_last_reading_says_was_left_but_never_long"
        status: pass
    human_judgment: false
  - id: D4
    description: "The global volume reaches Media Foundation on the audio session level and 0 is silence; no Windows session is muted"
    requirement: PLAY-02
    verification:
      - kind: other
        ref: "cargo xtask audio-probe on scratch runs: Engine Volume 30 level=0.30 audible=0.001900; 100 level=1.00 audible=0.006334; 0 audible_sessions=0 max_audible=0.000000"
        status: pass
    human_judgment: false
  - id: D5
    description: "Light pause is Pause; Heavy (after the held frame) remembers the position and shuts the media engine down; the resume creates it again, seeks and plays, the held frame staying until its first frame; no process is suspended"
    requirement: PLAY-05
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/engines.rs#a_heavy_pause_keeps_the_picture_and_releases_media_foundation"
        status: pass
    human_judgment: false
  - id: D6
    description: "A Use between two themes that both play on Media Foundation loads the new file in the running renderer (no new renderer, a second first frame)"
    requirement: ENG-05
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/engines.rs#a_video_plays_on_media_foundation"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/service.rs#loads_in_place_is_true_only_from_one_player_to_the_same_player"
        status: pass
    human_judgment: false
  - id: D7
    description: "docs/ARCHITECTURE.md and CLAUDE.md list sucrose-engine-vlc and sucrose-engine-mf among the existing crates"
    verification:
      - kind: other
        ref: "grep -c sucrose-engine-vlc docs/ARCHITECTURE.md = 1; grep -c engine-mf CLAUDE.md = 1; CLAUDE.md 80 lines"
        status: pass
    human_judgment: false
---

# Phase 4 Plan 77: Media Foundation plays like the other video engines Summary

**Media Foundation now follows the D-030 master clock on two monitors with one audible session, stretches with the shared `sucrose_engine::fit` rectangles, loops by the player's own replay, carries the volume on the audio session level, pauses Light and Heavy (shutdown and re-create) and loads the next theme in place.**

## Performance

- **Duration:** 39 min
- **Started:** 2026-11-30T17:08:10Z
- **Completed:** 2026-11-30T17:47:00Z
- **Tasks:** 3 (all `auto`, the first a tracer; its automated verify passed, so the expansion went on)
- **Files modified:** 13 (1 created)

## Accomplishments

- Tracer: two `engine started engine="MediaFoundation"` renderers (slot 0 and 1) in Duplicate, one master and one follower; follower drift summaries `mean_drift_frames=0.6977 max_drift_frames=3.048` and `mean=0.5294 max=1.1805`, no seek; `cargo xtask audio-probe --label mf-duplicate`: `audible_sessions=1 max_audible=0.006861 per_pid=27920:0.006861,35532:0.000000` (the follower's stream peak is 0).
- Stretch: `video_rects` turns `sucrose_engine::fit` into `UpdateVideoStream` arguments; a 480x480 clip on the 1920x1080 monitor logged `video fitted` None `[720, 300, 1200, 780]`, Fill `[0, 0, 1920, 1080]`, Uniform `[420, 0, 1500, 1080]`, UniformToFill source `[0, 0.21875, 1, 0.78125]` into `[0, 0, 1920, 1080]`, with no warning.
- Heavy: `heavy pause position=3.44059`, `heavy resume position=3.44059` (the second slot 3.4499946), `held frame released after_ms=995`, `heavy pause engine="MediaFoundation" frame=1.0` at the first and the second pause.
- Use in place: the second theme logs `source loaded` and a second `media foundation first frame` without a second `engine started`.
- Loop Mode turned on 9 s after the 6 s clip ended logs `loop turned on after the end, playing the video from its start`.

## Volume measurement and its branch (task 1)

With Engine Volume 30, 100 and 0 and the media engine's own `SetVolume` doing the work, the renderer's session stayed at `level=1.000` and the stream peak stayed `0.0063` (a 0.05 tone) in all three runs; the media engine's own mute (`SetMuted`) did not change the peak either, and only a deselected audio stream read `peak=0.000000` (the follower). The plan's rule reads session level 1.0 as "its own volume", but the probe cannot show that volume works, so 0 as silence could not be proven. Branch taken: `SetVolume` stays 1.0, the renderer gets `AudioController::new` (page_applies false) set as a follower at start, `Engine::set_page_mute` is the media engine's mute plus the audio stream deselected, never a session. Final readings: Engine Volume 30 `level=0.30 audible=0.001900`, 100 `level=1.00 audible=0.006334`, 0 `audible_sessions=0 max_audible=0.000000`.

## Task Commits

1. **Task 1: full clock, audio role, volume owner, two-monitor test** - `7401f688` (feat)
2. **Task 2: shared fit, stretch, Light and Heavy pause, Use in place** - `f04cc510` (feat)
3. **Task 2 addition: Loop Mode turned on after the end, test** - `c147a2c8` (test)
4. **Task 3: D-044 and D-048 lines, FEATURES rows, ARCHITECTURE and CLAUDE.md** - `042dcf66` (docs)

**Plan metadata:** the commit that follows this file (docs: complete plan).

## Files Created/Modified

- `crates/sucrose-engine/src/fit.rs` - the stretch rectangles, moved from the GIF crate with their tests
- `crates/sucrose-engine-gif/src/fit.rs` - re-exports `fit`, `pixels`, `Rect`; keeps `scaling`
- `crates/sucrose-engine-mf/src/player.rs` - `Events` metadata and reset, `Wraps`, `frame_period_of`, `replay_wait`, `video_rects`, `Player` (audio-stream selection, frame rate, stretch, replay, release, resume, load) and the worker's Release and Create commands
- `crates/sucrose-engine-mf/src/engine.rs` - the full `EngineClock`, `set_stretch`, `set_paused`, `load_source`, `held_frame_above`, `set_page_mute`, the pump following the surface size
- `crates/sucrose-engine-mf/Cargo.toml` - `windows` features `Win32_System_Com_StructuredStorage` and `Win32_System_Variant` (no new crate)
- `apps/sucrose/src/render.rs` - the audio controller for the built-in video player
- `apps/sucrose/src/service.rs` - `loads_in_place` for the built-in video player and its test
- `apps/sucrose/tests/engines.rs` - the three new ignored tests and the in-place expectation of `a_video_plays_on_media_foundation`
- `docs/DECISIONS.md`, `docs/FEATURES.md`, `docs/ARCHITECTURE.md`, `CLAUDE.md` - see Task 3

## Decisions Made

- D-048 amendment: player-owned replay instead of `SetLoop`; session-level volume; a mute also deselects the audio stream. D-044 amendment: Media Foundation's Heavy pause. Both are in `docs/DECISIONS.md`; no new decision id.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Loop through `SetLoop` left the follower 0.37 s ahead after every wrap**
- **Found during:** Task 1 (the first run of `a_video_on_media_foundation_plays_in_step_on_two_monitors`: `max_drift_frames=13.6`, `speed_changes=12`)
- **Issue:** the media engine's own loop restarted the follower (audio stream deselected) at media time 5.68 s while the master (with sound) wrapped at 6.00 s; the controller needed about 7 s to close 0.37 s, so every 6 s loop began 0.37 s off.
- **Fix:** `SetLoop` stays off; the player plays the file again on `MF_MEDIA_ENGINE_EVENT_ENDED` (seek 0, play) after waiting for what the last position reading says was left (measured 325 to 334 ms for the follower, 0 for the master); Loop Mode turned on after the end replays at once. Drift summaries: mean 0.70 and 0.53, max 3.05 and 1.18 frames.
- **Files modified:** `crates/sucrose-engine-mf/src/player.rs`, `engine.rs`
- **Committed in:** `7401f688`

**2. [Rule 1 - Plan wording] Volume owner branch**
- **Found during:** Task 1 (see the measurement above)
- **Issue:** the plan's branch rule reads "level 1.0 -> its own volume, keep the player-style controller", but the media engine's volume and mute are invisible to the probe, so "0 is silence" would be unproven.
- **Fix:** the session-level branch (as libVLC); `set_volume` of the engine is a no-op at 1.0, the controller carries the volume, `set_page_mute` mutes and deselects the audio stream.
- **Files modified:** `crates/sucrose-engine-mf/src/engine.rs`, `player.rs`, `apps/sucrose/src/render.rs`
- **Committed in:** `7401f688`

**3. [Rule 2 - Missing critical] A master at global volume 0 was audible**
- **Found during:** Task 1 (first session-level run at 0: `audible_sessions=1 max_audible=0.006334`)
- **Issue:** `Engine::set_audio` (the role) and `set_page_mute` (the controller) both muted the same media engine, and the mute alone does not silence the stream peak.
- **Fix:** the role only selects the audio stream; the controller's mute sets the media engine's mute and the stream is selected only for a master that is not muted. Re-run: `audible_sessions=0 max_audible=0.000000`.
- **Committed in:** `7401f688`

**4. [Rule 2 - Missing critical] Test for Loop Mode turned on after the end**
- **Found during:** Task 2 (the plan's must-have names it, no listed test covers it)
- **Fix:** an info log in `Player::set_loop` and the ignored test `loop_mode_turned_on_after_the_end_plays_a_media_foundation_video_again`.
- **Committed in:** `c147a2c8`

**5. [Plan consequence] `a_video_plays_on_media_foundation` expected a restart on Use**
- It now expects the in-place load (`source loaded`, one `engine started` per slot, a second first frame).
- **Committed in:** `f04cc510`

---

**Total deviations:** 5 (2 Rule 1, 2 Rule 2, 1 plan consequence). **Impact:** all measured; no scope change. The plan's `<verify>` shell one-liner of task 1 was run as its parts (the ignored test, then a scratch Duplicate run with `cargo xtask audio-probe --label mf-duplicate`) because each part needs the desktop and was repeated while the loop and the volume were being fixed.

## Issues Encountered

- `cargo fmt` through the Windows wrapper reformatted nothing beyond the touched files; every edited code file is `w/lf` in this tree (the plan listed `apps/sucrose/src/render.rs` as CRLF, `git ls-files --eol` says LF), so no CRLF was restored. `docs/FEATURES.md`, `docs/ARCHITECTURE.md` and `CLAUDE.md` were edited with in-line replacements and stayed `w/crlf` (FEATURES still has no final newline); `docs/DECISIONS.md` stayed `w/lf`.
- No load-sensitive test failed; no screen saver run was seen.
- The black gap before the first frame after a Heavy resume was not looked at; `held_frame_above` is true from the start as a precaution (D-044).

## Authentication Gates

None.

## Known Stubs

None.

## Next Phase Readiness

- 04-78 onward (Application wallpapers) is unaffected; 04-81 owns the eye checks (the follower in step, the four stretch modes, the held frame) and marks ENG-05, DESK-02, DESK-05, PLAY-01, PLAY-02 and PLAY-05. This plan marks nothing: `requirements-completed: []`.

## Self-Check: PASSED

- Created and modified files exist (`crates/sucrose-engine/src/fit.rs`, the mf crate files, the docs).
- Commits `7401f688`, `f04cc510`, `c147a2c8` and `042dcf66` are in `git log`; `git rev-list --count 6c6c5378..HEAD` is 4 before this file.
- `cargo xtask ci` exit 0 (fmt, clippy `-D warnings`, test); no `sucrose.exe` or app process left running.
