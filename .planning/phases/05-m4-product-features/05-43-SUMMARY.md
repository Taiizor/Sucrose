---
phase: 05-m4-product-features
plan: 43
subsystem: theme-create-dialog
tags: [theme-create, dialog, header, gpui, i18n, rtl]

requires:
  - phase: 05-m4-product-features
    provides: "05-42: PortalRequest::CreateTheme, PortalEvent::CreateProgress, sucrose_core::author (limits, parse_tags, validate_fields, extensions); 05-41: Header::set_connected, the disconnected tooltip key, the import dialog's middle_ellipsis"
provides:
  - "The header action Create Wallpaper (Plus, Library page only, disabled with the disconnected tooltip)"
  - "dialogs::create: the Create Theme dialog (type tiles, the Url and YouTube forms, pickers, prefills, per-field checks, creating state, result handling)"
  - "Portal.ThemeCreate. imported from the legacy locales; new and reworded Portal.ThemeCreate.* keys"
affects: [05-44, 05-45, 05-46, 05-50, 05-52, 05-53, 05-54]

actuals:
  tokens: 36000
  tasks: 2
  commits: 2
plan_head_before: 16f28df88b2773c0027b71b21a0e57d56f0c68a6
plan_head_after: 7fb670aa7ac1360e3d980e121f71dfb82f4cf4f4

tech-stack:
  added: []
  patterns:
    - "A dialog entity (CreateDialog) with a title entity and a footer entity that observe it; a global Open names it so the app routes the service's stages"
    - "A field's check is the author rules run on a probe form whose other fields are replaced by values that pass, so each field gets its own error from validate_fields"

key-files:
  created:
    - apps/sucrose-portal/src/dialogs/create.rs
  modified:
    - apps/sucrose-portal/src/header.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/assets.rs
    - apps/sucrose-portal/src/dialogs/mod.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/locales/legacy.*.yml
    - xtask/src/localize.rs
    - docs/FEATURES.md
    - docs/GPUI.md

key-decisions:
  - "The YouTube tile shows SquarePlay: the pinned gpui-kit-assets (Lucide) has no Youtube icon"
  - "Choose Another File closes only the notice; the failed file is not known to the Portal, so it does not reopen a picker"
  - "The Portal sends no Stop Creating: the IPC has no cancel request (UI-SPEC lists the button, the plan's truths do not)"

requirements-completed: []

coverage:
  - id: D1
    description: "Create Wallpaper on the Library header, disabled while disconnected, hidden on the Store page"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/header.rs#create_action_is_on_the_library_header_only_and_disabled_while_disconnected, create_action_fits_the_900_px_header_in_english_and_german"
        status: pass
    human_judgment: false
  - id: D2
    description: "Create Theme dialog: tiles, form, checks, creating state, result, notices"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/create.rs#create_* (17 tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The dialog mirrors in right-to-left and every text resolves"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/create.rs#rtl_create_mirrors_tiles_back_counters_and_footer, create_every_text_resolves"
        status: pass
    human_judgment: false
  - id: D4
    description: "How the dialog looks at 900 px and in Arabic (spacing, border, wrapping)"
    verification: []
    human_judgment: true
    rationale: "Looked at in the 05-54 captures; no screen was captured in this plan"

duration: 20min
completed: 2026-12-09
status: complete
---

# Phase 5 Plan 43: Create Theme dialog Summary

**The header's Create Wallpaper opens the legacy Create Theme dialog: Url and YouTube tiles, the form with counters, per-field author-rule checks, cover and preview pickers, the creating state and the result (toast, reason or the File in Use and Access Warning dialogs), with Portal.ThemeCreate. imported from the legacy locales.**

## Performance

- **Duration:** about 20 min
- **Started:** 2026-12-08T23:06:00Z
- **Completed:** 2026-12-08T23:26:00Z
- **Tasks:** 2
- **Files modified:** 10 (plus the 25 generated legacy locale files)

## Accomplishments

- Create Wallpaper (`Plus`, ghost) after the search box, Library page only; a wrapper div carries the tooltip (legacy text, or "Sucrose can't add themes until it is connected." while disconnected, with the button disabled).
- `dialogs::create`: step 1 tiles (184 x 96, legacy titles and descriptions, no tile for a type without a create path), step 2 form in the UI-SPEC order, counters at the end edge of the label line, 1 px destructive border plus `CircleAlert` and the error line, first failing field focused, check on blur, Enter creates only when Create Theme has the focus, Escape and Close do nothing while creating, Done and Started close with the toast and ask the app to reload the library, Failed keeps the form with the reason, Locked and Access open the legacy dialogs.
- `prefill(kind, source, ...)` is ready for 05-50; it carries `expect(dead_code)` outside tests, which 05-50 removes when it calls it.
- Run: `cargo xtask ci` (fmt, clippy -D warnings, workspace tests) passed; `cargo test -p sucrose-portal --no-fail-fast` 768 passed; both plan verify commands (including the localize gate) exit 0. No app was started and no screenshot was taken (view tests only).

## Task Commits

1. **Task 1: Create a Url theme from the header (tracer)** - `cf8efa39` (feat)
2. **Task 2: RTL, texts, FEATURES** - tests `rtl_create_mirrors_tiles_back_counters_and_footer` and `create_every_text_resolves` were written together with the dialog in `cf8efa39`; `7fb670aa` (docs) holds the FEATURES rows and the GPUI.md lessons.

