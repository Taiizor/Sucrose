---
phase: 05-m4-product-features
plan: 47
subsystem: theme-edit
tags: [theme-edit, localization, savetheme, versionly, ipc, gpui-dialog]

requires:
  - phase: 05-m4-product-features
    provides: "05-46: all six types creatable, Field/Values/field_invalid and the Create form; 05-43: the Create dialog's field block; 05-39: the theme worker, ThemeJob, the card menu with Delete Theme; 05-38: the card menu"
provides:
  - "sucrose_core::author::{increment_version, validate_localization, validate_texts, is_language_code}: the legacy version step and the language entry rules, once"
  - "IPC (append-only, protocol 16): PortalRequest::SaveTheme { folder, edit: ThemeEditView }, PortalEvent::ThemeSaved { folder, outcome: SaveOutcome }"
  - "theme_ops::save and ThemeWorker::save: SucroseInfo.json rewritten through a .part file and a rename, every other field kept"
  - "dialogs::edit::{EditDialog, EditData, EditFooter, Status, open, open_form, on_saved, set_connected} and dialogs::create::open_edit"
  - "The Edit Theme item of the card menu (Pencil, after Show in Folder, before the separator and Delete Theme)"
affects: [05-48, 05-52, 05-53, 05-54]

actuals:
  tokens: 32000
  tasks: 2
  commits: 2
plan_head_before: ea03efc484bc52b6a0a0785dd77c319b3aa5b347
plan_head_after: b381b10089b0bb4840822bbad2a502de3487e336

tech-stack:
  added: []
  patterns:
    - "A save is one job of the theme worker that reads, replaces named fields, writes a sibling file and renames it, so every unknown field survives and a crash leaves one whole file"
    - "A dialog with a buffer per language: the chosen language lives in the inputs, the others in a map; every read overlays the inputs on the map, so no event has to keep them in step"

key-files:
  created:
    - apps/sucrose-portal/src/dialogs/edit.rs
  modified:
    - crates/sucrose-core/src/author.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/theme_ops.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/themes.rs
    - apps/sucrose-portal/src/dialogs/create.rs
    - apps/sucrose-portal/src/dialogs/mod.rs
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
  - "SaveOutcome::Saved carries the version as text: LegacyVersion reads itself through deserialize_any, which postcard cannot do (the first round-trip test failed with WontImplement)"
  - "The edit dialog is its own module (dialogs/edit.rs) because create.rs is already 2000 lines; create.rs keeps open_edit as the entry beside open_create and shares field_block, error_line, error_key, Field and field_invalid"
  - "Unknown language codes cannot be told apart from a refused title: validate_localization answers FieldError::Title for them, so no FieldError variant was appended"
  - "Arguments belong to Application themes: the service ignores them for another type and keeps the theme's own"

requirements-completed: []

coverage:
  - id: D1
    description: "increment_version follows C# Versionly.Increment (carries, 1.0 becomes 0.0.0.0, overflow becomes 0.0.0.0) and validate_localization takes only the 25 upper case codes with both texts in range"
    requirement: THEM-02
    verification:
      - kind: unit
        ref: "crates/sucrose-core/src/author.rs#author_increment_version_follows_versionly, author_localization_needs_both_texts_and_known_codes"
        status: pass
    human_judgment: false
  - id: D2
    description: "The service saves the texts, raises the version, keeps every other field (unknown ones included) and answers Invalid, Missing or Failed without writing"
    requirement: THEM-02
    verification:
      - kind: unit
        ref: "apps/sucrose/src/theme_ops.rs#theme_ops_save_replaces_the_texts_and_raises_the_version, theme_ops_save_keeps_every_other_field, theme_ops_save_of_a_missing_theme_is_missing, theme_ops_save_runs_on_the_worker_in_order_with_the_other_jobs"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/themes.rs#themes_save_a_turkish_title_through_the_service"
        status: pass
    human_judgment: false
  - id: D3
    description: "The Edit Theme dialog: select opening rule, statuses, kept per-language text, Save enabled only for a valid change, incomplete-language line, discard question, saved/failed/missing answers"
    requirement: THEM-02
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/edit.rs#edit_select_opens_on_the_ui_language_when_complete_else_default, edit_statuses_follow_the_texts, edit_changing_the_language_keeps_what_was_typed, edit_save_is_disabled_until_a_valid_change, edit_an_incomplete_language_blocks_save_with_its_line, edit_discard_question_on_close_with_changes, edit_saved_reloads_and_closes"
        status: pass
    human_judgment: true
    rationale: "How the dialog looks on the maintainer's screen (select list, status icons, spacing at 640 px) is a judgment of 05-54"
  - id: D4
    description: "The Edit Theme item sits after Show in Folder and before the separator and Delete Theme, and opens the dialog of the card's theme"
    requirement: LIB-05
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/library/menu.rs#library_menu_edit_sits_before_delete"
        status: pass
    human_judgment: false
  - id: D5
    description: "Every text of the dialog resolves, and the dialog mirrors in Arabic and Hebrew with the theme's title isolated in the discard question"
    requirement: THEM-02
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/edit.rs#edit_every_text_resolves, rtl_edit_mirrors_and_draws_a_theme_title_in_its_own_direction"
        status: pass
    human_judgment: true
    rationale: "Reading order of Arabic and Hebrew words on screen is not something the maintainer or a test can judge here (docs/GPUI.md limit 1)"

