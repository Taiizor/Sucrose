---
phase: 05-m4-product-features
plan: 70
subsystem: portal-system-page
tags: [system-page, backup, restore, reset, settings-event, consent, rows-table, gpui]
requires:
  - phase: 05-m4-product-features
    provides: "05-67: BackUpSettings, RestoreSettings, ResetSettings, PortalEvent::Settings, SystemFailureView::{Newer, Unusable}; 05-69: the System page, its questions and Working state"
provides:
  - "The System page's Backup Settings row (Back Up Settings through the save dialog, Restore Settings as a two-item menu with a file and a folder picker) and Reset Settings row, each destructive action behind its own question"
  - "PortalEvent::Settings loads every page from the new view as the Welcome does and asks or closes the data question"
  - "CURRENT_ROUND = Owner::RoundD with its pin test and the Round D registration test"
affects: [05-71, 05-72, 05-73, 05-74, 05-75]
requirements-completed: []
plan_head_before: b7d14de33f634c4ae47b963a1b80eb0b78667e2b
plan_head_after: 2bf1ead0191f081fed568fb984fae32c9e46f36d
actuals:
  tokens: 22800
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "The Welcome body is split into load_pages (every page, language) and apply_look_and_ask (theme, backdrop, background, consent), shared by the Welcome and the Settings event"
    - "A restore keeps the picked source in the page (restore) and sends it only from the question's own button"
key-files:
  created: []
  modified:
    - apps/sucrose-portal/src/settings/system.rs
    - apps/sucrose-portal/src/settings/rows.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/src/i18n.rs
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "The reason of an unusable backup is localized: the six fixed English sentences of apps/sucrose/src/backup.rs map to Portal.SystemSettingPage.Unusable.* keys, and a source-scan test fails when the service gets a sentence the page does not map"
  - "A Settings event reloads the library with update_settings (a rescan only when the location changed), so a new installation ID does not rescan; the Welcome still uses load"
  - "Back Up Settings opens the same Access warning as the log bundle when the destination cannot be written"
coverage:
  - id: D1
    description: "Back Up Settings saves through the save dialog, sends the chosen path, ignores a cancelled dialog and toasts where the backup went"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/system.rs#system_back_up_settings_saves_through_the_save_dialog"
        status: pass
    human_judgment: true
    rationale: "The native Windows save dialog was not opened (a GPUI test window answers the prompt); the 05-75 desktop step covers it with the maintainer"
  - id: D2
    description: "Restore Settings is a menu with a file picker and a folder picker; a picked backup asks first and only its own button sends the request"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/system.rs#system_restore_offers_a_zip_or_a_classic_folder_and_asks_first"
        status: pass
    human_judgment: true
    rationale: "The native file and folder pickers were not opened; 05-75 covers them with the maintainer"
  - id: D3
    description: "A refused backup shows the unusable-backup toast with its reason in the person's language"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/system.rs#system_an_unusable_backup_shows_its_reason"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/system.rs#system_every_unusable_sentence_of_the_service_has_its_own_reason"
        status: pass
    human_judgment: false
  - id: D4
    description: "Reset Settings asks first (naming Sucrose.json.bak) and only then sends ResetSettings"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/system.rs#system_reset_settings_asks_first_and_sends_the_reset"
        status: pass
    human_judgment: false
  - id: D5
    description: "PortalEvent::Settings reloads every page and opens, keeps or closes the data question by the new view's consent answer"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/app.rs#system_a_settings_event_reloads_every_page_and_asks_for_consent_again_when_unanswered"
        status: pass
    human_judgment: false
  - id: D6
    description: "Every Round D settings row exists and CURRENT_ROUND is Round D"
    requirement: UI-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/rows.rs#setting_rows_every_round_d_row_is_registered_by_its_page"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/rows.rs#setting_rows_only_the_rounds_up_to_the_current_one_are_required"
        status: pass
    human_judgment: false
  - id: D7
    description: "A backup without the Properties folder restores the settings only (UI-SPEC E3, proven in the service)"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose/src/backup.rs#backup::tests::a_backup_without_properties_restores_the_settings_only"
        status: pass
    human_judgment: false
