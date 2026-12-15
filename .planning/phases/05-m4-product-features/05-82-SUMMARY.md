---
phase: 05-m4-product-features
plan: 82
subsystem: updater-service
tags: [update, auto-update, installer-handover, tray, service]

requires:
  - phase: 05-m4-product-features
    provides: "05-79 the check, 05-80 the verified download, 05-81 the Update window and LatestState"
provides:
  - "One automatic check at service start while Update.Auto is on, with the four AutoType modes deciding what is shown"
  - "The hand-over of a verified package to the installer (--update, --update -s) and the Close Applications exit that follows"
  - "Tray item 11, Check for Updates, with its four labels"
affects: [05-83, 05-86, 05-94, 05-98, 05-99]

actuals:
  tokens: 37000
  tasks: 2
  commits: 4

plan_head_before: 5fc1b76c1e5727cecbc821aa91f93026ac399d67
plan_head_after: d6abcb3de3265b6ee87995eac4864dc35417c804
commits: 4

tech-stack:
  added: []
  patterns: ["RED commit against wrong-answering stubs, then the implementation", "a pure gate (WindowGate) decides window raising; the service only carries it out"]

key-files:
  created: []
  modified:
    - apps/sucrose/src/update.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/tray_menu.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose/tests/common/mod.rs
    - crates/sucrose-platform/src/lib.rs
    - docs/FEATURES.md

key-decisions:
  - "No decision entry written (D-063 stays the last one)."
  - "A check a Portal asks for raises no second window (WindowGate::asked); an automatic check that fails closes the compact window the service started instead of showing an error."

requirements-completed: []

duration: 22 min
completed: 2026-12-15
status: complete
---

# Phase 05 Plan 82: Automatic checks, the hand-over to the installer and the tray item Summary

**The service checks for updates by itself at start by `Update.AutoType`, starts the verified installer detached with `--update` (or `--update -s`) and closes Sucrose for it, and the tray offers Check for Updates with Checking, Update Progress {percent}% and Preparing Update.**

This plan marks no requirement (`requirements-completed: []`, as the plan says): 05-98 and 05-99 mark SVC-03, SVC-06 and TRAY-02 from these tests and their own runs.

## Performance

- **Duration:** 22 min (2026-12-15T03:55Z to 04:18Z)
- **Tasks:** 2 (both TDD: a RED commit against stubs, then the implementation)
- **Files modified:** 8

## Accomplishments

- `update.rs`: `CheckKind::Automatic` (its post carries `Update.AutoType`), `InstallerRunner` and `UpdateDeps::runner` (the real one, `spawn_detached`, only in `UpdateDeps::product`), `installer_args`, `Outcome`, `shows_window`, `WindowGate`/`WindowStep`, `UpdateReport::Exit`, `reset_state`, `LatestState::shown`. One module at a time: an automatic request during a check is dropped; a manual one during a check marks it manual (shared flag in `Control`), so the next state carries `manual: true`. After `Verified` the module reports Installing, runs the runner, then asks the service to exit; a failed start reports InstallerNotStarted and keeps the package. The runner is reachable only from `Ended::Verified`.
- `service.rs`: `Update.State` is reset at start and exit; with `Update.Auto` on one automatic check starts (log `update automatic check mode=`), else `module off name="update"`; update states go through `WindowGate` and the window is shown by a Focus to the open Portal or by `sucrose-portal.exe UpdateWindow` (log `update window started pid=`); `Event::Update(UpdateReport::Exit)` shares the Close Applications branch of the exit item (whatever `AppExit` says); the tray item starts a manual check.
- `tray_menu.rs`: `TrayUpdate`, `TrayState::update`, item 11 between the Report Issue submenu and the last separator, `TrayCommand::CheckForUpdates`; `TrayAction::CheckForUpdates` appended in `sucrose-platform`.
- `settings_host.rs`: `set_update_state` (no write when unchanged) and `set_update_time`. `TestService` scratch settings start with `Update.Auto=false`.
- `docs/FEATURES.md`: the tray row and the Updates row.

## Task Commits

1. **Task 1 RED:** `667d382e` (test) - **GREEN:** `7417bcd3` (feat)
2. **Task 2 RED:** `cda0e528` (test) - **GREEN:** `d6abcb3d` (feat)

**Plan metadata:** the docs commit that follows this SUMMARY.

## What was run and what was only read

Run (Windows toolchain, this machine):
- `cargo xtask ci` exit 0 after the last code commit (fmt, `clippy --workspace --all-targets -D warnings`, `cargo test --workspace`: 4007 passed, 0 failed by the "(\d+) passed; (\d+) failed" count of the log).
- The eleven Task 1 tests, the six Task 2 tests (plus `a_check_the_portal_asked_for_raises_no_second_window`, `the_window_gate_raises_once_per_check_and_withdraws_after_an_automatic_failure`, `the_latest_state_can_be_marked_as_asked_for`, `the_update_item_follows_the_stage_of_the_check`), each with its "... ok" line; the whole `sucrose` binary test run (1168 passed, 0 failed).
- The ignored `live_auto_update_at_start_checks_once_and_off_starts_nothing`, alone by its exact name, once (before the tray commit): scratch settings with statistics, exceptions, Discord off, 1 KiB/s, UpdateSilent. Run 1: one `update automatic check mode=UpdateSilent`, one `update check result=up-to-date 26.11.22.1`, no `update installer started`, no `update window started`; run 2 (Auto off): `module off name="update"` and no check. Each service pid was gone after its drop (`wait_until_gone`). One real read of `/v8/Kernel/Release`; no post.
- `update::` and `tray_menu::` unit tests looped 20 times: 0 failures. No COM, registry or pipe call was added (the runner is faked in tests), so the FFI loop of the notes is covered by this.

