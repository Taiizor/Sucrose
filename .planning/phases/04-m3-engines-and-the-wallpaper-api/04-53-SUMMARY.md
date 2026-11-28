---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 53
subsystem: properties-editor
tags: [properties, editor, restore-default, delete-copy, filedropdown, file-picker, ipc, gpui, prop-04, prop-01]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-48..04-52: PropertiesHost, the working copies, ChangeProperty, the ten editor controls with the filedropdown buttons drawn disabled"
provides:
  - "PortalRequest::{RestoreProperties, DeletePropertyCopy, AddPropertyFile, DeletePropertyFile, EditorClosed}, PortalEvent::PropertyFileResult and PropertyFileOutcome::{Added, Deleted, InUse, AccessDenied, Refused} (appended, wire tests)"
  - "PropertiesHost::{refresh, restore, delete_copy, file_target, file_chosen, file_value} and the functions add_file, delete_file, value_after_delete in apps/sucrose/src/service/properties.rs"
  - "sucrose_platform::file_in_use (a sharing or lock violation)"
  - "the editor's header buttons (RotateCcw, RefreshCw, Trash) with the Delete Copy confirmation, the Skeleton rows while the document is on its way, and the working filedropdown buttons with the File in Use, Access Warning and File Not Accepted dialogs"
  - "fixture Web theme apps/sucrose/tests/fixtures/web-themes/all-controls (one control of each type, media/sample.png)"
affects: [04-54, 04-56, PROP-01, PROP-04]
requirements-completed: []
actuals:
  tokens: 29900
  tasks: 2
  commits: 3
plan_head_before: 821de615d861bb90ef88bb385a99d4b6c50757b1
plan_head_after: 2df609aa34857b364a050c45f526bbcb2846fa85
tech-stack:
  added: []
  patterns: ["a document made again from its source bytes (the theme's file byte for byte, else the built-in set) is written, read back and served in one host call, so Restore Default and Delete Copy share create_copy", "a file copy runs on a worker thread that reports as an Event, the property requests keep their arrival order on the loop", "the editor's modal questions are window dialogs built with the editor's own WeakEntity, and every action is a method the tests call without clicking"]
key-files:
  created:
    - apps/sucrose/tests/fixtures/web-themes/all-controls/SucroseInfo.json
    - apps/sucrose/tests/fixtures/web-themes/all-controls/SucroseProperties.json
    - apps/sucrose/tests/fixtures/web-themes/all-controls/index.html
    - apps/sucrose/tests/fixtures/web-themes/all-controls/media/sample.png
  modified:
    - crates/sucrose-ipc/src/portal.rs
    - crates/sucrose-platform/src/lib.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/service/properties.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/app/editor.rs
    - apps/sucrose-portal/src/app/editor/controls.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - docs/FEATURES.md
    - .planning/WINDOWS.md
key-decisions:
  - "Refresh Interface is the OpenProperties request read again: the host writes what changed, drops its in-memory document and reads the working copy, so a second request is a refresh and twice changes nothing"
  - "Restore Default and Delete Copy write the source bytes (the theme's own file as it is, or the text of the built-in set) and read them back; the answer carries every control with a value so a running wallpaper gets each as a live change (labels, buttons and unknown types are skipped)"
  - "Delete Copy reads the source first: a theme whose source cannot be read keeps the user's copy"
  - "EditorClosed is a request without fields that writes every open working copy; the window's Drop also sends the per-theme CloseProperties it sent before"
  - "A file the control's filter does not accept is refused by the service (GPUI's picker has no filter): the extension must match, the name must be a plain name, the folder a relative path that stays inside the theme after links are resolved"
patterns-established:
  - "OS-specific I/O error classification (a sharing violation) lives in sucrose-platform and the service only asks"
