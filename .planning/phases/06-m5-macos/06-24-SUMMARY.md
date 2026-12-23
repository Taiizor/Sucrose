---
phase: 06-m5-macos
plan: 24
subsystem: infra
tags: [macos, unix, ipc, socket, dirhelper, utimensat, spaces, desktop-picture, review-fixes]

requires:
  - phase: 06-04
    provides: "the private socket folder, the socket, the lock file and the peer check (D-072)"
  - phase: 06-09
    provides: "06-PROBE.md, b_dirhelper: what the temporary folder cleaning removes"
  - phase: 06-19
    provides: "SpacedOps, the picture records and the Space watch"
provides:
  - "EndpointKeeper: the Unix endpoint files are renewed every hour, a lost socket, lock or folder is repaired"
  - "sucrose_platform::touch"
  - "Five review findings of the macOS desktop picture path fixed"
  - "D-080, row RM-34 of 06-REAL-MAC.md"
affects: [06-25, 06-29, Round E uninstall, real-Mac session]

actuals:
  tokens: 16000
  tasks: 2
  commits: 7

commits: 7
plan_head_before: b4af38597917a9728d7f7f04237c282404122315
plan_head_after: 299b3eae0bf8fcb4aee9bbfedfb895c1229309b4

tech-stack:
  added: []
  patterns:
    - "A listener removes its socket file itself and only while the file is its own (device and inode); the crate's removal by path is off"
    - "A test that expects a file lock to be free does not run beside a test that starts a program (a child holds the descriptors between fork and exec)"

key-files:
  created: []
  modified:
    - crates/sucrose-ipc/src/unix.rs
    - crates/sucrose-ipc/src/lib.rs
    - crates/sucrose-platform/src/unix.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/Cargo.toml
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/os_wallpaper.rs
    - apps/sucrose/src/desktop_state.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/os_macos/os_wallpaper.rs
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md
    - .planning/phases/06-m5-macos/deferred-items.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md

key-decisions:
  - "D-080: a Unix service renews the times of its socket, lock and folder 5 s after the start and hourly, and repairs what is gone; Windows has no timer"
  - "A listener removes its socket file only while it is its own, so an earlier listener cannot take a rebound socket with it"
  - "At the 32-record limit a macOS picture record whose way back a newer one of the same display holds goes first"
  - "An owed macOS picture record ends 30 days after the first restore that missed it"

requirements-completed: []

coverage:
  - id: D1
    description: "The keeper renews the times of socket, lock and folder, binds a lost socket again, takes a lost lock again, leaves another service alone and refuses a link"
    requirement: "MAC-04"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-ipc --lib in the Linux container (unix::tests::sockets, 148 tests in all; the socket tests 80 times in a row)"
        status: pass
      - kind: unit
        ref: "cargo test -p sucrose-ipc --lib on Windows (the three next_step tests)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The service sets the endpoint timer only where there is a keeper and accepts on a rebound listener"
    requirement: "MAC-04"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose -- the_endpoint_timer a_rebound_endpoint (Windows and Linux container)"
        status: pass
    human_judgment: true
    rationale: "The two helpers are tested; no test drives the service loop, so the timer's arm and the keeper's place in run() are read only. 06-25 (the_temp_cleaning_leaves_the_service_reachable) is the first run, on macOS."
  - id: D3
    description: "Review findings A to E of the macOS picture path: Spaces watched after a finished copy, the earlier picture survives the record limit, a picture a path cannot bring back is not set, a Space switched after a set is no failure, an owed record ends"
    requirement: "MAC-01"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose --bin sucrose -- os_wallpaper desktop_state (Windows and Linux container, fake shell)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The macOS calls behind the fixes (os_picture_restorable, the read of the open pictures on the loop thread at a Space change) and utimensat on a macOS socket"
    requirement: "MAC-01"
    verification: []
    human_judgment: true
    rationale: "Compiled and linted only for both Apple targets; nothing ran on a Mac. Push 4 (06-25) runs the sucrose-ipc unix tests and the temp cleaning test; several Spaces need a real Mac."
  - id: D5
    description: "D-080, the endpoint sentence of ARCHITECTURE, the D-077 addendum, the resolved deferred item"
    verification:
      - kind: other
        ref: "grep of docs/DECISIONS.md (the entry, no number twice); the Linux clippy log has no unused tracing warning for sucrose-platform"
        status: pass
    human_judgment: false

duration: 36min
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 24: The Unix endpoint keeps its files, and five review fixes of the macOS desktop picture Summary

**A long-running service on macOS and Linux renews the times of its socket, lock and folder every hour and binds a lost socket again without a restart; before that, the five ways the macOS desktop picture path could still lose a person's picture, fail a good set or watch for ever are fixed.**

## Performance

