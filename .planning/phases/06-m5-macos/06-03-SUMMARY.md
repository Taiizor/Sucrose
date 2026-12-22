---
phase: 06-m5-macos
plan: 03
subsystem: platform
tags: [macos, appkit, nsapplication, cfrunloop, dispatch2, objc2, libc, confstr, event-loop]

requires:
  - phase: 06-01
    provides: "06-PROBE.md (window_server yes on all four macOS images) and the macOS and Intel CI legs that will run the main-thread test"
provides:
  - "macOS EventLoop, LoopProxy and LoopTimers on NSApplication (accessory application, main thread only)"
  - "sucrose_platform::current_uid and user_temp_dir (macOS and Linux)"
  - "Platform::user_key on macOS (the numeric uid)"
  - "crates/sucrose-platform/tests/macos_main_thread.rs, a harness = false test on the process main thread"
affects: [06-04, 06-05, 06-07, 06-08, Round B, Round C engines]

actuals:
  tokens: 10704
  tasks: 2
  commits: 2

commits: 2
plan_head_before: ec468637e48b6fc8937d0f0fc6f842984ecc07de
plan_head_after: ae609c4f7407b2af3faf041ad5fad6aabdd1fbad

tech-stack:
  added: [objc2, objc2-foundation, objc2-app-kit, objc2-core-foundation, objc2-core-graphics, dispatch2, libc]
  patterns:
    - "An OS callback loop hands events to its handler through a slot without OS calls (delivery.rs), so the ordering rules are tested on every build host"
    - "Work for AppKit from another thread goes through the main dispatch queue"
    - "A test that needs the process main thread is its own harness = false binary with a watchdog"

key-files:
  created:
    - crates/sucrose-platform/src/os_macos/event_loop.rs
    - crates/sucrose-platform/src/delivery.rs
    - crates/sucrose-platform/src/unix.rs
    - crates/sucrose-platform/tests/macos_main_thread.rs
    - .planning/phases/06-m5-macos/deferred-items.md
  modified:
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/Cargo.toml
    - Cargo.toml
    - Cargo.lock

key-decisions:
  - "LoopTimers::set and kill act at once on the main thread and hop through the main queue only from another thread, so a due timer cannot fire after kill returned"
  - "The order of delivery lives in delivery.rs (no OS calls, cfg macos or test): one call at a time, nothing after an exit, a waiting timer queued once, a timer floor of 10 ms as on Windows"
  - "run returns LoopEnd::Failed when NSApplication's run loop ends although the handler did not ask to exit"
  - "block2 is not declared yet: an unused dependency makes Cargo warn on every target"

patterns-established:
  - "macOS modules live in os_macos/ and replace types of unsupported.rs, which are then cfg-gated off for macOS"

requirements-completed: []

coverage:
  - id: D1
    description: "On macOS the event loop runs NSApplication on the main thread, refuses other threads and sessions without a window server, delivers wake, quit and timers, and never enters the handler twice"
    requirement: MAC-01
    verification:
      - kind: other
        ref: "Linux container: cargo clippy -p sucrose-platform --all-targets --locked --target aarch64-apple-darwin / x86_64-apple-darwin -- -D warnings (types and lints only)"
        status: pass
      - kind: integration
        ref: "crates/sucrose-platform/tests/macos_main_thread.rs (first run on a macOS runner at 06-08's push)"
        status: unknown
    human_judgment: true
    rationale: "No macOS code has run: the main-thread test runs first on the GitHub macOS runners, and a session without a window server is not checked there either"
  - id: D2
    description: "The order in which events reach the handler (before the loop, re-entered, after exit, coalesced and stopped timers)"
    requirement: MAC-01
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/delivery.rs tests (cargo test -p sucrose-platform)"
        status: pass
    human_judgment: false
  - id: D3
    description: "current_uid and user_temp_dir on Linux, including which /run/user folder is taken"
    requirement: MAC-01
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-platform --locked --lib unix in the Linux container (3 tests)"
        status: pass
    human_judgment: false
  - id: D4
    description: "macOS reports the uid as the user key and confstr's per-user temp folder"
    requirement: MAC-01
    verification:
      - kind: integration
        ref: "crates/sucrose-platform/tests/macos_main_thread.rs identity checks"
        status: unknown
    human_judgment: true
    rationale: "Linted for both Apple targets, not run: first run at 06-08's push"

duration: 19min
completed: 2026-12-22
status: complete
---

# Phase 6 Plan 03: macOS event loop and user identity Summary

**macOS has a message loop on NSApplication (wake, quit and repeating timers on the main thread) and names its user by uid with a private per-user temp folder; it is type-checked and linted for both Apple targets and has not run on a Mac yet**

## Performance

- **Duration:** 19 min
- **Started:** 2026-12-22T14:38:40Z
- **Completed:** 2026-12-22T14:57:44Z
- **Tasks:** 2
- **Files modified:** 10 in the two task commits

## Accomplishments

- `EventLoop::new` on macOS takes the process main thread only, refuses a process without a window server session and sets the process up as an accessory application (no Dock icon, D-31). `run` runs NSApplication until the handler returns `Flow::Exit`, which stops it and posts an event so that `run` returns.
- `LoopProxy::wake` and `quit` go through the main dispatch queue; `LoopTimers` are `CFRunLoopTimer`s of the main run loop in the common modes. `signals()` still answers false and `register_raw_input` still reports Unsupported.
- `Platform::user_key` is the uid on macOS. `current_uid` and `user_temp_dir` exist on macOS and Linux and read no environment variable.
- `desktop_wallpaper` stays false, so the service tests still skip on macOS.

## Task Commits

