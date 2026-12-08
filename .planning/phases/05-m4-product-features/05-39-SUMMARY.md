---
phase: 05-m4-product-features
plan: 39
subsystem: service-theme-worker-and-portal-library
tags: [recycle-bin, theme-worker, ipc, delete-theme, gpui, i18n]

requires:
  - phase: 05-m4-product-features
    provides: "05-38 card menu (MenuActions, card_menu) and the Review dialog (ReviewData, ReviewView), sucrose_core::library::folder_size, library_ops::Trash, store_ops worker pattern"
provides:
  - "IPC v16: PortalRequest::DeleteTheme, PortalEvent::ThemeDeleted, DeleteOutcome"
  - "apps/sucrose/src/theme_ops.rs: ThemeWorker (optional module, D-008), delete, is_library_folder, ThemeDirs"
  - "Delete Theme menu item and dialog (dialogs::review::open_delete) with toasts and library reload"
affects: [05-40, 05-42, 05-47, 05-48, 05-52, 05-53, 05-54]

actuals:
  tokens: 60000
  tasks: 2
  commits: 2

tech-stack:
  added: []
  patterns:
    - "A service worker that exists only while its jobs are queued (theme worker, same shape as the store worker) and reports through an Event variant to the main loop"
    - "One dialog body (ReviewView) with an optional consequence paragraph reused by Review and Delete"

key-files:
  created:
    - apps/sucrose/src/theme_ops.rs
    - apps/sucrose/tests/themes.rs
  modified:
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/service/properties.rs
    - apps/sucrose-portal/src/library/menu.rs
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/library/card.rs
    - apps/sucrose-portal/src/dialogs/review.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/locales/legacy.*.yml
    - xtask/src/localize.rs
    - docs/FEATURES.md

key-decisions:
  - "A name that is not one library folder, a staging folder, a link and a vanished folder all answer Missing (nothing touched); only a refused bin is Failed"
  - "The dialog sends nothing itself: the confirm button runs the handler the library gives it; the library keeps the title of each pending delete for the toast"
  - "The bin name reuses the existing Portal.Bin.RecycleBin and Portal.Bin.Trash keys through library::bin_name instead of the plan's new Portal.ThemeDelete.Bin.* keys"
  - "Playing in the Portal is the selected-and-running card or any connected monitor that runs the theme; the service decides again from running_wallpapers"

patterns-established:
  - "Portal.ThemeDelete. legacy prefix imported; ThemeDelete.Delete and LibraryCard.MenuDelete reworded through REPLACED_KEYS"

requirements-completed: []

duration: 22 min
completed: 2026-12-09
status: complete
plan_head_before: 1ee091d7
plan_head_after: 1280ee0310c4c4c3726b52bd530b95c26a2bacc3
coverage:
  - id: D1
    description: "A theme goes to the recycle bin from its card: menu, dialog, DeleteTheme, theme worker, bin, property files, ThemeDeleted, library reload"
    requirement: THEM-03
    verification:
      - kind: unit
        ref: "apps/sucrose/src/theme_ops.rs#theme_ops_delete_moves_the_folder_and_its_property_files"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/themes.rs#themes_delete_live_moves_a_scratch_theme_to_the_bin (ignored, run once)"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/library/menu.rs#delete_result_reloads_and_toasts"
        status: pass
    human_judgment: false
  - id: D2
    description: "A playing theme, a path, a staging folder, a link and a missing folder are refused without touching the disk; a refused bin keeps everything"
    requirement: THEM-03
    verification:
      - kind: unit
        ref: "apps/sucrose/src/theme_ops.rs#theme_ops_delete_refuses_a_path_a_staging_folder_and_a_link"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/themes.rs#themes_delete_of_the_playing_theme_is_refused"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/theme_ops.rs#theme_ops_a_refused_bin_keeps_the_folder_and_answers_failed"
        status: pass
    human_judgment: false
  - id: D3
    description: "The theme worker exists only while work is queued and runs jobs in arrival order"
    requirement: THEM-03
    verification:
      - kind: unit
        ref: "apps/sucrose/src/theme_ops.rs#theme_ops_worker_ends_when_idle"
        status: pass
    human_judgment: false
  - id: D4
    description: "The Delete Theme menu item is last, after a separator, disabled with its tooltip while the theme plays; the dialog focuses Keep Theme and sends only on Move to the bin"
    requirement: LIB-05
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/library/menu.rs#library_menu_delete_is_last_and_disabled_while_playing"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/review.rs#delete_dialog_focuses_keep_theme_and_sends_only_on_move"
        status: pass
    human_judgment: false
  - id: D5
    description: "How the Delete item (destructive color) and the dialog look on screen was not looked at in a real window, and whether the Windows shell showed a dialog during the live bin move was not observed by an agent"
    requirement: THEM-03
    verification: []
    human_judgment: true
    rationale: "No window was captured (no app run); the live bin move ran in a test process whose desktop the agent cannot see, so a shell dialog would not have been noticed"