- **Duration:** about 36 min
- **Started:** 2026-12-23T13:26:30Z
- **Completed:** 2026-12-23T14:02:23Z
- **Tasks:** 2 (plus five review fixes before them)
- **Files modified:** 14

## Accomplishments

- `Listener::keeper` answers an `EndpointKeeper` on Unix and `None` on Windows. `check()` makes a lost folder again, takes a new lock when the lock file is lost or replaced, binds a lost or replaced socket again under that lock, refuses a link and renews the times of all three.
- `sucrose_platform::touch` (`utimensat`, `AT_SYMLINK_NOFOLLOW`), one new unsafe block with its SAFETY comment; none in sucrose-ipc.
- The service looks 5 s after its start and then hourly (`ENDPOINT_TIMER`, 12). Cost: one wake an hour, three looks and three time changes.
- `tracing` of sucrose-platform is declared for Windows and macOS only; the deferred item is resolved.
- D-080, with the probe's facts as they are: dirhelper removed the 10-day-old plain files; the locked file, the sockets and everything fresh survived. The renewal and the rebind are the belt for other macOS versions and for a person who empties the folder.

## Task Commits

Review fixes, in the order made (before Task 1):

1. **A** - `e087a018` (fix(06-19)): keep watching Spaces while a finished copy may be on show
2. **B** - `a127ff6e` (fix(06-19)): never lose the earlier macOS picture to the record limit
3. **C** - `bec836d5` (fix(06-19)): do not restore a macOS picture that its path does not bring back
4. **D** - `e0dd5aac` (fix(06-19)): do not fail a macOS set when the Space was switched right after it
5. **E** - `fa48337e` (fix(06-19)): end the wait for a macOS Space that never shows its copy again

Plan tasks:

6. **Task 1 (tracer)** - `49c03afc` (feat): the keeper, `touch`, the rebind
7. **Task 2** - `299b3eae` (feat): the hourly check, the manifest, D-080

The tracer's verify command was run again after its commit and passed before Task 2 started.

## Review findings

All five were checked against the code. A, B, C and E hold. D holds, and its proposed rule does not cover one common case (below). D-077 has one dated addendum, points (e) to (i). Windows behaves as before: `SpacedOps` wraps nothing there and the new driver flag stays false.

| # | What changed | What stays |
|---|---|---|
| A | A job that finished a record keeps Spaces watched for the rest of the run; a Space change costs one read of the open pictures, and a job starts only when one is a copy (also while records are owed). | After a restart, a copy that only done records know is not looked for. |
| B | At the limit a record whose (display, earlier picture, layout) a newer record holds goes first, done before owed; a copy on show without a record gets the newest record of its display, and is reported as unknown without one. The same outcome as sharing the earlier picture among copies, without a new record shape. | A Space that shows the copy of a record that went shows a deleted file until a restore or a theme change finds it open. With 32 different ways back, one still goes. |
| C | `Platform::os_picture_restorable` applies the restorable rule to the recorded picture: not set, copy kept, reported as unknown, and not owed. | On a Mac whose person never chose a picture (`DefaultDesktop.heic`), turning the setting off now keeps Sucrose's picture and says so. |
| D | After an unconfirmed set the display is read once more: neither our copy nor the picture that was there means another Space, the set counts and the record stays owed; our copy means the answer came late. | **Not covered:** a switch right after the set to a Space that shows the same picture as the one that was written (every Space with one wallpaper, the usual case) still reads as "kept", fails the apply and turns Background Image off with the toast. A possible follow-up: on that answer try the set once more before failing. An empty answer of macOS also stays a failure. |
| E | A restore dates each record it misses; a restore 30 days later marks it done. A set of a new picture clears the dates. The record and copy stay. | Only a restore job ages records: a running service that never sees a copy keeps watching until it ends; the next start's restore ends it. |

## What was run

