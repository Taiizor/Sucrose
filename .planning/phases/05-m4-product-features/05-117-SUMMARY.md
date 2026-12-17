---
phase: 05-m4-product-features
plan: 117
subsystem: lock-screen
tags: [lock-screen, portal, dialog, localization, xtask, gpui, desk-10]
requires:
  - phase: 05-m4-product-features
    provides: "05-115 protocol 19 (GetLockScreen, ApplyLockScreen, LockScreen, LockScreenProgress, LockScreenApplied) and 05-116 LockModeView and previous_picture_kept"
provides:
  - "The Lock Screen card menu item and the Lock Screen dialog with every E14 state"
  - "xtask/data/lock-screen-native.yml: the 16 legacy lock screen texts of 25 languages from the pinned branch commit, read by cargo xtask localize without git"
  - "The 15 Portal.ThemeLockScreen Rust-only keys and the legacy keys in the Portal locale files and REQUIRED_KEYS"
affects: [05-118, 05-119, 05-120, 05-121, 05-122]
actuals:
  tokens: 70000
  tasks: 2
  commits: 4
tech-stack:
  added: []
  patterns: ["a committed extraction of an unmerged branch as one more localize source (opt-in flag, ignored equality test)", "a modal dialog entity whose open_dialog builder reads the entity's busy flag each frame"]
key-files:
  created:
    - apps/sucrose-portal/src/dialogs/lock_screen.rs
    - xtask/data/lock-screen-native.yml
  modified:
    - xtask/src/localize.rs
    - xtask/src/main.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/locales/legacy.*.yml
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/src/library/menu.rs
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/dialogs/mod.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/settings/row.rs
    - docs/FEATURES.md
key-decisions:
  - "The item is offered while the Portal has no answer yet by this computer's own capabilities (lock_screen_live or lock_screen_picture); once the service answered, its LiveSupportView decides (Unsupported hides the item)"
  - "The Portal sends GetLockScreen after every first Welcome (a read) so the menu knows the current medium before any dialog is opened"
  - "LockApplyOutcome::Busy is shown as the Failed line (nothing was changed here either); an Applied or progress event that arrives while this dialog is idle belongs to another Portal and is ignored"
  - "Apply is disabled before asking only when the theme names no medium file at all (empty Source, no disk read on the UI thread) or after the service answered MediumMissing; Sync with Desktop and Enable off lift it"
  - "PreviousUnknown shows only in picture mode on the current medium; TurnOff only in live mode when Enable goes on to off (turning a picture off asks Windows for nothing)"
requirements-completed: []
plan_head_before: b3240c7367d2fdeae364f3e32009231a38b79e89
plan_head_after: 3942ca8722f9b5726541137a469087d16556a4ba
commits: 3
duration: 40min
completed: 2026-12-17
status: complete
---

# Phase 5 Plan 117: The Lock Screen card item and dialog Summary

**A Video or GIF card now offers Lock Screen after Use, and its 560 px dialog (identity card, Enable, Fit Mode, Mute Audio, Sync with Desktop, permission note, Apply to Lock Screen) shows what the service says and sends one ApplyLockScreen with Waiting, Applying, refused, failed, missing-file, still-image-only and RTL states; the 16 legacy texts of 25 languages come from the pinned branch commit through a committed file that needs no git.**

## Performance

- **Duration:** about 40 min
- **Tasks:** 2 (Task 1 tracer, Task 2 tdd)
- **Files modified:** 37 (2 new; 25 of them generated legacy locale files)

## Accomplishments

