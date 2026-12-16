---
phase: 05-m4-product-features
plan: 111
subsystem: lockscreen
tags: [lock-screen, credential-provider, logonui, media-foundation, d3d11, wasapi, mute, idle-hold, first-frame-cache, desk-10]
requires:
  - phase: 05-m4-product-features
    provides: "05-110: the worker, the hook, the testable driver over FrameSource, the GIF player, the canvas, the records and the Trust seam"
provides:
  - "video.rs: VideoSource (Media Foundation source reader, Direct3D 11 hardware path with ARGB32 and a staging texture, software path with RGB32, the reopen on software), VideoPath, downscaled_size, Pacer, bgrx_row_to_rgba, VideoError"
  - "audio.rs: Gain and FADE_MS (pure), wants_audio (the Mute decision), PcmReader (first audio stream as float PCM), AudioPlayer (WASAPI shared, hold, resume, rewind, stop), AudioError"
  - "cache.rs: fnv1a_64, cache_name, read_cached, write_cached, prune (the legacy frame_<hash>.bgra first-frame cache)"
  - "driver.rs: IdleHold, IDLE_HOLD_MS, Driver::note_input, Driver::set_cached_frame, FrameSource::hold and FrameSource::decoder"
  - "tests/decode.rs: in-process decode proofs on the tone fixture and an ffmpeg H.264 clip"
affects: [05-112, 05-113, 05-114, 05-121, 05-122]
requirements-completed: []
actuals:
  tokens: 26000
  tasks: 2
  commits: 3
plan_head_before: 9f0bf38db27e2c3ebf0215b4181cfac8f50620ce
plan_head_after: 7f3ba1ce7b142775e03df1e05482c64b4e9bf85c
tech-stack:
  added: ["windows 0.62.2 features Win32_Media_MediaFoundation, Win32_Media_Audio, Win32_Graphics_Direct3D, _Direct3D11, _Dxgi, _Dxgi_Common, Win32_System_Com_StructuredStorage, Win32_System_Variant (no new package; Cargo.lock unchanged)"]
  patterns: ["a decoder that owns COM and Media Foundation on the thread that opened it (Runtime guard, dropped last)", "hold and resume as one static flag the UI thread sets and the frame thread reads, so the decoder and the sound idle without any call into XAML", "the status follows the decoder the frame thread actually opened (FrameSource::decoder)"]
key-files:
  created:
    - crates/sucrose-lockscreen/src/video.rs
    - crates/sucrose-lockscreen/src/audio.rs
    - crates/sucrose-lockscreen/src/cache.rs
    - crates/sucrose-lockscreen/tests/decode.rs
  modified:
    - crates/sucrose-core/src/lock_screen.rs
    - crates/sucrose-lockscreen/Cargo.toml
    - crates/sucrose-lockscreen/src/lib.rs
    - crates/sucrose-lockscreen/src/driver.rs
    - crates/sucrose-lockscreen/src/hook.rs
    - crates/sucrose-lockscreen/src/provider.rs
    - crates/sucrose-lockscreen/src/trust.rs
    - docs/ARCHITECTURE.md
key-decisions:
  - "DecoderKind is hardware, software or gif (it was media_foundation or gif): the status says which path really decoded, as the plan's truth asks; nothing outside the DLL read the old value"
  - "The hold is a static flag the UI thread sets from the driver and the frame thread reads: while held nothing is decoded and the sound fades out, no XAML call is involved"
  - "No new D-number: nothing here reopens a decision (D-069 stays 05-112's)"