duration: 17 min
completed: 2026-12-10
status: complete
---

# Phase 5 Plan 70: Back Up, Restore and Reset Settings on the System page Summary

**The System page now backs up through the save dialog, restores from a zip or a classic folder behind a question that names the backup, resets behind a question that names Sucrose.json.bak, and every Settings event reloads all pages and re-asks the data question when the new view has no answer; the settings rows table requires every Round D row.**

## Performance

- **Duration:** 17 min
- **Started:** 2026-12-10T12:20:00Z
- **Completed:** 2026-12-10T12:38:00Z
- **Tasks:** 2
- **Files modified:** 7

## Accomplishments

- `system.rs`: the Backup Settings row (Back Up Settings, then Restore Settings as a dropdown with From a Backup File (.zip) and From a Classic Backup Folder) and the Reset Settings row. The save dialog offers `Sucrose-Backup-yyyyMMdd.zip`. A picked path asks "Restore these settings?" naming the file or folder (destructive style, focus on Keep Current Settings, an unaimed Enter keeps); only the question's own button sends `RestoreSettings`. Reset asks "Reset all settings?" first, without waiting for a size.
- Results: toasts "The backup was saved to {path}.", "Settings restored.", "Settings reset."; a refused backup gives "This backup can't be used: {reason}. Choose another backup." with one of six localized reasons.
- `app.rs`: the Welcome body is now `load_pages` plus `apply_look_and_ask`; `PortalEvent::Settings` runs both, closes an open consent window when the new view has an answer, and opens it when the view has none (D-42, after a reset or a classic restore).
- `rows.rs`: `CURRENT_ROUND` is `Owner::RoundD`; the new test lists the Round D keys of the System and Other pages and checks them against the table and the page `KEYS`.
- Docs: FEATURES (settings pages row, the backup row, the Round D sentence) and ARCHITECTURE (system worker and System page paragraph).

## Task Commits

1. **Task 1: Restore asks, restores and every page shows the restored settings (tracer)** - `8a566546` (feat)
2. **Task 2: CURRENT_ROUND moves to Round D; FEATURES and ARCHITECTURE** - `2bf1ead0` (feat)

**Plan metadata:** the commit that carries this SUMMARY (docs: complete plan).

## Decisions Made

See key-decisions. The create-log-bundle toast question of the orchestrator: 05-69's `on_result` already shows "The log bundle was saved to {path}." for every Create Log Bundle result, whatever started it (tray, banner or page), so the toast is covered; no change was needed here.

## Deviations from Plan

**1. [Rule 2 - Missing critical] Texts and mapping the plan's key list did not name**
- **Issue:** the plan names `Unusable` only; the refusal reason has to be localized, and the service sends English sentences.
- **Fix:** keys `Portal.SystemSettingPage.Unusable.{Newer, Entry, Archive, Settings, Folder, Other}` and `unusable_reason`, plus a test that scans `apps/sucrose/src/backup.rs` so a new service sentence cannot silently show the general reason.
- **Commit:** 8a566546

**2. [Rule 2 - Missing critical] Back Up Settings opens the Access warning**
- **Issue:** a backup written to a folder the person cannot write answered `Failed(Access)`, which would have been a plain toast.
- **Fix:** the Access warning of the log bundle now takes the action and asks for another place for either.
- **Commit:** 8a566546

**3. [Rule 1 - Bug avoided] A Settings event no longer rescans the library for a new installation ID**
- **Issue:** a full `library.load` on every Settings event would rescan when only the installation ID changed.
- **Fix:** `load_pages(.., first = false, ..)` uses `update_settings`, which reloads only when the location changed.
- **Commit:** 8a566546

**4. Test locations (orchestrator note on tests living where their subject is):** the Settings-event test is in `app.rs`; `setting_rows_a_page_without_built_rows_is_not_shown` was updated in Task 1's commit (6 registered rows) and again in Task 2's (all six built). `AWAITING_TRANSLATION` already held the prefix `Portal.SystemSettingPage.` (05-69), so `xtask/src/localize.rs` was not touched.