---

# Phase 5 Plan 39: Delete Theme to the recycle bin Summary

**Delete Theme from a library card moves the theme folder to the recycle bin through a new optional service theme worker (IPC v16), deletes its property files, refuses a playing theme in the service, and answers the Portal with toasts and a library reload.**

## Performance

- **Duration:** 22 min
- **Started:** 2026-12-08T21:08:14Z
- **Completed:** 2026-12-08T21:30:00Z
- **Tasks:** 2 (both landed in one code commit, see Task Commits)
- **Files modified:** 39 in the code commit (25 of them regenerated legacy.*.yml)

## Accomplishments

- IPC v16: `DeleteTheme { folder }`, `ThemeDeleted { folder, outcome }`, `DeleteOutcome { Deleted, Playing, Missing, Failed }`, appended with the kind() arm, wire-index entries and round trips; `portal_protocol_version_is_16`.
- `theme_ops.rs`: `ThemeWorker` (queue of one job kind, thread starts with the first job, ends 30 s after the queue empties, `PanicMark`, a panic in a job answers Failed, queue cap 64), `delete` (plain-name check, symlink_metadata, bin via `library_ops::Trash`, then the cache file `<Cache/Properties>/<folder>.json` and every `PropertiesKind::ALL` working copy removed for good). Logs: `theme worker started`, `theme worker stopped`, `theme deleted folder=`, `theme delete refused folder= reason=`, `theme delete failed folder=`.
- Service: `PortalRequest::DeleteTheme` refuses a non-folder name (Missing), a moving library (Failed) and a playing theme (Playing, from `running_wallpapers`) without queuing; otherwise closes an open properties document of the theme (so it is not written back) and queues the job; `Event::Theme` forwards the answer and invalidates the tray memo; the worker is stopped with the store worker on Quit and Close Applications.
- Portal: Delete Theme item (`Trash` icon and text in the destructive color, after a separator, disabled with the playing tooltip), Delete Theme dialog (consequence paragraph above the Review body, Keep Theme focused, destructive Move to the bin disabled with the playing note while the theme plays), `LibraryView::on_theme_deleted` (Deleted: info toast and reload; Missing: reload; Playing and Failed: error toasts), pending deletes keep the title for the toast.
- Strings: `Portal.ThemeDelete.` imported (all 25 legacy files regenerated), `MenuDelete` and `ThemeDelete.Delete` reworded through REPLACED_KEYS, new keys `ThemeDelete.{Keep,Body,Playing,Done,Failed}` and `LibraryCard.DeletePlaying` in sucrose.en.yml, REQUIRED_KEYS and the test-only AWAITING_TRANSLATION list.
- docs/FEATURES.md: the Review, delete row (D-27 behavior change recorded), the card row, "Legacy problems not to carry over".

## Task Commits