coverage:
  - id: D1
    description: "A Video medium decodes in the DLL's code on Media Foundation, hardware first, software fallback, looping, paced by presentation time"
    requirement: DESK-10
    verification:
      - kind: integration
        ref: "crates/sucrose-lockscreen/tests/decode.rs#the_tone_video_decodes_in_software_and_loops"
        status: pass
      - kind: integration
        ref: "crates/sucrose-lockscreen/tests/decode.rs#the_h264_clip_decodes_and_names_its_path (ignored, run by name: decoder path: hardware)"
        status: pass
    human_judgment: true
    rationale: "Playback inside LogonUI is first seen in the Windows Sandbox run of 05-114; nothing here ran in LogonUI"
  - id: D2
    description: "Mute off plays the video's first audio stream through WASAPI with 0.6 s fades; Mute on starts no audio thread"
    requirement: DESK-10
    verification:
      - kind: unit
        ref: "crates/sucrose-lockscreen/src/audio.rs#mute_starts_no_audio and #the_gain_fades_in_and_out_over_six_tenths_of_a_second"
        status: pass
      - kind: integration
        ref: "crates/sucrose-lockscreen/tests/decode.rs#the_tone_video_audio_stream_reads_as_float_pcm"
        status: pass
    human_judgment: true
    rationale: "No test opens an audio device (the maintainer is at this PC); the WASAPI stream is first started in the Sandbox run of 05-114"
  - id: D3
    description: "The 300 s idle hold and the legacy first-frame cache"
    requirement: DESK-10
    verification:
      - kind: unit
        ref: "driver::tests::no_input_for_three_hundred_seconds_holds_the_frames_and_input_resumes_them, driver::tests::a_cached_first_frame_is_shown_before_the_decoder_has_one, cache::tests::*"
        status: pass
    human_judgment: true
    rationale: "The input messages reaching the hook procedure and the cache folder's real ACL are first seen in LogonUI (05-114)"
duration: 38min
completed: 2026-12-16
status: complete
---

# Phase 05 Plan 111: Real Video in the lock screen DLL Summary

**Media Foundation video (Direct3D 11 hardware path with a software fallback), WASAPI sound that exists only with Mute off, the 300 s idle hold and the legacy first-frame cache, all proven in a normal test process on the tone fixture and an H.264 clip.**

## Performance

- **Duration:** 38 min (18:21Z to 18:59Z)
- **Tasks:** 2 (the tracer, then the TDD task as a RED commit and a GREEN commit)
- **Files:** 12 changed (+2383 -50), 4 created
- **Commits:** 3 production commits

## Accomplishments

- A Video medium now plays from real decoded frames: the frame thread of 05-110 opens a `VideoSource` (hardware first, the software path when the device, the reader's hardware setup or the first 10 samples fail), paces frames at their presentation times (a clock 250 ms late shifts), loops the stream for ever and draws on the canvas with 05-110's `place`. The decoder fail-safe of 05-110 now only fires for a real decoder failure.
- The status records `hardware`, `software` or `gif` once the frame thread knows it, and the log says `hook: decoder: hardware, first frame after N ms` (and `hook: decoder: hardware unavailable (0x...), using software` after a fallback).
- Sound: `wants_audio` is false with Mute on (the default) and for a GIF, so no audio thread is created; with Mute off an `AudioPlayer` decodes the first audio stream to float PCM and feeds WASAPI shared mode (auto-convert, 200 ms buffer, a feed every 10 ms) at the stream's own level with 0.6 s fades; it rewinds when the video loops. The log says `hook: audio: started`, `hook: audio: muted` or `hook: audio: unavailable (0x...)` once per video session.
- Idle hold: the hook procedure counts `WM_KEYDOWN`, `WM_MOUSEMOVE`, `WM_LBUTTONDOWN` and `WM_POINTERDOWN`; 300 s without any holds the driver (no frame written, `FrameSource::hold(true)`), the frame thread stops decoding and the sound fades out; the next input resumes both. The password screen does not hold.
- First-frame cache: the first decoded frame is written as `Cache\frame_<16 hex>.bgra` (FNV-1a 64 of `<medium path>|<w>|<h>|<fit>|raw`, header `LVW4`, w, h, pad, BGRA), only inside the protected folder with `CREATE_NEW`; the next lock reads it through the same trust check and shows it on the first swap before the decoder's own frame (not counted as the decoder's first frame, so the 30 s first-frame fail-safe still applies); the folder is pruned to the 5 newest within 30 days.

## Task Commits

1. **Task 1 (tracer): the tone video decodes in a test process** - `09e453d4` (feat)
2. **Task 2 (TDD): sound, idle hold, first-frame cache** - RED `33e277c8` (test), GREEN `7f3ba1ce` (feat)

RED evidence (the stubs return the wrong values, so the tests fail on their assertions): `audio::tests::mute_starts_no_audio`, `audio::tests::the_gain_fades_in_and_out_over_six_tenths_of_a_second`, the three `cache::tests::*`, and the two `driver::tests::*` failed (7 of 63 library tests), and `the_tone_video_audio_stream_reads_as_float_pcm` failed on the stub reader. The plan is not `type: tdd`, so the evidence is the libtest output (target/vlog/111-2-red.log), not the `check tdd-red-evidence` record. Semantic assessment: each failure is the planned assertion (the gain stayed 0, Mute did not decide, the cache name was empty, no file was written, no hold, no cached frame).

