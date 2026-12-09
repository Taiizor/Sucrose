---
phase: 05-m4-product-features
plan: 46
subsystem: theme-create-folder-guard
tags: [theme-create, web, application, folder-guard, known-folders, d-25]

requires:
  - phase: 05-m4-product-features
    provides: "05-45: the Video create path, generated_preview_of, copy_chunked, the cancel flag, source_extensions, type_key, TestService::start_at; 05-44: the drop zone, Stop Creating; 05-42/05-43: the theme worker's create job and the Create Theme dialog"
provides:
  - "sucrose_core::guard::{KnownFolder, KnownFolders, GuardLimits, GuardOutcome, GuardRefusal, GuardError, scan_folder}: the folder guard of D-25"
  - "Platform::known_folders and Capabilities::known_folders (Windows: SHGetKnownFolderPath for the profile, Desktop, Documents, Downloads, Program Files x64 and x86, Windows)"
  - "library_ops::copy_tree_cancellable and CreateFailure::Guard(GuardRefusal)"
  - "Web and Application themes created through the service (whole folder of the picked file copied flat, Source = the file's name, Arguments for Application)"
  - "The six tiles in the legacy order, the picker button and guard panel, the Arguments field, keys Portal.ThemeCreate.Guard.*"
affects: [05-47, 05-52, 05-53, 05-54]

actuals:
  tokens: 38000
  tasks: 2
  commits: 2
plan_head_before: a3eedd4cdddf8cc4eeaf66fc9eb10ce0ba380d35
plan_head_after: 7e3c151681b88a3f38cb0226371823cf7b099338

tech-stack:
  added: []
  patterns:
    - "A pure guard that takes the OS knowledge as a value (KnownFolders) and is tested with an injected resolver and lister that count reads, so a refusal by name is proven to read nothing"
    - "A background scan with a generation counter: the answer of an older scan, or of a file that is no longer chosen, is dropped"

key-files:
  created:
    - crates/sucrose-core/src/guard.rs
    - crates/sucrose-platform/src/os_windows/known_folders.rs
  modified:
    - crates/sucrose-core/src/lib.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/theme_ops.rs
    - apps/sucrose/src/library_ops.rs
    - apps/sucrose/tests/themes.rs
    - apps/sucrose-portal/src/dialogs/create.rs
    - apps/sucrose-portal/src/assets.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md

key-decisions:
  - "The guard checks the name twice, both before any listing: the path as given (lexically folded, no file system access) and the folder it resolves to (canonicalize, verbatim prefix dropped), so a junction in the path cannot hide a known folder"
  - "A folder that cannot be read is Locked or Access in the service and the Access text in the Portal panel (treated as a refusal there); no new key"
  - "copy_tree_cancellable skips every folder that holds the destination, so a library under the picked folder is not copied into itself"

requirements-completed: []

