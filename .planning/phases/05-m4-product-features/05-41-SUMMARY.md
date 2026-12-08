---
phase: 05-m4-product-features
plan: 41
subsystem: portal-theme-import-dialog
tags: [import, theme-import-dialog, file-picker, compatibility-type, dotnet-fixtures, gpui]

requires:
  - phase: 05-m4-product-features
    provides: "05-40: sucrose_core::archive, PortalRequest::ImportThemes, PortalEvent::ImportRow and ImportDone, ImportOutcome, MAX_IMPORT_FILES (protocol 16)"
provides:
  - "The Import Theme item of the more menu (Library page only, disabled with a tooltip while the service is not connected) and the native multi-file picker"
  - "dialogs::import: open_import, pick_and_import, split_requests, ImportDialog, on_row, on_done, on_disconnected: the Theme Import dialog"
  - "The 53 CompatibilityType texts with Access and UnforeseenConsequences reworded (REPLACED_KEYS)"
  - "Two archives written by the .NET writer and the test that proves they pass, extract and are library themes"
affects: [05-50, 05-52, 05-53, 05-54]

actuals:
  tokens: 18200
  tasks: 2
  commits: 2

tech-stack:
  added: []
  patterns:
    - "A dialog fed by service events keeps the open requests in a queue and turns the row number of the request that is answered into its place in one list"
    - "A menu item drawn as an element so its tooltip can carry the reason it is disabled (as the library card menu does)"

key-files:
  created:
    - apps/sucrose-portal/src/dialogs/import.rs
    - crates/sucrose-core/tests/archive_csharp.rs
    - crates/sucrose-core/tests/fixtures/archive-csharp/showcase-sliding-clock.zip
    - crates/sucrose-core/tests/fixtures/archive-csharp/store-smallest.zip
    - crates/sucrose-core/tests/fixtures/archive-csharp/README.md
  modified:
    - apps/sucrose-portal/src/header.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/dialogs/mod.rs
    - apps/sucrose-portal/src/assets.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/locales/legacy.*.yml
    - xtask/src/localize.rs
    - docs/FEATURES.md

key-decisions:
  - "The picker takes no file filter (GPUI); a wrong file gets its Extension row from the service. PickerFilter is not added as a key"
  - "Reason Descriptions list the refused codes only (as the legacy Types list did), once each, in the order of their first row; Pass is not listed"
  - "A lost service connection ends the dialog's wait (Close works again) instead of leaving Close disabled for good"
  - "A pick is split by count (100) and by the encoded size of the request (the sum of the path lengths against one 64 KiB frame); a path that does not fit a frame alone is left out and logged"

patterns-established:
  - "The test seam for a native picker is simulate_path_prompt_response; the dialog's entry point open_import takes the paths, so a drop (05-50) calls it too"

requirements-completed: []

duration: 20 min
completed: 2026-12-09
status: complete
plan_head_before: accca90b582c9a83d8ae142d427918a8bc5901da
plan_head_after: 9c326ead09258af0df5212f93001646337f5c690
coverage:
  - id: D1
    description: "Import Theme in the more menu of the Library page only; disabled with the disconnected tooltip while the service is not connected; the picker (several files, title Select Theme Files) sends ImportThemes in requests of at most 100 paths in the order picked; a cancelled picker does nothing"
    requirement: THEM-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/header.rs#import_menu_item_is_on_the_library_page_only_and_disabled_while_disconnected"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/header.rs#import_menu_item_opens_the_picker_and_sends_the_picked_paths_in_order"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/import.rs#import_a_pick_of_long_paths_is_split_by_the_encoded_size_of_the_request"
        status: pass
    human_judgment: false
  - id: D2
    description: "The Theme Import dialog: summary, one row per file in order with the legacy code text, scrolling list, collapsed Reason Descriptions, empty state, Close and Escape blocked while it runs, a second pick joins the open dialog, a lost service ends the wait, a done import with themes reloads the library"
    requirement: THEM-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/import.rs#import_dialog_shows_running_rows_then_results_in_order"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/import.rs#import_close_and_escape_are_blocked_while_importing"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/import.rs#import_with_nothing_imported_shows_the_empty_state"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/import.rs#import_reason_descriptions_list_only_the_codes_that_occurred"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/app.rs#import_done_with_themes_reloads_the_library"
        status: pass
    human_judgment: true
    rationale: "The dialog was drawn only in GPUI test windows; no Portal window was opened and captured, so how it looks (row spacing, icon colors, the 560 px layout) was not judged by eye"
  - id: D3
    description: "The CompatibilityType texts: all 53 resolve, Access and UnforeseenConsequences are reworded, code names are left-to-right runs in Arabic and Hebrew"
    requirement: FMT-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/import.rs#import_every_code_has_a_text_and_two_are_reworded"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/import.rs#rtl_import_dialog_draws_code_names_left_to_right"
        status: pass
    human_judgment: false
  - id: D4
    description: "Two archives written by the .NET writer pass validate_archive, extract to exactly their entries and pass check_theme (C# to Rust)"
    requirement: FMT-04
    verification:
      - kind: integration
        ref: "crates/sucrose-core/tests/archive_csharp.rs#csharp_written_archives_pass_and_extract_to_their_entries"
        status: pass
    human_judgment: false
