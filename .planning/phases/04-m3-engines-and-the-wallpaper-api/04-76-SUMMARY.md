---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 76
subsystem: engines-builtin-video
tags: [round-e, media-foundation, built-in-video, nebula-live, eng-05, d-006, d-048]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-75 libVLC engine and the Round E test scaffolding; the engine seam (Engine, EngineClock, SurfacePump); the built-in GIF crate's child-window pattern; the audio controller for_player"
provides:
  - "crates/sucrose-engine-mf: BUILT, engine::{start, local_file, surface_size}, player::{Player, PlaybackWindow, Events, codec_failure}"
  - "The built-in video player (NebulaLive) on IMFMediaEngine in HWND mode, in a child window of the desktop surface, with no engine file next to the executable"
  - "EngineId::BuiltInVideo reported Installed where it is built (Windows), offered for Video only, started by the renderer with the mpv-style audio controller"
  - "cargo xtask synth-library --video-file <path> and its Video theme video-file"
  - "Ignored desktop test a_video_plays_on_media_foundation (also switches to a second theme and expects a clean renderer stop)"
  - "D-048 and the Video and Engine names and fallback rows of docs/FEATURES.md"
affects: [04-77, 04-81]
plan_head_before: abf403cfa7179585a2b6431f53c4c85d80cfec42
plan_head_after: 4f97609c3fd18c94358947c5aa20a051f5a7b76c
actuals:
  tokens: 17800
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A free-threaded COM engine lives in an MTA worker thread that outlives every handle: the caller's handle is released first, then the worker shuts the engine down and Media Foundation, then the window goes"
    - "A COM notification sink written out (vtable, reference count) when the implement macro would need a new direct dependency"
key-files:
  created:
    - crates/sucrose-engine-mf/Cargo.toml
    - crates/sucrose-engine-mf/src/lib.rs
    - crates/sucrose-engine-mf/src/engine.rs
    - crates/sucrose-engine-mf/src/player.rs
  modified:
    - Cargo.toml
    - Cargo.lock
    - apps/sucrose/Cargo.toml
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/engines.rs
    - apps/sucrose/tests/engines.rs
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose/tests/portal.rs
    - xtask/src/synth_library.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md
key-decisions:
  - "D-048: Media Foundation's media engine in HWND mode (frame-server mode not needed); MTA worker thread; hand-written IMFMediaEngineNotify sink; local verified file only; codec outcome table of this machine"
requirements-completed: []
duration: "37 min"
completed: 2026-11-30
status: complete
coverage:
  - id: D1
    description: "With no engine installed (a lone copy of sucrose.exe) a Video theme set to mpv plays an H.264 file on the built-in video player: engine chosen BuiltInVideo fell_back=true, engine started MediaFoundation, media foundation first frame, and a switch to another theme stops the renderer cleanly"
    requirement: ENG-05
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/engines.rs#a_video_plays_on_media_foundation"
        status: pass
      - kind: manual_procedural
        ref: "target/no-engines/sucrose.exe --no-portal on target/mf-tracer (plan verify chain, exit 0)"
        status: pass
    human_judgment: true
    rationale: "The picture was judged by the held-frame capture of a Heavy pause (frame=1.0 on both monitors), not by eye; the eye check of the picture is 04-81"
  - id: D2
    description: "A file Windows cannot decode ends as a failed start whose reason names the Store extension and mpv, and the tray tooltip carries it; other errors keep Media Foundation's code and HRESULT"
    requirement: ENG-05
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-mf/src/player.rs#a_codec_windows_has_no_decoder_for_gets_the_store_or_mpv_hint"
        status: pass
      - kind: manual_procedural
        ref: "synth-library --video-file with FFV1 (mkv) and ProRes (mov) on a lone sucrose.exe: exit code 4, StartFailed, reason in the service status"
        status: pass
    human_judgment: false
  - id: D3
    description: "The service reports the built-in video player installed where it is built and not in this build elsewhere, offers it for Video only and Video plays with it alone"
    requirement: ENG-05
    verification:
      - kind: unit
        ref: "apps/sucrose/src/engines.rs#the_built_in_video_player_is_offered_for_video_only_and_alone_makes_video_playable"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/engines.rs#the_built_in_video_player_is_installed_where_it_is_built"
        status: pass
    human_judgment: false
  - id: D4
    description: "cargo xtask synth-library --video-file copies a real video into the Video theme video-file; a missing file is refused before anything is written"
    verification:
      - kind: unit
        ref: "xtask/src/synth_library.rs#synth_video_file_is_copied_into_a_video_theme_and_selected"
        status: pass
    human_judgment: false
