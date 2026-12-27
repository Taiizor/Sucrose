---
phase: 06-m5-macos
plan: 59
subsystem: platform
tags: [macos, rust, coreaudio, objc2-core-audio, sound-rules, responsibility, ci]

requires:
  - phase: 06-m5-macos
    provides: "06-54's probe keys d_sound_list, d_sound_own, d_sound_beep, d_sound_paused, d_responsible and d_tap_unasked; 04-68's Scanner and sound rules; 06-46's macOS engines"
provides:
  - "\"Play sound only when all applications are silent\" on macOS: Core Audio's process objects, no permission"
  - "The rule for Sucrose's own sound (tree, responsible program, WebKit's processes), also for the media session and the volume tests"
  - "A bounded read that keeps a hanging Core Audio call away from the scan and the main loop"
  - "The rust.yml step \"macOS audio tests (Round D)\" with a test of five engines"
affects: [06-60, 06-62, 06-64, 06-75]

actuals:
  tokens: 23900
  tasks: 2
  commits: 4

tech-stack:
  added: [objc2-core-audio 0.3.2, objc2-core-audio-types 0.3.2]
  patterns: ["BoundedRead: one job on a helper thread at most; callers stop waiting at their limit and get nothing at once while it hangs"]

key-files:
  created:
    - crates/sucrose-platform/src/os_macos/audio.rs
    - crates/sucrose-platform/src/os_macos/responsible.rs
  modified:
    - Cargo.toml
    - Cargo.lock
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/src/audio.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/tests/macos_reads.rs
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose/tests/portal.rs
    - .github/workflows/rust.yml
    - docs/FEATURES.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md

key-decisions:
  - "The alert sound of macOS is told by the bundle id the probe read, systemsoundserverd (no com.apple. prefix)"
  - "The process table is listed only while some process has running output, so a silent Mac costs the scan the Core Audio read alone"
  - "The own-sound test counts a quiet rule only while the wallpaper's own output runs, and starts each engine on a Mac where nothing sounds"
  - "The silent rule test waits 15 s on macOS for the unmute after its second service is killed: nothing ends the renderer with the service there"

patterns-established:
  - "A runner test that proves something stays quiet first proves that the thing it could react to is there"

requirements-completed: []

coverage:
  - id: D1
    description: "The rule tells Sucrose's own sound from another program's, and a read that hangs costs its limit once"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/audio.rs: own_sound_is_known_by_tree_responsibility_and_webkit, a_webkit_process_nobody_answers_for_counts_as_own, only_running_output_of_another_program_counts, a_read_that_hangs_costs_its_limit_once"
        status: pass
    human_judgment: false
  - id: D2
    description: "A Mac's processes with running output are read from Core Audio without a permission"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "cargo clippy for aarch64-apple-darwin and x86_64-apple-darwin in the Linux container (sucrose-platform)"
        status: pass
      - kind: integration
        ref: "crates/sucrose-platform/tests/macos_reads.rs#the_sounding_processes_of_this_mac_are_read_without_a_permission"
        status: unknown
    human_judgment: true
    rationale: "The macOS reads are type-checked and linted only; they run first on a GitHub macOS runner"
  - id: D3
    description: "No engine's own sound silences the wallpaper and another program's sound does (CEF, WKWebView, mpv, libVLC, built-in player)"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/portal.rs: own_sound_never_silences_the_wallpaper_and_another_program_does, the_silent_rule_mutes_while_another_application_plays (rust.yml, macOS audio tests (Round D))"
        status: unknown
    human_judgment: true
    rationale: "Both tests are ignored and run on the macOS legs only; they were linted for both Apple targets, not run"
  - id: D4
    description: "FEATURES says what macOS cannot tell, and RM-106 and RM-107 hold what only a real Mac can show"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "grep checks of the plan's Task 2 verify on docs/FEATURES.md and 06-REAL-MAC.md"
        status: pass
    human_judgment: false

duration: 28 min
completed: 2026-12-26
status: complete
---

# Phase 6 Plan 59: Sound only when other apps are silent, on macOS Summary

**The silent rule reads Core Audio's process objects on macOS without a permission and leaves out Sucrose's own sound by process tree, responsible program and WebKit's processes; the macOS reads and the five-engine test have not run on a Mac yet.**

## Performance

- **Duration:** 28 min
- **Started:** 2026-12-26T22:56:43Z
- **Completed:** 2026-12-26T23:25:09Z
- **Tasks:** 2
- **Files modified:** 14

## Accomplishments

