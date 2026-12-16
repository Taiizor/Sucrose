---
phase: 05-m4-product-features
plan: 110
subsystem: lockscreen
tags: [lock-screen, credential-provider, logonui, hook, gif, driver, records, desk-10]
requires:
  - phase: 05-m4-product-features
    provides: "05-109: sucrose-lockscreen (provider, trust, paths, the session state machine and Swaps), sucrose_core::lock_screen"
provides:
  - "hook.rs: the worker, the WH_GETMESSAGE hook on the LogonUI window's thread, the XAML stage (WriteableBitmap, IBufferByteAccess copy, password screen detection) and the frame thread"
  - "driver.rs: the testable per-tick driver over Stage, FrameSource, RecordSink and WindowProbe, and preflight (not_found for this build and revision, full crash guard)"
  - "gif.rs: lazy pure-Rust GIF frames (legacy delay rule, loop, transparent pixels black) and the paced GifPlayer"
  - "canvas.rs: the legacy 960 px canvas of the primary aspect and the four fit modes"
  - "record.rs: Status.json, Guard.json and Logs\\LockScreen.log through the Trust seam into existing files only, the log stops at 1 MiB; windows_build"
  - "xaml.rs: the generated Windows.UI.Xaml bindings copied from the spike (one provenance line)"
affects: [05-111, 05-112, 05-113, 05-114, 05-115, 05-116, 05-117, 05-118, 05-119, 05-120, 05-121, 05-122]
actuals:
  tokens: 29000
  tasks: 2
  commits: 2
plan_head_before: 84c7a81a
plan_head_after: 16f979679e37769ebaf946cb202e98656f81786a
tech-stack:
  added: ["image, serde_json and thiserror as dependencies of sucrose-lockscreen (workspace copies already in Cargo.lock; no new package)"]
  patterns: ["a worker in a foreign process split into a pure driver over traits and a thin Win32/XAML shell", "a Trust seam so the record code is tested in a temp folder while production keeps the unchanged protected-folder rule", "leak the UI-thread state at a quiet end instead of releasing objects of a dead tree"]
key-files:
  created:
    - crates/sucrose-lockscreen/src/driver.rs
    - crates/sucrose-lockscreen/src/canvas.rs
    - crates/sucrose-lockscreen/src/gif.rs
    - crates/sucrose-lockscreen/src/record.rs
    - crates/sucrose-lockscreen/src/hook.rs
    - crates/sucrose-lockscreen/src/xaml.rs
  modified:
    - Cargo.lock
    - crates/sucrose-lockscreen/Cargo.toml
    - crates/sucrose-lockscreen/src/lib.rs
    - crates/sucrose-lockscreen/src/provider.rs
    - crates/sucrose-lockscreen/src/trust.rs
    - docs/legacy/lock-screen.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "A Video medium starts the worker and ends in the decoder fail-safe until 05-111 (the frame thread publishes a failure at once)"
  - "GifSource::next_frame returns a Result, not an Option: the GIF loops for ever, so the only way it ends is a failure"
  - "A not_found status is also written when the LogonUI window is never found within 30 s, so a build where nothing can be found does not wait 30 s at every lock"
  - "The log stop is a hard stop with a margin of one longest line (it never exceeds 1 MiB and never grows again once it is within a line of the cap)"