---

# Phase 4 Plan 76: The second slice-7 tracer, an H.264 theme on Media Foundation Summary

**A new sucrose-engine-mf crate plays an H.264 Video theme with Media Foundation's media engine (HWND mode, MTA worker thread, hand-written notification sink) from a lone sucrose.exe with no engine beside it, reports a codec Windows lacks with the Store-or-mpv hint, and records the choice in D-048.**

## Performance

- **Duration:** 37 min
- **Started:** 2026-11-30T16:25:00Z
- **Completed:** 2026-11-30T17:02:00Z
- **Tasks:** 2
- **Files modified:** 15 (4 created)

## Accomplishments

- The built-in video player plays on `IMFMediaEngine` created with `MF_MEDIA_ENGINE_PLAYBACK_HWND` set to a child window of the desktop surface. The frame-server mode was not needed.
- Plan verify chain, run in full at the end (exit 0). Lines of the no-engine run (a copy of the debug `sucrose.exe` alone in `target/no-engines`, theme Video engine left at MpvPlayerLive):
  - `2026-11-30T16:58:52.567878Z  INFO sucrose::service: engine chosen kind=Video configured=MpvPlayerLive engine=BuiltInVideo fell_back=true`
  - `2026-11-30T16:58:52.632593Z  INFO sucrose::render: engine started engine="MediaFoundation"`
  - `2026-11-30T16:58:54.165478Z  INFO sucrose_engine_mf::player: media foundation first frame`
- Presentation mode that showed the picture: HWND mode. The proof is the held-frame capture of a Heavy pause on the same lone exe (`heavy pause engine="MediaFoundation" frame=1.0` on both monitors, a colored test pattern, so the surface is not black); no screen or desktop capture was taken. The eye check of the picture is left to 04-81.
- Codec check on this machine (6 s clips made with ffmpeg, each played 12-14 s on a lone `sucrose.exe` through `synth-library --video-file ... --engine Video=NebulaLive`):

| Codec (container) | Result |
|---|---|
| H.264 (MP4) | played (first frame about 1.4 s after the start) |
| HEVC (MP4, hvc1) | played |
| VP9 (WebM) | played |
| AV1 (MP4) | played |
| Theora (Ogg) | played (an extra probe) |
| FFV1 (Matroska) | failed start, exit code 4: `media foundation error code=4 hresult=0x8000FFFF`, reason "Windows cannot decode this video's format; install its codec extension from the Microsoft Store or set Video Player to mpv." in the service status (tray tooltip text) |
| ProRes (MOV) | failed start, same reason (`code=4 hresult=0xC00D5212`, MF_E_TOPO_CODEC_NOT_FOUND) |

- `synth-library --video-file`, the ignored desktop test, the portal engine report and the docs (D-048, two FEATURES rows) are in.

## Task Commits

1. **Task 1: H.264 theme plays on Media Foundation with libmpv absent (tracer)** - `5db7bfe5` (feat)
2. **Task 2: codec limits, release order, offered choice, D-048 and FEATURES** - `4f97609c` (feat)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md and ROADMAP.md.

_TDD note: Task 2 is marked tdd, but the codec_failure and engine report behaviors were delivered with the tracer, so their tests passed on first run; there was no RED commit for them._

## Files Created/Modified

- `crates/sucrose-engine-mf/src/player.rs` - codec_failure, Events (the notification state), Player on an MTA worker thread, PlaybackWindow, the notification sink
- `crates/sucrose-engine-mf/src/engine.rs` - start, local_file (only an absolute existing local file), MfEngine behind Engine and EngineClock, the window pump
- `crates/sucrose-engine-mf/src/lib.rs`, `Cargo.toml` - BUILT and the windows features
- `apps/sucrose/src/render.rs`, `engines.rs` - the renderer starts BuiltInVideo; detection reports it; tests
- `apps/sucrose/tests/engines.rs`, `common/mod.rs`, `portal.rs` - the desktop test, the H.264 fixture helper, the engine report expectation
- `xtask/src/synth_library.rs` - `--video-file`
- `docs/DECISIONS.md` (D-048), `docs/FEATURES.md`

## Decisions Made