1. **Task 1 and Task 2: delete through the theme worker, the Portal item and dialog, the strings** - `83bdcb5d` (feat). The strings, the RTL and text-resolves tests live in the same files as Task 1, so both tasks landed together (as 05-38 did).
2. **FEATURES rows** - `1280ee03` (docs)

**Plan metadata:** the commit that carries this SUMMARY, STATE and ROADMAP.

## What was run and what was only read

Run (this machine, Windows toolchain):
- `cargo test -p sucrose-ipc`: passed (`portal_protocol_version_is_16`, the wire-index and round-trip tests).
- `cargo test -p sucrose theme_ops`: 6 passed; the sucrose bin test binary was looped 20 times on `theme_ops`: 20 of 20 passed.
- `cargo test -p sucrose --test themes delete -- --test-threads=1`: 2 passed, 1 ignored; looped 20 times: 20 of 20 passed; `tasklist.exe` shows no sucrose process afterwards.
- The one live bin test, once: `themes_delete_live_moves_a_scratch_theme_to_the_bin` passed (0.59 s). **The scratch folder now in the real Recycle Bin of E: is named `SucroseTestScratchTheme24940`; the maintainer may empty it.** Its Library folder, cache file and two working copies were checked gone; the log has `theme worker started` and `theme deleted folder=SucroseTestScratchTheme24940`. I did not look at the desktop, so I did not see whether the shell showed a dialog; the move returned in 0.59 s and the test passed, which a dialog waiting for an answer would not allow.
- Portal tests: the three plan-named tests (`library_menu_delete_is_last_and_disabled_while_playing`, `delete_dialog_focuses_keep_theme_and_sends_only_on_move`, `delete_result_reloads_and_toasts`) plus `delete_every_text_resolves`, `rtl_delete_dialog_mirrors_and_keeps_the_footer`, `delete_confirm_is_disabled_with_the_playing_note_while_the_theme_plays` and `a_page_left_empty_by_a_delete_shows_the_previous_page` each print `... ok`; the tooltip scans (`no_text_tooltip_outside_theme_text_tip`, `component_tooltip_labels_fit_in_260_px_in_every_language`) and `every_icon_the_portal_names_is_embedded` are part of the full run and pass.
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo test --workspace --no-fail-fast`: 3438 passed, 1 failed. The failure is `store_settings_round_trip_through_the_service` (apps/sucrose/tests/portal.rs:535: a `Memory` event arrived where the test expected `Changed`); it passed alone on rerun (1 passed). It is a load-sensitive ordering test of an earlier plan, not touched by this plan; flagged, not fixed.
- `cargo -q xtask localize --check`: exit 1 with exactly the 11 Round C keys missing in each of the 24 Rust-only files (264 lines: the three of 05-38 and the eight of this plan), every generated file current; the committed-locale test passes through the AWAITING_TRANSLATION list.

Not run: `cargo xtask ci` as one command (its parts fmt, clippy and test were run separately as above); no app and no Portal window was started or captured, so the look of the menu item and the dialog is unseen; the `themes_delete_of_the_playing_theme_is_refused` test plays a GIF wallpaper from a scratch folder on the maintainer's monitors for about a second (as the earlier non-ignored desktop tests do); Linux and macOS were not built (the new code has no OS `cfg`).

## Files Created/Modified

- `apps/sucrose/src/theme_ops.rs` - the theme worker, `delete`, `is_library_folder`, its six unit tests
- `apps/sucrose/tests/themes.rs` - two service tests and the ignored live bin test
- `crates/sucrose-ipc/src/portal.rs` - the v16 messages
- `apps/sucrose/src/service.rs`, `main.rs`, `service/properties.rs` - the request arm, `Event::Theme`, the worker, `PropertiesKind::ALL`, `properties` made `pub(crate)`
- `apps/sucrose-portal/src/library/menu.rs`, `mod.rs`, `card.rs` - the item, the handlers, `on_theme_deleted`
- `apps/sucrose-portal/src/dialogs/review.rs`, `app.rs` - the dialog and the event arm
- `apps/sucrose-portal/locales/*`, `i18n.rs`, `xtask/src/localize.rs` - strings
- `docs/FEATURES.md` - three rows

## Names later plans rely on

New public (crate) names:
- IPC: `PortalRequest::DeleteTheme { folder }`, `PortalEvent::ThemeDeleted { folder, outcome }`, `DeleteOutcome`, `PORTAL_PROTOCOL_VERSION = 16` (the one Round C bump; later plans append under 16).
- `theme_ops::{ThemeWorker, ThemeDirs, delete, is_library_folder, IDLE_END}`; `ThemeWorker::{new, delete, stop}`. **05-40..05-48 add their jobs as new variants of the private `ThemeJob` enum and new methods of `ThemeWorker`; the worker answers through the `report` closure, which the service turns into `Event::Theme(PortalEvent)`.** `ThemeWorker::new(trash, report)` takes an `Arc<dyn Trash + Send + Sync>`; `service::OsBin` is the real one.
- `service::properties::PropertiesKind::ALL`; `service::properties` is now `pub(crate)`.
- `library::menu::MenuActions` gained `on_delete` and `playing`; `card_menu(menu, &MenuSpec, &App)` now takes the `App` (for the theme color). 05-47 and 05-48 add Edit Theme and Share Theme before the last separator in `card_menu`; `item(...)` takes an optional tone color.
- `dialogs::review::{open_delete, consequence_text}`; `ReviewView::{playing, set_playing}`; `LibraryView::{delete_theme, confirm_delete, on_theme_deleted, is_playing}`; `LibraryView.deleting` and `delete_dialog`.
- Element marks: `library-menu-delete-{index}`, `delete-consequence`, `delete-playing-note`, `delete-keep`, `delete-confirm`.
- Keys: `Portal.LibraryCard.{MenuDelete,DeletePlaying}`, `Portal.ThemeDelete.{Title,Delete,Keep,Body,Playing,Done,Failed}` (legacy `Portal.ThemeDelete.*` labels are imported, not used). 05-42 makes the dialog optional with the Deletion Confirmation switch: `LibraryView::delete_theme` is the place (it opens the dialog; `confirm_delete` is the send).
- Tests: `portal_protocol_version_is_16`; `theme_ops_delete_moves_the_folder_and_its_property_files`, `theme_ops_delete_refuses_a_path_a_staging_folder_and_a_link`, `theme_ops_delete_of_a_missing_folder_is_missing`, `theme_ops_a_refused_bin_keeps_the_folder_and_answers_failed`, `theme_ops_worker_ends_when_idle`, `theme_ops_jobs_run_in_arrival_order_and_a_second_delete_answers_missing`; `themes_delete_of_a_missing_folder_answers_missing`, `themes_delete_of_the_playing_theme_is_refused`, ignored `themes_delete_live_moves_a_scratch_theme_to_the_bin`; `library_menu_delete_is_last_and_disabled_while_playing`, `delete_dialog_focuses_keep_theme_and_sends_only_on_move`, `delete_confirm_is_disabled_with_the_playing_note_while_the_theme_plays`, `delete_result_reloads_and_toasts`, `a_page_left_empty_by_a_delete_shows_the_previous_page`, `rtl_delete_dialog_mirrors_and_keeps_the_footer`, `delete_every_text_resolves`.
- Renamed or moved: the test `the_portal_protocol_is_at_version_fifteen_since_the_store_messages_were_appended` is now `portal_protocol_version_is_16`. The `dialogs::review::open_review` and `ReviewView::new` callers: `ReviewView::new` gained two arguments (consequence, playing); `open_review` is unchanged.

## Decisions Made

See key-decisions. No entry in docs/DECISIONS.md (D-27 already records the bin decision; D-061 stays reserved for 05-51).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The icon is `Trash`, not `Trash2`**
- **Found during:** Task 1 (Portal build)
- **Issue:** The plan names `Trash2` and says to add it to `PageIcons`; the gpui-kit 0.13 icon set has only `Trash` and `TrashOff`, so `IconName::Trash2` does not compile.
- **Fix:** The item uses `IconName::Trash`, which `PageIcons` already embeds; no asset change. Recorded in the FEATURES card row.
- **Committed in:** 83bdcb5d

**2. [Rule 3 - Blocking] Bin names reuse the existing keys**
- **Found during:** Task 2
- **Issue:** The plan adds `Portal.ThemeDelete.Bin.Windows` and `.Bin.Trash`; `Portal.Bin.RecycleBin`, `Portal.Bin.Trash` and `library::bin_name()` (chosen by OS, used by the corrupt-theme toast) already exist, and a second pair would be two keys for one word.
- **Fix:** The dialog and the toasts call `bin_name()`; no `Bin.*` key was added under `Portal.ThemeDelete.`.
- **Committed in:** 83bdcb5d

**3. [Rule 2 - Missing critical functionality] The service closes an open properties document of the deleted theme**
- **Found during:** Task 1
- **Issue:** An editor that had the theme's properties open would write the working copy back after the delete.
- **Fix:** `props.close(&folder)` runs before the job is queued.
- **Committed in:** 83bdcb5d

**4. [Rule 2 - Missing critical functionality] Refusals the plan did not list**
- **Found during:** Task 1
- **Issue:** A library move that runs must not meet a delete; a Portal without a connection must not look as if the request was sent; names with a trailing dot or space name another folder on Windows (`x.tmp.` is the staging folder `x.tmp`).
- **Fix:** The service answers Failed while the library moves; the Portal shows the Failed toast when not connected; `is_library_folder` rejects a trailing dot or space and a NUL.
- **Committed in:** 83bdcb5d

---

**Total deviations:** 4 auto-fixed (2 blocking, 2 missing critical). **Impact:** none beyond what the plan's scope needs; no dependency, lock or asset change.

## Issues Encountered

- `store_settings_round_trip_through_the_service` failed once in the full workspace run (a `Memory` event before the expected `Changed`) and passed on rerun; unrelated, see above.
- The race the plan names (a Use that lands between the service's check and the move) is only narrowed: the check and the queueing run in the service's main loop, but the worker moves the folder later, so a Use handled in between would make the move fail (the renderer holds files) and answer Failed, not delete a playing theme silently. Not tested with a real race.
- The Playing refusal test and the live test start a real service that plays/queues on scratch data; both ended their service (no sucrose process remained).
- Out of scope, not fixed: a disabled Delete Theme item is skipped by the arrow keys (the recorded gpui-component limit, already in FEATURES).

## User Setup Required

None - no external service configuration required. The maintainer may empty `SucroseTestScratchTheme24940` from the Recycle Bin.

## Known Stubs

None.

## Threat Flags

None beyond the plan's register: T-05-82 is covered by `theme_ops_delete_refuses_a_path_a_staging_folder_and_a_link` and the service's own `is_library_folder` check; T-05-83 by `themes_delete_of_the_playing_theme_is_refused` and the disabled item and button; T-05-SC: no manifest or lock file changed.

## Next Phase Readiness

- 05-40 can add its first job to `ThemeWorker` (the worker, the `Event::Theme` route and the stop on Quit exist). 05-42 skips the dialog when Deletion Confirmation is off by calling `confirm_delete` from `delete_theme`.
- The look of the Delete item and dialog on screen is for 05-54 or the maintainer.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-09*

## Self-Check: PASSED

The created files exist (`apps/sucrose/src/theme_ops.rs`, `apps/sucrose/tests/themes.rs`) and the commits 83bdcb5d and 1280ee03 are ancestors of HEAD.