requirements-completed: []
coverage:
  - id: D1
    description: "A GIF medium plays into fake lock screen images through the driver at the pace of its delays, and the S1 unlock ends quietly: no restore call, no call on the dead images, no error line, the guard back to 0 at the unlock, the status found and quiet"
    requirement: DESK-10
    verification:
      - kind: unit
        ref: "driver::tests::{a_gif_medium_plays_into_fake_images_and_the_unlock_ends_quietly, the_s1_hresult_at_the_unlock_makes_no_restore_call_on_the_fake_images}"
        status: pass
    human_judgment: false
  - id: D2
    description: "The fail-safe puts the original sources back newest first on a failing swap, a decoder failure or nothing found in 30 s, and writes the pinned lines and the status"
    requirement: DESK-10
    verification:
      - kind: unit
        ref: "driver::tests::{a_failing_swap_restores_the_fake_images_and_writes_the_error_line, nothing_found_writes_the_not_found_status_for_this_build, a_decoder_failure_stops_the_session_and_restores_nothing_it_never_swapped}"
        status: pass
    human_judgment: false
  - id: D3
    description: "A not_found status for this build and revision, or two strikes, keep the next start inert; the guard file counts a start and resets when the lock ends"
    requirement: DESK-10
    verification:
      - kind: unit
        ref: "driver::tests::{a_not_found_status_for_this_build_keeps_the_next_start_inert, the_crash_guard_file_counts_a_start_and_resets_when_the_lock_ends}"
        status: pass
    human_judgment: false
  - id: D4
    description: "GIF frames are decoded lazily in pure Rust with the legacy delay rule, loop for ever and show transparent pixels black; the canvas and the four fit modes follow legacy 4.2 and 4.4"
    requirement: DESK-10
    verification:
      - kind: unit
        ref: "gif::tests (4), canvas::tests (2)"
        status: pass
    human_judgment: false
  - id: D5
    description: "Status, guard and log are written only into existing files through the trust check; nothing is created; the log stops at 1 MiB"
    requirement: DESK-10
    verification:
      - kind: unit
        ref: "record::tests::{the_log_stops_at_one_mebibyte_and_never_creates_a_file, status_guard_and_config_are_read_and_replaced_in_place_and_an_untrusted_folder_is_left_alone}, trust::tests::the_replace_open_refuses_a_user_file_and_leaves_its_content_alone"
        status: pass
    human_judgment: false
  - id: D6
    description: "Every extern system function of the hook and the thread entries run inside catch_unwind; the DLL still imports no VC++ runtime and the generated bindings are byte-identical to the spike's apart from one provenance line"
    requirement: DESK-10
    verification:
      - kind: unit
        ref: "hook::tests::every_hook_entry_runs_inside_catch_unwind"
        status: pass
      - kind: other
        ref: "cargo xtask check-imports --no-vc-runtime target/debug/sucrose_lockscreen.dll: ok; cmp of xaml.rs against the spike: ok"
        status: pass
    human_judgment: false
  - id: D7
    description: "The hook, the XAML stage, the worker and the frame thread behave inside a real LogonUI session (frames visible, the clean unlock)"
    verification: []
    human_judgment: true
    rationale: "Nothing in this plan loads the DLL into LogonUI or installs a hook (CLAUDE.md desktop safety); the XAML and Win32 half is compiled and source-tested only. The first real run is the Sandbox checkpoint of 05-114"
duration: 29min
completed: 2026-12-16
status: complete
---

# Phase 5 Plan 110: The production hook and GIF playback Summary

**The production DLL now carries the real WH_GETMESSAGE hook and worker, a tested per-tick driver over the 05-109 state machine, a pure-Rust GIF source on the legacy canvas with the four fit modes, and status, crash guard and log records written only through the trust check; a GIF theme plays into fake lock screen images and the S1 unlock ends quietly in tests, ready for the first Sandbox run (05-114).**

## Performance

- **Duration:** 29 min
- **Started:** 2026-12-16T17:39Z
- **Completed:** 2026-12-16T18:08Z
- **Tasks:** 2 (Task 1 tracer, Task 2 auto)
- **Files modified:** 13 (6 new)

## Accomplishments

