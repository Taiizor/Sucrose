---
phase: 05-m4-product-features
plan: 69
subsystem: portal-system-page
tags: [system-page, settings-tab, log-bundle, clear-cache, clear-store, clear-library, system-sizes, confirmations, gpui]
requires:
  - phase: 05-m4-product-features
    provides: "05-60: CreateLogBundle, ClearLogs; 05-67: SystemActionView backup/restore/reset; 05-68: ClearCache, ClearStore, ClearLibrary, GetSystemSizes, PortalEvent::SystemSizes"
provides:
  - "SettingsTab::System (between Wallpaper and Other), PortalPage::System (appended), the Portal argument SystemSetting and the service's portal_args open it"
  - "settings::system::{SystemPage, Action, SIZES_EVERY, KEYS (test only)}: Log Files, Clear Cache, Clear Store and Clear Library rows with sizes, questions, Working state and result toasts"
  - "Portal.SystemSettingPage.* strings: ten reworded legacy keys and the Rust-only hints, questions, Done and Failed texts"
affects: [05-70, 05-71, 05-72, 05-73, 05-74, 05-75]
requirements-completed: []
plan_head_before: bb0b38243105be99093f2cefb1cc3f35d64c16ee
plan_head_after: 5ac78f79467d17ac5d7f9efa31bcb7575005429e
actuals:
  tokens: 21700
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A page that polls the service owns a Task that exists only while the page is shown: set_shown(true) asks once and spawns the 3 s loop, set_shown(false) drops the task"
    - "A destructive question is one function (open_question) over a Question value: Keep is focused when it opens, Enter confirms only while the action's own button holds the focus, the request is sent by the page (start) and never by the dialog"
key-files:
  created:
    - apps/sucrose-portal/src/settings/system.rs
  modified:
    - apps/sucrose-portal/src/settings/mod.rs
    - apps/sucrose-portal/src/settings/rows.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/header.rs
    - apps/sucrose-portal/src/main.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/locales/legacy.*.yml
    - apps/sucrose/src/portal_link.rs
    - crates/sucrose-ipc/src/portal.rs
    - xtask/src/localize.rs
    - docs/FEATURES.md
key-decisions:
  - "Every clear is off until the first measurement arrives (nothing to name in the question); Create Log Bundle never waits for a size"
  - "Clear Library counts themes, not bytes: a library with bytes and no theme is 'Nothing to clear.'"
  - "The page handles the log bundle result whatever started the bundle (tray, banner, page), so its toast shows too; the Backup, Restore and Reset answers are left to 05-70"
coverage:
  - id: D1
    description: "The System tab between Wallpaper and Other, PortalPage::System and the SystemSetting argument open the System page"
    requirement: UI-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/mod.rs#system_tab_sits_between_wallpaper_and_other_and_system_setting_opens_it"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/main.rs#general_setting_opens_general_and_system_setting_opens_the_system_page"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/portal_link.rs#the portal_args test (System -> SystemSetting)"
        status: pass
      - kind: unit
        ref: "crates/sucrose-ipc/src/portal.rs#round_d_system_page_round_trip"
        status: pass
    human_judgment: false
  - id: D2
    description: "Create Log Bundle opens the save dialog, sends the chosen path, ignores a cancelled dialog and opens the Access warning for a folder that cannot be written"
    requirement: SVC-07
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/system.rs#system_log_row_creates_a_bundle_through_the_save_dialog_and_clears_after_its_question"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/system.rs#system_results_show_the_done_and_failed_toasts"
        status: pass
    human_judgment: true
    rationale: "The native Windows save dialog was not opened (a GPUI test window answers the prompt); the 05-75 desktop step covers it with the maintainer"
  - id: D3
    description: "Clear Logs, Clear Cache, Clear Store Cache and Clear Library ask first and send their request only from the action's own button"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/system.rs#system_clear_rows_ask_first_and_send_their_request"
        status: pass
    human_judgment: false
  - id: D4
    description: "The sizes are asked now and every 3 s only while the page is on screen; a zero size or count disables its clear with Nothing to clear"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/system.rs#system_sizes_are_asked_every_3_seconds_only_while_the_page_is_visible"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/system.rs#system_a_zero_size_disables_the_clear_with_nothing_to_clear"
        status: pass
      - kind: integration
        ref: "debug Portal --no-focus SystemSetting on scratch data: 6 'system sizes measured' lines in 6 s of Service log"
        status: pass
    human_judgment: false
  - id: D5
    description: "A running action shows a Spinner and Working and every other button is off; the results are toasts"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/system.rs#system_a_running_action_shows_working_and_disables_the_other_buttons"
        status: pass
    human_judgment: false
  - id: D6
    description: "The System page mirrors in Arabic and Hebrew and does not leave the window in German"
    requirement: UI-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/system.rs#rtl_system_page_mirrors"
        status: pass
    human_judgment: true
    rationale: "Proven by the test only; the +40 % pseudo-locale build and the page in an RTL language on screen were not looked at in Round D"
  - id: D7
    description: "The page is a registered page of the settings rows table: its four rows are drawn in the table order"
    requirement: UI-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/rows.rs#setting_rows_the_system_page_draws_its_keys_in_the_table_order"
        status: pass
    human_judgment: false
