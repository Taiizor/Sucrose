---
phase: 06-m5-macos
plan: 60
subsystem: platform
tags: [macos, rust, coreaudio, process-tap, audio-spectrum, objc2-core-audio, ci, tcc]

requires:
  - phase: 06-m5-macos
    provides: "06-54's d_tap_* and d_tcc_client keys; 06-59's own_sound_processes, the audio step of rust.yml and the two Core Audio crates"
provides:
  - "AudioCapture on macOS: a Core Audio process tap of every program feeding the 128 bands, rebuilt by rule, with no Core Audio call on the hub's or the main thread"
  - "process_sound: the peak of named processes through a tap of those alone"
  - "The volume tests of apps/sucrose on macOS (CEF, WKWebView, libVLC)"
  - "The rust.yml step that writes the permission rows of Round D, and the matrix flag audio_tap"
  - "D-089 and the real-Mac rows RM-108..RM-113"
affects: [06-61, 06-62, 06-64, 06-75]

actuals:
  tokens: 63700
  tasks: 2
  commits: 3

tech-stack:
  added: []
  patterns: ["Supervisor over a worker it never joins, with one seat per process for the thread that makes blocking OS calls", "A real-time callback that only stores atomics; the analysis runs on the supervisor"]

key-files:
  created:
    - crates/sucrose-sysinfo/src/audio/tap.rs
    - crates/sucrose-sysinfo/src/audio/rebuild.rs
    - crates/sucrose-sysinfo/tests/macos_audio.rs
  modified:
    - Cargo.lock
    - crates/sucrose-sysinfo/Cargo.toml
    - crates/sucrose-sysinfo/src/audio.rs
    - crates/sucrose-sysinfo/src/lib.rs
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose/tests/engines.rs
    - .github/workflows/rust.yml
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md

key-decisions:
  - "D-089: one Core Audio process tap, nothing left out; rebuilt by rule; one Core Audio thread per process that nothing waits for"
  - "The IO block stores samples in a ring of atomics; the visualizer runs on the supervising thread, so the real-time thread takes no lock and allocates nothing"
  - "Core Audio is told to send its notifications on its own thread (kAudioHardwarePropertyRunLoop null), so test programs without a run loop hear them too"
  - "Listeners watch the life and rate of the aggregate device and of the default output; the Core Audio thread says whether a rate really changed"
  - "Only the runner agent gets the permission row, as d_tcc_client=app+agent says"

patterns-established:
  - "A tap test proves a rebuild by the new UID of the aggregate device, not by sound that might have gone on"

requirements-completed: []

coverage:
  - id: D1
    description: "The rebuild rules and a supervisor that never waits: debounce, wake, zeros, retry, a hanging call, start and drop under 300 ms, one thread per process, bands falling to zero"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/audio/rebuild.rs: several_signals_give_one_rebuild_after_a_second, a_wake_is_seen_from_the_clocks, a_deaf_tap_is_replaced_within_seconds_every_time, zeros_that_no_build_ends_are_built_for_less_and_less, no_device_is_tried_again_later, a_stuck_call_ends_the_attempts, a_start_and_a_drop_return_while_a_call_hangs, the_bands_fall_to_zero_when_no_buffer_comes"
        status: pass
    human_judgment: false
  - id: D2
    description: "The tap of the Mac's sound: bands move with a tone, one program alone, no device left after a drop, the next capture hears after a kill -9, the Mac may sleep while it runs, it comes back after another default output, and its cost"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "cargo clippy for aarch64-apple-darwin and x86_64-apple-darwin in the Linux container (sucrose-sysinfo, all targets)"
        status: pass
      - kind: integration
        ref: "crates/sucrose-sysinfo/tests/macos_audio.rs (six tests, the macOS audio step of rust.yml)"
        status: unknown
    human_judgment: true
    rationale: "Core Audio code is type-checked and linted only; it runs first on the GitHub macOS runners at push 3 (06-62)"
  - id: D3
    description: "A capture that hears nothing still gives 128 zeros per array and the media keys"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/audio.rs#a_silent_capture_still_gives_the_media_keys"
        status: pass
    human_judgment: false
  - id: D4
    description: "The volume tests measure real sound on macOS: six on CEF and WKWebView, one on libVLC; Need::AudioSessions is gone"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "cargo clippy -p sucrose --all-targets on Windows and for both Apple targets (round-c stand-in compiler scripts)"
        status: pass
      - kind: integration
        ref: "cargo test -p sucrose --test portal on Windows (63 passed, 47 ignored)"
        status: pass
      - kind: e2e
        ref: "rust.yml step 'macOS audio tests (Round D)', the volume and global_volume arrays"
        status: unknown
    human_judgment: true
    rationale: "The volume tests are ignored tests that play sound; the macOS side runs first at push 3 and the Windows side was not run either (they play on the maintainer's desktop)"
  - id: D5
    description: "One step of rust.yml writes the runner agent's permission row on a hosted runner only; the tap and volume tests run behind it where audio_tap is true"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "the plan's python check of rust.yml and 06-PROBE.md; bash -n on both step scripts"
        status: pass
    human_judgment: true
    rationale: "The step has not run on a runner"
  - id: D6
    description: "D-089, the FEATURES sentences, the ARCHITECTURE row and RM-108..RM-113"
    verification:
      - kind: other
        ref: "grep checks of the plan's Task 2 verify"
        status: pass
    human_judgment: false

