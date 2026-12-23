---
phase: 06-m5-macos
plan: 10
subsystem: platform
tags: [macos, appkit, nsnotificationcenter, distributed-notifications, sigterm, application-delegate, screen-saver, governor]

requires:
  - phase: 06-03
    provides: "the macOS event loop (NSApplication, Delivery, timers, proxy) and the macos_main_thread runner test"
  - phase: 06-09
    provides: "06-PROBE b_display_notification and b_screen_saver (run 51208480858)"
provides:
  - "DisplayChanged, Session, Power, EndSession and Quit events on macOS through the existing seam"
  - "Platform::session_snapshot and screen_saver_running on macOS; Capabilities::performance_signals true"
affects: [06-11, 06-12, 06-13, 06-19, 06-22, 06-29, real-Mac session]

actuals:
  tokens: 14800
  tasks: 2
  commits: 2

commits: 2
plan_head_before: 0e351367a440357b5313c306915e34d5c2573729
plan_head_after: 3e073b2d26d98d673e4840bfd4c1e930050afd9f

tech-stack:
  added: []
  patterns:
    - "One block observer type (Observer) over the default, workspace and distributed centers, main queue, removed on drop"
    - "What a notification means is a pure function in session_mac.rs, tested on every build host; os_macos/ only subscribes"

key-files:
  created:
    - crates/sucrose-platform/src/os_macos/observers.rs
    - crates/sucrose-platform/src/os_macos/session.rs
    - crates/sucrose-platform/src/session_mac.rs
  modified:
    - crates/sucrose-platform/src/os_macos/event_loop.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/tests/macos_main_thread.rs
    - apps/sucrose/src/governor.rs
    - Cargo.lock

key-decisions:
  - "The screen saver state ends at didstop, at screenIsUnlocked, or when its process was seen after the start and is gone; a process never seen ends nothing, and a look never starts a screen saver"
  - "SIGTERM is caught by an empty handler and read by a dispatch signal source, so child processes keep the default disposition"
  - "A quit request without a preceding power-off notice is refused (TerminateCancel) and becomes Quit; with it, EndSession and TerminateNow"

requirements-completed: []

coverage:
  - id: D1
    description: "The notification names map to the session and power events, the snapshot, the quit decision and the screen saver state behave as written"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-platform (session_mac::tests, 10 tests)"
        status: pass
    human_judgment: false
  - id: D2
    description: "A wake before the unlock keeps the Lock rule, sleep and lock act once, a lock while another rule holds changes nothing"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose governor (a_wake_before_the_unlock_keeps_the_lock_rule, sleep_and_lock_together_act_once, a_lock_while_another_rule_holds_changes_nothing)"
        status: pass
    human_judgment: false
  - id: D3
    description: "On macOS our subscriptions, the application delegate, SIGTERM and the screen saver observers deliver what is posted to them"
    verification:
      - kind: e2e
        ref: "crates/sucrose-platform/tests/macos_main_thread.rs#notification_checks and power_off_check on the macOS runners (Round B push 2, 06-13)"
        status: unknown
    human_judgment: true
    rationale: "Compiled and linted for both Apple targets only; it has not run"
  - id: D4
    description: "macOS itself posts the lock, unlock, sleep, wake and user switch notifications, and a real log out reaches the service as EndSession"
    verification: []
    human_judgment: true
    rationale: "Only a real Mac can show this"

duration: 22min
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 10: macOS display, session, power, screen saver and end-of-session events Summary

**macOS now tells the loop about display changes, lock, sleep, user switch, the screen saver, quit requests and SIGTERM, and reports `performance_signals`; the macOS code is compiled and linted but has not run yet.**

## Performance

- **Duration:** 22 min
- **Started:** 2026-12-23T00:55:26Z
- **Completed:** 2026-12-23T01:17:17Z
- **Tasks:** 2
- **Files:** 11 (3 created)

## Accomplishments

- `LoopEvent::DisplayChanged` from `NSApplicationDidChangeScreenParametersNotification` (06-PROBE `b_display_notification: yes` on all four images, so the CGDisplay callback was not needed). The service's debounce is unchanged.
- An application delegate answers `applicationShouldTerminate:`: after the workspace's power-off notice `EndSession` and terminate now, else `Quit` and cancel. SIGTERM arrives as `Quit`.
- `LoopSignals`, `session_snapshot` and `screen_saver_running` for macOS; session, power and screen saver observers exist only while asked for.
- The loop's own end uses `stop:` plus a posted event, never `terminate:`, so it does not pass `applicationShouldTerminate` and cannot be cancelled by it.

## Task Commits

1. **Task 1 (tracer): display change, quit requests and SIGTERM** - `4d16bd64` (feat)
2. **Task 2: lock, sleep, user switch and screen saver** - `3e073b2d` (feat)

Tracer gate: the Task 1 `<verify>` was run again after its commit and passed (auto-continue, end-of-phase mode).

## What was run

