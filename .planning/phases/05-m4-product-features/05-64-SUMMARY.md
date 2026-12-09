---
phase: 05-m4-product-features
plan: 64
subsystem: service-cycling
tags: [cycling, svc-01, tray-02, d-20, d-21, d-33, tray, ipc, loop-timer]
requires:
  - phase: 05-m4-product-features
    provides: "05-63: next_assignments, can_cycle, CyclingModule, CYCLING_TIMER, handle_use_on, cycle_wallpaper"
provides:
  - "cycling.rs: CyclingModule::{pause, resume, remaining, paused, fresh, epoch}, cycling::view, ViewKey/view_key, ThemeCache, re-export of CyclingView"
  - "sucrose_ipc::portal::{CyclingView, MAX_CYCLING_EXCLUSION, MAX_CYCLING_FOLDER}, PortalEvent::Cycling, SettingChange::{CyclingActive, CyclingTime, CyclingMode, CyclingMonitors, CyclingExclude, CyclingResetList}, PortalSettings.{cycling_active, cycling_time, cycling_mode, cycling_monitors, cycling_exclusion}"
  - "TrayAction::ChangeWallpaper, TrayCommand::ChangeWallpaper, TrayState.can_change, tray_menu::can_change"
  - "service.rs: change_wallpaper_now, cycle_input, cycle_input_from, scan_cycle_themes, publish_cycling; log lines cycling paused and cycling resumed remaining_ms="
  - "settings_host: check_in_library, CYCLING_FOLDER_INVALID, CYCLING_FOLDER_UNKNOWN"
affects: [05-65, 05-75]
plan_head_before: ddddb3bb44de85253ce33d08c22142b046bcdc58
plan_head_after: 150436d21dda9f416425cfcf84dd384eb5cde770
actuals:
  tokens: 28600
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A held clock stores the elapsed time, so a changed interval counts what had passed and the time left is derived, never stored"
    - "A kept list (ThemeCache) keyed by library folder mtime, sort and language: the tray and the Portal view are made after every loop event without scanning the library each time"
    - "The Portal's countdown is sent once with an epoch of the clock; time passing alone does not resend it"
key-files:
  created: []
  modified:
    - apps/sucrose/src/cycling.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/tray_menu.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose/src/i18n.rs
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose-portal/src/app.rs
    - crates/sucrose-ipc/src/portal.rs
    - crates/sucrose-platform/src/lib.rs
    - docs/FEATURES.md
key-decisions:
  - "CyclingView lives in sucrose-ipc (the Portal needs the type); cycling.rs re-exports it"
  - "The clock is held while Fleet::rule_state is Paused or Closed (the same test 05-63's cycle_wallpaper uses); the condition shown is the active rule's"
  - "A timer event and a Change Wallpaper that meet change once: an interval that started less than 1 s ago is fresh and a step finds it so (the shortest interval is 10 s)"
  - "The exclusion list in the view skips names above 100 bytes and stops at 200 names so the Welcome stays under half a frame; the file keeps every name"
  - "Change Wallpaper is offered by the same test as the timer's step (can_cycle), computed only while cycling is on and a wallpaper runs (D-008)"
requirements-completed: []
coverage:
  - id: D1
    description: "A pausing or closing rule stops the cycling clock and the resume continues with the time that was left; a new interval counts the time already passed"
    requirement: SVC-01
    verification:
      - kind: unit
        ref: "apps/sucrose cycling::tests::{a_pausing_or_closing_rule_stops_the_clock_and_the_resume_continues_from_where_it_was, a_new_interval_counts_the_time_already_passed}"
        status: pass
    human_judgment: true
    rationale: "The wiring from the governor's state to pause and resume sits in the service loop and no test drives a real rule against the loop; 05-75 covers it with the maintainer"
  - id: D2
    description: "The tray shows Change Wallpaper after Reload while cycling can change, disabled with (Paused) while a rule pauses, and the choice changes the wallpaper by Cycling.MonitorType"
    requirement: TRAY-02
    verification:
      - kind: unit
        ref: "tray_menu::tests::{change_wallpaper_appears_only_while_cycling_can_change_and_is_disabled_while_paused, change_wallpaper_follows_the_monitor_type}"
        status: pass
      - kind: other
        ref: "scratch run on target/round-d-64: tray menu built items=[Open, CloseWallpapers, ReloadWallpapers, ChangeWallpaper, Customize(0), ...] and two cycling changed lines at the 10 s interval"
        status: pass
    human_judgment: true
    rationale: "No test synthesizes a tray click (the maintainer's desktop); the click itself goes through route -> change_wallpaper_now, which the unit tests and the log line cover in pieces only"
  - id: D3
    description: "The Portal changes cycling and sees it: six setting changes, five view fields and PortalEvent::Cycling"
    requirement: SVC-01
    verification:
      - kind: unit
        ref: "settings_host::tests::cycling_changes_clamp_the_interval_and_edit_the_exclusion_list; sucrose-ipc portal::tests::{round_d_cycling_messages_round_trip, the_largest_cycling_exclusion_fits_one_frame}; cycling::tests::the_view_says_next_change_paused_or_too_few"
        status: pass
    human_judgment: false