duration: 27 min
completed: 2026-12-09
status: complete
---

# Phase 5 Plan 47: Edit Theme Summary

**Edit Theme from the card menu: a Localization select with Default and the 25 languages and their statuses, saved by the service's theme worker as an atomic SucroseInfo.json rewrite with the legacy Versionly step**

## Performance

- **Duration:** 27 min
- **Started:** 2026-12-09T01:08:00Z
- **Completed:** 2026-12-09T01:35:00Z
- **Tasks:** 2
- **Files modified:** 42 (25 of them the regenerated legacy locale files and 1 new)

## Accomplishments

- **Core:** `author::increment_version` (C# `Versionly.Increment`: revision + 1 and carries above 9; no build or revision, or an overflow, is 0.0.0.0 as the legacy `catch`), `validate_localization`, `is_language_code`, and `validate_texts` (`validate_fields` without the source, which `validate_fields` now calls).
- **IPC:** `PortalRequest::SaveTheme`, `ThemeEditView`, `PortalEvent::ThemeSaved`, `SaveOutcome`, appended; a worst-case request (25 languages of three-byte characters, every field full) is checked to fit one 64 KiB frame.
- **Service:** `theme_ops::save` checks the folder name (one plain library folder, no link, no staging), the fields and the language entries, replaces Title, Description, Author, Contact, Tags (null when empty), Arguments (Application only, null when empty), Localization (null when none), raises Version, writes `SucroseInfo.json.part` and renames it over the file. It runs on the worker behind earlier jobs; the service refuses while the library moves. Log: `theme saved folder= version=`. A theme that plays is saved too, nothing is restarted.
- **Portal:** `dialogs/edit.rs` (640 px): type chip, the Localization select (200 px, Default first, 12 px status icons CircleCheck, Pencil, Ban and a muted CircleX), Title and Description of the chosen language, Author, Contact, Tags, Arguments for Application; the select opens on the Portal's language when the theme has both texts for it; texts typed for other languages are kept; Save Theme is enabled only for a changed, valid form with no half-done language and a connected service; the version note stands above the footer; Close, Escape and a click outside ask "Discard your changes?" when something was typed. The answer arrives through `app.rs` (`ThemeSaved`): saved or missing closes the dialog and scans the library again, failed or invalid keeps it open with the failed line.
- **Menu:** Edit Theme (`Pencil`) after Show in Folder, before the separator and Delete Theme.
- **Strings:** `Portal.ThemeEdit.` imported (`PREFIXES`), `Portal.LibraryCard.MenuEdit` and `Portal.ThemeEdit.Save` reworded (`REPLACED_KEYS`, "Edit Theme", "Save Theme"), the seven new keys in `sucrose.en.yml` and `REQUIRED_KEYS`; `Portal.LibraryCard.MenuEdit` and `Portal.ThemeEdit.` in `AWAITING_TRANSLATION`.
- **Docs:** FEATURES Edit row (🟨 until 05-54) and the card menu rows; GPUI.md lessons.

## Task Commits

1. **Task 1: Turkish title saved from the card (tracer)** - `76c6846b` (feat). It also holds Task 2's strings, key lists, regenerated locale files and its two tests: the dialog cannot be tested without its texts.
2. **Task 2: docs** - `b381b100` (docs): FEATURES.md and GPUI.md.

**Plan metadata:** the docs(05-47) completion commit that holds this file, STATE.md and ROADMAP.md.

## Files Created/Modified

See the front matter. The new file is `apps/sucrose-portal/src/dialogs/edit.rs`.

## Names later plans rely on

- Core: `sucrose_core::author::{increment_version, validate_localization, validate_texts, is_language_code, known_language_code}`.
- IPC (protocol stays 16): `PortalRequest::SaveTheme { folder, edit }`, `ThemeEditView { title, description, author, contact, tags: Option<Vec<String>>, arguments: Option<String>, localization: Option<BTreeMap<String, LocalizedText>> }`, `PortalEvent::ThemeSaved { folder, outcome }`, `SaveOutcome::{Saved { version: String }, Invalid(FieldError), Missing, Failed}`. **The plan said `Saved { version: LegacyVersion }`: it is text (see deviations); `SaveOutcome` is not `Copy`.**
- Service: `theme_ops::{save, ThemeWorker::save}`, private `ThemeJob::Save`; the service arm of `SaveTheme` is next to `CancelCreate`.
- Portal: `dialogs::edit::{EDIT_WIDTH, EditData::from_theme(theme, ui_language), EditDialog, EditFooter, Status, open, open_form, on_saved, set_connected}`, `dialogs::create::open_edit(data, link, connected, window, cx)`, `LibraryView::edit_theme`, `MenuActions::on_edit`. Shared with Create and now `pub(super)`: `create::{field_block, error_line, error_key, Field::slug, Field::of_error, COLUMN_WIDTH, DESCRIPTION_HEIGHT}`. **05-48 adds Share Theme between Show in Folder and Edit Theme in `card_menu`.**
- Marks: `library-menu-edit-{index}`, `edit-heading`, `edit-chip`, `edit-form`, `edit-select`, `edit-select-value`, `edit-label-localization`, `edit-{title,description,author,contact,tags,arguments}`, `edit-label-*`, `edit-counter-*`, `edit-error-*`, `edit-incomplete`, `edit-failed`, `edit-version-note`, `edit-save`, `edit-close`, `edit-discard-body`, `edit-discard-keep`, `edit-discard-confirm`.
- Keys: `Portal.LibraryCard.MenuEdit`, `Portal.ThemeEdit.{Save, Discard.Title, Discard.Body, Discard.Confirm, Discard.Keep, Incomplete, VersionNote, Failed}` (new or reworded) and the legacy `Portal.ThemeEdit.{Title, Close, Localization, ThemeLocalization, ThemeTitle, ThemeDescription, ThemeAuthor, ThemeContact, ThemeTags, ThemeArguments}` with their `.Hint`. The field error lines reuse `Portal.ThemeCreate.Error.*`.
- Icons added to `PageIcons`: `Ban`, `Pencil`.
- Log line: `theme saved folder= version=`; refusals: `theme save refused`, `theme save failed`.
- Tests: the 4 `author_`/IPC/theme_ops names of the plan, `theme_ops_save_runs_on_the_worker_in_order_with_the_other_jobs`, `theme_ops_save_keeps_localization_entries_of_unknown_codes`, `edit_data_shows_a_known_code_in_any_case_and_hides_unknown_ones`, `save_messages_round_trip_and_keep_their_kinds`, `the_largest_edit_request_fits_a_frame`, `themes_save_a_turkish_title_through_the_service`, `edit_select_opens_on_the_ui_language_when_complete_else_default`, `edit_statuses_follow_the_texts`, `edit_changing_the_language_keeps_what_was_typed`, `edit_save_is_disabled_until_a_valid_change`, `edit_an_incomplete_language_blocks_save_with_its_line`, `edit_discard_question_on_close_with_changes`, `edit_saved_reloads_and_closes`, `edit_every_text_resolves`, `rtl_edit_mirrors_and_draws_a_theme_title_in_its_own_direction`, `library_menu_edit_sits_before_delete`. The older `library_menu_lists_review_use_customize_and_show_in_folder_in_order` no longer lists "edit" among the items that have no placeholder.

## Decisions Made

See key-decisions. No entry in docs/DECISIONS.md (the accepted atomic-write change is already recorded in 05-CONTEXT D-01; D-061 stays reserved for 05-51).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] `SaveOutcome::Saved` carries the version as a string**
- **Found during:** Task 1 (IPC round-trip test)
- **Issue:** The plan names `Saved { version: LegacyVersion }`; `LegacyVersion` deserializes through `deserialize_any`, which postcard does not support, so the event could be sent but never read (`decode: WontImplement`).
- **Fix:** `version: String` (the legacy text form); `SaveOutcome` lost `Copy`.
- **Files modified:** crates/sucrose-ipc/src/portal.rs
- **Committed in:** 76c6846b