- `Capabilities::other_audio_detection` is true on macOS. `other_audio_playing` reads the process objects (pid, bundle id, running output); every Core Audio call runs inside one `BoundedRead` with a limit of 2 s.
- Sucrose's own sound: a descendant of the service, a process whose responsible program is in that tree, or a `com.apple.WebKit.` process whose responsible program is the service's, missing or itself. The alert sound does not count.
- The test `own_sound_never_silences_the_wallpaper_and_another_program_does` covers five engines (three with `SUCROSE_ENGINE_TESTS=short`), and the rule against a second Sucrose service runs on macOS too, in the new step "macOS audio tests (Round D)".
- FEATURES row "Sound only when other apps are silent" is ⚠️ on macOS with its limits; real-Mac rows RM-106 and RM-107.

## Task Commits

1. **Task 1 (tracer, TDD)** - `7fd34e5b5` (test: failing tests, the two crates), `575e9cb96` (feat: the macOS rule and its reader)
2. **Task 2** - `e21bbd0ba` (test: engine test, CI step, docs), `f3756c81e` (test: performance rules set to Resume in the own-sound test)

RED: the four new tests of `audio.rs` failed on their assertions against placeholders that answered nothing (18 passed, 4 failed). GREEN: 27 passed, 0 failed in `cargo test -p sucrose-platform audio`.

The tracer gate after Task 1 (`end-of-phase`, automated verify only) passed on the committed tree: tracer verified end-to-end, expanding.

## What was run

