---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 74
subsystem: engines-libvlc
tags: [round-e, libvlc, duplicate, loop, stretch, volume, heavy-pause, eng-04, desk-02, desk-05, play-01, play-02, play-05]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-72 libVLC pinned, loaded and playing a Video theme; 04-73 cargo xtask audio-probe"
provides:
  - "sucrose_engine_vlc::player::Player: the libVLC player with the full EngineClock (time, length, frame rate from the video track, rate, seek, loop count from time wraps), Light and Heavy pause, loop rebuild, stretch, audio role and page mute, a new source in place"
  - "sucrose_engine_vlc::options: instance_args, media_options, StretchArgs, stretch_args, wrapped (pure and unit-tested)"
  - "VlcEngine returns a SurfacePump that passes the surface size to the stretch arguments; libVLC's volume is carried by the renderer's audio controller on the audio session (measured)"
  - "loads_in_place is true from libVLC to libVLC"
  - "apps/sucrose/tests/engines.rs (Round E desktop tests) and shared helpers in tests/common/mod.rs"
  - "D-047, the D-044 amendment for libVLC, and the libVLC FEATURES rows"
affects: [04-75, 04-81]
plan_head_before: b0d33eea3582463fb44d3426bf670210a6b3da05
plan_head_after: 4a76cb941cb10f0d00cb668041bcb736d619841b
actuals:
  tokens: 47400
  tasks: 3
  commits: 3
tech-stack:
  added: []
  patterns:
    - "libVLC event callbacks only set atomics and wake a channel; the clock thread applies the audio track and the sound settings libVLC could not take before its tracks existed"
    - "A seek to a saved position is made only after libVLC reports the input playing (a seek asked for right after play is lost), and the first frame is announced after it"
key-files:
  created:
    - crates/sucrose-engine-vlc/src/player.rs
    - crates/sucrose-engine-vlc/src/options.rs
    - crates/sucrose-engine-vlc/tests/player.rs
    - apps/sucrose/tests/engines.rs
  modified:
    - crates/sucrose-engine-vlc/src/engine.rs
    - crates/sucrose-engine-vlc/src/lib.rs
    - crates/sucrose-engine-vlc/Cargo.toml
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/common/mod.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - Cargo.lock
key-decisions:
  - "libVLC's volume on Windows is the audio session level of the process: libVLC volume 30 gave level 0.027 and an unchanged stream peak, so libVLC stays at 100 and the audio controller (AudioController::new, page_applies false) carries the volume on the sessions and mutes with libVLC's audio track off (set_page_mute); no session is muted (D-045, D-047)"
  - "A renderer on libVLC starts as a follower (controller.set_follower(true), audio track off) and plays sound only when the service names it the master (D-02)"
  - "Loop changes and Heavy resumes use play then a seek after the input plays, not the :start-time media option, because input-repeat would repeat to the start time"
requirements-completed: []
duration: "25 min"
completed: 2026-11-30
status: complete
coverage:
  - id: D1
    description: "Two libVLC renderers play one video in step on two monitors in Duplicate and only the master is audible"
    requirement: DESK-02
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#a_video_on_libvlc_plays_in_step_on_two_monitors"
        status: pass
      - kind: e2e
        ref: "cargo xtask audio-probe --label vlc-duplicate on target/vlc-dup: audio summary sessions=2 audible_sessions=1"
        status: pass
    human_judgment: true
    rationale: "Whether the follower looks in step with the master to the eye is the 04-81 E4 check"
  - id: D2
    description: "Loop on libVLC: :input-repeat=65535 while on, rebuild on a live change, replay from the start after the end"
    requirement: PLAY-01
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-vlc/src/options.rs#a_looping_wallpaper_repeats_the_input_and_the_gpu_setting_picks_the_decoder"
        status: pass
      - kind: integration
        ref: "crates/sucrose-engine-vlc/tests/player.rs (a_looping_video_wraps_and_raises_the_loop_count, without_the_loop_the_video_ends_and_the_loop_turned_on_plays_it_again_from_the_start, a_live_loop_change_plays_on_from_the_current_position)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Stretch on libVLC follows engines.md section 3 and the surface size"
    requirement: DESK-05
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-vlc/src/options.rs stretch_args tests (Fill, UniformToFill, Uniform, None, no area)"
        status: pass
    human_judgment: true
    rationale: "The arguments are proved; the picture on the desktop is looked at in 04-81"
  - id: D4
    description: "The global volume reaches libVLC through the session level, 0 is silence, no session is muted"
    requirement: PLAY-02
    verification:
      - kind: integration
        ref: "cargo xtask audio-probe on target/vlc-vol at Engine Volume 30, 0 and 100: level=0.300 audible=0.014996, peak=0, level=1.000"
        status: pass
    human_judgment: false
  - id: D5
    description: "Light pause is libVLC's pause; Heavy stops the player after the held frame and resumes at the saved position"
    requirement: PLAY-05
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#a_heavy_pause_keeps_the_picture_and_releases_libvlc"
        status: pass
      - kind: integration
        ref: "crates/sucrose-engine-vlc/tests/player.rs#a_heavy_pause_stops_the_player_and_the_resume_goes_on_from_its_position"
        status: pass
    human_judgment: true
    rationale: "A black gap between the held frame and libVLC's first picture cannot be seen in logs; the eye check is 04-81"
  - id: D6
    description: "A Use between two libVLC themes loads the new file in the running renderer"
    requirement: ENG-04
    verification:
      - kind: unit
        ref: "apps/sucrose/src/service.rs#loads_in_place_is_true_only_from_one_player_to_the_same_player"
        status: pass
      - kind: integration
        ref: "crates/sucrose-engine-vlc/tests/player.rs#a_new_source_plays_in_the_running_player"
        status: pass
    human_judgment: false