duration: 38 min
completed: 2026-12-27
status: complete
commits: 3
plan_head_before: 6136be2d7b1d7a169974e277297f87aaaa4edc16
plan_head_after: 2c2ea7d0133409c56f2dddbf546b38d76920255b
---

# Phase 6 Plan 60: The system audio tap on macOS Summary

**An audio-reactive theme on macOS gets its 128 bands from a Core Audio process tap that is rebuilt by rule and never makes the service wait, and the volume tests now read real peaks there; no macOS code of this plan has run on a Mac yet.**

## Performance

- **Duration:** 38 min
- **Started:** 2026-12-26T23:30:22Z
- **Completed:** 2026-12-27T00:08:00Z
- **Tasks:** 2
- **Files modified:** 15

## Accomplishments

- `AudioCapture` on macOS reports ready before the first Core Audio call. A supervising thread applies the rules and settles the bands; a second thread makes every Core Audio call and is never joined.
- The tap is built again on a changed default output, device or rate, a restarted Core Audio, a wake and once for exact zeros while a program plays; a failed build waits 2, 5, then 30 s.
- `process_sound` is the measuring aid: six volume tests on CEF and WKWebView and one on libVLC read the peak on macOS where Windows reads audio sessions.
- rust.yml writes one permission row (the runner agent, `kTCCServiceAudioCapture`) and runs five tap tests and the volume tests behind it.

## Task Commits

1. **Task 1 (tracer, TDD)** - `5c6d2179f` (test: failing tests and stubs), `ffd481531` (feat: rules, supervisor, tap, runner tests)
2. **Task 2** - `2c2ea7d01` (test: volume tests, CI steps, D-089, docs)

RED: 9 of the new tests failed on their assertions against the stubs, and `a_start_and_a_drop_return_while_a_call_hangs` hung, which is the fault it exists to catch; I stopped that one test process by its id. GREEN: 144 + 22 + 4 passed, 0 failed, 1 ignored in `cargo test -p sucrose-sysinfo`. The RED classifier has no adapter for cargo output, so the record is this paragraph.

The tracer gate after Task 1 (`end-of-phase`, automated verify only) passed on the committed tree: tracer verified end-to-end, expanding.

## What was run