## Files Created/Modified

- `apps/sucrose-portal/src/dialogs/create.rs` - the dialog, its title and footer entities, the tests
- `apps/sucrose-portal/src/header.rs` - Create Wallpaper and its tests
- `apps/sucrose-portal/src/app.rs` - CreateProgress goes to the dialog; a lost link ends the wait
- `apps/sucrose-portal/locales/sucrose.en.yml`, `i18n.rs`, `xtask/src/localize.rs`, `legacy.*.yml` - keys, prefix, replaced keys, awaiting-translation prefix
- `docs/FEATURES.md`, `docs/GPUI.md`

## Names later plans rely on

New public names: `dialogs::create::{open_create, prefill, open_form, on_stage, on_disconnected, CreateDialog, CreateStep, CreateTitle, CreateFooter, Field, Values, field_invalid, invalid_fields, prefill_name, prefill_contact, type_key, CREATE_WIDTH}`; the private `TILES` array (type, icon) is where 05-44..05-46 add their tiles, and `CreateDialog::enter` is where a type's form fields differ (the form body is `CreateDialog::form`, the source label and field in it; the picker notes are in `picker`). `field_invalid` and `probe` take their per-type source from `probe(kind)`; the five non-Url types already return Source errors. Debug selectors: `create-tiles`, `create-tile-{Url|YouTube}`, `create-back`, `create-heading`, `create-form`, `create-{source,title,description,author,contact,tags}`, `create-label-*`, `create-counter-*`, `create-error-*`, `create-pick-{thumbnail,preview}`, `create-remove-*`, `create-note-*`, `create-tile-{thumbnail,preview}`, `create-stage`, `create-failed`, `create-close`, `create-submit`, `create-notice-message`, `create-notice-close`, `header-create`. Test names: the nine of Task 1 and two of Task 2 as in the plan, plus `create_the_rules_refuse_what_the_author_rules_refuse`, `create_contact_prefill_follows_the_legacy_forms`, `create_enter_presses_create_theme_only_when_it_has_the_focus`, `create_pickers_refuse_a_wrong_extension_and_take_a_right_one`, `create_prefill_opens_step_two_with_the_type_and_the_source`, `create_losing_the_service_ends_the_wait`, `create_action_fits_the_900_px_header_in_english_and_german`.

New keys: `Portal.ThemeCreate.{Create, Creating, Lock.Close, Access.Close, Access.Message}` reword the legacy ones (REPLACED_KEYS), and `{Back, Remove, Error.Title, Error.Description, Error.Author, Error.Contact, Error.Tags, Error.Url, Error.YouTube, Error.Arguments, Error.Source, PreviewNote.Default, CoverNote, Created, CreatedStarted, Failed, Progress.Copying, Progress.Preview, Progress.Cover, Progress.Writing}` are new; the 05-52/05-53 translations cover them (`Portal.ThemeCreate.` is in AWAITING_TRANSLATION). `Error.Arguments` is not in the plan's key list: the service can refuse the arguments, so the mapping needs a text (05-46 shows the field).

## Decisions Made

See key-decisions. The legacy Author/Contact prefills are kept as the plan flagged.

## Deviations from Plan

**1. [Rule 3 - Blocking] YouTube tile icon.** The plan and UI-SPEC name `Youtube`; gpui-kit-assets 0.13 (Lucide) has no brand icons, so the tile shows `SquarePlay` (`Link` for Url is in the set). Recorded in create.rs, FEATURES and GPUI.md. Commit `cf8efa39`.

**2. [Rule 2 - Missing] `Portal.ThemeCreate.Error.Arguments`** added (UI-SPEC text "Use up to 250 characters.") so a service refusal of the arguments has a line.

**3. Task 2's two tests landed in the Task 1 commit** (they exercise the same file); the Task 2 commit holds the docs.

**4. Not built:** the "Stop Creating" button of the UI-SPEC (no cancel request exists in the IPC and the plan's truths do not list it), and a decoded picture in the 96 x 60 picker tile (the tile shows an icon and the file name below it, so no image is decoded on the UI thread); the picker notes for Gif and Video are 05-44 and 05-45's.

**Total deviations:** 2 auto-fixed, 2 scope notes. **Impact:** none on the plan's truths.

## Issues Encountered

A GPUI test window is not active by default, so `InputEvent::Blur` never fired in the first run of the blur test; `activate_window()` fixes it (documented in docs/GPUI.md). The `Open` global outlives a test window, so tests that open the dialog twice close the first one.

## Known Stubs

None.

## Threat Flags

None. The Portal sends the request and the service checks again (T-05-92); the prefill stays on the machine (T-05-93, accepted). No file of the theme is written by the Portal.

## Next Phase Readiness

05-44..05-46 add a tile to `TILES`, a form body and their picker notes; 05-50 calls `prefill` (and removes its `expect(dead_code)`). Open for 05-54: how the dialog looks at 900 px and in Arabic, and a real Create against a service (no service was started here).

## Self-Check: PASSED

- `create.rs` exists; commits `cf8efa39` and `7fb670aa` are on this branch (`git rev-list --count` from the recorded base gives 2); touched text files show `i/lf w/lf`.
