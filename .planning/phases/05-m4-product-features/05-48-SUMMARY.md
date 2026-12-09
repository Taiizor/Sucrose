---
phase: 05-m4-product-features
plan: 48
subsystem: theme-share
tags: [theme-export, zip, premium-block, save-dialog, ipc, gpui-dialog]

requires:
  - phase: 05-m4-product-features
    provides: "05-40: archive::compress_theme and validate_archive; 05-39: the theme worker, the card menu, the Review header; 05-47: SaveTheme and the Edit Theme item; 05-46: KnownFolders in the Portal"
provides:
  - "sucrose_core::author::{file_name_for, PREMIUM_FILE}: the legacy Clean.FileName and the premium mark's file name"
  - "IPC (append-only, protocol 16): PortalRequest::ExportTheme { folder, destination }, PortalEvent::ExportResult { folder, outcome: ExportOutcome }"
  - "theme_ops::{export, ThemeWorker::export}: the premium block, the destination checks and compress_theme through .part and a rename"
  - "dialogs::review::{open_share, ShareView, open_export_blocked, export_file_name, export_start_folder}: the Theme Sharing dialog (export section) and the legacy Export Warning"
  - "The Share Theme item of the card menu (Share2, between Show in Folder and Edit Theme)"
affects: [05-49, 05-52, 05-53, 05-54]

actuals:
  tokens: 33000
  tasks: 2
  commits: 3
plan_head_before: 3dcaffc8a3afcc7bd7e8ea76c940eaf039de87b1
plan_head_after: 7548e69f098bbf8f20fd934b2721271125f440d8

tech-stack:
  added: []
  patterns:
    - "A native save dialog is asked for through cx.prompt_for_new_path inside a spawned task; the test platform queues it and a test answers it, so no OS dialog opens"
    - "A request the Portal sends from a dialog is routed back by folder: the library keeps the pending exports and the weak handle of the open dialog, as it does for deletes"

key-files:
  created: []
  modified:
    - crates/sucrose-core/src/author.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/theme_ops.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/themes.rs
    - apps/sucrose-portal/src/dialogs/review.rs
    - apps/sucrose-portal/src/library/menu.rs
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/assets.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/locales/legacy.*.yml
    - xtask/src/localize.rs
    - docs/FEATURES.md
    - docs/GPUI.md

key-decisions:
  - "The export works on the service's theme worker and writes only through <destination>.part and a rename; the destination is never logged"
  - "The save dialog's suggested name is the title the Portal shows (its own language), cleaned by the legacy Clean.FileName rules"
  - "The premium mark is looked for off the UI thread; the service refuses a premium theme again"

requirements-completed: []

duration: 22min
completed: 2026-12-09
status: complete
---

# Phase 05 Plan 48: Export a theme from its card Summary

**Share Theme opens Theme Sharing with an Export Theme section: the premium block, the save dialog in the Desktop folder with the clean title, and a service-side export that writes the legacy archive layout through a `.part` file and a rename.**

## Performance

- **Duration:** 22 min
- **Started:** 2026-12-09T01:48:00Z
- **Completed:** 2026-12-09T02:11:00Z
- **Tasks:** 2
- **Files modified:** 40 (15 outside the 25 generated `legacy.*.yml`)

## Accomplishments

- `PortalRequest::ExportTheme` and `PortalEvent::ExportResult` (`ExportOutcome::{Exported { path }, Premium, Failed}`) are appended under protocol 16 with a postcard round trip, a wire-index case and a frame-size test.
- `theme_ops::export` refuses a name that is not a library folder, a link, a premium theme (`Premium`), a destination that is not absolute, is over 4096 bytes, is a folder, whose folder is missing or that lies inside the theme's own folder; otherwise it writes `archive::compress_theme` (files at the archive root, deflate level 9, links skipped) through `<destination>.part` and a rename. The log line is `theme exported folder= bytes=` (bytes of the written archive).
- The Theme Sharing dialog (560 px): the Review header (96 x 60 thumbnail, one-line title and description with tooltips) and the Export Theme section; the legacy Export Warning for a premium theme; the save dialog in the Desktop folder; the `ExportDone` and `ExportFailed` toasts; the button stays disabled while the person chooses and until the service answers (also freed when the connection drops).
- Share Theme (`Share2`) sits between Show in Folder and Edit Theme; the Round C card menu is complete except the Round D cycle items.
- A Rust round trip: an exported theme passes `validate_archive`, extracts to the same tree, and a second service imports it with the same file names and sizes.