Only read, not run: no real installer, UAC, tray icon, Update window or Portal was started by a test or a run (the window launch and the tray are proven through `shows_window`, `WindowGate`, `TrayState` and `tray_menu::{build, route, changes}`); the Linux and macOS builds (every new item is cross-platform: `spawn_detached` exists on every OS, no new `cfg`).

## Names later plans rely on

- `update::{CheckKind::Automatic, InstallerRunner, UpdateDeps::runner, installer_args, Outcome, shows_window, WindowGate::{on_state, asked}, WindowStep, UpdateReport::Exit, reset_state, LatestState::shown}`; `UpdateDeps` now ends with `runner`, `Snapshot` with `auto_type`.
- `Ended::Verified` carries `(LegacyVersion, PathBuf)`, the verified file (`verify::Verified::installer`).
- `SettingsHost::{set_update_state, set_update_time}` (the pure `apply_time` and `apply_state` of update.rs are gone).
- `tray_menu::{TrayUpdate, TrayUpdate::of, TrayState::update, TrayCommand::CheckForUpdates}`, `TrayAction::CheckForUpdates`; service `TrayMemo::update`, `start_update`, `show_update_window`, `open_update_window`.
- Installer arguments `--update` and `--update -s` (05-86 reads them; the working folder is the bundle folder). Log lines `update automatic check mode=`, `update installer started args=`, `update installer failed`, `update window started pid=`, `the update installer started, Sucrose closes for it`.
- `TestService::start` scratch settings now have `Update.Auto=false`; a test that wants a check at start sets it.

## Decisions Made

None new (D-063 remains the last).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Existing tests of the flow and the menu follow the new behavior**
- **Found during:** Task 1 and Task 2
- **Issue:** a verified package now ends in Installing (not Verifying) and the menu has an extra item, so five tray_menu tests, one service test, `a_found_release_downloads_and_verifies...` and `a_trusted_signature_of_another_publisher_is_refused` expected the old shape.
- **Fix:** their expected stages and rows were updated (no assertion was removed).
- **Committed in:** 7417bcd3, d6abcb3d

**2. [Rule 2 - Missing critical] Scratch services start with `Update.Auto=false`**
- **Found during:** Task 1
- **Issue:** `Update::default()` has Auto on, so every integration test's service would now check the real release list by itself (and a Visible mode could open a window).
- **Fix:** `TestService` defaults `Update.Auto` to false; the live test sets it on purpose.
- **Committed in:** 667d382e

**3. [Rule 2 - Missing critical] A Portal-asked check must not raise a second window**
- **Found during:** Task 2
- **Issue:** the service raising the window for every manual check would make the open Portal open its dialog twice (About's button already opens it).
- **Fix:** `WindowGate::asked` (called on `PortalRequest::CheckForUpdates`), tested by `a_check_the_portal_asked_for_raises_no_second_window`.
- **Committed in:** d6abcb3d

**Total deviations:** 3 auto-fixed. **Impact:** none on the plan's goal.

### Choices the plan left open

- A failed automatic check shows no error: if the service started the compact window it sends it `Close`; a dialog inside an open Portal cannot be closed from the service and shows the error.
- `UpdateSilent` ("Update Invisible") starts the installer with `--update` like the visible modes (as the plan says); a check the person asked for always uses `--update`.
- The tray item does not start the window itself: the manual check's first state raises it through the gate (Focus to an open Portal, else `UpdateWindow`).

## Issues Encountered

- Known limit: the exit after the installer started waits like the tray's exit item while a library move runs (the move is not cut off), so the installer could start while Sucrose still runs for a moment in that rare case.
- `TestService::start_migrated` (ignored desktop tests) migrates the maintainer's own `Update.Auto`, so such a run can start an automatic check; I did not run them. Not changed (outside the plan's scope); worth a `--set`-style override in a later plan.
- Open items for later plans: the installer's handling of `--update` and `-s` is 05-86; no Portal-side change was needed (the existing Focus handler opens the dialog).

## Known Stubs

None.

## Threat Flags

None: T-05-171 (the runner is reached only from `Verified`; `an_unverified_package_never_reaches_the_runner` covers a tampered package and a `.sig` of an unknown key), T-05-172 (one module, silent failures in invisible modes) and T-05-224 (the live test stopped at the check result; no installer, no real runner) hold.

## Next Phase Readiness

05-83 can start the Update window with `portal_args(Some(PortalPage::Update))` as before and append its keys; 05-86 receives `--update [-s]` with the bundle folder as working folder.

## Self-Check: PASSED

- Commits `667d382e`, `7417bcd3`, `cda0e528`, `d6abcb3d` are ancestors of HEAD; the changed files exist; `cargo xtask ci` exit 0.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-15*