status: complete
coverage:
  - id: D1
    description: "Restore Default replaces the working copy with its source at once (twice gives the same bytes), Refresh reads the copy again (twice changes nothing), Delete Copy removes only the Rust working copy and makes it again from the source (PROP-04)"
    requirement: PROP-04
    verification:
      - kind: unit
        ref: "sucrose service::properties::tests restore_default_makes_the_copy_the_source_bytes_and_twice_is_the_same_as_once, restore_default_drops_a_change_that_was_not_written_yet, refresh_reads_the_copy_again_and_twice_changes_nothing, delete_copy_removes_only_the_working_copy_and_makes_it_again_from_the_source, delete_copy_of_a_theme_without_a_copy_only_creates_it, delete_copy_keeps_the_users_copy_when_the_source_cannot_be_read"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs delete_copy_restarts_the_wallpaper_with_the_source_values (ignored test run for this plan: ok in 15.3 s, CEF)"
        status: pass
    human_judgment: false
  - id: D2
    description: "A change that follows Delete Copy lands in the new copy and the write that was due for the old document never lands (PROP-04 concurrency)"
    requirement: PROP-04
    verification:
      - kind: unit
        ref: "sucrose service::properties::tests a_change_after_delete_copy_goes_into_the_new_copy_and_the_old_write_never_lands"
        status: pass
    human_judgment: false
  - id: D3
    description: "A filedropdown add copies the picked file inside the theme folder with the legacy access and lock checks, a delete removes only a listed file, nothing leaves the theme folder (PROP-01 filedropdown, T-04-117)"
    requirement: PROP-01
    verification:
      - kind: unit
        ref: "sucrose service::properties::tests a_filedropdown_target_exists_only_for_a_filedropdown_with_a_folder_inside_the_theme, a_picked_file_is_copied_into_the_folder_and_an_old_file_of_that_name_is_replaced, a_file_picked_from_the_folder_itself_is_already_in_place, a_file_the_filter_does_not_accept_a_missing_file_and_a_folder_are_refused_before_anything_is_copied, a_file_another_process_holds_open_is_in_use, only_a_listed_file_is_deleted_and_never_a_path, after_a_delete_the_value_moves_to_the_file_before_it_and_stays_when_it_was_another_file"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs delete_copy_restarts_the_wallpaper_with_the_source_values (AddPropertyFile: Added, the png is in the scratch theme's media folder)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The editor's header buttons, the Delete Copy and Delete File confirmations, the picker button, the legacy file dialogs and EditorClosed work as the plan says"
    requirement: PROP-04
    verification:
      - kind: unit
        ref: "sucrose-portal editor::tests restore_default_sends_at_once_with_no_question_..., refresh_interface_asks_again_keeps_the_controls_and_the_scroll_position, delete_copy_asks_first_and_sends_only_after_the_confirm_then_shows_the_skeleton, the_header_actions_do_nothing_while_the_document_is_on_its_way, the_folder_button_opens_the_picker_and_sends_the_chosen_path_..., the_trash_button_needs_a_selected_file_asks_first_..., a_failed_file_action_opens_its_legacy_dialog_..., the_file_dialogs_use_the_legacy_texts, closing_the_editor_window_sends_editor_closed"
        status: pass
    human_judgment: false
  - id: D5
    description: "How the header buttons, the Skeleton rows and the dialogs look in the editor window"
    requirement: PROP-04
    verification: []
    human_judgment: true
    rationale: "capture.ps1 captures only a process's first window, so the editor window cannot be captured automatically; the maintainer's eye on the all-controls fixture in 04-56"
duration: 19min
completed: 2026-11-28
---

# Phase 4 Plan 53: The editor's actions Summary

**Restore Default, Refresh Interface, Delete Copy (with its confirmation and the wallpaper's restart on the source values) and the filedropdown's add and delete now work from the editor through the service, with the legacy File in Use and Access Warning dialogs, a fixture Web theme with every control type, and an integration test that restarts a real CEF wallpaper.**

## Performance

- **Duration:** 19 min
- **Started:** 2026-11-28T21:13:00Z
- **Completed:** 2026-11-28T21:32:30Z
- **Tasks:** 2
- **Files modified:** 15 (4 new)
- **Commits:** 3 (two feature commits, one docs commit)

## Accomplishments

- **Tracer (Task 1):** five requests and `PropertyFileResult` appended with wire tests; the host restores, refreshes and deletes its working copy from the source bytes; Delete Copy closes the theme's renderers through the fleet's restart path, so they start again on the new copy; Restore pushes every value as a live change; a picked file is copied on a worker thread into the control's folder after the legacy access and lock checks; EditorClosed writes everything. The ignored integration test plays the all-controls fixture on CEF, changes the slider, deletes the copy, sees the copy equal the fixture's file byte for byte, one more engine start per slot and the document again, then adds a png to the media folder; it passed (15.3 s) and no Rust Sucrose process was left.
- **Editor (Task 2):** three 32 px ghost buttons in the header (RotateCcw, RefreshCw, Trash) disabled while the document is on its way; Restore sends at once, Refresh keeps the controls and the scroll position, Delete Copy asks first and then shows three Skeleton rows until the new document arrives; the filedropdown's folder button opens the native picker and its trash button asks before deleting the selected file; the three file dialogs; closing the window sends EditorClosed.

## Task Commits

1. **Task 1 (tracer):** `8163d6b7` (feat) the service actions, the IPC, the fixture theme and the integration test
2. **Task 2:** `abebdae5` (feat) the header actions, the confirmations and the file buttons
3. **Docs:** `2df609aa` (docs) FEATURES row for Restore default, refresh, delete copy

**Plan metadata:** the commit of this SUMMARY with STATE.md, ROADMAP.md and .planning/WINDOWS.md (the 04-52 stub entry for the disabled file buttons is marked fixed).

## Files Created/Modified

- `crates/sucrose-ipc/src/portal.rs` - the requests, the result event, `PropertyFileOutcome`, wire tests
- `crates/sucrose-platform/src/lib.rs` - `file_in_use`
- `apps/sucrose/src/service/properties.rs` - the host methods, `add_file`, `delete_file`, 14 new tests
- `apps/sucrose/src/service.rs` - the handlers, the file-copy worker event, `PropertyEnv` with the fleet borrowed for change
- `apps/sucrose/tests/portal.rs` and `tests/fixtures/web-themes/all-controls/*` - the integration test and the fixture theme
- `apps/sucrose-portal/src/app/editor.rs`, `editor/controls.rs`, `app.rs`, `i18n.rs`, `locales/sucrose.en.yml` - the buttons, dialogs, Skeleton, picker, strings, 9 new tests
- `docs/FEATURES.md` - the behavior and the changed behavior

## Decisions Made

See `key-decisions`. None reopens an Accepted entry of docs/DECISIONS.md.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The header buttons were not drawn yet**
- **Found during:** Task 2
- **Issue:** the plan's interfaces said the editor already had its header buttons drawn; 04-52 drew only the file buttons.
- **Fix:** the three header buttons were drawn here, as UI-SPEC E7 describes (32 x 32, 8 px apart, tooltips Property.RestoreTip, RefreshTip, DeleteTip, disabled while the document is on its way).
- **Committed in:** abebdae5

**2. [Interpretation] The native picker has no filter**
- **Found during:** Task 2
- **Issue:** GPUI's `PathPromptOptions` has no file filter, so the picker cannot be filtered by the control's `filter` as the plan says.
- **Fix:** the picker shows every file and the service refuses a file the filter does not accept (Refused); the editor opens a new dialog "File Not Accepted" (keys Property.FileDropDown.Refused.*, defined once in sucrose.en.yml). Recorded as a changed behavior in FEATURES. The legacy dialog offered an "All Files" entry and accepted anything; the plan's threat register (T-04-117) asks for the extension match, so the plan wins.
- **Committed in:** abebdae5, 2df609aa

**3. [Rule 2 - Missing critical] OS-specific error classification in sucrose-platform**
- **Found during:** Task 1
- **Issue:** telling "a file is held by another process" from "no permission" needs the Windows sharing-violation codes; the rules keep OS-specific code in sucrose-platform.
- **Fix:** `sucrose_platform::file_in_use(&io::Error)`; the service only asks. Test on Windows holds a file with share mode 0.
- **Committed in:** 8163d6b7

**4. [Interpretation] Trash, not Trash2**
- This Lucide set has `Trash` only (04-52): the header and file buttons use it.

**5. [Interpretation] Concurrency edge**
- The plan's "refused with the not-running reason" is not needed: the service handles property requests one at a time and Delete Copy is synchronous in the host, so a following ChangeProperty finds the new document. The unit test checks the host: a change after Delete Copy lands in the new copy and the write that was due for the old document never lands.

**6. [Interpretation] Delete File is enabled with one file left**
- The legacy editor disabled the trash button when one file was left; the plan and UI-SPEC say "disabled with no selection", which is what is implemented.

---

**Total deviations:** 6 (1 blocking, 1 missing critical, 4 interpretations). **Impact on plan:** none on the architecture; the only behavior that differs from the legacy editor is recorded in FEATURES.

## Issues Encountered

- `cargo fmt` through the Windows wrapper rewrote `apps/sucrose/tests/portal.rs` (CRLF in the repository) to LF; CRLF was restored before the commit. `crates/sucrose-platform/src/lib.rs` and `docs/FEATURES.md` were edited byte-wise and kept CRLF (FEATURES keeps its missing final newline). Every other touched file was already LF; the new fixture files are LF.
- GPUI's test window clamps a scroll offset at every drawn frame (too little content to scroll), so the scroll-position test runs the whole refresh round trip inside one update.
- `cargo xtask ci` passed (exit 0) on its second run; the first run's output was cut by my own `tail`, and no flaky test failed.
- No visual check was made: capture.ps1 cannot capture the editor (second window); the maintainer's eye on the all-controls fixture is in 04-56.

## Known Stubs

None. The 04-52 stub (the file buttons drawn disabled) is resolved and its WINDOWS.md entry is marked fixed.

## Threat Flags

None beyond the plan's register: T-04-117 (folder and name checks, canonical containment, filter match, only a listed file is deleted), T-04-118 (the copy runs on a worker) and T-04-119 (the confirmation names the theme; only the Rust working copy is removed) are implemented and tested.

## Next Phase Readiness

- 04-54 and 04-56 can open the all-controls fixture for the eye check of the header, the Skeleton and the dialogs; PROP-01 and PROP-04 are left for 04-56 to mark.

## Self-Check: PASSED

- Files found: the four fixture files, `fn delete_copy` in properties.rs (1), `DeletePropertyCopy` in portal.rs, `DeletePropertyFile` in controls.rs (1), `EditorClosed` in editor.rs (2).
- Commits found as ancestors of HEAD: 8163d6b7, abebdae5, 2df609aa.
- `cargo xtask ci` exit 0; the ignored test `delete_copy_restarts_the_wallpaper_with_the_source_values` passed; `cargo xtask localize --lang EN --check` is current; `tasklist.exe` shows no Rust Sucrose process.

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-28*

## Addendum: Delete Copy flake (2026-11-29)

- **Cause:** the `delete_copy` tests failed in about 1 of 15 runs of the whole bin test binary with Windows error 32 (sharing violation), mapped to `OpenError::Unreadable`. Temporary logging showed the failing step was `File::create` of the fixed `<name>.tmp` in `write_atomic`, not the delete and not the rename. The previous write had just renamed that same name away, and another process (scanner, indexer) still held the old name, so creating it again was refused.
- **Fix:** every write uses its own temporary name (process id and counter), the Add File copy too; the final rename retries briefly on access denied, sharing and lock violations (Windows only). Delete Copy keeps its order and rules: source read first, only the Rust working copy replaced, C# copies untouched, `NoProperties` still an error.
- **Loop:** before the fix 7 failures in 80 runs, then 3 in 100 with the step logged. After the fix 0 `delete_copy` failures in 250 runs of the bin test binary. The known `a_restart_of_another_engine_closes_nothing_and_one_during_a_library_move_is_refused` flake failed twice in those 250 runs and was left alone. `cargo fmt`, clippy with `-D warnings` and `cargo test --workspace` pass.