- D-048 (Accepted, reversible): HWND mode, MTA worker thread, local verified file only, codec outcomes of this machine.
- Sound starts muted (a follower) and the master unmutes through `set_audio`; the volume is the media engine's, and the renderer uses `AudioController::for_player` like mpv until 04-77 decides.
- Loop is set at start; with it on Media Foundation wraps by itself and fires no ended event, so `loop_gen` stays 0 until 04-77.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The notification sink is written out, not built with the implement macro**
- **Found during:** Task 1
- **Issue:** `#[implement(IMFMediaEngineNotify)]` generates `::windows_core::` paths, so the macro needs `windows-core` as a direct dependency. T-04-SC requires a legitimacy check and a blocking human checkpoint for a new direct dependency.
- **Fix:** a small COM object (vtable, reference count, query for IUnknown and IMFMediaEngineNotify) in `player.rs`, with SAFETY comments and a unit test that checks event forwarding, the query and the release that frees it. No dependency was added. If the maintainer prefers the macro, adding `windows-core` (the crate `windows` already uses, in Cargo.lock) is a small swap.
- **Files modified:** crates/sucrose-engine-mf/src/player.rs
- **Committed in:** 5db7bfe5

**2. [Rule 1 - Bug] The renderer crashed on the way out of a failed start**
- **Found during:** Task 2 codec check (FFV1)
- **Issue:** the first version released the caller's last engine handle after the worker had left the COM apartment; the renderer ended with an access violation (status -1073741819, class Crashed) instead of exit code 4, and some processes could not be terminated for a moment.
- **Fix:** `Player::shutdown` releases the caller's handle first, while the worker keeps the apartment and Media Foundation alive, then ends the worker. Rerun: exit code 4, class StartFailed, no leftover process. The ignored test now also switches to a second theme and expects `the renderer stopped` with no ERROR line.
- **Files modified:** crates/sucrose-engine-mf/src/player.rs, apps/sucrose/tests/engines.rs
- **Committed in:** 4f97609c

**3. [Rule 1 - Bug] An old test pinned the built-in video player as not in this build**
- **Found during:** `cargo xtask ci`
- **Issue:** `the_engine_report_follows_the_welcome_and_comes_again_on_request` in `apps/sucrose/tests/portal.rs` expected NebulaLive Unsupported. Round E otherwise does not edit portal.rs; this is one assertion.
- **Fix:** it expects Ready where `sucrose_engine_mf::BUILT`, Unsupported otherwise.
- **Files modified:** apps/sucrose/tests/portal.rs (CRLF kept)
- **Committed in:** 4f97609c

**4. [Rule 3 - Blocking] Small plan mismatches**
- The fixture helper `h264_video_file` went into `apps/sucrose/tests/common/mod.rs` (the Round E rule for shared helpers), not only engines.rs.
- The Task 2 codec tests were named with "codec" so the plan's `cargo test -p sucrose-engine-mf codec` filter runs them (3 tests).
- The plan listed `render.rs` as CRLF; `git ls-files --eol` says it is LF, so nothing was restored.

---

**Total deviations:** 4 (2 Rule 1, 2 Rule 3). **Impact:** all necessary for a working, crash-free engine and a green CI; no scope creep.

## Issues Encountered

- `cargo xtask ci` failed once on `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` (a known load-sensitive exit-bound test); it passed alone and the full `cargo xtask ci` passed on the next run (exit 0).
- Line endings: `git ls-files --eol` was recorded before and after every `cargo fmt --all`; no tracked file changed its working-copy ending, so no file was restored. `Cargo.toml` and `apps/sucrose/Cargo.toml` (CRLF) were edited with a CRLF-aware line insert.

## Known Stubs

None. Stretch, Use in place, Heavy release, Duplicate and loop following answer Unsupported or behave like the simple case on purpose; they are 04-77 (stated in the plan and in FEATURES).

## User Setup Required

None - no external service configuration required. Scratch only (not committed): `target/tone-h264`, `target/codecs`, `target/no-engines`, `target/mf-tracer`, `target/mf-heavy`.

## Next Phase Readiness

- 04-77 can build on `MfEngine`: clock following, Duplicate, loop, stretch, volume ownership, Light and Heavy pause and Use in place.
- ENG-05 is partial in Round E plan 04-76 and not marked Complete; 04-81 marks it. Requirements-completed is empty on purpose.

## Self-Check: PASSED

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-30*
