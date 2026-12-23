---
phase: 06-m5-macos
plan: 19
subsystem: platform
tags: [macos, nsworkspace, desktop-picture, spaces, state-file, os-wallpaper]

requires:
  - phase: 06-10
    provides: "the loop's observers on macOS (Observer, Center::Workspace, LoopSignals)"
  - phase: 06-18
    provides: "Desktop/State.json and desktop_state::update"
  - phase: 06-09
    provides: "the probe of the desktop picture (06-PROBE.md, b_desktop_picture)"
provides:
  - "os_wallpapers and set_os_wallpaper on macOS through NSWorkspace, with the read-back of a set picture"
  - "SpacedOps: a copy and a record per changed Space, and the restore by records"
  - "LoopEvent::SpaceChanged and LoopSignals::watch_spaces, watched only while a Space is owed its picture"
  - "D-077"
affects: [06-20, 06-25, 06-29, Round E uninstall, real-Mac session]

actuals:
  tokens: 23721
  tasks: 2
  commits: 2

commits: 2
plan_head_before: 30a49e5dc2c8581cb6656d91e6f914470153ec85
plan_head_after: 469ac96c93b752d3768b630c7ca962e31bb214fa

tech-stack:
  added: []
  patterns:
    - "A job posted to the main thread is given up or waited for, never both (picture_mac::run_posted)"
    - "Where an OS holds a setting per Space, the driver's rules stay and a wrapper of the OS calls keeps the records"

key-files:
  created:
    - crates/sucrose-platform/src/os_macos/os_wallpaper.rs
    - crates/sucrose-platform/src/picture_mac.rs
  modified:
    - apps/sucrose/src/os_wallpaper.rs
    - apps/sucrose/src/desktop_state.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/render.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/os_macos/display.rs
    - crates/sucrose-platform/src/os_macos/session.rs
    - crates/sucrose-platform/src/os_windows/event_loop.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/tests/os_wallpaper.rs
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md

key-decisions:
  - "On macOS a restore goes by the records, not by the one stored path, so an empty or missing Engine.BackgroundImagePath does not stop it"
  - "A record whose earlier picture is not known or gone stays, with its copy on show, and does not by itself make the service watch Spaces"
  - "The picture number stays in State.json when the records are gone, so that no copy gets the name of an earlier one"

patterns-established:
  - "What is ours for a job may be added to by the operations (OsWallpaperOps::judge_by)"

requirements-completed: []

coverage:
  - id: D1
    description: "A copy and a record per changed Space; a second theme keeps the first picture; a restore touches only displays that show a copy; a gone picture is reported and left; 32 records at most; no wrapper outside macOS"
    requirement: "MAC-01"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose -- os_wallpaper desktop_state (apps/sucrose/src/os_wallpaper.rs, SpacedOps over the fake shell)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The owed restore: a Space opened later gets its picture, Spaces are watched only while one is owed, a picture the user chose stays, a start with records and the setting off restores"
    requirement: "MAC-01"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose -- os_wallpaper (the five driver tests of task 2)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Which pictures count as not restorable, and the wait for a job of the main thread"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-platform --lib picture_mac"
        status: pass
    human_judgment: false
  - id: D4
    description: "The NSWorkspace calls, the Space observer and the service's wiring of SpaceChanged, watch_spaces and the start's records"
    requirement: "MAC-01"
    verification: []
    human_judgment: true
    rationale: "Compiled and linted only (the macOS calls in the Linux container for both Apple targets, the wiring on Windows and Linux); none of it has run, and no test drives the service loop. The first run is Round B push 4 (06-25); switching Spaces and Aerial or dynamic pictures need a real Mac."
  - id: D5
    description: "D-077 and the picture records in docs/ARCHITECTURE.md"
    verification:
      - kind: other
        ref: "grep of docs/DECISIONS.md (the entry, one entry per number)"
        status: pass
    human_judgment: false

duration: 28min
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 19: OS wallpaper on macOS Summary

**The service can put the theme's picture on the open Space of each display through NSWorkspace and give each Space back what it showed, from a copy and a record per changed Space in `Desktop/`; a Space that was not open gets its picture when it is opened. The macOS capability stays off until the warning exists (06-20).**

## Performance

- **Duration:** about 28 min
- **Started:** 2026-12-23T09:29:00Z
- **Completed:** 2026-12-23T09:57:00Z
- **Tasks:** 2
- **Files modified:** 15

## Accomplishments

- `os_wallpapers` and `set_os_wallpaper` work on macOS. A set picture is read back, so "success, but another picture" (seen on macos-26-intel by the probe) is a failure.
- `SpacedOps` sits under the existing driver: every picture is a copy of its own name, the record with the earlier picture is saved before the set, a second theme keeps the first picture, and a display that shows something else is never written.
- The service watches Space changes only while a Space is owed its picture and Background Image is off or nothing is placed, and restores at a start that finds records with the setting off.
- `os_wallpaper_restorable` answers false for folders, `.heic`, `.heif`, `.madesktop`, the default desktop file, the idle assets folder and no answer.
- Windows runs on the platform calls as before: no wrapper, no `Desktop` folder, no `State.json`.
- D-077 (the number taken at write time).

## Task Commits

1. **Task 1 (tracer): the picture and the way back, Space by Space** - `ce27c837` (feat)
2. **Task 2: the owed restore when a Space is opened, and the decision** - `469ac96c` (feat)

The tracer's verify command was run again after its commit and passed before Task 2 started.

## What was run

