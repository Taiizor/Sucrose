---
phase: 06-m5-macos
plan: 18
subsystem: platform
tags: [macos, finder, desktop-icons, cfpreferences, nsrunningapplication, sigterm, state-file, log-out]

requires:
  - phase: 06-10
    provides: "quit, SIGTERM and log out on macOS as LoopEvent::Quit and LoopEvent::EndSession"
  - phase: 06-17
    provides: "the macOS platform and service that this plan adds to"
  - phase: 06-09
    provides: "the probe of the Finder restart (06-PROBE.md, b_finder_restart)"
provides:
  - "Hide desktop icons for macOS below the Portal: Finder's CreateDesktop, its restart and the value from before in Desktop/State.json"
  - "IconsKeeper: the value goes back when the toggle turns off, at quit, at log out, and is judged again at the next start"
  - "D-076"
affects: [06-19, 06-20, 06-25, 06-29, Round E uninstall, real-Mac session]

actuals:
  tokens: 19080
  tasks: 2
  commits: 2

commits: 2
plan_head_before: 3f481d12a01e3cfed4cb4443bd6173ed3b70327c
plan_head_after: 0e4177c3998d664191295f6162d08c1457734aa7

tech-stack:
  added: ["serde as a direct dependency of apps/sucrose (already in Cargo.lock; 976 packages)", "CFPreferences and CFPropertyList features of objc2-core-foundation"]
  patterns:
    - "What Sucrose changes on the user's desktop is recorded on disk before the change, and the record goes only once the value is back"
    - "A lock shared with the service loop is never held across a wait that needs that loop"

key-files:
  created:
    - apps/sucrose/src/desktop_icons.rs
    - apps/sucrose/src/desktop_state.rs
    - crates/sucrose-platform/src/icons_mac.rs
    - crates/sucrose-platform/src/os_macos/desktop_icons.rs
  modified:
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/Cargo.toml
    - Cargo.lock
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/Cargo.toml
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md

key-decisions:
  - "A hide with the icons shown records the current value even when a record exists: a record the user overtook would give back the wrong value"
  - "A log out that arrives while a change runs writes the value from before and keeps the record; the next start judges it"
  - "A Finder that is not running: the preference is written and the change is answered as failed"

patterns-established:
  - "desktop_state::update is the one way to change Desktop/State.json (one writer at a time in the process)"

requirements-completed: []

coverage:
  - id: D1
    description: "Hide and show through the keeper: the value from before is on disk before the preference changes, absent comes back as absent, a second hide never records Sucrose's own value, a failed restart is answered with the state read again"
    requirement: "MAC-01"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose -- desktop_icons desktop_state (apps/sucrose/src/desktop_icons.rs, fake Finder)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The keeper's rules for quit (holds the exit), log out (preference only, no restart) and the next start"
    requirement: "MAC-01"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose -- desktop_icons service:: (a_quit_restores_..., a_log_out_..., a_start_after_..., a_quit_without_a_record_...)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Finder's preference values of every type are read into default, shown or hidden"
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/icons_mac.rs#finder_preferences_of_every_kind_are_read"
        status: pass
    human_judgment: false
  - id: D4
    description: "The macOS calls (CFPreferences, SIGTERM to the user's Finder, the wait and open -b) and the service's quit, log out and start wiring"
    requirement: "MAC-01"
    verification: []
    human_judgment: true
    rationale: "Compiled and linted only (the macOS calls in the Linux container for both Apple targets, the wiring on Windows and Linux); none of it has run. The first run is Round B push 4 (06-25)."
  - id: D5
    description: "D-076 and the Desktop folder in docs/ARCHITECTURE.md"
    verification:
      - kind: other
        ref: "grep of docs/DECISIONS.md (one entry per number) and docs/ARCHITECTURE.md (Desktop/State.json)"
        status: pass
    human_judgment: false

duration: 18min
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 18: Hide desktop icons on macOS Summary