On this Windows machine:
- `cargo test -p sucrose-sysinfo`: 170 passed, 0 failed, 1 ignored.
- `cargo test -p sucrose --test portal`: 63 passed, 47 ignored.
- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check`: clean.

In the Linux container (rust 1.100.1):
- `cargo clippy --workspace --all-targets --locked` for Linux: clean.
- clippy for `sucrose-sysinfo` (both Apple targets, with the runner tests) and for `sucrose` with all its targets (both Apple targets, round-c stand-in compiler scripts): clean.

Static checks: the plan's three verify commands (exit 0), `bash -n` on the two step scripts, the acceptance greps, `Cargo.lock` at 985 packages, no `INTO access` under crates, apps or xtask.

Not run: anything on macOS, and none of the ignored tests on Windows. `cargo xtask ci` and the full workspace suite were not run (the orchestrator's gate).

## What differs on a Mac, and the bounds chosen

- No volume per process: `TreeAudio` has `sessions` = the service's processes with a Core Audio object, `min_level` 1.0 and `muted` false by construction, so the "full level" and "never muted" assertions say nothing there. The peaks are the proof, and a muted page must read exactly 0 (the line prints `sessions`, so a 0 from no process at all can be told apart).
- Both web engines apply the level in the page, so CEF takes the path WebView2 takes on Windows (D-045).
- The processes are those of `own_sound_processes`, because WebKit's GPU process is not a child of the service.
- Waits: the tone is waited for 90 s (Windows 30 s), a renderer log line 60 s (20 s), a saved copy 15 s (5 s). The reasons are an engine's first start read from disk and software drawing on the Intel images.
- The permission step waits 12 s after `killall tccd`, so that the next request is not held by launchd inside a timed call.

## Names later plans rely on

- `sucrose_sysinfo::{audio_silent_with, process_sound, ProcessSound, DEVICE_UID_PREFIX}` (the last three macOS only)
- `audio/tap.rs`: `Scope`, `Tap`, `run`, `process_sound`; `audio/rebuild.rs`: `TapEvent`, `Rebuild`, `Step`, `Order`, `Report`, `Link`, `Watch`, `Kind`, `Limits`, `LIMITS`, `Sink`, `Seat`, `supervise`, `spawn`
- `apps/sucrose/tests/common/mod.rs`: `TreeAudio`, `read_tree_audio`, `read_tone`, `TONE_PEAK` (moved from portal.rs); `Need::AudioSessions` is removed
- `apps/sucrose/tests/portal.rs`: `web_engine_played` (was `webview2_played`), `web_need`; `a_webview2_page_plays_at_the_set_volume` and `a_webview2_page_follows_the_global_volume` take the engine setting and name
- `apps/sucrose/tests/engines.rs`: `a_volume_change_is_heard_on_a_running_libvlc_video`
- `crates/sucrose-sysinfo/tests/macos_audio.rs`: `a_tone_moves_the_bands_and_silence_rests_them`, `a_tap_of_one_program_hears_only_that_one`, `a_dropped_or_killed_capture_leaves_no_device_behind`, `the_tap_comes_back_after_the_default_output_changed`, `what_the_tap_costs`
- rust.yml: the step "Allow what the Round D tests need on this runner (macOS, D-62)" (array `services`, the second half adds to it), the matrix flag `audio_tap`, the audio step's arrays `tests`, `volume`, `global_volume`, `tap_tests` and its log `target/macos-app/tap-tests-audio.log`
- Decision number taken: D-089

## Decisions Made

See `key-decisions` and D-089.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] The IO block does not push into the visualizer**
- **Found during:** Task 1
- **Issue:** the plan's `Sink::push` would have run the FFT, with its allocations and a lock, on the real-time thread.
- **Fix:** `push` stores atomics in a ring; `settle`, on the supervising thread, feeds the visualizer in 16 ms parts and publishes the bands.
- **Files modified:** crates/sucrose-sysinfo/src/audio/rebuild.rs
- **Committed in:** `ffd481531`

**2. [Rule 2 - Missing critical] Core Audio's notification thread**
- **Found during:** Task 1
- **Issue:** notifications can go through the main thread's run loop, which a test program never turns (06-59 noted this as unchecked); the default-output test would then see no change.
- **Fix:** `kAudioHardwarePropertyRunLoop` is set to null on the Core Audio thread and in `process_sound`; the crate feature `AudioHardwareDeprecated` names the constant (one feature more than the plan lists, no package).
- **Committed in:** `ffd481531`

**3. [Rule 1 - Bug] A fault in one of my own tests**
- **Found during:** Task 1 (GREEN)
- **Issue:** `the_supervisor_gives_the_worker_its_orders` (a test beyond the plan's list) left its reporting loop before the last order.
- **Fix:** the worker reports to the end.
- **Committed in:** `ffd481531`

**4. [Small choices beyond the plan's words]**
- Two tests more than the plan lists: `another_rate_starts_the_bands_anew` and the supervisor test above.
- A build on a Mac with no default output device fails at once, so that it is retried as "no device".
- The default-output test also requires a new device UID and a drop under 300 ms is asserted in the leftover test.
- A failed tap test does not stop the service tests of the audio step; the step fails at its end. Its limit went from 25 to 45 minutes.
- `docs/ARCHITECTURE.md` (not in the plan's file list) named ScreenCaptureKit for the loopback; corrected. In FEATURES, "Global volume", "no runner hears" became a statement about that run.

**Total deviations:** 3 auto-fixed (2 missing critical, 1 bug in a test) and the small choices above.
**Impact on plan:** no product behaviour beyond the plan.

## Assumptions about macOS not checked

Looked at the locked objc2 crate sources (signatures, constants), the probe's `RoundDAudio.swift` and the facts file. Apple's documentation pages were not opened in this plan.

- `kAudioHardwarePropertyRunLoop` null meaning "use your own thread": from memory of Apple's header and of other audio libraries; the crate gives the constant only.
- A private tap and a private aggregate device are listed to the process that made them (`kAudioHardwarePropertyTapList`, `kAudioHardwarePropertyDevices`). If the tap list is empty, the leftover test says "exactly one tap".
- The string of `kAudioDevicePropertyDeviceUID` is the caller's to release (header convention, as 06-59 did for the bundle id).
- The tap's format is 32-bit float; if not, the build fails with the format, flags and bits it saw.
- The life and rate listeners fire as described, and building the tap does not itself change a watched rate (a loop would show as repeated "the sound of the Mac is tapped" lines).
- A service that quits while its Core Audio thread is still taking the tap down exits cleanly; the rust.yml crash-report step would show otherwise.
- `SwitchAudioSource -a -t output`, `-c -t output` and `-t output -s` as the tool's usage has them.
- A muted CEF or WKWebView page reads exactly 0, and libVLC at 30 reads 0.2 to 0.4 of its peak at 100.

## Issues Encountered

- The RED stub hung one test (see Task Commits).

## Post-execution review

Two blockers, eight warnings, eight minor findings; all held. Nothing of the fixes has run on a Mac.

- `dc4a941c2`: SwitchAudioSource is on no image, so the default-output test sets the output through Core Audio; two notes corrected. `b84a19177`: the tap tests print the capture's log, `deaf_after`, `heard=<n>/20`; the search after kill -9 proves nothing by itself, the next capture that hears does.
- `a21f0e579`: the tap kept the Mac from idle sleep; the service now sets `kAudioHardwarePropertySleepingIsAllowed` before each build. New runner test `a_running_capture_does_not_keep_the_mac_awake` (`pmset`, with the default as counter-proof).
- `ce79a95bd`: a tap that went deaf (macOS 26: 5 of 15 in the probe's records) is built again after 2 s of zeros; without success after 10, 20 .. 300 s; never where nothing plays. This replaces "once per set of programs, not twice a minute".
- `f0c501449`: a listener's call is looked into before a rebuild (`Order::Check`, `Report::MayHaveChanged`, once `CheckRate` and `RateMayHaveChanged`); rebuilds in a row wait 1, 1, 2, 5, 30 s.
- `a6d491982`: 70 s limit for building and teardown; the service's end waits up to 300 ms for the teardown (`audio_capture_left`). `b3cb84a1d`: spare room in the list of programs.
- `9df26a509`: volume tests: three tries for a tap, the level is waited for in the sound (`wait_for_quieter`), a page silent at 0 is heard again at 100. `3e02c81b8`: the audio step survives a tap program that dies or hangs, and leaves the taps out without the permission rows.
- Runner lines that prove it: `macos audio: kept awake for the tap by default=[..] .. for the capture=[] .. proven=yes`, `macos audio: default output changed from <id> to <id>` (macos-latest), `deaf_after=`, `heard=<n>/20`.
- `a96f881ad` (after run 52031486178, which heard CEF at full level at every volume from 1 to 99): the page volume script never ran in a CEF page, because DevTools runs it only with `Page.enable`; the time base shim of Duplicate on CEF had the same fault on every OS. The test `document_script` of sucrose-engine-cef shows it on Windows; the volume tests of push 3 have to hear it (ratio about 0.30, 0 when muted, a renderer that starts at 30).
- Not changed and not measured: by the same rule of Core Audio a renderer that plays sound keeps the Mac awake with Stay Awake off too; on Windows the power override covers that for web engines (D-065).

## Known Stubs

None.

## User Setup Required

None.

## Next

- Not proven yet, and the runner lines of push 3 (06-62) that will prove it:
  - bands and rest: `macos audio: tap heard peak=<peak> band=<Hz>`, `macos audio: tap rests highest=<value> after the tone`
  - one program: `macos audio: one program tone=<peak> silent=0.000 processes=1/1`
  - kill -9: `macos audio: after a kill the next capture heard=true peak=<peak>`
  - default output: `macos audio: default output changed, built again after <ms> ms, peak=<peak>` (arm64) or `macos audio: default output: one device only` (Intel)
  - cost: `macos audio measurement tap cpu=<percent> memory=<MiB> silent_cpu=<percent> silent_memory=<MiB>`
  - volume: `<test>: sessions=<n> ... ratio=<r>`, `<test>: at a volume of 0: TreeAudio {...}`, `macos audio: libvlc volume 30 ratio=<r>`
  - the step: `macos audio tests (Round D): 9 of 9 passed` on a full leg (7 of 7 on the short one), and the rows printed by the permission step
- RM-108..RM-113 hold what only a real Mac can show.
- MAC-03 stays open: 06-75 decides it.
- Noticed, not changed: section 2.3 of `.github/PRIVACY_POLICY.md` says audio is captured "through Windows loopback"; it belongs to the C# app's sections, and the section about the new app says nothing about audio. The maintainer or the plan with the permission notes may want a sentence for macOS. `apps/sucrose/src/data_hub.rs` still calls the capture a "loopback capture" in two comments (the plan leaves that file as it is).

## Self-Check: PASSED

Commits `5c6d2179f`, `ffd481531` and `2c2ea7d01` are ancestors of HEAD; the three new source files exist; `uat.classify-coverage` accepts the coverage block.