- Task 1 verify, twice, exit 0: the named tests, `os_wallpaper_capability_follows_the_os`, workspace clippy on Windows, and in the container (rustc 1.100.1) clippy of `sucrose-platform` natively and for both Apple targets.
- Task 2 verify, exit 0: the five named tests among 388 of `os_wallpaper` and `service::` (1 ignored), the same clippy runs, the decision checks.
- The `os_wallpaper`, `desktop_state` and `desktop_icons` unit tests 60 times in a row, no failure.
- In the Linux container, after Task 2: workspace clippy, `cargo test -p sucrose --bin sucrose -- os_wallpaper desktop_state` (57 passed) and the `picture_mac` tests (5 passed). `cargo fmt --all -- --check`, exit 0.
- Not run here: `cargo test --workspace` and the integration tests of `sucrose`; the orchestrator's gate runs them. No Sucrose app was started, and no real desktop picture was read or written (this is a Windows machine and the Windows integration test only reads the capability).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A restore through the stored path alone would skip the records**
- **Found during:** Task 1
- **Issue:** The plan routes a restore through `set_wallpaper` with another file. `restore_background` calls it only when `Engine.BackgroundImagePath` names an existing picture, so an empty or gone stored path would leave every Space unrestored although its record knows the picture.
- **Fix:** `OsWallpaperOps::restore_recorded` (none by default); `run_job` uses it where it answers. A set of any other picture still restores, which the rollback of a failed apply uses.
- **Committed in:** `ce27c837`

**2. [Rule 2 - Missing Critical] The job on the main thread and the read-back**
- **Found during:** Task 1
- **Fix:** A job that did not start within 10 s is cancelled and never runs; one that started is waited for. Off the main thread the read-back is polled for up to 5 s before a set counts as ignored (the probe waited between set and read).
- **Committed in:** `ce27c837`

**3. [Rule 3 - Blocking] A test of 06-18 used the two new field names as unknown fields**
- **Found during:** Task 1
- **Fix:** `the_desktop_state_keeps_fields_it_does_not_know` now uses `later` and `more`.
- **Committed in:** `ce27c837`

Smaller differences: the wrapping is `SystemOps::wrapped()` (a `new` that returns a trait object is a clippy error); `os_macos/display.rs` (`screens_by_uuid`) and `docs/ARCHITECTURE.md` changed although they are not in `files_modified`; `Cargo.toml` needed no change; five tests more than the plan names (three of the main-thread wait, one of the state file, all run above).

**Total deviations:** 3 auto-fixed (1 bug, 1 missing critical, 1 blocking). No scope change.

## Issues Encountered

- Pre-existing, out of scope: Cargo warns "unused dependency `tracing`" for `sucrose-platform` natively on Linux.

## Names later plans rely on

- `Platform::{os_wallpaper_restorable, os_wallpaper_is_per_space}`; `LoopEvent::SpaceChanged`; `LoopSignals::watch_spaces`.
- `picture_mac::{restorable, run_posted}`; `os_macos/os_wallpaper.rs`: `wallpapers`, `set_wallpaper`, `restorable`; `os_macos/display.rs`: `screens_by_uuid`.
- `apps/sucrose/src/os_wallpaper.rs`: `SpacedOps`, `SystemOps::wrapped`, `OsWallpaperOps::{judge_by, restore_recorded, previous_unknown, owed_spaces}`, `Ours::desktop`, `Ran::{previous_unknown, owed_spaces}`, `Finished::{previous_unknown, owed_spaces}`, `records_left`, `Driver::{records_found, owes_spaces, watches_spaces, space_opened}`.
- `desktop_state.rs`: `PictureRecord { id, display, file, previous }`, `PICTURE_LIMIT`, `DesktopState::{pictures, next_picture, add_picture, record_of, drop_picture}`.
- Files: `<data folder>/Desktop/picture-<id>.<ext>`.
- Log lines: `a picture was set on the open Space` (monitor, record), `the picture from before is not known or gone, the picture stays`, `os wallpaper restored` (monitors), `os wallpaper restore skipped` with `reason="no recorded picture to put back"`, `the desktop picture is not back everywhere` (previous_unknown, owed_spaces).

For 06-20: `apply_background` still calls `disable_slideshow` when the slideshow box is on, which macOS refuses, so the slideshow wishes must be cut by `os_slideshow` before the capability goes on (the plan of 06-20 says so). `previous_unknown` is set by every restore that meets such a record, so the toast can come again at a later stop.

For 06-25 and Round E: once a picture was set, `Desktop/State.json` stays with `next_picture` even with no record left (06-18 wrote that the file exists only while a value is owed; that now holds only until the first picture). A copy whose earlier picture is unknown, or whose Space is never opened again, stays in `Desktop/`; removing that folder at uninstall would take the picture from such a Space.

## Known Stubs

None. `Capabilities::os_wallpaper` stays false on macOS on purpose until the warning of 06-20, so the driver asks macOS for nothing yet.

## Next: what is not proven yet

| Unproven | Line or place that proves it |
|---|---|
| set, read back and restore through NSWorkspace; the job from the worker thread to the main queue; the path under the data folder | 06-25, `the_desktop_picture_is_set_and_comes_back_after_a_kill` (it needs the capability of 06-20) |
| what the runner's picture is and what `os_wallpaper_restorable` says to it | the same test prints both |
| the Space observer and `SpaceChanged` through the service; several Spaces and the late restore | real Mac only; 06-REAL-MAC.md has no row yet, 06-25 writes it |
| the rule against a real Aerial and a real dynamic wallpaper, and what `desktopImageURL` answers for them | real Mac only; same |
| a set in a locked session (macos-26-intel kept its picture in the probe) | 06-25 on that leg |

## User Setup Required

None.

## Next Phase Readiness

06-20 can turn `os_wallpaper` on behind its warning and show `previous_unknown`. MAC-01 stays Pending: only 06-29 decides it.

## Self-Check: PASSED

The two created files exist; commits `ce27c837` and `469ac96c` are on `develop-rust`.