metrics:
  duration: 19 min
  completed: 2026-12-09
status: complete
---

# Phase 5 Plan 64: Cycling pause clock, tray Change Wallpaper and the Portal's cycling settings Summary

**The cycling clock keeps its time while a performance rule holds the wallpaper, the tray offers Change Wallpaper by the D-20 choice, and the Portal can change the six cycling settings and receives a CyclingView over IPC.**

## Performance

- **Duration:** 19 min
- **Started:** 2026-12-09T21:10Z
- **Completed:** 2026-12-09T21:29Z
- **Tasks:** 2
- **Files modified:** 10

## Accomplishments

- The clock (`CyclingModule`) holds the elapsed time on `pause` and re-arms the rest on `resume`; the service pauses it while the fleet's rule state is Paused or Closed and resumes it when the rule clears (logs `cycling paused`, `cycling resumed remaining_ms=`). A changed interval counts the time already passed, also while held.
- Tray Change Wallpaper (`Launcher.WallChangeText`, a legacy key already in the 25 languages) after Reload, shown while a wallpaper runs and cycling can change, disabled with the " (Paused)" suffix under a rule; choosing it runs the same step as the timer, restarts the interval, and a click that meets the timer changes the wallpaper once.
- IPC: six `SettingChange` variants, five `PortalSettings` fields and `PortalEvent::Cycling(CyclingView)`, appended; the settings host clamps the interval to 10..99999, takes only plain library folder names as exclusions (T-05-135) and writes nothing when an exclusion is already in the wanted state or an empty list is reset.
- The Portal is told `CyclingView { next_in_ms, paused_by, too_few, single_wallpaper }` after its Welcome and whenever the clock or the shown parts change (an epoch counter, so the countdown alone does not resend).

## Task Commits

1. **Task 1: pause clock, tray Change Wallpaper, IPC and settings** - `0b1c8f74` (feat)
2. **Task 2: scratch tray check and FEATURES** - `150436d2` (docs)

**Plan metadata:** the docs commit that follows this SUMMARY.

## Files Created/Modified

- `apps/sucrose/src/cycling.rs` - the hold, resume, remaining, fresh, view and ThemeCache
- `apps/sucrose/src/service.rs` - the loop wiring, cycle_input, change_wallpaper_now, publish_cycling, tray_state.can_change, the library check before Add to Cycle
- `apps/sucrose/src/tray_menu.rs`, `crates/sucrose-platform/src/lib.rs` - the item, TrayAction::ChangeWallpaper
- `apps/sucrose/src/settings_host.rs` - validate, write, unchanged, check_in_library, the view fields
- `crates/sucrose-ipc/src/portal.rs` - the appended messages and fields
- `docs/FEATURES.md` - the tray and cycling rows

## Decisions Made