- xtask localize: `--extract-branch-strings` (opt-in; `git show` of `LOCK_SCREEN_REV` 112de37f5c4ff9223be199a4b6e7a9f5f23ab683, nothing checked out) writes `xtask/data/lock-screen-native.yml` (25 sections of 16 keys); the portal target reads it as one more source (`Target::branch`), so `cargo xtask localize`, `--check` and the locale tests run on a checkout without the branch (proved with `GIT_DIR` pointing nowhere). `Portal.ThemeLockScreen.` is a Portal prefix, `Portal.ThemeLockScreen.Save` a `REPLACED_KEYS` entry. Each `legacy.<xx>.yml` gained 15 keys (843 keys now).
- Locale files: the 15 Rust-only English keys (Save as "Apply to Lock Screen", Permission, TurnOff, Waiting, Applying, Applied, Refused, Failed, MediaMissing, SyncManual, Unsupported, PictureTitle, PictureDesc, Checking, PreviousUnknown) in `sucrose.en.yml` and `REQUIRED_KEYS`, plus the 13 legacy dialog keys and `MenuLockScreen`; the test-only `AWAITING_TRANSLATION` filter lists exactly the 15 whole keys (05-120 removes it). No English was added to the 24 Rust-only language files.
- Card menu: `MenuActions::lock: Option<LockItem>` (`selected`, `connected`, `on_open`); the item (icon `Lock`) stands between Use and Customize for Video and Gif themes, reads "Lock Screen (Selected)" when the view's theme is the card's theme and the mode is Live or Picture, is hidden when the view says `Unsupported`, and is disabled with the not-connected tooltip of Use ("Use (Unavailable)") while the service is away.
- Dialog (`dialogs::lock_screen`): `LockScreenDialog`, `LockTheme`, `open_lock_screen`, `rows_for`, `notes_for`. It sends `GetLockScreen` when it opens, shows the identity card (112 x 72 thumbnail, title on one line with tooltip, description on two lines, `Image` or `Video` icon), four rows through `SettingRow` (which gained an optional 16 px start `icon`) with Fit, Mute and Sync disabled while Enable is off, the notes (Checking, TurnOff, PreviousUnknown) and the permission note always last, and the footer through `footer()` (Close, then the primary). Apply sends one `ApplyLockScreen`; while it runs the primary shows a Spinner and Escape, Close and a click outside are ignored. Refused, Failed (and Busy) keep the dialog open with their line and put the controls back at the service's view; MediumMissing shows its line with Apply disabled; Applied shows the info toast and closes. StillImageOnly shows the Info alert, the picture wording and no Mute row.
- App and library: `app.rs` sends `GetLockScreen` after the first Welcome and hands the three events to the library, which keeps the last `LockScreenView` for the menu and forwards to an open dialog (`set_lock_screen`, `on_lock_progress`, `on_lock_applied`; the dialog follows `set_connected`).

## Task Commits

1. **Task 1 (tracer): the item opens the dialog and Apply sends the choice** - `27684d7a` (feat). The tracer verify was run end to end (see below) before Task 2.
2. **Task 2 (tdd): every dialog state**
   - tests - `f29dce42` (test): see the TDD note, the states were already built in the tracer commit.
3. **Docs** - `3942ca87` (docs): the lock screen and library card rows of `docs/FEATURES.md`.

**Plan metadata:** the SUMMARY commit follows this file.

## TDD Gate Compliance (Task 2)

Honest record: there is no RED commit with failing tests. The tracer commit already carried the whole dialog (stages, outcomes, notes, alert, RTL), because the app routing of the three events needed those methods and clippy -D warnings forbids unused ones, so the nine tests were green the first time they ran (`target/vlog/117-2-red.log`: 12 passed, 0 failed). To show that they bite, the dialog was mutated once and restored (Escape always allowed, the Mute row always drawn, the turn-off note without the Enable check): 3 tests FAILED on their planned assertions (`turning_enable_off_on_the_current_medium_shows_the_turn_off_note`, `the_still_only_state_shows_the_alert_the_picture_wording_and_no_mute_row`, `apply_shows_waiting_then_applying_and_ignores_escape`; `target/vlog/117-2-mutation.log`). The cargo output is not a format of `check tdd-red-evidence`, so the classifier was not run. The nine test lines of the verify (all `... ok`, `target/vlog/117-2.log`):

- `dialogs::lock_screen::tests::apply_shows_waiting_then_applying_and_ignores_escape ... ok`
- `dialogs::lock_screen::tests::refused_failed_and_medium_missing_keep_the_dialog_open_with_their_line ... ok`
- `dialogs::lock_screen::tests::applied_shows_the_toast_and_closes ... ok`
- `dialogs::lock_screen::tests::the_still_only_state_shows_the_alert_the_picture_wording_and_no_mute_row ... ok`
- `dialogs::lock_screen::tests::the_not_checked_state_shows_its_note ... ok`
- `dialogs::lock_screen::tests::turning_enable_off_on_the_current_medium_shows_the_turn_off_note ... ok`
- `dialogs::lock_screen::tests::an_unknown_previous_picture_shows_its_note_in_picture_mode ... ok`
- `dialogs::lock_screen::tests::the_dialog_mirrors_in_arabic ... ok`
- `dialogs::lock_screen::tests::long_fit_options_truncate_with_a_tooltip ... ok`

Extra tests beyond the plan's names: `a_theme_without_a_medium_file_disables_apply_with_its_line`, `the_lock_screen_item_is_disabled_while_the_service_is_away`, `choosing_the_lock_screen_item_opens_the_dialog_and_asks_the_service`, `localize::tests::a_branch_file_round_trips_through_its_text`.

## Decisions Made

See key-decisions. No new `docs/DECISIONS.md` entry (D-070 was not taken).

## Deviations from Plan

**1. [Plan reading] The Task 2 tests were not RED** (see TDD Gate Compliance): the dialog's states were built in Task 1, because the routing of the events in `app.rs` (a Task 1 requirement) needs `on_view`, `on_progress` and `on_applied` and the lints forbid stubs that nothing reads.