- **The driver (Task 1, tracer):** `driver::Driver` is generic over `Stage` (the XAML tree, the bitmap, the frame copy), `FrameSource`, `RecordSink` and `WindowProbe`. Each tick asks `Session::observe`, scans once a second, attaches through `Swaps`, writes the newest frame and reports `FrameShown`; `ImagesAway` drops the element references without a call, a quiet end makes no XAML call and releases nothing, a fail-safe restores newest first, and every line is the state machine's. `preflight` keeps a `not_found` status for the same build and UBR, and a full crash guard, from starting the worker.
- **GIF and canvas:** `gif::GifSource` decodes one frame at a time with `image`'s decoder (header, size and allocation limits as the engine's, magic check first), reopens the file for each loop through the trust check, keeps a single-frame file's frame, applies the delay rule (10 ms or less is 100 ms) and shows transparent pixels black. `GifPlayer` paces frames by their delays and moves the clock when more than 250 ms late. `canvas` gives 960 px wide, the primary aspect, even, 180..4096, and `place` draws cover, fill, fit and center by nearest neighbour as legacy 4.4.
- **Records:** `record::FileRecords` reads and replaces `Status.json` and `Guard.json` in place (opened first, emptied only after the handle passed the check) and appends to `Logs\\LockScreen.log` with a time, never creating a file or folder, stopping at 1 MiB. `windows_build` reads `RtlGetVersion` and the read-only `UBR` value. The `Trust` seam keeps `folder_is_trusted` unchanged for production (`Protected`) and gives tests a stand-in (`TestOwnFolder`, test builds only).
- **The hook (Task 2):** `hook.rs` ports the spike's XAML node and image wrappers, the `WriteableBitmap` and `IBufferByteAccess` copy (opaque black until the first frame), the window search, hook procedure and worker. The worker posts the registered `SucroseLockScreenTick` message when the frame thread has a frame (one pending at a time) and once a second, and falls back to a thread message once the window is gone so the UI thread can still see the end. A finished session is leaked (`std::mem::forget`). `xaml.rs` is the spike's file plus one provenance line. `provider.rs` reads the config through the trust check and refuses a missing or disabled config, a medium name that is not `Medium.<ext>`, a kind that does not fit the extension and a missing or untrusted medium, then applies `preflight` and starts the worker once.
- **Attribution:** `docs/legacy/lock-screen.md` has the production notice; the same notice heads `hook.rs`, `driver.rs` and `session.rs`.

## Task Commits

1. **Task 1 (tracer): a GIF medium plays into fake lock screen images and the unlock ends quietly** - `0049285d` (feat)
2. **Task 2: the production hook, the generated XAML bindings and the provider wiring** - `16f97967` (feat)

**Plan metadata:** the docs commit that holds this file, STATE.md and ROADMAP.md follows.

## Files Created/Modified

- `crates/sucrose-lockscreen/src/{driver,canvas,gif,record,hook,xaml}.rs` - new
- `crates/sucrose-lockscreen/src/{lib,provider,trust}.rs`, `Cargo.toml`, `Cargo.lock` - wired in
- `docs/legacy/lock-screen.md`, `docs/ARCHITECTURE.md` - the attribution line and the crate entry

## Decisions Made

- No new D- entry: the plan's design decisions were settled in 05-CONTEXT (Round F planner confirmations) and D-068 (D-069 is 05-112's).
- A Video medium starts the worker and ends in the decoder fail-safe, as the plan says; the frame thread publishes the failure at once, so the first tick stops the session without touching an image.
- `GifSource::next_frame` returns `Result` instead of the plan's `Option`: the GIF loops for ever, so `None` could only mean a failure, and the error text goes to the log.
- The not_found status is written in two places: the driver (nothing found in 30 s) and the worker (no LogonUI window in 30 s).
- `image`'s workspace features (jpeg, png, gif, webp, tiff) come with the dependency; the DLL calls only the GIF decoder. A workspace dependency cannot drop features per member.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Critical] A truncating open for the two JSON files**
- **Found during:** Task 1 (record.rs)
- **Issue:** the 05-109 `open_trusted_existing(path, write)` opens for append only (no write-data access), so the status and guard could not be replaced in place; truncating at open would empty a file before the handle was checked.
- **Fix:** `trust::open_trusted_existing_for_replace` (read and write, no truncation, no creation, the same handle check); the caller truncates after the check. The 05-109 functions are unchanged.
- **Files modified:** crates/sucrose-lockscreen/src/trust.rs
- **Verification:** `trust::tests::the_replace_open_refuses_a_user_file_and_leaves_its_content_alone`, `record::tests::status_guard_and_config_are_read_and_replaced_in_place_and_an_untrusted_folder_is_left_alone`
- **Committed in:** 0049285d