**Total deviations:** 3 auto-fixed (2 Rule 2, 1 Rule 1) plus 1 note. **Impact:** none on scope.

## Issues Encountered

- `service::tests::the_cycling_input_comes_from_the_library_and_the_monitors_and_is_kept_until_the_library_changes` (apps/sucrose/src/service.rs, not touched by this plan) failed once in `cargo xtask ci` and 2 of 5 alone reruns, and passed in the following full workspace run. It adds a third theme folder and expects the cycling cache to see it; the failure shows the cache did not (probably a directory modified-time that did not change within the filesystem's resolution). Out of scope; logged in `deferred-items.md` of the phase directory.

## Verification

Ran: the five Task 1 tests and `backup::tests::a_backup_without_properties_restores_the_settings_only` (each shows its `... ok` line); the five Task 2 tests (each `... ok`, CURRENT_ROUND pin and both doc sentences found); the `system_*` tests looped 60 times (0 failures); `cargo test -p sucrose-portal --no-fail-fast` 884 passed, 0 failed (this includes the tooltip scan tests, the i18n tests and the rows tests); `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace --no-fail-fast` 3878 passed, 0 failed, 139 ignored, 87 binaries (a first `cargo xtask ci` run stopped on the flaky service test above, which passed in the full run). `git ls-files --eol` shows `i/lf w/lf` for every touched text file.

Only read, not run: the native save dialog and the native file and folder pickers (GPUI test windows answer the prompts), a restore, backup or reset against a real service from this page (the service side is 05-67's tests), the page in Arabic or Hebrew with the new rows beyond the RTL button-order test, non-Windows targets (no `cfg` arm was added), and the Portal was not started on screen in this plan.

## Names later plans rely on

- `settings::system::{Action::{Backup, Restore, Reset}, SystemPage::{pick_backup, backup_picked, save_path_chosen, choose_save_path, restore_menu}, BackupKind, backup_file_name, backup_name, unusable_reason, restore_question}`; the page field `restore: Option<RestoreSourceView>`.
- `PortalApp::{load_pages(settings, runtime, first, window, cx), apply_look_and_ask(window, cx)}`.
- Test-window marks: `system-backup`, `system-restore` (the wrapper of the menu button), `system-restore-zip`, `system-restore-folder`, `system-restore-confirm`/`-keep`, `system-reset`, `system-reset-confirm`/`-keep`.
- Keys: `Portal.SystemSettingPage.{BackupHint, RestoreFrom.Zip, RestoreFrom.Folder, Restore.Confirm.Title, Restore.Confirm.Body, Restore.Keep, Reset.Confirm.Title, Reset.Confirm.Body, Reset.Keep, Unusable, Unusable.{Newer, Entry, Archive, Settings, Folder, Other}, Done.Backup, Done.Restore, Done.Reset}` (the `Portal.SystemSettingPage.` prefix is already in `AWAITING_TRANSLATION`).
- Tests: `system_back_up_settings_saves_through_the_save_dialog`, `system_the_backup_is_offered_as_sucrose_backup_with_the_date`, `system_restore_offers_a_zip_or_a_classic_folder_and_asks_first`, `system_an_unusable_backup_shows_its_reason`, `system_every_unusable_sentence_of_the_service_has_its_own_reason`, `system_reset_settings_asks_first_and_sends_the_reset`, `system_a_settings_event_reloads_every_page_and_asks_for_consent_again_when_unanswered`, `setting_rows_every_round_d_row_is_registered_by_its_page`.

## Known Stubs

None.

## Threat Flags

None. T-05-147 is mitigated as written: Restore and Reset send nothing until their own button of the question (Keep, Escape and an unaimed Enter tested for both); the picked path and the backup name are never logged.

## Next Phase Readiness

The Round D rows of the settings table all exist. 05-71..05-74 translate the new keys; 05-75 marks SVC-08 (and the other Round D requirements) from these tests and its own run; UI-04 stays partial until Round E.

## Self-Check: PASSED

- Modified files found: apps/sucrose-portal/src/settings/system.rs, rows.rs, app.rs
- Commits found in HEAD: 8a566546, 2bf1ead0