- Task 1 verify, exit 0 (twice after the fix below: before the commit and as the tracer gate): `sucrose-ipc` tests on Windows and in the Linux container (rustc 1.100.1, 148 passed), clippy on Windows, Linux and both Apple targets.
- Task 2 verify, exit 0: `cargo test -p sucrose -- service::` (342 passed, 1 ignored), workspace clippy on Windows and native Linux, `sucrose-platform` clippy for both Apple targets.
- In the container: the `sucrose-platform` unix tests (4 passed); the `os_wallpaper`, `desktop_state` and two new service tests (75 passed).
- On Windows after the last commit: `cargo test -p sucrose --bin sucrose` (1308 passed, 2 ignored), `cargo test -p sucrose-ipc -p sucrose-platform` (all passed), workspace clippy, `cargo fmt --all -- --check`.
- Loops: the socket tests 80 times in the container, the new `os_wallpaper`, `desktop_state` and service tests 60 times on Windows, no failure.
- Not run here: `cargo test --workspace` and the integration tests of `sucrose` (the orchestrator's gate). No Sucrose app was started, and no real desktop picture, setting or endpoint of the maintainer's install was touched.

## Decisions Made

D-080 is the decision number taken. The rest is in key-decisions and in the table above.

## Deviations from Plan

### Auto-fixed Issues

**1. [Review findings] Five fixes in 06-19 code**, asked for by the orchestrator; see the table above. They touch files outside `files_modified` (`os_wallpaper.rs` of the service and of the platform, `desktop_state.rs`, `os_macos.rs`).

**2. [Rule 1 - Bug] An earlier listener would have removed the rebound socket**
- **Found during:** Task 1
- **Issue:** `interprocess` 2.4.9 unlinks the listener's path when the listener is dropped, whatever lies there by then. The plan's "the old listener stays harmless" did not hold.
- **Fix:** `reclaim_name(false)`, and the new `unix::Socket` removes the file only while its device and inode are its own. `bind_at` returns it in place of the crate's listener.
- **Committed in:** `49c03afc`

**3. [Rule 1 - Bug] The new times test made an existing lock test flaky**
- **Found during:** Task 1, the loop in the container (2 failures in 80 runs of `a_second_listener_on_the_same_endpoint_is_already_running`)
- **Issue:** the child that runs `/usr/bin/touch` holds every descriptor between fork and exec, the lock files of the other tests among them.
- **Fix:** the two tests share a mutex; 0 failures in 80 runs after.
- **Committed in:** `49c03afc`

Smaller differences: `next_step` has a fifth answer, `MakeFolder`, and one check does the lock and the socket in the same call (`Rebound` then also means a renewed lock); a replaced socket file is bound again like a missing one; a test of `touch` in sucrose-platform; row RM-34 in 06-REAL-MAC.md, as the plan's backstop truth says.

**Total deviations:** 3 auto-fixed (the review findings, 2 bugs). No scope change otherwise.

## Issues Encountered

- A few calls failed with the WSL interop error `UtilAcceptVsock: accept4 failed 110` and passed when run again.

## Names later plans rely on

- sucrose-ipc: `Checked::{Fresh, Rebound, LockRenewed, AnotherService}`, `EndpointKeeper::check`, `Listener::keeper`; in `unix`: `next_step`, `Step`, `LockFound`, `Socket`, `listen_on`; `bind_at` now returns `(Socket, File)`.
- sucrose-platform: `touch`, `Platform::os_picture_restorable`.
- service.rs: `ENDPOINT_TIMER`, `ENDPOINT_FIRST_MS`, `ENDPOINT_EVERY_MS`, `endpoint_first_timer`, `keep_endpoint`, `start_accepting`; `Accept` is `Clone`.
- Log lines: `the service endpoint was missing and is bound again`, `the lock of the service endpoint was missing and is taken again`, `another Sucrose holds the service endpoint now, it is left alone`, `the service endpoint cannot be kept`, `the service endpoint files are kept` (debug), `another Space is open, the picture counts as set`.
- Desktop picture: `Driver::space_opened(saved, shows_a_copy)` (changed), `os_wallpaper::shows_a_copy`, `OsWallpaperOps::{copies_left, can_bring_back}`, `Ran::copies_left`, `Finished::copies_left`, `DesktopState::{newest_of, age_pictures}`, `OWED_SECONDS`, `PictureRecord::owed_since` (also in `State.json`).

For 06-25:

- `the_desktop_picture_is_set_and_comes_back_after_a_kill`: its "off, the path is the one before" now fails on a leg whose picture is refused by the restorable rule (`DefaultDesktop.heic`, which macos-26-intel showed in the probe). Set a plain picture first, or expect the kept copy where `os_wallpaper_restorable` is false.
- A state file after a restore can hold `owed_since` in a record.
- "A service older than three days" is already RM-34; do not add it twice.

## Known Stubs

None.

## Next: what is not proven yet

| Unproven | Line or place that proves it |
|---|---|
| `utimensat` on a socket path on macOS, and the rebind there | push 4: `sucrose-ipc` `the_times_of_the_socket_the_lock_and_the_folder_are_renewed` and `a_removed_socket_is_bound_again_and_answers` in `cargo test` on the macOS runners; each prints its values when it fails |
| the timer in the running service, the first check 5 s after the start | 06-25, `the_temp_cleaning_leaves_the_service_reachable` |
| a service that runs for more than three days | real Mac, RM-34 |
| the restorable rule on the pictures a Mac answers, the second read after an unconfirmed set, the read at a Space change on the loop thread | compiled for both Apple targets only; several Spaces need a real Mac |

## Threat Flags

None.

## User Setup Required

None.

## Next Phase Readiness

06-25 can build its bundle tests on this. MAC-01 and MAC-04 stay Pending: only 06-29 decides them.

## Self-Check: PASSED

The seven commits above are on `develop-rust`; no file was to be created besides this one.