coverage:
  - id: D1
    description: "scan_folder refuses a root and every listed known folder by name before anything is listed or resolved, allows their subfolders, compares with or without case as the list says, and counts without following links"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "crates/sucrose-core/src/guard.rs#guard_refuses_known_folders_by_name_before_reading, guard_refuses_a_filesystem_root_by_name, guard_a_resolved_path_is_checked_again_and_the_verbatim_prefix_is_dropped, guard_does_not_follow_links"
        status: pass
    human_judgment: false
  - id: D2
    description: "The limits: exactly 536,870,912 bytes and 2,000 files are Ready, one more Large; exactly 2,147,483,648 bytes and 20,000 files are Large, one more Refused; the walk stops at refuse + 1 entries"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "crates/sucrose-core/src/guard.rs#guard_limits_default_is_the_four_numbers_of_d_25, guard_limits_at_the_edges, guard_stops_early_past_a_refusal_limit, guard_a_cancel_ends_the_scan_without_an_answer"
        status: pass
    human_judgment: false
  - id: D3
    description: "Platform::known_folders lists the Windows folders from SHGetKnownFolderPath"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/os_windows/known_folders.rs#known_folders_lists_the_windows_folders"
        status: pass
    human_judgment: false
  - id: D4
    description: "A Web or Application theme is created through the service: the whole folder copied flat, Source the file's name, Arguments kept (empty is null), a guarded folder refused with nothing written, the library under the picked folder not copied into itself, cancel before the copy writes nothing"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "apps/sucrose/src/theme_ops.rs#theme_ops_create_web_copies_the_folder_flat_with_source_the_file_name, theme_ops_create_application_copies_the_folder_and_keeps_the_arguments, theme_ops_create_refuses_a_guarded_folder_and_writes_nothing, theme_ops_create_web_does_not_copy_the_library_into_itself, theme_ops_create_web_stopped_before_it_begins_makes_nothing; apps/sucrose/src/library_ops.rs#copy_tree_cancellable_copies_the_contents_skips_itself_and_stops_on_the_flag"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/themes.rs#themes_create_a_web_theme_through_the_service, themes_create_an_application_theme_through_the_service"
        status: pass
    human_judgment: false
  - id: D5
    description: "The Portal shows the six tiles, the picker button, the guard panel (scanning, ready, large, refused) and the Arguments field; a refused folder disables Create Theme; an older scan's answer is dropped"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/create.rs#create_web_guard_panel_shows_scanning_then_ready, create_guard_refused_disables_create_and_a_new_pick_rescans, create_guard_drops_an_older_scan_answer, create_tiles_are_the_six_in_the_legacy_order, create_application_has_arguments_with_its_counter_and_others_do_not, create_guard_texts_resolve_for_every_reason"
        status: pass
    human_judgment: true
    rationale: "GPUI view tests prove bounds, texts and behaviour; how the guard panel and the two-row tile layout look on the maintainer's screen was not captured (05-54 and the maintainer's verification own it)"
  - id: D6
    description: "The guard on a real Web or Application folder of the maintainer's own kinds and the file-count limits (assumed numbers, 05-RESEARCH A20)"
    verification: []
    human_judgment: true
    rationale: "No real known folder was scanned and no real theme folder was used (note 3 of the run); the numbers are measured against the store's themes only and are checked in 05-54"

duration: 31min
completed: 2026-12-09
status: complete
---

# Phase 5 Plan 46: Web and Application themes behind the folder guard Summary

**Web and Application themes copy the whole folder of the picked file into the new theme after sucrose_core::guard::scan_folder has refused drives and the profile, Desktop, Documents, Downloads, Program Files and Windows folders by name (before any read) and by size and file count (512 MiB / 2,000 files warn, 2 GiB / 20,000 refuse); the Portal shows the guard's panel under a picker button and the service checks again, so all six types can be created.**

## Performance

- **Duration:** about 31 min
- **Started:** 2026-12-09T00:32:29Z
- **Completed:** 2026-12-09T01:03:00Z
- **Tasks:** 2
- **Files modified:** 15 (2 new)

## Accomplishments

- guard.rs is pure and platform-neutral: the name checks (a root, then the known folders, on the path as given and again on the resolved folder) run before the first listing; the walk never follows a link and stops at the first entry past a refusal limit. The tests use an injected resolver and lister that count calls, so "refused before reading" is a counted zero, and sparse or listed sizes, so no limit test writes more than a few bytes (one test makes a 600 MiB sparse file).
- Platform::known_folders on Windows lists eight paths (Program Files twice) from SHGetKnownFolderPath with CoTaskMemFree on every path; Capabilities.known_folders is true there and false on macOS and Linux, whose list is empty (only a root and the limits refuse there).
- The service: guard_folder runs before the library folder is even created (a refusal is CreateFailure::Guard(reason) and nothing is written), then copy_tree_cancellable copies the contents flat with the cancel flag read before each entry and each 256 KiB piece. Locked and Access come from the same read_failure as for Gif.
- The Portal: Web and Application tiles (Globe, AppWindow) so that the six tiles sit three to a row in the legacy order; a picker button with the chosen path and Remove File replaces the drop zone for these two; the guard panel scans on the background executor with a generation counter and shows scanning (Spinner), ready (Info), large (warning colours, Create Theme enabled) or refused (destructive, Create Theme disabled); the Arguments field (Application only, counter n/250) is sent as null when empty.
- docs/FEATURES.md (the create row, a new "not to carry over" bullet) and docs/ARCHITECTURE.md describe the guard, its numbers, the name list and the known-folders capability.