**2. [Rule 2 - Missing critical functionality] Rules the plan left to the executor**
- **Found during:** Task 1
- **Issue:** `validate_fields` checks a source the edit does not change (a theme with an odd stored source could never be edited); the legacy edit refused arguments of blanks only; arguments are meaningless for a non-Application theme.
- **Fix:** `validate_texts` split out of `validate_fields`; the service refuses blank-only arguments and keeps a non-Application theme's own arguments; `validate_localization` answers `FieldError::Title` for a code outside the 25 (no `FieldError` variant appended, so no fan-out into the Create dialog's matches).
- **Committed in:** 76c6846b

### Scope notes

- **Edit dialog in its own file.** The plan's artifact says `pub fn open_edit` in create.rs; it is there (a thin entry beside `open_create`), the dialog itself is `dialogs/edit.rs`, because create.rs is 2000 lines of Create-specific state. The shared field block was moved out of `CreateDialog::block` into `field_block` instead of being copied.
- **Task 2's strings and its two tests landed in the Task 1 commit** (the dialog and its tests need the texts); the Task 2 commit holds the docs.
- **Behavior changes, recorded in FEATURES:** a language without texts shows empty fields (the legacy status function fell back to the Default texts and showed it complete); an entry of `Localization` under a key that is none of the 25 codes is not shown and a save leaves it exactly as it was (the legacy edit changes only the entry of the language being edited; fixed after the orchestrator's finding in the fix(05-47) commit), and a known code stored in another letter case (`tr`) is shown and saved as `TR` with the old spelling replaced, so no duplicate is left (the legacy dictionary would have added `TR` beside `tr`); entries are written in key order, as the library reader keeps them; the dialog gives its Title field the focus when it opens.
- **"Drawn in its own direction"** is proven where the dialog draws the theme's title as text of its own: the discard question's `{title}` (isolated in Arabic and Hebrew). The Title input itself is the text system's own run; no test reads its glyph order.
- **Not built:** no separate toast for a saved theme (no key in the plan's list); the card shows the new texts after the library scan.

**Post-execution fix:** the first version dropped `Localization` entries under unknown keys on save; `theme_ops::save` now keeps them as they were (limit: an unknown entry's own extra properties, if it had any besides Title and Description, are not read by `LocalizedText` and so not kept).

**Total deviations:** 2 auto-fixed (1 bug, 1 missing functionality), 5 scope notes. **Impact:** none on the plan's truths beyond the version type on the wire.

## Issues Encountered

- GPUI facts found while testing, recorded in docs/GPUI.md: `on_close` does not fire for a close made by code, `set_value` sends no `Change`, a select inside a plain column does not mirror.
- Two of my own edits briefly clobbered a block of portal.rs and a use list in theme_ops.rs (a bad search string); both were repaired at once and the diffs reviewed before the commit.

## What was run and what was only read

Run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` (clean), `cargo xtask ci` (exit 0, 3593 passed in 87 binaries; before this plan 3574), `cargo xtask localize` (regenerated, only the ThemeEdit labels and the two reworded keys changed), the Round C localize gate of Task 2 (GATE_OK: 1800 missing-key lines, all Round C keys, summary count equal), the new tests by name, 12 loops of the Portal edit and menu tests (all green), the service integration test (started a scratch service, no sucrose process was left). Only read: the look of the dialog on screen; no app was started, no window captured, nothing of the maintainer's data or library was touched (all tests use scratch folders of their own). Linux and macOS clippy were not run; the new code has no `cfg` arm. No COM, shell or FFI call was added, so no 20-fold loop of a crate binary was needed.

## Known Stubs

None.

## Threat Flags

None beyond the plan's register. T-05-99 is mitigated and tested: `theme_ops_save_of_a_missing_theme_is_missing` (path-like names, a staging folder, a link, a missing description), `theme_ops_save_keeps_every_other_field` (every refused field writes nothing, unknown fields stay) and the `.part` rename. The `.part` file is the one new write inside a library folder; it is removed on any failure.

## Next Phase Readiness

- 05-48 can add Share Theme between Show in Folder and Edit Theme in `card_menu`.
- 05-52 and 05-53: the new Portal keys wait in `AWAITING_TRANSLATION` (`Portal.LibraryCard.MenuEdit`, `Portal.ThemeEdit.`).
- Open for 05-54: the look of the dialog at 640 px and in Arabic, the select list with 26 options, a real Save against a scratch theme of a running service, and that the card shows the saved texts.

## Self-Check: PASSED

- `apps/sucrose-portal/src/dialogs/edit.rs` exists; commits 76c6846b and b381b100 are ancestors of HEAD (`git rev-list --count` from the recorded base gives 2); `grep -c "pub fn increment_version" crates/sucrose-core/src/author.rs` is 1 and `grep -c "SaveTheme {" crates/sucrose-ipc/src/portal.rs` is at least 1; `git ls-files --eol` shows `i/lf w/lf` for create.rs and FEATURES.md.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-09*