**2. [Rule 2 - missing] `SettingRow` gained an optional `icon`** (file not in the plan's list): the UI-SPEC rows have a 16 px start icon and the settings pages' row had none.

**3. [Rule 2 - correctness] `GetLockScreen` is sent after the first Welcome** so the menu can hide the item and mark the current medium before any dialog is open; a read only.

**4. [Plan reading] Busy** is shown as the Failed line; no key was planned for it (note 15 forbids a 16th key).

**Total deviations:** 4 minor, no scope creep.

## Issues Encountered

- `cargo xtask ci` stopped at the known load-sensitive `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` (apps/sucrose/tests/portal.rs, 1.5 s bound); it passed alone, and `cargo test --workspace --no-fail-fast -j 4` then passed. fmt and clippy of that ci run were clean (the ci log shows both before the test stage).

## What was run and what was only read

Run: `cargo xtask localize --extract-branch-strings` once (git show of the pinned commit, read only) and `cargo xtask localize --target portal`; `cargo test -p xtask -- localize::tests` (37 ok) also with `GIT_DIR` pointing nowhere; the ignored `the_committed_branch_file_equals_the_pinned_commit` (ok); `cargo test -p sucrose-portal` (931 passed) incl. the two tooltip tests, the 12 dialog and 5 new menu tests (looped 15 times with the whole menu module, no failure); clippy `-D warnings` of sucrose-portal and xtask and, through `cargo xtask ci`, of the workspace; `cargo test --workspace --no-fail-fast -j 4`: 4435 passed, 0 failed, 144 ignored (one more ignored than before: the branch equality test). `git diff HEAD -- src` is empty. Only read, never run: no real service received an Apply (the dialog is tested over a recording link and fed views), no Portal was started and no window of the desktop was captured, no elevated step, registry or lock screen picture was touched. The Linux and macOS arms were not compiled here (the new code is OS neutral; CI covers them).

## Names later plans rely on

- xtask: `localize::{LOCK_SCREEN_REV, BRANCH_FILE, Target::branch, render_branch_file, parse_branch_file, branch_texts_from_git}`, flag `--extract-branch-strings`, test-only `AWAITING_TRANSLATION` and `is_awaiting_translation` (05-120 removes both and `an_awaited_translation_is_told_from_any_other_problem`).
- Portal: `dialogs::lock_screen::{LockScreenDialog, LockTheme, Rows, Note, rows_for, notes_for, open_lock_screen}`, `LockScreenDialog::{on_view, on_progress, on_applied, set_connected, apply, busy, can_apply}`; `library::menu::{LockItem, MenuActions::lock}`; `LibraryView::{set_lock_screen, on_lock_progress, on_lock_applied}`; `SettingRow::icon`.
- Keys: the 15 `Portal.ThemeLockScreen.*` Rust-only keys listed above (05-119 and 05-120 translate them); legacy keys `Title, Close, EnableTitle, EnableDesc, FitTitle, FitDesc, Fit.{Cover,Fill,Fit,Center}, MuteTitle, MuteDesc, MatchDesktopTitle` and `Portal.LibraryCard.MenuLockScreen` (`MatchDesktopDesc` is generated but unused: SyncManual replaces it).
- Test selectors (05-118/05-122 captures): `lock-identity`, `lock-thumbnail`, `lock-row-{enable,fit,mute,sync}`, `lock-switch-{enable,mute,sync}`, `lock-fit`, `lock-apply`, `lock-close`, `lock-status`, `lock-problem`, `lock-missing`, `lock-alert`, `lock-note-{checking,turn-off,previous-unknown,permission}`, menu item `library-menu-lock-<card>`.
- Tests by exact name: the 12 `dialogs::lock_screen::tests::*`, `library::menu::tests::{the_lock_screen_item_stands_after_use_for_video_and_gif_themes_only, the_lock_screen_item_reads_selected_for_the_current_medium, the_lock_screen_item_is_hidden_where_the_platform_reports_unsupported, the_lock_screen_item_is_disabled_while_the_service_is_away, choosing_the_lock_screen_item_opens_the_dialog_and_asks_the_service}`, `localize::tests::{the_lock_screen_keys_come_from_the_committed_branch_file, a_branch_file_round_trips_through_its_text, the_committed_branch_file_equals_the_pinned_commit (ignored), an_awaited_translation_is_told_from_any_other_problem}`.

## Known Stubs

None. The 24 Rust-only language files lack the 15 new keys on purpose (the app falls back to English until 05-119 and 05-120; the filter above passes exactly those "is missing" lines).

## Threat Flags

None beyond the plan's register: T-05-328 (the permission note is always shown; the prompt is Windows' own), T-05-329 (the commit is pinned by its full hash, the strings are committed and the ignored test compares them with the commit), T-05-SC (`Cargo.lock` has no diff).

## Next Phase Readiness

05-118 can build on the dialog and the item; 05-119 and 05-120 translate the 15 keys and 05-120 removes `AWAITING_TRANSLATION`. No capture of the dialog was made (no Portal was started; a capture needs a service that never receives an Apply, note 19).

## Self-Check: PASSED