---

# Phase 5 Plan 41: Import Theme and the Theme Import dialog Summary

**The ⋮ menu imports .zip themes: the native picker hands the paths to the service in frame-sized requests, the Theme Import dialog lists each file's legacy result in the order picked, and archives written by the .NET writer pass the Rust check.**

## Performance

- **Duration:** 20 min
- **Started:** 2026-12-08T22:16:00Z
- **Completed:** 2026-12-08T22:36:00Z
- **Tasks:** 2
- **Files modified:** 38 (5 new; 25 of them generated legacy locale files)

## Accomplishments

- Import Theme (`Upload`) is the last item of the more menu on the Library page and is absent on the Store page; while the service is not connected it is disabled and its tooltip reads "Sucrose can't add themes until it is connected." The header learned `set_connected`, fed from `on_link_event`.
- `dialogs::import`: `pick_and_import` (native picker, several files, prompt "Select Theme Files") and `open_import(paths, link, window, cx)`, the seam a drop can use. `split_requests` cuts by 100 files and by encoded size. The dialog (560 px) shows the summary, a list of at most 320 px with one row per file (Spinner, `CircleCheck` in the success token, `CircleX` in the danger token; the file name cut in the middle over the message), the collapsed Reason Descriptions and the empty state. Close is disabled and Escape and a click outside are blocked while a request is open.
- The service answers each request with rows numbered from 0 and its own ImportDone, so the dialog keeps the open requests in a queue and maps a row to its place in the whole list; a second pick while one runs joins the open dialog.
- An ImportDone with at least one theme reloads the library (`library.reload`).
- `Portal.ThemeImport.` is imported through `PREFIXES` (Title, Close, Type, Info); Access and UnforeseenConsequences are in `REPLACED_KEYS` and `sucrose.en.yml`; the new keys wait in `AWAITING_TRANSLATION`.
- Fixtures: `showcase-sliding-clock.zip` (628,050 bytes; the Showcase theme "Sliding Clock Black White-1") and `store-smallest.zip` (65,701 bytes; the smallest public store theme, "Workshop / Fenerbahce Bayragi-1", read from the real store by `live_store_install_of_the_smallest_theme`, TelemetryData false, into a scratch library under target/). Both hold only public theme data (title, description, author and contact as the theme publishes them); the README names the sources and the command. Made with PowerShell 7.6.10 on .NET 10.0.15 (the plan names the C# app's .NET 11; the writer API is the same).

## Task Commits

1. **Task 1 (tracer): Import Theme to the dialog** - `3852b352` (feat). It also holds the locale work of Task 2 (the two rewordings, `Portal.ThemeImport.` in PREFIXES) and the two Task 2 Portal tests, because the localize gate and the dialog's texts need them at once.
2. **Task 2: .NET fixtures, their test, FEATURES** - `9c326ead` (feat)

**Plan metadata:** the commit that carries this SUMMARY, STATE and ROADMAP.

## What was run and what was only read

Run (this machine, Windows toolchain):
- The seven Task 1 tests by name, the three Task 2 tests, and extra tests of mine (request splitting by count and by size, a path that fits no frame, row numbering over two requests, the reasons list, middle ellipsis, a second pick joining the dialog, losing the service): 17 Portal tests of the `import_`/`rtl_import` family plus `import_done_with_themes_reloads_the_library` in app.rs, all `ok`; `archive_csharp`: 1 passed. `every_icon_the_portal_names_is_embedded`, `no_directional_icon_outside_flip_icon` (it caught a chevron outside `flip_icon`, fixed), the tooltip scans: part of the full Portal run (748 passed, 0 failed).
- `cargo -q xtask localize` then `--check`: exit 1 with only "is missing" lines for keys of sucrose.en.yml that the Round C base commit does not have (the old Round C keys of 05-38 and 05-39 and the new ones), as the plan's gate allows. I did not run the plan's long shell gate line as one command; I read the check output for any other kind of line (none).
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`: clean. `cargo test -p xtask`: 190 passed.
- `cargo test --workspace --no-fail-fast`: 3475 passed, 0 failed, 86 test binaries (before: 3457, 85). `cargo xtask ci` once stopped at `apps/sucrose/tests/portal.rs store_settings_round_trip_through_the_service` (a service test this plan does not touch); alone it passed 6 of 6, and the workspace run with `--no-fail-fast` afterwards passed it. I record it as a load-sensitive test, as the orchestrator's note 4 describes the others.
- The live read of the store (`live_store_install_of_the_smallest_theme`, 2.07 s) for the second fixture; no sucrose process remained afterwards (`tasklist.exe`).

Not run:
- No Portal window was opened or captured, and the native picker was never opened (the tests answer it through `simulate_path_prompt_response`). The look of the dialog is therefore not judged by eye (D2 of the coverage is `human_judgment: true`).
- Linux and macOS were not built. The new code has no `cfg` arms.
- `cargo deny` (still not installed here).
- The real C# app was not run; Rust to C# and the C# app's own export are 05-54.
- The 24 translations of the new keys (05-52 and 05-53).

## Files Created/Modified

- `apps/sucrose-portal/src/dialogs/import.rs` - the dialog, the splitting, the state and 14 tests
- `apps/sucrose-portal/src/header.rs` - the Import Theme item, `set_connected`, two tests, a `header-more` wrapper for the tests
- `apps/sucrose-portal/src/app.rs` - the ImportRow and ImportDone arms, the header's connected state, the disconnect call, the reload test
- `apps/sucrose-portal/src/{assets,i18n}.rs`, `dialogs/mod.rs` - `CircleX` and `Upload` icons, the required keys, the module
- `apps/sucrose-portal/locales/*`, `xtask/src/localize.rs` - the keys, PREFIXES, REPLACED_KEYS, AWAITING_TRANSLATION
- `crates/sucrose-core/tests/archive_csharp.rs` and the three fixture files
- `docs/FEATURES.md` - the import row, the header actions row (Import Theme as New) and the archives row

## Decisions Made

The four in the front matter. Nothing new for docs/DECISIONS.md.

## Deviations from Plan

**1. [Order of work] The Task 2 locale work and two Task 2 tests are in the Task 1 commit**
- The dialog draws the code texts and the localize check needs PREFIXES, REPLACED_KEYS and the English file in one consistent state, so they were committed with the dialog. Task 2's commit has the fixtures, their test and the docs. Both tasks' tests pass at HEAD.

**2. [Rule 2 - Missing critical] A lost connection ends the wait**
- **Found during:** Task 1 design
- **Issue:** if the service link ended while a request was open, Close stayed disabled for good and Escape stayed blocked.
- **Fix:** `on_disconnected` (called from `on_link_event` when the state is not connected) clears the open requests; test `import_losing_the_service_ends_the_wait`.
- **Committed in:** 3852b352

**3. [Plan text not met] The Spinner is not replaced by a static icon under reduced motion in this plan's code**
- gpui-component's `Spinner` already draws no animation and requests no frame when `reduce_motion` is on (its own test `reduced_motion_spinner_is_static_and_requests_no_frame`), so the row uses the kit's Spinner; I wrote no Portal test of it.

**Total deviations:** 1 auto-fixed (Rule 2), 2 plan-text differences above.

## Issues Encountered

- `use super::*` in a test module that has `use gpui_kit::*` above it makes `#[test]` resolve to gpui-kit's macro and stops compiling with "recursion limit reached"; the module names its imports one by one (worth a line in docs/GPUI.md if it recurs).
- Limit, not fixed: a request the service refuses at once (`import_unavailable`, while the library is moving) is answered immediately, so its rows could arrive before the rows of an earlier request that is still running. The dialog numbers rows by the order of the requests, so it would put them in the wrong place. This needs the library to start moving during an import; the move starts from Settings, which the open dialog blocks. Recorded for a later round if the service ever answers out of order.

## Next Phase Readiness

- 05-50 (drop) calls `dialogs::import::open_import(paths, link, window, cx)`; a second call while a dialog runs joins it.
- 05-52 and 05-53 translate the keys in `AWAITING_TRANSLATION`.
- 05-54 completes THEM-04 and FMT-04 with the two-way C# proof; this plan marks nothing.

## Names later plans rely on

New public names: `dialogs::import::{open_import, pick_and_import, split_requests, middle_ellipsis, code_key, reason_line, on_row, on_done, on_disconnected, ImportDialog, Row, IMPORT_WIDTH}`; `Header::set_connected`; icons `Upload` and `CircleX` in `PageIcons`; keys `Portal.MainWindow.MenuImport`, `Portal.LibraryDrop.Disconnected` (05-50's drop overlay reuses it), `Portal.ThemeImport.{Summary, SummaryRunning, Imported, Empty.Title, Empty.Body, Duplicate, LocationError, PickerTitle}` and the legacy `Portal.ThemeImport.{Title, Close, Type, Info}`. Debug selectors for view tests: `header-more`, `header-menu-import`, `import-summary`, `import-list`, `import-row-{n}`, `import-close`, `import-reasons-toggle`, `import-reason-{n}`, `import-empty-body`.

Tests: `import_menu_item_is_on_the_library_page_only_and_disabled_while_disconnected`, `import_menu_item_opens_the_picker_and_sends_the_picked_paths_in_order`, `import_dialog_shows_running_rows_then_results_in_order`, `import_close_and_escape_are_blocked_while_importing`, `import_with_nothing_imported_shows_the_empty_state`, `import_reason_descriptions_list_only_the_codes_that_occurred`, `import_done_with_themes_reloads_the_library` (app.rs), `import_every_code_has_a_text_and_two_are_reworded`, `rtl_import_dialog_draws_code_names_left_to_right`, `csharp_written_archives_pass_and_extract_to_their_entries`, plus `import_a_pick_is_split_by_count_and_in_the_order_picked`, `import_a_pick_of_long_paths_is_split_by_the_encoded_size_of_the_request`, `import_a_path_that_alone_does_not_fit_a_frame_is_left_out`, `import_two_requests_number_their_rows_one_after_the_other`, `import_the_reasons_are_the_refused_codes_once_each_in_order`, `import_a_long_file_name_is_cut_in_the_middle_and_keeps_its_end`, `import_a_second_pick_while_one_runs_joins_the_open_dialog`, `import_losing_the_service_ends_the_wait`.

AWAITING_TRANSLATION gained `Portal.MainWindow.MenuImport`, `Portal.LibraryDrop.`, `Portal.ThemeImport.`, `Portal.Enum.CompatibilityType.Access` and `Portal.Enum.CompatibilityType.UnforeseenConsequences`.

## Known Stubs

None.

## Threat Flags

None. The Portal never reads an archive; rows carry file names only (T-05-89), and the fixtures are public theme data (T-05-90).

## Self-Check: PASSED

- `dialogs/import.rs`, `archive_csharp.rs` and the three fixture files exist; commits `3852b352` and `9c326ead` are on this branch (`git rev-list --count` from the recorded base gives 2); fixtures show `-text` for the zips and `i/lf w/lf` for the README.