1. **Task 1: the macOS message loop (tracer)** - `3bbc5aed` (feat)
2. **Task 2: the user key and the per-user folder** - `ae609c4f` (feat)

Tracer feedback gate (`end-of-phase`, automated verify only): the Task 1 verify command was run again on the committed tree, exit 0, then Task 2 started.

## What was run

- Both task verify commands of the plan, exit 0. Windows `cargo test -p sucrose-platform`: 415 passed, 0 failed, and `macos_main_thread: skipped, macOS only`.
- Linux container (rustc 1.100.1): `cargo test -p sucrose-platform --lib unix` 3 passed; clippy `-D warnings` for Linux, aarch64-apple-darwin and x86_64-apple-darwin.
- Windows `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all -- --check`: clean. Cargo.lock stays at 976 packages.
- Not run: `cargo test --workspace` (the orchestrator's gate), and any macOS code. The macOS behavior (run loop, stop, timers, confstr) was checked by reading it against the locked crate sources and Apple's documented behavior.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A killed timer could still fire**
- **Found during:** Task 1
- **Issue:** the plan hops every `set` and `kill` through the main queue; a timer that is due can fire between a `kill` called in the handler and the queued block.
- **Fix:** on the main thread both act at once (as `SetTimer`/`KillTimer` do on Windows); other threads hop. `kill` also drops a waiting event of that timer.
- **Committed in:** `3bbc5aed`

**2. [Rule 2 - Missing Critical] The ordering rules had no test that can run before the push**
- **Found during:** Task 1
- **Fix:** `delivery.rs` (cfg macos or test) holds the handler slot and the queue, with 7 unit tests on the Windows host. It also gives the 10 ms timer floor (a `CFRunLoopTimer` of interval 0 fires once) and queues a waiting timer once, as WM_TIMER does.
- **Committed in:** `3bbc5aed`

**3. [Rule 2 - Missing Critical] An unexpected end of the run loop looked like a quit**
- **Fix:** `LoopEnd::Failed` and an error log when NSApplication's `run` returns without `Flow::Exit`.
- **Committed in:** `3bbc5aed`

**4. [Rule 3 - Blocking] unsupported.rs (not in the plan's file list)**
- **Issue:** its EventLoop, LoopProxy and LoopTimers are dead code on macOS once os_macos has its own, which fails `-D warnings`.
- **Fix:** those types are cfg-gated off for macOS.
- **Committed in:** `3bbc5aed`

**5. [Rule 3 - Blocking] block2 is not added**
- **Issue:** nothing calls it yet; Cargo 1.100 warns for an unused member dependency and, without the member line, for the unused workspace dependency.
- **Fix:** neither line was added. The crate stays locked (0.6.2).
- **Committed in:** `3bbc5aed`

**6. [Rule 1 - Bug] The planned main-thread test could not prove two of the truths**
- **Issue:** a wake after 120 ms never tests "sent before run", and a nested run loop inside the tick's callout cannot re-fire that same timer.
- **Fix:** the wake is sent before `run`; the nested run loop waits for a second timer. Also checked: a replaced, a stopped and a remotely started timer, the loop signals and raw input. The handler exits once the quit and three ticks have arrived, so a slow runner does not fail it.
- **Committed in:** `3bbc5aed`

One test more than planned in unix.rs: which folder is accepted as the runtime folder (another owner, open mode bits, a link, a file, nothing there).

**Total deviations:** 6 auto-fixed (2 Rule 1, 2 Rule 2, 2 Rule 3).
**Impact on plan:** no scope change; one planned dependency line waits for its first use.

## Issues Encountered

- The container build for Linux warns `unused dependency `tracing`` in sucrose-platform. Older container logs show it too; recorded in `deferred-items.md`, not changed.

## Known Stubs

Intentional, reported as such and planned for later rounds: `LoopSignals::watch_session` and `watch_power` answer false (Round B), `register_raw_input` reports Unsupported (Round D).

## Names later plans rely on

- Public: `sucrose_platform::current_uid() -> u32`, `sucrose_platform::user_temp_dir() -> PathBuf` (cfg unix).
- Modules: `os_macos/event_loop.rs` (`EventLoop`, `LoopProxy`, `LoopTimers`, private `deliver`), `delivery.rs` (`Delivery`, `timer_seconds`), `unix.rs`.
- Test binary `macos_main_thread` with the functions `refused_off_the_main_thread`, `event_loop_checks`, `identity_checks` and the lines `macos_main_thread: event loop checks passed` and `macos_main_thread: identity checks passed`.
- Tests: `current_uid_matches_id_u`, `user_temp_dir_is_an_existing_absolute_folder`, `only_a_real_folder_closed_to_others_is_taken_as_the_runtime_folder`.
- `block2` is NOT in the manifests: the first plan that calls it adds `block2 = "0.6.2"` to `[workspace.dependencies]` and `block2 = { workspace = true }` to the macOS table (no new package).

## Next Phase Readiness

- **06-04:** on macOS `user_key` now succeeds, so `service_endpoint_for` returns `owner: Some(uid)`; its doc comment in sucrose-ipc ("macOS and Linux ... no user identity") is now wrong for macOS.
- **06-05:** the comment on `service_runs` in `apps/sucrose/tests/common/mod.rs` ("The Linux and macOS loops are stubs") is now wrong for macOS.
- **Round C and later:** the main dispatch queue is not drained again while one of its blocks runs. A handler called for a wake or quit that spins a nested run loop and waits there for main-queue work (a web view callback, a message pump) would not get it.
- MAC-01 stays partial (Round B completes it); nothing of this plan is proven on macOS until 06-08's push.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-22*

## Self-Check: PASSED

The created files exist and the task commits 3bbc5aed and ae609c4f are ancestors of HEAD.