See `key-decisions`. Nothing new needed a DECISIONS.md entry (D-20, D-21 and D-33 are the maintainer's).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The Portal's exhaustive event match**
- **Found during:** Task 1
- **Issue:** a new `PortalEvent` variant stops apps/sucrose-portal/src/app.rs compiling; the file is not in the plan's files_modified
- **Fix:** an arm that logs the view at debug level (05-65 shows it)
- **Files modified:** apps/sucrose-portal/src/app.rs
- **Committed in:** 0b1c8f74

**2. [Rule 1 - Bug] The test Portal saw the new event as the answer to its own requests**
- **Found during:** Task 1 (a full `cargo test -p sucrose`: 11 integration tests failed on `Cycling` where they expected `Changed`)
- **Fix:** `PortalClient::next_event` skips `PortalEvent::Cycling` like the engine report; `next_event_any` still shows it
- **Files modified:** apps/sucrose/tests/common/mod.rs
- **Committed in:** 0b1c8f74

**3. [Rule 2 - Missing critical] A bound on the exclusion list in the Welcome**
- **Found during:** Task 1
- **Issue:** a legacy file can hold any number of exclusion names, and the Welcome must stay far below the frame limit
- **Fix:** `MAX_CYCLING_EXCLUSION` (200) and `MAX_CYCLING_FOLDER` (100 bytes) for the view only, with a test; the file keeps every name
- **Committed in:** 0b1c8f74

**4. [Plan wording] `cycling::CyclingView`**
- The type is defined in sucrose-ipc (the Portal needs it) and re-exported from cycling.rs, so `cycling::CyclingView` resolves as the plan says.

**5. [Task 2 verify] The scratch settings**
- The plan's command line starts the service on a settings file with no selected theme, so no wallpaper runs and Change Wallpaper is never offered (the 05-63 deviation). The run set `Library.Selected` to a synthetic theme and `Engine.DisplayScreenType` to SameDuplicate in the scratch `Setting/Sucrose.json` before it started.

No translation keys were added (the item uses the legacy key), so `AWAITING_TRANSLATION` is unchanged.

**Total deviations:** 3 auto-fixed (1 blocking, 1 bug, 1 missing critical), 2 wording notes. **Impact:** no scope growth.

## Issues Encountered

None that remain. The first draft of the settings test removed a file twice; fixed in the test.

## Names later plans rely on

- `cycling::{CyclingModule::{pause, resume, remaining, paused, fresh, epoch}, view, view_key, ViewKey, ThemeCache, CyclingView}`
- `sucrose_ipc::portal::{CyclingView, PortalEvent::Cycling, SettingChange::{CyclingActive, CyclingTime, CyclingMode, CyclingMonitors, CyclingExclude, CyclingResetList}, PortalSettings.{cycling_active, cycling_time, cycling_mode, cycling_monitors, cycling_exclusion}, MAX_CYCLING_EXCLUSION, MAX_CYCLING_FOLDER}`
- `TrayAction::ChangeWallpaper`, `TrayCommand::ChangeWallpaper`, `TrayState.can_change`, `tray_menu::can_change`
- `settings_host::{check_in_library, CYCLING_FOLDER_INVALID, CYCLING_FOLDER_UNKNOWN}`
- service.rs: `change_wallpaper_now`, `cycle_input`, `publish_cycling`; PortalClient::next_event now skips Cycling
- tests: `cycling::tests::{a_pausing_or_closing_rule_stops_the_clock_and_the_resume_continues_from_where_it_was, a_new_interval_counts_the_time_already_passed, the_view_says_next_change_paused_or_too_few, a_tray_change_and_a_timer_that_arrive_together_change_the_wallpaper_once}`, `tray_menu::tests::{change_wallpaper_appears_only_while_cycling_can_change_and_is_disabled_while_paused, change_wallpaper_follows_the_monitor_type}`, `settings_host::tests::cycling_changes_clamp_the_interval_and_edit_the_exclusion_list`, `portal::tests::round_d_cycling_messages_round_trip`

## What was run and what was only read

Run: `cargo test -p sucrose --no-fail-fast` (1088 unit tests and the integration binaries, 0 failed), the named tests above (each "... ok"), `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo xtask ci` (exit 0, 3804 passed, 0 failed). A scratch service run on `target/round-d-64` (cycling on at 10 s, the tray on, SUCROSE_DATA_DIR scratch, consent answered, both data switches and Discord off): `module started name="tray"`, `tray menu built` listing ChangeWallpaper, two `cycling changed` lines; no Sucrose process was left (tasklist 0).

Only read, not run: the pause and resume against a real performance rule in the live loop (the module is unit-tested; the loop wiring is a few lines after every event), a tray click (note 3), Linux and macOS builds (no `cfg` arm was added; nothing compiled there), the Portal dialog (05-65). The apps/sucrose integration test binaries ran once, not 20 times: the plan adds no COM, shell or pipe FFI.

## Known Stubs

None. The Portal's `PortalEvent::Cycling` arm only logs until 05-65 builds the dialog on it; that is the plan's own order, not a stub of this plan's goal.

## Threat Flags

None beyond the plan's register: T-05-135 is mitigated (plain library folder name, no separator, no `..`, at most MAX_PATH_TEXT bytes, an Add must be a folder of the library).

## Next Phase Readiness

05-65 can build the Wallpaper Cycling dialog on `PortalSettings.cycling_*`, the six `SettingChange` variants and `PortalEvent::Cycling`. 05-75 marks SVC-01 and TRAY-02 (TRAY-02 stays partial until Round E).

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-09*

## Self-Check: PASSED

- Files present: the ten files above (git diff --stat ddddb3bb..HEAD lists them).
- Commits present: 0b1c8f74, 150436d2 (ancestors of HEAD).
