---
phase: 05-m4-product-features
plan: 42
subsystem: theme-create-service
tags: [theme-create, author-rules, theme-worker, auto-start, personal-rows, ipc]

requires:
  - phase: 05-m4-product-features
    provides: "05-39/05-40: the theme worker and its job queue, sucrose_core::archive (is_mail, is_youtube_all), IPC protocol 16; 05-26: the store's Auto Start path (D-38)"
provides:
  - "sucrose_core::author: the legacy field rules once (limits, tags parsing, contact and source checks, cover and preview extensions)"
  - "PortalRequest::CreateTheme and PortalEvent::CreateProgress: the service creates Url and YouTube themes with the legacy layout and defaults"
  - "Auto Start for created themes (Engine.LibraryStart) through the Use path of the store's Auto Start"
  - "The Personal rows Deletion Confirmation and Auto Start (created theme), and Delete Theme without the dialog when the first is off"
affects: [05-43, 05-44, 05-45, 05-46, 05-52, 05-53, 05-54]

actuals:
  tokens: 33000
  tasks: 3
  commits: 3
plan_head_before: c92592d27206e1757fca77782697b79f08bb2960
plan_head_after: f6c32bde955463eeac31d83b628a4db39c0b7fbd

tech-stack:
  added: []
  patterns:
    - "A create builds in <key>.tmp with an empty .creating marker; the next create removes marked leftovers only, never a staging folder of the store or of an import"
    - "The service re-validates every field of a Portal request with the shared rules before it writes anything"

key-files:
  created:
    - crates/sucrose-core/src/author.rs
    - apps/sucrose/assets/theme/Thumbnail.jpg
    - apps/sucrose/assets/theme/Preview.gif
  modified:
    - crates/sucrose-core/src/lib.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/theme_ops.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose/tests/themes.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/settings/personal.rs
    - apps/sucrose-portal/src/settings/rows.rs
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/library/menu.rs
    - docs/FEATURES.md

key-decisions:
  - "A create reports Done from the worker and the service loop turns it into Started when Auto Start runs the Use path and it is applied (same shape as the store's Auto Start)"
  - "A staging folder left by a dead create is recognised by an empty .creating marker, so the next create never removes a store or import staging folder"
  - "Until 05-44..05-46 the service answers Invalid(Source) for Gif, Web, Video and Application"

requirements-completed: []

coverage:
  - id: D1
    description: "Legacy field rules in sucrose_core::author, shared by Create, Edit and the archive check"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "crates/sucrose-core/src/author.rs#author_limits_accept_the_limit_and_refuse_one_more, author_tags_follow_the_legacy_parsing, author_contact_is_a_url_or_a_mail, author_url_and_youtube_sources"
        status: pass
    human_judgment: false
  - id: D2
    description: "The service creates Url and YouTube themes in <key>.tmp with the legacy defaults and SucroseInfo.json, and removes the staging folder on failure"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "apps/sucrose/src/theme_ops.rs#theme_ops_create_*"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/themes.rs#themes_create_a_url_theme_through_the_service, themes_create_a_youtube_theme_through_the_service, themes_create_refuses_a_bad_youtube_address"
        status: pass
    human_judgment: false
  - id: D3
    description: "Auto Start for created themes applies the theme through the Use path"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "apps/sucrose/src/service.rs#create_with_library_start_runs_use_and_reports_started, create_without_library_start_reports_done"
        status: pass
    human_judgment: true
    rationale: "Proven with a fake supervisor that starts no process; Started with a real engine is not exercised (a test must not load an address)"
  - id: D4
    description: "Personal rows Deletion Confirmation and Auto Start (created theme), and Delete Theme without the dialog when the first is off"
    requirement: UI-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal personal_library_rows_follow_the_settings, library_menu_delete_without_confirmation_sends_at_once, setting_rows_*; apps/sucrose delete_confirm_and_library_start_are_stored_under_their_legacy_keys, tests/portal.rs library_settings_round_trip_through_the_service"
        status: pass
    human_judgment: true
    rationale: "No eye check of the drawn page was made in this plan; 05-54 and the maintainer's verification own it"

duration: 20min
completed: 2026-12-08
status: complete
---

# Phase 5 Plan 42: Create Url and YouTube themes in the service Summary

**The service creates Url and YouTube themes with the C# dialog's field rules, layout and default cover and preview (built in `<key>.tmp`, checked, renamed), applies them through the store's Auto Start path when Engine.LibraryStart is on, and the Personal page gains Deletion Confirmation and Auto Start (created theme).**

## Performance