**The service can hide and show the desktop icons on macOS through Finder's CreateDesktop preference and a Finder restart, with the user's own value written to `Desktop/State.json` first and given back at toggle off, quit, log out and after a crash; the capability stays off until the Portal asks first (06-20).**

## Performance

- **Duration:** about 18 min
- **Started:** 2026-12-23T08:54:00Z
- **Completed:** 2026-12-23T09:12:00Z
- **Tasks:** 2
- **Files modified:** 13

## Accomplishments

- `SetDesktopIcons` goes to `IconsKeeper` where `Platform::desktop_icons_setting()` answers; its thread exists only while a request runs, and the Portal gets the state read back as `Event::DesktopIcons`.
- The value from before (absent, shown or hidden) is on disk before Finder's preference changes. Without a place to store it, Finder is not touched.
- Quit restores it and restarts Finder while the exit waits (at most 5 s). Log out writes the preference only. A start after a kill keeps or forgets the record by what the preference says.
- Windows and Linux make no keeper, write no `Desktop` folder and answer as before.
- D-076 (the number taken at write time) records the design.

## Task Commits

1. **Task 1 (tracer): hide, then show, with the previous value stored first** - `303fa5cf` (feat)
2. **Task 2: quit, log out and the next start, and the decision** - `0e4177c3` (feat)

The tracer's verify command was run again after its commit and passed before Task 2 started.

## What was run

- Task 1 verify, twice, exit 0: the seven named tests, `finder_preferences_of_every_kind_are_read`, the Windows integration test `desktop_icons_state_is_reported_without_a_change`, workspace clippy on Windows, and in the container (rustc 1.100.1) clippy of `sucrose-platform` natively and for both Apple targets.
- Task 2 verify, exit 0: 347 tests of `desktop_icons` and `service::`, `cargo clippy -p sucrose`, the document checks.
- After Task 2: `cargo fmt --all -- --check`, workspace clippy on Windows and natively on Linux, both exit 0. The 15 `desktop_icons` and `desktop_state` unit tests 80 times in a row, no failure.
- Not run here: the other integration tests of `sucrose` (`portal.rs` among them) and `cargo test --workspace`; the orchestrator's gate runs them. No Sucrose app was started outside the one integration test, and no real Finder or preference was touched (this is a Windows machine).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The hold sender alone did not make the exit wait**
- **Found during:** Task 2
- **Issue:** Close Applications with no renderer and no Portal is done at once (`Closing::new(0, false)`), and the loop drops its own hold as soon as the Windows picture worker is idle, so the service would exit while the keeper still restored, whatever clone of the sender the keeper held.
- **Fix:** `IconsKeeper::putting_back()`; the loop keeps its hold while it is true. The shutdown thread still waits at most `OS_PICTURE_EXIT_WAIT`.
- **Files modified:** apps/sucrose/src/desktop_icons.rs, apps/sucrose/src/service.rs
- **Committed in:** `0e4177c3`
- No test drives the service loop for this; the keeper half is tested, the loop half is read only.

**2. [Rule 1 - Bug] A record the user overtook is replaced**
- **Found during:** Task 1
- **Issue:** The plan says a hide stores the value unless one is stored. After the user shows the icons themselves while a record exists, the old record would be given back at quit instead of what they chose.
- **Fix:** A hide stores the current value whenever it is not Hidden. A hide with the icons already hidden keeps what is recorded.
- **Committed in:** `303fa5cf`

**3. [Rule 1 - Bug] Log out during a running change**
- **Found during:** Task 2
- **Issue:** A change in flight could write `Hidden` after the log out wrote the value from before and removed the record, which would lose the user's value.
- **Fix:** A shared gate: nothing starts after `end_session`, and a record stays while a change still runs.
- **Committed in:** `0e4177c3`

**4. [Rule 3 - Blocking] `serde` added to `apps/sucrose`**
- **Found during:** Task 1
- **Issue:** `DesktopState` derives serde traits and the app had no direct dependency. `apps/sucrose/Cargo.toml` and one dependency line of `Cargo.lock` changed, outside `files_modified`. The package count stays 976.
- **Committed in:** `303fa5cf`