## Task Commits

1. **Task 1: a theme is exported from its card** - `591976f4` (feat; it also holds the Task 2 strings, i18n keys, locale import and the two Task 2 tests, because the dialog and its tests need the texts)
2. **Task 2: docs** - `9d4066d8` (docs: the FEATURES Export row and card menu, the GPUI lesson)
3. **Review of my own test** - `7548e69f` (fix: a Windows-only path spelling in a test, see Deviations)

## Deviations from Plan

**1. [Rule 2 - Missing critical functionality] One more Portal key, `Portal.ThemeShare.ExportBody`**
- **Found during:** Task 1
- **Issue:** The UI-SPEC layout needs "one line of text" in the Export section; the String Inventory has no text for it and the legacy dialog had none (icon buttons only).
- **Fix:** `Portal.ThemeShare.ExportBody` ("Save this theme as a .zip file that you can share or import into Sucrose again.") in `sucrose.en.yml`, `REQUIRED_KEYS` and covered by `AWAITING_TRANSLATION` through the `Portal.ThemeShare.` prefix. The maintainer may reword it; 05-52/05-53 translate it.

**2. [Rule 2] Extra refusals the plan did not list**
- The service and `theme_ops::export` also refuse a destination that is a folder, a destination inside the theme's own folder (the `.part` file would be swallowed into the archive), a destination folder that does not exist and a path over `MAX_PATH_TEXT`; the Portal frees the button and clears pending exports when the connection drops.

**3. [Plan text read as written, noted] Two more legacy keys are reworded**
- `Portal.ThemeShare.ThemeExport` ("Export" becomes "Export Theme") and `Portal.ThemeShare.ThemeExport.Premium.Close` ("Got It" becomes "Close") follow the UI-SPEC forced-generic rule; both are in `REPLACED_KEYS` and `sucrose.en.yml`, with `Portal.LibraryCard.MenuShare`.

**4. [Order of work] Task 2's strings and tests landed in the Task 1 commit** (as in 05-47); the Task 2 commit holds the docs.

**5. [Rule 1 - Bug in my own test] `7548e69f`**: `theme_ops_export_refuses_a_premium_theme_and_a_relative_path` spelled a missing folder with a backslash, which is a file name on Linux and macOS and would have let the export succeed in CI there. It now builds the path with `join`.

**Total deviations:** 2 missing critical (1 and 2), 1 bug in my own test, 2 recorded plan-text points. **Impact:** none on scope; no dependency, lock or protocol-version change.

## What was run and what was only read