duration: 21 min
completed: 2026-12-10
status: complete
---

# Phase 5 Plan 69: The System page (log bundle, Clear Logs, Clear Cache, Clear Store Cache, Clear Library) Summary

**A System tab and page that open from `SystemSetting`, refresh their folder sizes every 3 s only while shown, and run the log bundle and four clears, each clear behind its own question with the focus on Keep, a Working state and a result toast.**

## Performance

- **Duration:** 21 min
- **Started:** 2026-12-10T11:49:00Z
- **Completed:** 2026-12-10T12:10:00Z
- **Tasks:** 2
- **Files modified:** 37 (1 created; 25 of them the regenerated legacy locale files)

## Accomplishments

- `PortalPage::System` is appended (wire index 6) and `SettingsTab::System` sits between Wallpaper and Other; the Portal argument `SystemSetting` opens it and the service's `portal_args` builds the argument from the enum.
- `settings/system.rs`: the four rows in the legacy order with the size hint (a Skeleton line until the first measurement), 160 px outline buttons 8 px apart, the question of each clear (Clear Library in the destructive style, focus on Keep, Enter confirms only while the action's own button holds the focus), the Working state (16 px Spinner, every other button off), the result toasts and the Access warning for the log bundle.
- `SIZES_EVERY` is 3 s: the page asks `GetSystemSizes` when it is shown (and when the link returns while shown) and drops its task when it is hidden. A size or count of 0 turns its clear off with the tooltip "Nothing to clear."; before the first measurement every clear is off.
- Localization: prefix `Portal.SystemSettingPage.` imported (22 legacy keys per language), ten legacy keys reworded in `sucrose.en.yml` (`REPLACED_KEYS`), the new keys in `REQUIRED_KEYS` and under `AWAITING_TRANSLATION`.
- Run once: the debug Portal with `--no-focus SystemSetting` on a scratch data folder drew the page (capture of its own window, read) and the Service log showed one `system sizes measured` line every 3 s (6 in 6 s).

## Task Commits

1. **Task 1: SystemSetting opens the System page, its sizes refresh every 3 s and the clears ask and run (tracer)** - `b434a3df` (feat)
2. **Task 2: the System page in the rows table, RTL, capture and FEATURES** - `5ac78f79` (feat)

**Plan metadata:** the commit that carries this SUMMARY (docs: complete plan).

## Files Created/Modified

- `apps/sucrose-portal/src/settings/system.rs` - the page, its questions, the Access warning and 7 tests
- `apps/sucrose-portal/src/settings/{mod,rows}.rs` - the tab, the mode for the page, the rows table entry and its draw test
- `apps/sucrose-portal/src/{app,header,main,i18n}.rs` - the page entity, its events, the tab, the argument, the required keys
- `apps/sucrose/src/portal_link.rs`, `crates/sucrose-ipc/src/portal.rs` - `SystemSetting` and `PortalPage::System`
- `xtask/src/localize.rs`, `apps/sucrose-portal/locales/*` - prefix, reworded keys, new keys
- `docs/FEATURES.md` - the settings-pages row and the log and clear rows

## Decisions Made

See key-decisions. The question of Clear Library keeps the UI-SPEC sentences but draws the count as its own line ("Themes in your library: {count}", the label-plus-number key the UI-SPEC names) after the body, so the body no longer has the count in the middle of its text.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The page-to-argument mapping is in `portal_link.rs`, not `service.rs`**
- **Found during:** Task 1
- **Issue:** the plan says `service.rs` `open_portal` maps the page; the mapping is `portal_link::portal_args`.
- **Fix:** `PortalPage::System` to `SystemSetting` there, with its test line.
- **Files modified:** apps/sucrose/src/portal_link.rs (not in files_modified)
- **Commit:** b434a3df

**2. [Rule 2 - Missing critical] Texts the plan's key list did not name**
- **Issue:** the page needs the thing names of the size hint (`Size.Log`, `Size.Cache`, `Size.Store`, `Size.Library`), a Clear Logs toast (`Done.Logs`, the UI-SPEC lists none for it) and the failure reasons (`Failed.Access`, `Failed.Busy`, `Failed.Other`).
- **Fix:** added under `Portal.SystemSettingPage.`, all in `sucrose.en.yml`, `REQUIRED_KEYS` and `AWAITING_TRANSLATION`.
- **Commit:** b434a3df

**3. AWAITING_TRANSLATION** (orchestrator note 15): `xtask/src/localize.rs` gained the prefix `Portal.SystemSettingPage.` in the awaiting list; `cargo xtask localize --check` still reports the missing translations.

**4. The ten reworded keys include Back Up Settings, Restore Settings and Reset Settings** (the plan lists them, though their buttons are 05-70's): they are defined and required now and unused until 05-70.

**5. Tests live where their subject is:** `system_tab_sits_between_wallpaper_and_other_and_system_setting_opens_it` and `settings_system_page_is_asked_for_like_the_others` in `settings/mod.rs`; `rtl_system_page_mirrors` was written with the page and is in Task 1's commit; the `main.rs` test `general_and_system_setting_both_open_general` was renamed `general_setting_opens_general_and_system_setting_opens_the_system_page` (its meaning changed).

**Total deviations:** 2 auto-fixed (Rule 3, Rule 2) plus 3 notes. **Impact:** none on scope.

## Issues Encountered

- A toast stack holds at most 3 (`toast::MAX_TOASTS`), so the toast test checks the texts and the cap, not a count of five.
- In the capture run `taskkill` found no `sucrose.exe` afterwards: the service the Portal started had already gone; `tasklist` showed no Sucrose process before or after.

## Verification

Ran: the seven Task 1 tests and the seven Task 2 tests plus `round_d_system_page_round_trip` (each shows its `... ok` line); the new Portal tests looped 60 times (0 failures); `cargo test -p sucrose-portal --no-fail-fast` 877 passed, 0 failed (this includes both tooltip tests, the i18n tests and the rows tests); `cargo test -p sucrose-ipc -p xtask -p sucrose --lib --bins` 1430 passed, 0 failed (the localize tests with `AWAITING_TRANSLATION`); `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo xtask ci` exit 0: 87 binaries, 3870 passed, 0 failed, 139 ignored (3859 before; +11). The debug Portal with `--no-focus SystemSetting` on a scratch data folder drew the System page (read the capture of its own window: tab, three rows, buttons, hints) and the Service log held `system sizes measured` 6 times.

Only read, not run: the native save dialog (a GPUI test window answers the prompt), a real Clear Library, Clear Cache or Clear Logs from the page against a real service (the service side is 05-68's tests), the page in Arabic or Hebrew on screen and the +40 % pseudo-locale, non-Windows targets (no cfg arm was added).

## Names later plans rely on

- `settings::system::{SystemPage::{new(link, cx), set_connected, load(cx), rebuild_labels, set_shown(bool, cx), on_sizes(SystemSizesView, cx), on_result(&SystemResultView, window, cx)}, Action, SIZES_EVERY, KEYS (cfg(test))}`; `SystemPage` is the field `system` of `PortalApp`. `on_result` ignores the Backup, Restore and Reset answers: 05-70 extends `Action` and the match there.
- `SettingsTab::System`, `PortalPage::System`, the argument `SystemSetting`.
- Test-window marks: `system-log-bundle`, `system-log-clear`, `system-cache-clear`, `system-store-clear`, `system-library-clear` (the tooltip box of a disabled clear adds `-box`), their questions `system-<log|cache|store|library>-confirm|keep`, `system-access-choose`, hints `hint:<row title key>` and `hint-skeleton:<row title key>`.
- Keys: `Portal.SystemSettingPage.{Size, Size.Log, Size.Cache, Size.Store, Size.Library, Working, NothingToClear, BundleHint, LogTemporary.Confirm.*, CacheTemporary.Confirm.*, StoreTemporary.Confirm.*, LibraryTemporary.Confirm.*, ClearLibrary.Count, Done.Bundle, Done.Logs, Done.Cache, Done.Store, Done.Library, Failed, Failed.Access, Failed.Busy, Failed.Other}` and the ten reworded keys (05-70 uses `SettingBackup.Export`, `SettingBackup.Import`, `SettingReset.Start`).
- Tests: the fourteen named in the two verify commands plus `round_d_system_page_round_trip`.

## Known Stubs

None.

## Threat Flags

None: T-05-145 (no request before the action's own button; Keep, Escape and an unaimed Enter send nothing; tested for the three clears and the log row) and T-05-146 (size requests only while the page is shown and connected; tested) are mitigated as written.

## Notes for the maintainer and later plans

- Clear Logs (05-60): the question says "Logs of the current run are kept". The keep list is taken when the request is accepted, after the person confirmed, and the daily file names are UTC, so the text holds except for a process that starts, or a UTC midnight that passes, between the accept and the deletion. Nothing in this plan breaks it; recorded as 05-60's executor noted.
- On the fresh scratch data of the check, Clear Logs was off: every log file there belonged to a running process, so its clearable size was 0 (the intended meaning of "Nothing to clear.").

## Next Phase Readiness

05-70 adds the Backup Settings and Reset Settings rows (and the restore menu) to this page, extends `Action` and `on_result`, and moves `CURRENT_ROUND` only when the last Round D row lands. This plan marks nothing: SVC-07, SVC-08 and UI-04 are for 05-75 (UI-04 completes in Round E).

## Self-Check: PASSED

- Created file found: apps/sucrose-portal/src/settings/system.rs
- Commits found in HEAD: b434a3df, 5ac78f79
