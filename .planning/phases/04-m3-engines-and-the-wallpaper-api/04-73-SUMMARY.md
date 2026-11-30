---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 73
subsystem: measurement-audio
tags: [round-e, audio-probe, wasapi, iaudiometerinformation, measure, application-role, play-02, desk-02]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "The audio session walk of the default render device (04-68: set_process_tree_volume, other_audio_playing), audio::descendants and cargo xtask measure (classify, scan, rust_cell)"
provides:
  - "sucrose_platform::audio_session_levels(processes): read-only level, mute, state and stream peak (IAudioMeterInformation) of the sessions of the listed processes; unsupported on other OSes"
  - "sucrose_platform::audio::{SessionLevel, audible}: audible = level x peak, each held to 0..1; muted and NaN are silent"
  - "cargo xtask audio-probe [--label] [--duration-ms] [--interval-ms] [--out]: 'audio session' lines per sample and one 'audio summary' line over the sessions of every sucrose.exe process and what it started; exit 1 when no sucrose.exe runs"
  - "measure role application (measure::application_pids): a process a renderer started that is neither sucrose.exe nor msedgewebview2.exe, with its children; rust_cell and its per-role breakdown name it; audio-probe labels the same processes"
affects: [04-74, 04-75, 04-76, 04-77, 04-78, 04-79, 04-80, 04-81]
plan_head_before: bfb3892a3e86648f7d1a67b629347c5aac18a01c
plan_head_after: e9bddac5ceeef5495200c6f649fb9432c20d04bb
actuals:
  tokens: 7800
  tasks: 2
  commits: 3
tech-stack:
  added: []
  patterns:
    - "A measurement reads sound by number (level, peak, audible) from the audio sessions of the Sucrose process tree, selected by process id before any other property of a session is looked at"
    - "One function labels the processes of an Application wallpaper's app for both measure and audio-probe"
key-files:
  created:
    - xtask/src/audio_probe.rs
  modified:
    - crates/sucrose-platform/src/audio.rs
    - crates/sucrose-platform/src/os_windows/audio_session.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/Cargo.toml
    - xtask/src/main.rs
    - xtask/src/measure.rs
key-decisions:
  - "IAudioMeterInformation lives in Windows::Win32::Media::Audio::Endpoints, so the sucrose-platform windows features gain Win32_Media_Audio_Endpoints (a feature flag of the existing crate, no new crate)"
  - "audible(level, peak) takes no mute flag; SessionLevel::audible() applies the mute (a muted session is 0) and calls it"
  - "An application is a direct child of a renderer whose image is not sucrose.exe or msedgewebview2.exe, plus everything that child starts; the renderer's helpers and their children (CEF subprocesses, the WebView2 browser and its crashpad) are never application"
requirements-completed: []
duration: "19 min"
completed: 2026-11-30
status: complete
coverage:
  - id: D1
    description: "cargo xtask audio-probe reads level, peak and audible of the Sucrose audio sessions read-only; a tone-video on mpv at Engine Volume 100 reads audible above 0 on the renderer's session"
    requirement: PLAY-02
    verification:
      - kind: integration
        ref: "cargo xtask audio-probe --label mpv-100 --duration-ms 3000 on target/probe-tone (mpv, tone-video)"
        status: pass
      - kind: unit
        ref: "crates/sucrose-platform/src/audio.rs#a_session_at_level_zero_or_with_peak_zero_is_silent_and_one_with_both_above_zero_is_not"
        status: pass
      - kind: unit
        ref: "xtask/src/audio_probe.rs#both_sides_of_the_silence_boundary_come_from_the_same_numbers"
        status: pass
    human_judgment: false
  - id: D2
    description: "cargo xtask measure --side rust counts a process a renderer started (not sucrose.exe, not msedgewebview2.exe) as role application and the Rust cell names it"
    requirement: DESK-02
    verification:
      - kind: unit
        ref: "xtask/src/measure.rs#an_app_a_renderer_started_and_its_children_are_application_and_nothing_else_is"
        status: pass
      - kind: unit
        ref: "xtask/src/measure.rs#the_rust_cell_names_application_processes_and_a_row_without_them_is_unchanged"
        status: pass
    human_judgment: false
---

# Phase 4 Plan 73: Audio probe and the application measure role Summary

**`cargo xtask audio-probe` reads the level, stream peak and audible value (level x peak) of every Sucrose audio session through IAudioMeterInformation without changing anything, and `cargo xtask measure` counts an Application wallpaper's app as role `application`.**

## Performance

- **Duration:** 19 min
- **Started:** 2026-11-30T15:03:00Z
- **Completed:** 2026-11-30T15:22:00Z
- **Tasks:** 2
- **Files modified:** 9 (1 created)

## Accomplishments

- `sucrose_platform::audio_session_levels` reads, for the listed process ids only, the session volume, mute, state and the stream peak; nothing is set and no name is read. Other OSes report it as unsupported.
- `cargo xtask audio-probe` prints one `audio session` line per sample and session and one `audio summary` line; `--out` writes the same as JSON. No sucrose.exe process exits 1 (a probe that found nothing must not look like silence); a tree without sessions prints `sessions=0` and exits 0.
- Tracer proof on a real run (tone-video on mpv, Engine Volume 100, debug build, scratch data folder target/probe-tone): the Renderer log has `engine started engine="Mpv"`, and the probe printed

  `audio summary label=mpv-100 sessions=1 audible_sessions=1 max_audible=0.035347 per_pid=25728:0.035347`

  with the session line `audio session label=mpv-100 pid=25728 role=renderer level=1.000 peak=0.035347 audible=0.035347` (14 samples in 3 s; the tone is quiet by design, 0.05 amplitude). The service had no session.