**5. [Rule 2 - Missing Critical] The state file keeps what it cannot judge**
- **Found during:** Task 1
- **Fix:** `DesktopState` keeps fields of a newer version (`unknown`, flattened), `update` writes nothing when nothing changes (so an unreadable file is never removed), and all writes of the process take one lock, which 06-19's second writer needs.
- **Committed in:** `303fa5cf`

Smaller differences: only the `CFPreferences` and `CFPropertyList` features had to be added (objc2-app-kit's `libc` was already on); the warning of `wait_for_os_picture` now reads "the desktop was not put back in time", because it covers the icons too.

**Total deviations:** 5 auto-fixed (3 bugs, 1 blocking, 1 missing critical). No scope change.

## Issues Encountered

- One run of the Task 2 verify stopped at clippy with a WSL interop error (`UtilAcceptVsock: accept4 failed 110`), after its tests had passed. The second run passed; it is not a code failure.
- Pre-existing, out of scope: Cargo warns "unused dependency `tracing`" for `sucrose-platform` natively on Linux (the same line is in the container logs of earlier plans).

## Names later plans rely on

- `sucrose_platform::IconsSetting` (`Default`, `Shown`, `Hidden`), `Platform::{desktop_icons_setting, write_desktop_icons_setting}`; `icons_mac::{PreferenceValue, setting_of, visible}`; `os_macos/desktop_icons.rs`: `setting`, `write`.
- `apps/sucrose/src/desktop_state.rs`: `FOLDER` (`Desktop`), `DesktopState { icons_previous, unknown }`, `load`, `save` (an empty state removes the file), `update`, `test_support::Scratch`. For 06-19: add `pictures` and `next_picture` as named fields, write through `update`, and a struct literal needs `..DesktopState::default()`.
- `apps/sucrose/src/desktop_icons.rs`: `IconsKeeper::{for_platform, new, adopt, set, quit, putting_back, end_session}`, `IconsOs`; `Event::DesktopIcons(PortalEvent)`.
- Log lines: `desktop icons set`, `desktop icons not changed`, `desktop icons put back reason="quit"` and `reason="log out"` (a problem on the way: `desktop icons not put back whole`), `the desktop icons are still hidden, the value from before is kept`, `the desktop icons were shown meanwhile, the value from before is forgotten`.

For 06-25: `SetDesktopIcons` reaches the keeper although the capability is off, while `GetDesktopIcons` answers no state until 06-20. An answer can take 15 s. `State.json` exists only while a value is owed. A hide with the icons already hidden still restarts Finder.

Where the main run loop does not turn: `NSRunningApplication` would not show the new Finder, so a restart would wait its full time, start Finder again and report a failure. The service calls a restart only from the keeper's thread while its loop turns, also while it closes. A direct call of `Platform::set_desktop_icons_visible` from a process without a running loop is that case.

## Known Stubs

None. `Capabilities::desktop_icons` stays false on macOS on purpose until the dialog of 06-20.

## Next: what is not proven yet

| Unproven | Line or place that proves it |
|---|---|
| CFPreferences write and read back, SIGTERM to Finder, the new process seen from the worker thread, the own-uid check | 06-25, `hidden_icons_come_back_on_toggle_quit_and_after_a_kill`: `macos app: finder restart ms=<n>` |
| quit by SIGTERM and the next start after a kill, through the service | the same test |
| the `open -b com.apple.finder` fallback | no planned run: macOS restarted Finder by itself on every probe image |
| a real log out leaves the user's value | real Mac only |
| Finder's windows come back and no permission question appears | real Mac only; 06-REAL-MAC.md has no row yet, and 06-25 writes the rows of this part of the round (06-29 adds an announced row that nobody wrote) |

## User Setup Required

None.

## Next Phase Readiness

06-19 can add the picture records to `DesktopState`; 06-20 can turn the capability on behind its dialog. MAC-01 stays Pending: only 06-29 decides it.

## Self-Check: PASSED

The four created files exist; commits `303fa5cf` and `0e4177c3` are on `develop-rust`.