## What was run and what was only read

Run: `cargo test -p sucrose-lockscreen` (63 library tests, 2 decode tests, 1 ignored H.264 test by exact name, the DLL load test); the H.264 test printed `decoder path: hardware` on this machine (the test names the path; the ffmpeg clip is 1280x720 H.264 with AAC, scratch under target/lockscreen-media, not committed); the tone video on the software path with a 4 ms fake clock past one loop; the tone's audio stream decoded to float PCM with a zero-crossing count inside 430..450 Hz; the library test binary and the decode binary 20 times each (0 failures) and the H.264 test 20 times (0 failures); `cargo clippy -p sucrose-lockscreen --all-targets -- -D warnings`; the release DLL and `cargo xtask check-imports --no-vc-runtime` (ok); `cargo xtask ci` (fmt, clippy, the workspace tests: 4332 passed, 0 failed; target/vlog/111-ci.log, exit 0). Cargo.lock is unchanged.

Only read, not run: nothing in this plan ran inside LogonUI, started a WASAPI stream or opened an audio device; `AudioPlayer` (device open, the 10 ms feed, hold, resume, rewind) is compile-checked only. The input messages reaching `hook_proc`, the hold and resume in a real lock, and the cache folder's real DACL are first seen in the Sandbox run of 05-114. The Linux and macOS builds were not run here; the pure modules (`audio` gain and Mute, `video` size and pacing, `driver`) contain no Windows-only item outside `cfg(windows)`.

## Decisions Made

DecoderKind changed from `media_foundation` to `hardware` and `software` (see key-decisions). No D-number was taken: the last entry is still D-067 (05-109 and 05-112 own D-068 and D-069).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Task 1 touched files its list does not name**
- **Found during:** Task 1
- **Issue:** the status must say the decoder actually used, and the frame thread must run the video, so `hook.rs`, `driver.rs` and `sucrose-core/src/lock_screen.rs` changed in the tracer (the plan lists hook.rs and driver.rs only under Task 2, and core not at all).
- **Fix:** `DecoderKind::MediaFoundation` became `Hardware` and `Software`; `Driver::new` takes `Option<DecoderKind>`; `FrameSource::decoder` lets the frame thread report the real path; the video loop in `hook::frames_loop` replaced 05-110's decoder fail-safe. The video source is chosen in `hook.rs` (`video_loop`), not in `provider.rs` (which only passes `muted`).
- **Files modified:** crates/sucrose-core/src/lock_screen.rs, crates/sucrose-lockscreen/src/driver.rs, crates/sucrose-lockscreen/src/hook.rs
- **Committed in:** 09e453d4

**2. [Rule 1 - Bug] The hold test expected a frame the hold must not write**
- **Found during:** Task 2 (GREEN)
- **Issue:** the RED test asserted one more frame at the tick where the hold starts; the hold (no input for exactly 300 s) writes none.
- **Fix:** the assertion now expects no frame after the hold starts.
- **Committed in:** 7f3ba1ce

**3. [Rule 3 - Blocking] The Media Foundation code lives inline in video.rs**
- **Issue:** the plan's artifact check looks for `MF_SOURCE_READER_D3D_MANAGER` in `video.rs`; a submodule file would not contain it. `mod mf { ... }` is inline.
- **Committed in:** 09e453d4

**Total deviations:** 3 auto-fixed. **Impact on plan:** none on scope.

## Issues Encountered

None that changed the plan. Behaviours that differ from the legacy component on purpose or by necessity:
- Media Foundation opens the protected copy by its path (inside the protected folder, after the same trusted open that the GIF path uses and that `start_live` did), not from the already trusted handle; the folder is writable by administrators only, so the window between check and open is not attacker-writable.
- The cache key uses the protected copy's path (`...\Media\Medium.<ext>`), the UTF-8 bytes of the key text and lower-case fit words; the legacy hashed its own path form. No legacy cache file exists to stay compatible with (the legacy lock screen never shipped).
- A half-written cache file (a crash in the write) keeps its name for good, because names are created new only; it is never used (its size is wrong) and goes at the next prune by age or count.
- Resuming from the hold takes up to a second (the 1 s housekeeping tick) after the input, like the legacy worker while held.
- The release DLL now imports `mfplat.dll`, `mfreadwrite.dll` and `d3d11.dll` statically (check-imports lists them; no VC++ runtime). They exist on every Windows client edition; a Windows Server Core without the Media Foundation feature would fail to load the DLL. 05-112 or the capability rule may want to know.