- The silence boundary is reported from the same numbers: level 0 or peak 0 reads audible 0, level 1.0 with a peak above 0 reads above 0, a muted session reads 0 (unit tests in audio.rs and audio_probe.rs).
- `measure::application_pids` marks the app a renderer started and its children as role `application`; `rust_cell` adds " + N application processes" and the per-role breakdown only when there are any, so a row without them is unchanged. audio-probe labels the same processes.

## Task Commits

1. **Task 1: the probe reads a playing tone-video's session (tracer)** - `7de665df` (feat)
2. **Task 2: the application role in cargo xtask measure (TDD)** - RED `cc2df736` (test), GREEN `e9bddac5` (feat)

**Plan metadata:** the docs commit of this SUMMARY (and STATE.md, ROADMAP.md).

## Files Created/Modified

- `crates/sucrose-platform/src/audio.rs` - `SessionLevel`, `audible`, their tests
- `crates/sucrose-platform/src/os_windows/audio_session.rs` - `read_levels` and `audio_session_levels` (IAudioMeterInformation, ISimpleAudioVolume reads, SAFETY comments), a test on a silent stream of the test process
- `crates/sucrose-platform/src/lib.rs`, `os_windows.rs`, `unsupported.rs` - the free function and its per-OS dispatch
- `crates/sucrose-platform/Cargo.toml` - windows feature `Win32_Media_Audio_Endpoints`
- `xtask/src/audio_probe.rs` - the probe (new), `xtask/src/main.rs` - task and usage line
- `xtask/src/measure.rs` - `application_pids`, the `application` role in `scan`, `rust_cell` and the usage text

## Decisions Made

See key-decisions. No docs/DECISIONS.md entry: the plan says no decision is made (a read-only tool). No docs/FEATURES.md row changes: the probe is a measurement tool and Sucrose gains no flag.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Windows feature for IAudioMeterInformation**
- **Found during:** Task 1
- **Issue:** `IAudioMeterInformation` is not in `Win32::Media::Audio` but in `Win32::Media::Audio::Endpoints`; the crate did not build.
- **Fix:** Added the feature `Win32_Media_Audio_Endpoints` to the windows features of sucrose-platform (a feature flag of an existing crate, allowed by the Round E rule; Cargo.lock unchanged).
- **Files modified:** crates/sucrose-platform/Cargo.toml, crates/sucrose-platform/src/os_windows/audio_session.rs
- **Committed in:** 7de665df

**2. [Ordering] audio_probe.rs labels the application role in Task 2, not Task 1**
- **Found during:** Task 1/2
- **Issue:** Task 1's probe is to label with Task 2's rule, which does not exist until Task 2; Task 1 therefore labels with `measure::classify` only (service, renderer, cef, webview2, child) and Task 2's GREEN commit changes xtask/src/audio_probe.rs to also label `application` through `application_pids` (the plan lists audio_probe.rs among the plan's files).
- **Files modified:** xtask/src/audio_probe.rs
- **Committed in:** e9bddac5

---

**Total deviations:** 2 (1 blocking feature flag, 1 ordering). **Impact:** none on scope.

## Issues Encountered

- A first self-check test of audio_probe.rs that grepped its own source for the setter names failed because the test text itself contained them; it was removed. The acceptance check is the grep of the source for `SetMasterVolume` and `SetMute`, which counts 0.
- The tracer gate: the verify (real run, automated only) passed, so expansion continued. The real run was done step by step (build, synth-library, start with --no-portal, probe, taskkill) instead of the plan's one-line chain; the result is the same. No Sucrose process was left (tasklist: 0).

## Line endings

Converted to LF while editing and restored to CRLF before the commit: crates/sucrose-platform/src/audio.rs, lib.rs, unsupported.rs, os_windows/audio_session.rs. crates/sucrose-platform/Cargo.toml stayed CRLF through the edit tool. LF files (os_windows.rs, xtask/src/main.rs, measure.rs) and the new audio_probe.rs were left alone. `git ls-files --eol` confirmed w/crlf and w/lf as before.

## Verification

- `cargo test -p sucrose-platform audio`: 23 passed. `cargo test -p xtask`: 147 passed. `cargo clippy -p xtask -p sucrose-platform --all-targets -- -D warnings`: clean.
- `cargo xtask ci` (fmt check, clippy workspace, test workspace): exit 0.
- Requirements: this plan builds part of PLAY-02 and DESK-02 and marks none; the final Round E checkpoint 04-81 marks them.

## Known Stubs

None.

## Threat Flags

None: the probe adds no network, auth or file-access surface; it reads only sessions of the Sucrose process tree (T-04-158) and prints roles, never process names.

## Next Phase Readiness

04-74 onward can read sound as numbers (`cargo xtask audio-probe`) and measure an Application wallpaper's app with `--side rust`. Note for later plans: the peak of a quiet tone is small (0.035 at 0.05 amplitude), so compare against 0, not against a fixed level.

## Self-Check: PASSED

- FOUND: xtask/src/audio_probe.rs
- FOUND commits: 7de665df, cc2df736, e9bddac5