---

# Phase 4 Plan 74: libVLC in step, loop, stretch, volume and pause Summary

**libVLC plays like mpv: two renderers follow one master clock on DISPLAY1 and DISPLAY9 with one audible session, loop through :input-repeat, stretch by the legacy aspect and crop strings, take the global volume on the Windows audio session (measured), pause Light and Heavy with the held frame, and switch themes in place.**

## Performance

- **Duration:** 25 min
- **Started:** 2026-11-30T15:29:00Z
- **Completed:** 2026-11-30T15:54:00Z
- **Tasks:** 3 (Task 1 the tracer)
- **Files modified:** 13 (4 created)

## Accomplishments

- The player moved out of engine.rs into `player.rs` with the full EngineClock; callbacks only set atomics (T-04-159). The loop count comes from `options::wrapped` fed by libVLC's time events.
- Tracer, Duplicate on two monitors (debug build, tone-video 30 fps): both slots `engine started engine="Vlc"`; the follower's summaries
  `follower drift summary ticks=30 mean_drift_frames=1.0125 max_drift_frames=3.7021 speed_changes=26 seeks=0` and
  `follower drift summary ticks=30 mean_drift_frames=1.4106 max_drift_frames=4.0915 speed_changes=21 seeks=0`; no seek for drift.
- One sound: `cargo xtask audio-probe --label vlc-duplicate --duration-ms 3000` on a SameDuplicate run read `audio summary label=vlc-duplicate sessions=2 audible_sessions=1 max_audible=0.049988 per_pid=9096:0.049988,26264:0.000000` (the follower has a session with peak 0).
- Volume measurement (task 2): with libVLC's own volume set to 30 (first build, volume set at start), `level=1.000 peak=0.049988` before the audio output existed and, once set after the output existed, `level=0.027 peak=0.049988 audible=0.001350` (0.3 cubed): libVLC's volume is the Windows session level. Branch taken: libVLC's volume stays 100, the renderer gets `AudioController::new` (page_applies false) set as follower at start, `set_page_mute` is the audio track off. Final readings: Engine Volume 30 `level=0.300 audible=0.014996`, 0 `peak=0.000000` (level left at 0.300 by the run before, a muted page gets no level), 100 `level=1.000 audible=0.049988`.
- Heavy pause (task 3) on two monitors: `heavy pause engine="Vlc" frame=1.0`, `heavy pause position=2.728`, `vlc seek landed target=2.728 reached=2.728`, `heavy resume position=2.728`, `held frame released engine="Vlc" after_ms=1003`; a second pause after the resume held `frame=1.0` again.
- Crate tests on a real libVLC with dummy outputs (7 ignored tests, all pass): loop count 1 within one 5 s cycle, loop off ends, loop on after the end replays from 0.00 s, a loop change at 2.1 s plays on at 2.13 s, Heavy resume at 1.58-1.63 s after a pause at ~1.5 s, frame period 0.0667 s final, a new source from 0, the audio track follows role and mute.
- D-047, the D-044 amendment and the FEATURES rows written.

## Task Commits

1. **Task 1: libVLC plays in step on two monitors with one sound** - `77adf733` (feat)
2. **Task 2: loop, stretch, volume ownership and Use in place** - `d9f066bc` (feat)
3. **Task 3: D-047, the D-044 amendment and the FEATURES rows** - `4a76cb94` (docs)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md and ROADMAP.md.

## Files Created/Modified

See key-files. `render.rs` (LF) carries the libVLC audio controller and the controller's volume after a new source; `service.rs` (LF) carries `loads_in_place` and its test.

## Decisions Made