**2. [Rule 2 - Missing Critical] serde_json and thiserror as dependencies of the crate**
- **Found during:** Task 1
- **Issue:** the records are JSON and the GIF errors want a typed enum (rules/rust.md); the plan names only `image`.
- **Fix:** both added as workspace dependencies; both are already in Cargo.lock, so the diff against a9baedf6 adds only the `sucrose-lockscreen` entry.
- **Committed in:** 0049285d

**3. [Rule 1 - Bug] Status was not flushed on a tick that only continued**
- **Found during:** Task 1 (first test run)
- **Issue:** the status (found) was written only on non-Continue actions, so it missed the first swap.
- **Fix:** the driver flushes after every tick.
- **Committed in:** 0049285d

**4. [Rule 1 - Bug] The 1 MiB log stop let a short line through after a long one did not fit**
- **Found during:** Task 1 (first test run)
- **Fix:** a hard stop once less than one longest line (1056 bytes) is left; lines are cut at 1024 bytes (legacy cut at 1024 characters).
- **Committed in:** 0049285d

### Other differences from the plan text

- The plan's `driver::Driver::tick(...)` takes the stage as an argument (`tick(&mut self, stage, now_ms)`): the stage is created on the UI thread after the guard's strike is written. `Driver::new` runs the guard, so a strike is written before any XAML call.
- The `Stage` trait (the XAML tree, the bitmap and the frame copy) and `GifPlayer` are additions to the plan's trait list; `hook.rs` also posts a thread message once the window is gone, so the quiet end can be seen.
- The password screen detection of legacy 4.3 is implemented in `XamlStage::password_screen` (best effort, never an error), so the crash guard can also reset on 1 s of the password screen.
- `session.rs` already carried the attribution notice from 05-109, so it needed no edit.
- `rustfmt` skips `xaml.rs` (`#[rustfmt::skip]` on the module), so the generated file stays byte-identical to the spike's.

**Total deviations:** 4 auto-fixed (2 Rule 1, 2 Rule 2). **Impact on plan:** none on scope.

## Issues Encountered

None beyond the fixes above.

## What was run and what was only read

- **Run:** `cargo test -p sucrose-lockscreen` (52 unit tests and the dll_load test, all pass); the unit test binary run 20 times in a row (0 failures; the plan adds registry, ACL and file calls); the Task 1 verify chain (named tests, Cargo.lock gate: only the `sucrose-lockscreen` package entry added) and the Task 2 verify chain (named tests, xaml.rs against the spike, `cargo xtask check-imports --no-vc-runtime target/debug/sucrose_lockscreen.dll` ok, clippy, the attribution count); `cargo clippy -p sucrose-lockscreen --all-targets -- -D warnings`; `cargo fmt --all -- --check`; Linux: clippy of sucrose-lockscreen and sucrose-core and the crate's tests in the Docker rust image with the checkout mounted read-only (target/linux-check/110-lockscreen.log, exit 0, 36 tests, the pure modules); `cargo xtask ci` with `CARGO_BUILD_JOBS=4` (target/vlog/110-ci.log, exit 0, 4319 passed, 0 failed, 142 ignored).
- **Only read, not run:** the XAML and Win32 half of `hook.rs` (the worker, the window search, the hook installation, the real WriteableBitmap copy and the bindings) is compiled and source-tested (`every_hook_entry_runs_inside_catch_unwind`) but never executed: no LogonUI, no hook, no DLL load outside the dll_load test. macOS was not run (the crate has no non-Windows code beyond the pure modules, which compile on Linux). i686 and aarch64 Windows builds are for CI.
- **Machine state:** the tests read the ACL of the Program Files folder and one HKLM value (`UBR`, read only) and write only under `target/lockscreen-scratch` (per-process folder, removed on drop) and the temp folder. No registration, no HKLM write, no UAC, no screen capture, no network, no start of a Sucrose process.

## Names later plans rely on