## Task Commits

1. **Task 1: Web themes behind the folder guard (tracer)** - 5da229b8 (feat)
2. **Task 2: Application themes, Arguments, guard texts, FEATURES** - 7e3c1516 (feat)

**Plan metadata:** the docs commit that follows this file.

## Decisions Made

No entry in docs/DECISIONS.md (D-25 covers it; D-060 stays the last id, D-061 stays reserved for 05-51). See key-decisions.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The unsupported-type case of the invalid-fields test**
- **Found during:** Task 1. theme_ops_create_refuses_invalid_fields_and_writes_nothing used Web as the unsupported type. Web became supported in Task 1, so the case moved to Application (still unsupported until Task 2); in Task 2 no unsupported type was left, so the case was replaced by Application with 251 characters of arguments (FieldError::Arguments). The case count stays eight.
- **Commits:** 5da229b8, 7e3c1516

**2. [Rule 1 - Bug] A library inside the folder of the picked page copied itself**
- **Found during:** Task 1, first run of theme_ops_create_web_does_not_copy_the_library_into_itself. With the library under the picked folder, the staging folder (and every theme of the library) was copied into the new theme. copy_tree_cancellable now skips every folder that holds the destination.
- **Commit:** 5da229b8

### Scope notes

- create_theme gets its shell and known folders through a small private struct (Host) because clippy refused an eighth argument; create_files takes the known folders as a new argument and the worker asks the platform for them only for a Web or Application create. The four direct callers in the tests pass KnownFolders::default().
- The 05-45 step-one test keeps its name and now expects six tiles (the plan's new create_tiles_are_the_six_in_the_legacy_order checks the grid, the icons and the order separately); rtl_create compares Url with Web (the same row) instead of Video.
- The Portal keys of the Web and Application tiles (Portal.ThemeCreate.Web, .Web.Description, WebSource.Title, Application, .Application.Description, ApplicationSource.Title, ThemeArguments, ThemeArguments.Hint) are legacy keys and joined REQUIRED_KEYS; the new Rust-only keys are the fifteen Portal.ThemeCreate.Guard.* ones (sucrose.en.yml, REQUIRED_KEYS), covered by the existing Portal.ThemeCreate. entry of AWAITING_TRANSLATION. The Windows-folder reason has its own key (the plan's list has it; the UI-SPEC lists only six reasons).
- A folder that cannot be read has no guard state of its own: the Portal shows the existing "no permission" text in the refused style and blocks Create Theme; the service answers Locked or Access.
- The file in the copied folder with the name of a default (Thumbnail.jpg, Preview.gif, SucroseInfo.json) is replaced by the default, as legacy did.
- The link test of guard.rs and of theme_ops returns without checking when the system does not let the test make a link (as copy_tree_skips_symbolic_links does); I did not check whether this machine could, so the no-follow rule is proved here by the entry-kind logic, not seen on a real junction.

**Total deviations:** 2 auto-fixed (1 blocking, 1 bug), 6 scope notes. **Impact:** none on the plan's truths.

## Issues Encountered

None that remain. A first loop of the Portal tests failed 60 of 60 because my command line passed two filters to cargo; the corrected loop passed 60 of 60.

## What was run and what was only read

Run: cargo xtask ci (fmt, clippy -D warnings, workspace tests), exit 0, 3574 passed, 0 failed (3549 before this plan, 25 new). The two tasks' verify pieces one by one (guard 9, copy_tree_cancellable, the two named theme_ops tests, platform known_folders, themes create_a_web and create_an_application against a real service, the Portal tests, clippy of the five crates, the localize gate: exit 1 with 1584 missing-key lines that are all Round C keys, summary count equal, as the gate allows). Loops: known_folders 20 times, the two service integration tests 20 times, theme_ops_create and copy_tree_cancellable 60 times, guard_ 60 times, the five Portal create/guard tests 60 times: 0 failures. The service tests start a real sucrose.exe from the test binary with Engine.LibraryStart=false; tasklist shows no Sucrose process after the run. No real known folder was scanned or copied, no real theme or maintainer folder was used (the tests use their own scratch folders and a made-up KnownFolders value; the platform test asserts structure only), no EXE or MSI was started (placeholder files), nothing was sent to sucrose.soferity.com.
Not run: the macOS and Linux arms (the empty known_folders list and its test, CI), the GitHub CI, a real junction or symbolic link (see scope notes), the guard on a real Desktop or on 20,001 real files, a capture or a view of the panel and the two-row tiles, a release-build measurement, the 24 other languages (05-52, 05-53).

## Names later plans rely on

New public names: sucrose_core::guard::{KnownFolder, KnownFolders (entries, case_insensitive, get), GuardLimits (DEFAULT), GuardOutcome, GuardRefusal, GuardError, scan_folder(dir, known, limits, cancel)}; Platform::known_folders, Capabilities::known_folders; library_ops::copy_tree_cancellable(from, to, cancel); CreateFailure::Guard(GuardRefusal) (appended; PORTAL_PROTOCOL_VERSION stays 16); theme_ops: WEB_EXTENSIONS, APPLICATION_EXTENSIONS, guard_folder, copy_folder, create_files(.., shell, known, cancel). Portal: TILES has six entries, GuardView {Scanning, Answer(GuardOutcome), Unreadable}, CreateDialog::{guard, guard_blocks}, Field::Arguments, Values.arguments, reason(failure, folder), selectors create-source-pick, create-source-path, create-guard, create-guard-text, create-arguments, create-counter-arguments, create-error-arguments. Keys: Portal.ThemeCreate.Guard.{Scanning, Ready, Large, Refused, Files, Size, Reason.{Drive, Profile, Desktop, Documents, Downloads, ProgramFiles, Windows, TooLarge, TooMany}}. Log lines: "theme create guard: the folder is ready|large|refused". Tests: guard_* (9), copy_tree_cancellable_copies_the_contents_skips_itself_and_stops_on_the_flag, theme_ops_create_web_*, theme_ops_create_application_copies_the_folder_and_keeps_the_arguments, theme_ops_create_refuses_a_guarded_folder_and_writes_nothing, themes_create_a_web_theme_through_the_service, themes_create_an_application_theme_through_the_service, create_web_guard_panel_shows_scanning_then_ready, create_guard_refused_disables_create_and_a_new_pick_rescans, create_guard_drops_an_older_scan_answer, create_tiles_are_the_six_in_the_legacy_order, create_application_has_arguments_with_its_counter_and_others_do_not, create_guard_texts_resolve_for_every_reason, create_the_arguments_are_checked_for_an_application_only. Renamed: none. Changed: Values has a new field (arguments), so a struct literal of Values needs it or ..Default::default().

## Known Stubs

None.

## Threat Flags

None beyond the plan's threat model. T-05-97 is mitigated and tested (names before any read, limits with an early exit, the service checks again, links never followed); T-05-98 is accepted as planned (the program is copied, never started).

## Next Phase Readiness

- 05-47 can rely on all six types being creatable.
- Open for 05-54: the look of the guard panel and the two-row tiles on the maintainer's screen, a real Web and Application folder, the real limits against the maintainer's own folders, and a real junction.

## Self-Check: PASSED

- guard.rs and known_folders.rs exist; commits 5da229b8 and 7e3c1516 are ancestors of HEAD; the plan's acceptance greps (scan_folder, 536_870_912, Guard( in portal.rs, the TooMany key in sucrose.en.yml) return at least 1; git ls-files --eol shows i/lf w/lf for the touched text files.