See key-decisions; D-047 is in docs/DECISIONS.md.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A seek asked for right after play was lost**
- **Found during:** Task 2 (the ignored crate tests: a Heavy resume and a live loop change came back at 0.00 s)
- **Issue:** `set_time` before the input plays is ignored by libVLC, so the plan's "play then set_time" resumed from the start.
- **Fix:** `Player::seek_when_ready` waits (3 s at most, a few hundred ms in practice) until libVLC reports Playing with a known length, seeks, waits for the time to arrive and only then announces the first frame; first-frame events are held back meanwhile (`holding`), so the held frame never gives way to the start of the file. `:start-time` was not used: `input-repeat` repeats to the start time. The call blocks the pause or loop command for that time.
- **Files modified:** crates/sucrose-engine-vlc/src/player.rs
- **Verification:** the crate tests and `a_heavy_pause_keeps_the_picture_and_releases_libvlc` (reached 2.728 for target 2.728)
- **Committed in:** 77adf733

**2. [Rule 1 - Bug] The starting volume did not reach libVLC's audio output**
- **Found during:** Task 2 (the volume measurement)
- **Issue:** a volume set before the audio output exists had no effect (04-72 noted it unproved); libVLC's tracks and output appear after play.
- **Fix:** the audio switch is applied again from the clock thread when libVLC reports a track or the start of playing (`audio_dirty`).
- **Files modified:** crates/sucrose-engine-vlc/src/player.rs
- **Committed in:** 77adf733

**3. [Plan wording] Volume and mute ownership** - the measurement said the session carries libVLC's volume, so `Engine::set_volume` of libVLC is a no-op (the controller sets the sessions) and `set_page_mute` is implemented as the audio track off, the branch the plan names. The renderer's `SetVolume` and `LoadSource` paths now go to the controller for libVLC (`audio.set_global(settings.volume)` after a new source, for any controller that drives its engine).

**4. [Plan wording] Task 1 verify** was run as its parts: the ignored test (62 s), then a Duplicate scratch run on `target/vlc-dup` with `audio-probe` (the `audible_sessions=1 ` summary), not as the one chained command.

**5. [TDD order]** Tasks 1 and 2 were written code first for the player and tests first for `options.rs` (its tests were written with it and passed); the crate integration tests were written after the player and failed (RED) on the lost seek, then passed.

---

**Total deviations:** 2 auto-fixed (2 bugs), 3 notes
**Impact on plan:** no scope change.

## Issues Encountered

- `cargo xtask ci` and `cargo test --workspace --no-fail-fast` fail one test of `apps/sucrose/tests/portal.rs`, `switching_web_themes_on_webview2_closes_each_renderer_cleanly`: `Refused(RulePaused)`. The scratch service logged `rule active condition=ScreenSaver action=Pause`: the maintainer's machine had its screen saver rule firing during the run (the migrated default pauses on it), which is environmental and not related to this plan (libVLC is not on that path). It failed three times in a row, so it is not the flaky exit-bound kind; `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` failed in the first run and passed alone. Every other test passed (63 test results ok, 40 portal tests). Flagged for /gsd-verify-work.
- libVLC's `Playing` state with a known length took a few hundred ms before the seek was accepted; the Heavy resume therefore blocks that long on the IPC thread.
- A black gap before libVLC's first picture after a Heavy resume cannot be seen from logs; `held_frame_above` stays false and the eye check is 04-81 (D-044 amendment says so).
- Line endings: no file I edited was CRLF except `docs/FEATURES.md`, which my read converted to LF and which I put back to CRLF without a final newline before its commit (`git ls-files --eol`: i/lf w/crlf). `cargo fmt` changed none of the CRLF files.

## Known Stubs

None.

## Threat Flags

None: no new network, file or auth surface; no crates.io crate added (Cargo.lock only gains the workspace dev-dependency of sucrose-engine-vlc on itself with the test-support feature); no libVLC call mutes a session (`libvlc_audio_set_mute` is not bound, D-045); no libVLC call is made from an event callback (T-04-159); `grep -rlE 'NtSuspendProcess|DebugActiveProcess' crates apps` prints nothing (T-04-160 and PLAY-05).

## User Setup Required

None.

## Next Phase Readiness

04-75 (the VLC property set) can build on `Player`; the volume of PROP-05's D-06 pair is the controller's session level for libVLC. The requirements this plan moves (ENG-04, DESK-02, DESK-05, PLAY-01, PLAY-02, PLAY-05) are marked only by 04-81.

## Self-Check: PASSED

Files found: crates/sucrose-engine-vlc/src/{player,options}.rs, crates/sucrose-engine-vlc/tests/player.rs, apps/sucrose/tests/engines.rs. Commits found on HEAD: 77adf733, d9f066bc, 4a76cb94. Acceptance criteria: `fn wrapped` in options.rs 1, the tracer test name in engines.rs 1, `input-repeat=65535` in options.rs 2, `Vlc` inside `loads_in_place` 2, `^## D-047` 1, `^| libVLC | ?` in FEATURES 0, the suspend/debugger grep prints nothing. Verified: `cargo test -p sucrose-engine-vlc` (25 unit tests), the 7 ignored crate tests, `cargo test -p sucrose loads_in_place`, `cargo clippy -p sucrose-engine-vlc -p sucrose --all-targets -- -D warnings`, the two ignored desktop tests; no Sucrose process left running.