On this Windows machine:
- `cargo test -p sucrose-platform audio`: 27 passed.
- `cargo test -p sucrose sound`: 22 passed (with `-j 2`, see Issues).
- `cargo test -p sucrose --test portal`: 63 passed, 47 ignored.
- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check`: clean.

In the Linux container (rust 1.100.1):
- `cargo clippy --workspace --all-targets --locked` for Linux: clean.
- clippy for `sucrose-platform` (both Apple targets) and for `sucrose` with all its targets (both Apple targets, with the round-c stand-in compiler scripts): clean.

Static checks: the plan's python check of the new step, `bash -n` on the step's script, the grep acceptance criteria, `Cargo.lock` at 985 packages with exactly the two new ones.

Not run: anything macOS. `cargo xtask ci` and the full workspace suite were not run (the orchestrator's gate).

## How the test tells afplay from Sucrose

On a runner the test process, the service and everything they start have the runner agent as responsible program (06-54, `d_responsible`). Sucrose's own sound is then the service's descendants (CEF's helpers, mpv, libVLC, the built-in player) and WebKit's GPU process, by rule 3. `afplay` is a child of the test process, not of the service, and its bundle id does not begin with `com.apple.WebKit.`, so no rule holds: sharing the responsible program is not enough. When an engine's own sound silences the wallpaper, the test prints pid, parent, responsible pid and the answer of each rule for every process with running output, and no bundle id.

## What differs on a Mac, and the bounds chosen

- A web engine's first start is slow on the Intel images: the test waits up to 30 s for the wallpaper's own output.
- Mute and unmute around `afplay`: 5 s each, with a scan every second.
- A killed service: its renderer and CEF's helpers end only once they see it gone, so the next engine waits up to 15 s for quiet and the silent rule test allows 15 s (Windows: 5 s, unchanged).
- Performance rules are set to Resume in the own-sound test: a pause would end the sound.
- The step looks for a default output device first, restarts `coreaudiod` once and ends with `::error::macos audio: no output device on this image` when there is still none.

## Names later plans rely on

- `sucrose_platform::audio::{MacSound, is_own, sounds_for_another, BoundedRead, ALERT_SOUNDS, PLAYS_FOR_AN_APP}` (every OS)
- `sucrose_platform::own_sound_processes(root)` and `sucrose_platform::sounds()` (macOS only; either can take 2 s, never under a lock or on the main loop)
- `os_macos/responsible.rs`: `responsible_pid(pid) -> Option<u32>`, visible inside `os_macos` only
- `apps/sucrose/tests/common/mod.rs`: `write_tone_wav(path, seconds)`
- `apps/sucrose/tests/portal.rs`: `own_sound_never_silences_the_wallpaper_and_another_program_does`, `say_sounds`, `own_running`, `wait_for_sound`, `Ended`
- `crates/sucrose-platform/tests/macos_reads.rs`: `the_sounding_processes_of_this_mac_are_read_without_a_permission`
- rust.yml step "macOS audio tests (Round D)": array `tests`, log `target/macos-app/service-tests-audio.log`, cargo line `--test portal --test engines`

## Decisions Made

See `key-decisions`. No entry was added to `docs/DECISIONS.md` (the plan asks for none).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] The own-sound test could have passed without proving anything**
- **Found during:** Task 2
- **Issue:** a wallpaper with no sound, a scan that cannot read Core Audio or a paused wallpaper all leave the rule quiet.
- **Fix:** the test requires the service's own running output before and after the five scans, no "the audio sessions cannot be read" line, nothing else sounding before each engine, and performance rules set to Resume.
- **Files modified:** apps/sucrose/tests/portal.rs
- **Committed in:** `e21bbd0ba`, `f3756c81e`

**Total deviations:** 1 auto-fixed (missing proof).
**Impact on plan:** test code only; no change of the product beyond the plan.

## Issues Encountered

- `cargo test -p sucrose sound` failed twice on this machine with "invalid metadata files" and a rustc abort (0xc0000409) under memory pressure; with `-j 2` it passed. Not a code error.

## Assumptions about macOS not checked

- **Core Audio's values in a process whose main run loop does not turn.** The service's main loop turns; the test processes (and any later caller of `sounds()` from a test) have none. The probe read the flag while its main thread ran a run loop (`RoundDAudio.swift`, `supervise`). Looked at: the probe source and the objc2-core-audio 0.3.2 bindings (`kAudioHardwarePropertyRunLoop` is in the deprecated module). If the list is stale, the runner test fails with "has no running output" or "is still listed with running output".
- **The bundle id string is the caller's to release.** The binding says nothing; the probe took it retained and ran (`takeRetainedValue`). Apple's AudioHardware.h convention for CF properties.
- **`responsibility_get_pid_responsible_for_pid`** has no header; signature as the probe used it. A missing symbol or a value not above 0 names nobody.
- **The alert sound's bundle id on a real Mac** (virtual images only said `systemsoundserverd`): RM-107.
- **`system_profiler`** prints "Default Output Device: Yes" on these images: read from its usual format, not from a run log.
- **libVLC under the software renderer and the 6 s tone video looping** in each video engine for the length of the test: not seen on a runner.

## Post-execution review

Four warnings and eight minor findings; all held but half of the last one. Nothing of it has run on a Mac.

- `7f888f456`: Core Audio's notifications get a thread of its own in one place, `sucrose_platform::core_audio_on_own_thread()`, set once before the first call; the tap of 06-60 uses it too (`sucrose-sysinfo` depends on `sucrose-platform` on macOS). Apple's AudioHardwareDeprecated.h says what null means; whether values go stale without it is not proven.
- `e5eb48c4a`: another program counts after two readings in a row, and a process that has ended never does. `df568a4db`: room for 16 newcomers in the list. `13f4c08a2`: switching the rule off or quitting can wait 2 s, once (the plan's truth is corrected).
- `f0765956c`: the own-sound test counts the mute from afplay's output and gives five scans 8 s. mpv's renderer must log volume 0 and 100. The built-in player logs neither on macOS (its volume goes through the audio controller), so that half is not applied.
- `8de152aac`: "Keep the display on (macOS)" looks for the output device and starts the audio daemon again, before "Test"; the plan's check of the audio step for `killall coreaudiod` no longer holds.
- Changed line: `macos audio: <engine> afplay heard after <ms> ms, muted after <ms> ms, back after <ms> ms`. New names: `core_audio_on_own_thread`, `audio::heard_twice`.

## Known Stubs

None.

## User Setup Required

None.

## Next

- **The order of the pushes:** 06-58 has no SUMMARY yet (its push 2 was still waiting when this plan ran). If push 2 sends the head of develop-rust, this plan's code runs there already, in the step "Test" (the reader test) and in "macOS audio tests (Round D)": a failure in either belongs to 06-59. `Cargo.lock` changed, so the Rust cache is cold and the Intel legs take long.
- Not proven yet, and the runner lines that will prove it:
  - the reads: `macos audio: processes=<n> read in <ms> ms`
  - each engine: `macos audio: silent rule <engine> own=quiet other=muted back=yes` (cef, webkit, mpv; libvlc and avfoundation on the full legs), with the measured times in the lines `macos audio: <engine> own sound after ...` and `... muted after ...`
  - the step: `macos audio tests (Round D): 2 of 2 passed, none skipped, no renderer crashed`
- 06-60 adds the volume tests to the step's `tests` array and removes `Need::AudioSessions`.
- MAC-03 stays open: 06-75 decides it.

## Self-Check: PASSED

Commits `7fd34e5b5`, `575e9cb96`, `e21bbd0ba` and `f3756c81e` are ancestors of HEAD; the two new source files exist; `uat.classify-coverage` accepts the coverage block.