## User Setup Required

None - no external service configuration required.

## Names later plans rely on

- `sucrose_lockscreen::video`: `VideoSource::{open(path, canvas, fit, screen_width, prefer), path, hardware_failure, due_ms, take_looped}` (implements `FrameSource`), `VideoPath::{Hardware, Software, name}`, `VideoError::{Open, NoVideo, NoFrame, Decode, code}`, `downscaled_size(native, canvas, fit, screen_width)`, `Pacer::{new, reset, wait_ms}`, `bgrx_row_to_rgba`, `LATE_SHIFT_MS`, `PRIME_SAMPLES`; `pub(crate) Runtime` (COM and Media Foundation on this thread).
- `sucrose_lockscreen::audio`: `FADE_MS`, `wants_audio(muted, kind)`, `Gain::{new, fade_in, fade_out, level, step}`, `PcmReader::{open, channels, sample_rate, read, rewind}`, `AudioPlayer::{start, hold, resume, rewind, stop}`, `AudioError`.
- `sucrose_lockscreen::cache` (Windows): `fnv1a_64`, `cache_name(medium, canvas, fit)`, `read_cached(trust, folder, name, canvas)`, `write_cached(trust, folder, name, canvas, bgra)`, `prune(trust, folder, now)`.
- `driver`: `IDLE_HOLD_MS`, `IdleHold::{note_input, is_held}`, `Driver::{note_input, set_cached_frame}`, `Driver::new(.., decoder: Option<DecoderKind>, ..)` (was `DecoderKind`), `FrameSource::{hold, decoder}` (default methods).
- `trust::Trust::create_new(&self, path) -> Option<File>` (Protected: parent folder trusted, `CREATE_NEW`, no reparse point; `TestOwnFolder` for tests). Every future `Trust` implementor must add it.
- `sucrose_core::lock_screen::DecoderKind::{Hardware, Software, Gif}` (serialized `hardware`, `software`, `gif`; `MediaFoundation` is gone). `hook::Start` has a new field `muted`.
- Log lines the Sandbox run (05-114) reads: `hook: decoder: <hardware|software>, first frame after N ms`, `hook: decoder: hardware unavailable (0x...), using software`, `hook: audio: started|muted|unavailable (0x...)`, `hook: cached first frame read`, `hook: cached first frame shown`, `hook: cached the first frame`, `hook: idle hold: no input for 300 s, the playback holds`, `hook: idle hold ended: input, the playback resumes`.
- Tests later plans may run by name: the nine named in the plan plus `video::tests::the_paths_have_the_words_the_log_uses` and `video::tests::rgb32_rows_become_opaque_rgba`; the ignored `the_h264_clip_decodes_and_names_its_path` needs `target/lockscreen-media/h264.mp4` (ffmpeg command in the plan's Task 1 verify).

## Out-of-scope findings

- The FEATURES.md lock screen row is not changed here (the plan names no doc row; 05-122 owns the requirement).
- Hardware decoding was seen on one machine (the maintainer's GPU); other GPUs and drivers take the software fallback by the rules above, unproven here.

## Known Stubs

None.

## Threat Flags

None: the surface (Media Foundation parsing the protected copy, the audio device, the cache folder) is the plan's own threat model (T-05-309..311). T-05-311 is mitigated as planned: created only in the trusted `Cache` folder, new names only, read back through the trust check, used only when magic and size match.

## Next Phase Readiness

05-112 can build the helper that creates the `Cache` folder (and the files of 05-110) with the owner and DACL `folder_is_trusted` accepts; nothing in the DLL needs a change for it. The first real run of the video, the sound, the hold and the cache is the Sandbox run of 05-114.

---
*Phase: 05-m4-product-features, Plan 111*
*Completed: 2026-12-16*

## Self-Check: PASSED