- **Duration:** about 20 min
- **Started:** 2026-12-08T22:41:00Z
- **Completed:** 2026-12-08T23:02:00Z
- **Tasks:** 3
- **Files modified:** 16 (13 listed above plus 2 binary defaults and lib.rs)

## Accomplishments

- `sucrose_core::author` holds the legacy limits (title 1..50, description 1..500, author 1..50, contact 1..250 with IsUrl or IsMail, up to 5 tags of 1..20, tags text 104, arguments 250, source 250) counted in UTF-16 units as .NET does, the tags parsing of the dialog, and the cover and preview extensions. `is_mail` and `is_youtube_all` stay in `sucrose_core::archive` and are reused, no second copy.
- `PortalRequest::CreateTheme(CreateThemeView)` and `PortalEvent::CreateProgress(CreateStageView)` (appended under protocol 16): the worker re-checks the fields, validates picked cover and preview paths (absolute, a regular file, never a link, accepted extension), builds `<key>.tmp`, writes the legacy default `Thumbnail.jpg` and `Preview.gif` (copied byte for byte from the C# assets) or the picked files as `t_<name>` and `p_<name>`, writes `SucroseInfo.json` as the C# dialog does (CRLF, 2-space indent, nulls explicit, Tags [] when none), runs `check_theme`, removes the marker and renames. The stages are Copying, Preview, Cover, Writing, then Done, Started or Failed.
- Auto Start: a Done create with `Engine.LibraryStart` on runs `handle_use` on the service loop and tells the Portal Started only when the Use was applied.
- Personal page: Deletion Confirmation and Auto Start (created theme) around Corrupt Themes in the legacy order; `CURRENT_ROUND` is Round C; Delete Theme sends at once, with the same toasts, when the confirmation is off.

## Task Commits

1. **Task 1: A Url theme is created through the service** - `8c4f985d` (feat)
2. **Task 2: The YouTube path and the Themes row** - `cdf95f21` (test)
3. **Task 3: The Personal rows and Delete without the dialog** - `f6c32bde` (feat)

**Plan metadata:** the docs commit that follows this file.

## Decisions Made

- The worker always reports Done; the service loop (which owns placement and renderers) upgrades it to Started, exactly as for a store install.
- Dead-create cleanup is by marker: a `*.tmp` folder holding `.creating` is removed by the next create; others stay. The import and the store keep their own leftover rules.
- The other four types answer `Invalid(Source)` until their plans (05-44..05-46) add their file handling.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Portal needed an arm for the new event**
- **Found during:** Task 1 (cargo check of the whole workspace)
- **Issue:** `PortalEvent::CreateProgress` made the match in `apps/sucrose-portal/src/app.rs` non-exhaustive.
- **Fix:** a debug-log arm with a comment that the Theme Create dialog (05-43) will show the stages.
- **Files modified:** apps/sucrose-portal/src/app.rs
- **Committed in:** 8c4f985d

**2. [Rule 1 - Bug] Shared English text "Auto Start" broke the table test**
- **Found during:** Task 3
- **Issue:** Auto Start of the store and of created themes read the same English text; the rows.rs test gives the nth drawing of a shared text to the nth key that gave it, so the new row had to be built after the store's.
- **Fix:** the two new rows are built after `adult`, with a comment.
- **Files modified:** apps/sucrose-portal/src/settings/personal.rs
- **Committed in:** f6c32bde

---

**Total deviations:** 2 auto-fixed (1 blocking, 1 bug in my own ordering)
**Impact on plan:** none on scope.

## Issues Encountered

None. `store_settings_round_trip_through_the_service` did not fail in any run of this plan.

## What was run and what was only read

Run: `cargo xtask ci` (fmt, clippy with warnings denied, workspace tests): exit 0, 3497 passed, 0 failed, with the new tests named in the plan (`author_*` 5, `theme_ops_create_*` 5 plus the queue test, `create_with_*` 2, `themes_create_*` 3 against a real service on a scratch folder, `personal_library_rows_follow_the_settings`, `setting_rows_*`, `delete_confirm_and_library_start_are_stored_under_their_legacy_keys`, `library_settings_round_trip_through_the_service`, `library_menu_delete_without_confirmation_sends_at_once`, IPC round trips and wire indexes). The integration tests run with `Engine.LibraryStart=false`, so no created Url or YouTube theme was applied and no address was loaded. Auto Start is proven with a fake supervisor that starts no process. Not run: the FFI loop (no new FFI; `file_in_use` is existing), the 24 other languages (no new key), a visual capture of the Personal page (no eye check was asked of this plan), Linux and macOS builds (CI). `cargo xtask localize --check` still prints the known awaiting-translation keys of Round C (none added here). I started no Sucrose process outside the tests; the msedgewebview2 processes on the machine are not mine.

## Names later plans rely on

- `sucrose_core::author::{ThemeFields, FieldError, validate_fields, parse_tags, length, has_extension, TITLE_MAX, DESCRIPTION_MAX, AUTHOR_MAX, CONTACT_MAX, TAGS_TEXT_MAX, TAG_MAX, TAGS_MAX, ARGUMENTS_MAX, SOURCE_MAX, COVER_EXTENSIONS, PREVIEW_EXTENSIONS}`. `FieldError` has Title, Description, Author, Contact, Tags, Arguments, Url, YouTube, Source; it derives Serialize and Deserialize (it travels in `CreateFailure::Invalid`). `validate_fields` takes the tags as a `Vec<String>` (05-43 uses `parse_tags` for the text field; 05-47's edit reuses `validate_fields`).
- IPC: `PortalRequest::CreateTheme(CreateThemeView)`, `CreateThemeView { kind, source, thumbnail, preview, title, description, author, contact, tags, arguments }`, `PortalEvent::CreateProgress(CreateStageView)`, `CreateStageView { Copying, Preview, Cover, Writing, Done { folder }, Started { folder }, Failed(CreateFailure) }`, `CreateFailure { Invalid(FieldError), Locked, Access, Library }`, `SettingChange::{DeleteConfirm, LibraryStart}`, `PortalSettings::{delete_confirm, library_start}` (all appended, protocol still 16).
- `theme_ops::ThemeWorker::create(view, library)`; private `ThemeJob::Create`, `create_files`, `create_theme` (the Url/YouTube-only gate is the first lines of `create_theme`: 05-44..05-46 widen it and add their source handling there); constants `DEFAULT_COVER`, `DEFAULT_PREVIEW`, `CREATE_MARKER`; files `apps/sucrose/assets/theme/{Thumbnail.jpg, Preview.gif}` (`-text`).
- Service: `create_auto_start`, `create_start_folder`, `create_start_answer` in service.rs.
- Portal: `LibrarySettings::delete_confirm`; selectors `delete-confirm` and `library-start` on the Personal page; `CURRENT_ROUND` is Round C.
- Log lines: `theme created folder=<key> kind=<Type>`, `theme create failed reason=<failure>`.
- Tests: `author_limits_accept_the_limit_and_refuse_one_more`, `author_tags_follow_the_legacy_parsing`, `author_contact_is_a_url_or_a_mail`, `author_url_and_youtube_sources`, `author_extensions_are_matched_in_any_letter_case`; `theme_ops_create_writes_the_legacy_info_and_the_defaults`, `theme_ops_create_refuses_invalid_fields_and_writes_nothing`, `theme_ops_create_removes_the_staging_folder_on_failure`, `theme_ops_create_copies_a_picked_cover_and_preview_with_their_prefixes`, `theme_ops_two_creates_run_one_after_the_other_behind_earlier_jobs`, `theme_ops_create_youtube_follows_is_youtube_all`; `create_with_library_start_runs_use_and_reports_started`, `create_without_library_start_reports_done`; `themes_create_a_url_theme_through_the_service`, `themes_create_a_youtube_theme_through_the_service`, `themes_create_refuses_a_bad_youtube_address`; `create_messages_round_trip_and_keep_their_kinds`, `the_two_library_changes_round_trip_and_change_only_their_own_field`; `personal_library_rows_follow_the_settings`, `library_menu_delete_without_confirmation_sends_at_once`, `delete_confirm_and_library_start_are_stored_under_their_legacy_keys`, `library_settings_round_trip_through_the_service`.

## Known Stubs

None. The Portal arm for `CreateProgress` only logs, by design: nothing sends `CreateTheme` before 05-43.

## Threat Flags

None. T-05-91 (only addresses the legacy IsUrl and IsYouTubeAll accept) and T-05-92 (the service validates the fields itself; picked paths must be absolute regular files with an accepted extension, never links; nothing outside `<key>.tmp` is written) are mitigated and covered by tests.

## Next Phase Readiness

- 05-43 can build the Theme Create dialog on `CreateThemeView`, `parse_tags` and the stage events; 05-44..05-46 widen the type gate in `create_theme`.
- Open for 05-54: Started with a real engine was not exercised.

## Self-Check: PASSED

- `author.rs`, the two default pictures and this plan's tests exist; commits `8c4f985d`, `cdf95f21` and `f6c32bde` are on this branch (`git rev-list --count` from the recorded base gives 3).