- Ran and passed: `cargo test -p sucrose-core author_file_name_for`; `cargo test -p sucrose-ipc`; `cargo test -p sucrose theme_ops_export` (4 tests); `cargo test -p sucrose --test themes export_then_import -- --test-threads=1` (a real service, ran: the Windows service loop is supported); the four named Portal tests plus `share_*`, `rtl_share_dialog_mirrors`, the menu tests; the whole of `sucrose-portal`, `sucrose-core`, `sucrose-ipc`, `xtask` (including the tooltip source scans and the i18n tests); `cargo clippy --workspace --all-targets -- -D warnings`; `cargo fmt --all -- --check`; `cargo xtask ci` (exit 0, 3612 passed, 0 failed across the run's binaries, before the one-line test fix; the fixed test was rerun alone and clippy of `sucrose` rerun). `cargo xtask localize --check`: every missing key is a Round C key (checked against the keys of `sucrose.en.yml` at 524e44e4); no other problem; the legacy files are current.
- Not run: no app window was started and no picture was captured (the plan names none); the layout is checked by view tests (bounds in English, Arabic and Hebrew), not by eye. The code under non-Windows `cfg` is not compiled here (no such arm was added; the tests build paths with `join`). The FFI loop of note 4 does not apply (no new COM or shell call).
- Only read: the real save dialog of Windows was never opened (the test platform answers the prompt); `Windows save dialog with an empty start folder` is therefore untested: on an OS with no Desktop folder the prompt gets an empty path, which the gpui platform layers are expected to treat as no start folder.
- Not forced: `theme_ops_export_leaves_no_part_file_on_failure` proves that refused destinations leave nothing and that no `.part` file stays beside an export of a theme with an open file; a failure in the middle of writing (full disk) is covered by `compress_theme`'s own removal of its `.part` file (05-40), not by a deterministic failure here.

## Known Stubs

None.

## Issues Encountered

None beyond the deviations.

## Names later plans rely on

- Core: `sucrose_core::author::{file_name_for, PREMIUM_FILE}`.
- IPC (protocol stays 16): `PortalRequest::ExportTheme { folder, destination }`, `PortalEvent::ExportResult { folder, outcome }`, `ExportOutcome::{Exported { path }, Premium, Failed}`.
- Service: `theme_ops::{export, ThemeWorker::export}`, private `ThemeJob::Export`; the service arm of `ExportTheme` is next to `SaveTheme`. **05-49 (publish) adds its job beside it and the Publish in Store section to `ShareView`'s render; it can call `compress_theme` and `validate_archive` as 05-40 said.**
- Portal: `dialogs::review::{open_share, ShareView (set_exporting), open_export_blocked, export_file_name, export_start_folder}`, `LibraryView::{share_theme, export_theme, on_export_result}` and fields `share_dialog`, `exporting`, `MenuActions::on_share`. 05-49 extends `ShareView` and the dialog builder in `open_share`.
- Marks: `library-menu-share-{index}`, `share-title`, `share-description`, `share-thumbnail`, `share-export-section`, `share-export-text`, `share-export`, `share-premium-warning`.
- Keys: `Portal.LibraryCard.MenuShare` (reworded), `Portal.ThemeShare.{ThemeExport (reworded), ThemeExport.Premium.Close (reworded), ExportBody, ExportDone, ExportFailed}` and the legacy `Portal.ThemeShare.*` now imported (the publish lines are there for 05-49: `ThemePublish.*`, `Title`, `Close`).
- Icon `Share2` in `PageIcons`. Log line: `theme exported folder= bytes=`; refusals: `theme export refused`, `theme export failed`.
- Tests: `author_file_name_for_cleans_like_the_legacy_helper`; `export_messages_round_trip_and_keep_their_kinds`, `the_longest_export_request_fits_a_frame`; `theme_ops_export_writes_a_zip_with_files_at_the_root`, `theme_ops_export_refuses_a_premium_theme_and_a_relative_path`, `theme_ops_export_leaves_no_part_file_on_failure`, `theme_ops_export_runs_on_the_worker_in_order_with_the_other_jobs`; `themes_export_then_import_round_trips_through_the_service`; `library_menu_lists_share_between_show_in_folder_and_edit`, `share_export_result_toasts`, `share_export_without_a_connection_fails_at_once`, `share_export_names_the_file_after_the_clean_title_and_starts_in_the_desktop`, `share_export_opens_the_save_dialog_with_the_clean_title`, `share_export_of_a_premium_theme_shows_the_warning_and_sends_nothing`, `share_dialog_keeps_the_export_button_disabled_while_the_service_works`, `rtl_share_dialog_mirrors`, `share_every_text_resolves`.
- Changed, not renamed: `library_menu_lists_review_use_customize_and_show_in_folder_in_order` no longer lists "share" among the items without a placeholder; `library_menu_edit_sits_before_delete` allows two item steps between Show in Folder and Edit Theme.

## Threat Flags

None (the one new boundary, the export destination, is T-05-100 of the plan: absolute path, `.part` and rename, folder name checked).

## Next Phase Readiness

05-49 (publish) can add its section to `ShareView` and its job to the worker. THEM-05, FMT-04 and LIB-05 stay open by design (marked by 05-54 or Round D); this SUMMARY marks nothing.

## Self-Check: PASSED

- Files: `crates/sucrose-core/src/author.rs`, `apps/sucrose/src/theme_ops.rs`, `apps/sucrose-portal/src/dialogs/review.rs`, `docs/FEATURES.md` exist; `grep -c "ExportTheme {" crates/sucrose-ipc/src/portal.rs` and `grep -c "pub fn open_share" apps/sucrose-portal/src/dialogs/review.rs` are at least 1.
- Commits `591976f4`, `9d4066d8` and `7548e69f` are ancestors of HEAD.
- `git ls-files --eol` shows `i/lf w/lf` for the touched text files.