- Ran on the Windows host: both plan `<verify>` commands (`cargo test -p sucrose-platform`, `cargo test -p sucrose governor`, `cargo clippy -p sucrose-platform -p sucrose`), `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`.
- Ran in the Linux container: clippy of `sucrose-platform` for native Linux, `aarch64-apple-darwin` and `x86_64-apple-darwin`.
- Not run: `cargo test --workspace` (the orchestrator's gate) and every line of macOS-gated code.
- Acceptance criteria: all greps pass, `Cargo.lock` has 976 packages (one new dependency edge, `block2`), `06-REAL-MAC.md` is not edited.

## What changes for a macOS user

- The service now arms the lock, sleep, user switch and screen saver rules. With the default settings (counter on) lock, sleep and user switch **close** the wallpaper and the screen saver **pauses** it; before this plan none of them acted.
- Because the screen saver rule is polled and armed by default, the governor's 1 s timer now runs on macOS by default.
- The warning "this OS cannot announce lock, sleep, user switch, log out or the screen saver" is no longer logged.
- The log-out performance rule still has no signal of its own: nothing sends `SessionEvent::LoggedOff` on macOS. At a log out the process gets `EndSession` and ends with the session.
- A second monitor gets a wallpaper after it is plugged in, after the existing 2000 + 500 ms debounce.
- SIGTERM now ends the service through its normal shutdown, and a renderer through its own.
- The Portal does not read `performance_signals` (searched; only `service.rs` does).

## Decisions Made

See `key-decisions`. No entry was added to `docs/DECISIONS.md`: the undocumented notifications are already 06-CONTEXT D-52 item 6, and the rest is detail written where the code is. `docs/FEATURES.md` rows "Session lock, sleep, user switch, log out" and "Screen saver" are left to 06-13, which names them.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug, directed by the orchestrator] The screen saver state could stay "running" for ever**
- **Found during:** Task 2
- **Issue:** the plan clears the state only on `didstop`, which did not arrive on any image of the probe; the governor would have kept the wallpaper paused.
- **Fix:** `session_mac::screen_saver_after` also ends it on `com.apple.screenIsUnlocked` and, at the 5 s look, when `com.apple.ScreenSaver.Engine` was seen running after the start and is gone. So there are three observers, not the plan's two, and one look at the process right after `didstart`.
- **Files modified:** `session_mac.rs`, `os_macos/session.rs`
- **Committed in:** `3e073b2d`

**2. [Rule 2 - Missing test of a must-have] The runner test checks more than the plan lists**
- **Found during:** Tasks 1 and 2
- **Fix:** a quit request through `terminate:`, the power-off path in a child process of the test binary (`--power-off-child`), a child that must still die from SIGTERM, and the unlock and didstop ends of the screen saver. The quiet wait is 13 s by the clock (the plan says 11 s): the 5 s look has some leeway and an idle process's ticks may be spaced out.
- **Committed in:** `4d16bd64`, `3e073b2d`

**3. The `NSProcessInfo` feature was not added.** No call of this plan needs it.

---

**Total deviations:** 3. **Impact:** one behaviour the plan did not have (the two extra ends of the screen saver); the rest is test and manifest detail. No scope creep.

## Issues Encountered

- A rule that recovers does not re-apply another rule that still holds until the next evaluation (Sleep, then Lock, then a wake while locked). Not macOS-specific; recorded in `deferred-items.md`, governor behaviour unchanged.

## Names later plans rely on

- `os_macos/observers.rs`: `Center::{Default, Workspace, Distributed}`, `Observer::new(center, &NSString, impl Fn() + 'static)`.
- `os_macos/session.rs`: `LoopSignals::{watch_session, watch_power}`, `session_snapshot`, `screen_saver_running`, `release`.
- `os_macos/event_loop.rs`: `pub(super) deliver`, the delegate `AppDelegate` (class `SucroseApplicationDelegate`; 06-22 adds its reopen method there).
- `session_mac.rs`: `session_event_of`, `power_event_of`, `snapshot_of`, `on_terminate`, `ScreenSaver`, `SaverSignal`, `screen_saver_after`, the name constants.
- `tests/macos_main_thread.rs`: `notification_checks`, `power_off_check`, `Step`, `step`, `run_steps`; timer ids 7 to 13 are taken; the watchdog is 120 s.

## Next: what is not proven yet

At Round B push 2 (06-13), in the output of `macos_main_thread` on each macOS leg:

| Unproven | Line that proves it |
|---|---|
| display, SIGTERM and quit subscriptions | `macos_main_thread: a display change: ...`, `SIGTERM: ...`, `a quit request: ...` |
| children stay endable | `a child got SIGTERM: ...` with signal 15 |
| snapshot | `session Some(SessionSnapshot { locked: false, console_connected: true, remote: false })` |
| session and power subscriptions, and their removal | `session and power: [...]`, `session and power switched off: []` |
| screen saver observers and their removal | `screen saver after the observers went: Some(false)` |
| the power-off path ends with exit code 0 | `power-off check passed` |
| all of the above | `notification checks passed` |

Only a real Mac can show:
- that macOS posts the lock, unlock, sleep, wake and user switch notifications (rows added by 06-13), and that two accounts each hear only their own;
- that a real log out sends the power-off notice **before** the quit request. If it did not, the service would refuse that quit, close itself, and macOS could report the log out as interrupted. A cancelled log out leaves the flag set, so a later quit would end the process at once without closing. No `06-REAL-MAC.md` row covers this yet; 06-13 could add one;
- that the workspace lists `ScreenSaverEngine` as a running application. The runner test never sees a screen saver. If it is not listed, the process-gone end does nothing and `didstop` and the unlock remain.

Not looked at: whether App Nap spaces out the governor's 1 s timer in an idle service. If it did by more than 5 s, the screen saver observers would be dropped and made again between ticks.

The runner test posts `com.apple.screenIsLocked` and the screen saver names as distributed notifications, which every program of the session can hear; run by hand on a developer's Mac, they would.

## User Setup Required

None.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-23*

## Self-Check: PASSED

The three created files exist, and commits `4d16bd64` and `3e073b2d` are ancestors of HEAD. This covers files and commits only; what has not run is listed under "Next".