- `crates/sucrose-lockscreen`: modules `canvas`, `driver`, `gif` (every OS); `hook`, `record` (Windows); `xaml` is private.
- `canvas`: `RENDER_WIDTH`, `canvas_size(screen) -> (w, h)`, `Canvas {width, height}` (`for_screen`, `bytes`), `place(frame_rgba, frame_size, canvas, fit, screen_width, out_bgra)`.
- `gif`: `GifSource` (`open(Opener)`, `from_bytes(Arc<[u8]>)`, `canvas()`, `next_frame() -> Result<(RgbaImage, Duration), GifError>`), `GifPlayer` (`new(source, canvas, fit, screen_width)`, `due_ms()`, implements `FrameSource`), `GifError`, `Opener`, `ReadSeek`, `DEFAULT_DELAY_MS`, `MAX_SOURCE_PIXELS`; test fixture `gif::fixtures::gif` (crate-private, tests).
- `driver`: `FramePoll {Ready, Pending, Failed}`, `FrameSource::poll(now_ms, &mut Vec<u8>)`, `RecordSink` (`status`, `guard_strikes`, `write_status`, `write_guard`, `log`), `WindowProbe::state`, `Stage` (`root`, `image_of`, `source`, `fill`, `password_screen`, `write_frame`), `Preflight {Run, NotFoundForThisBuild, CrashGuard}`, `preflight(&mut records, build, ubr)`, `Driver::{new, tick, panicked, is_finished, ended_quietly, session, records_mut}`. **05-111's video decoder implements `FrameSource`**: fill the buffer with the opaque BGRA canvas (`Canvas::bytes()`), draw with `canvas::place`, return `Ready` when a frame is due; the hook's frame thread (`hook::frames_loop`) currently rejects `MediumKind::Video` with `publish_failure` and is where the video player goes.
- `record`: `FileRecords::new(&dyn Trust, folder)` (`read_config`, and the `RecordSink` methods), `MAX_LOG_BYTES`, `windows_build() -> (build, ubr)`.
- `trust`: `Open {Read, Append, Replace}`, `Trust` (`folder_is_trusted`, `open_existing`), `Protected`, `PROTECTED`, `open_trusted_existing_for_replace`, and test-only `TestOwnFolder::new(folder)`. **05-112's helper creates `Status.json`, `Guard.json` and `Logs\\LockScreen.log`** (the DLL creates none) in the protected folder, with the owner and DACL `folder_is_trusted` accepts.
- `hook`: `Start {folder, medium, kind, fit, build, ubr}`, `start_worker(Start) -> bool`, `worker_started()`; the registered message `SucroseLockScreenTick`; log lines of the hook: `hook: worker started`, `hook: installed on thread N`, `hook: first tick on the UI thread; bitmap WxH`, `hook: swapped <name>`, `hook: first frame shown`, `hook: decoder: <reason>`, `hook: inert, <reason>`, plus the pinned vocabulary of `session`.
- `provider`: `medium_name_is_plain(name)` (`Medium.<media extension>`), `start_live` (private).
- Tests later plans may run by name: the `driver::tests`, `gif::tests`, `canvas::tests`, `record::tests`, `hook::tests`, `trust::tests::the_replace_open_refuses_a_user_file_and_leaves_its_content_alone` and `provider::tests::the_medium_name_is_the_protected_copy_and_nothing_else`.

## Out-of-scope findings

- The first real run of the hook, the thread-message fallback after the window is gone, the 1/s housekeeping tick (the legacy scanned faster during the first 5 s) and the password screen detection are unproven until the Sandbox run of 05-114; the log lines above are what that run reads.
- Video playback is 05-111; a Video theme currently ends in the decoder fail-safe with the images untouched.

## Known Stubs

None. (The Video branch of `frames_loop` is the planned decoder fail-safe, replaced by 05-111.)

## Threat Flags

None: the new surface (the frame thread reading the protected medium, the posted tick messages, the record writes) is the plan's own threat model (T-05-305..308).

## Next Phase Readiness

05-111 can add the Media Foundation `FrameSource` behind `hook::frames_loop`; 05-112 owns the helper that creates the protected files and D-069; nothing in the DLL needs a change for them.

---
*Phase: 05-m4-product-features, Plan 110*
*Completed: 2026-12-16*

## Self-Check: PASSED
