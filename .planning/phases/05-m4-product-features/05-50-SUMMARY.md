---
phase: 05-m4-product-features
plan: 50
subsystem: themes
tags: [drop, drag-and-drop, library, overlay, url-shortcut, create-theme, import, gpui]

requires:
  - phase: 05-m4-product-features
    provides: "05-41 dialogs::import::{open_import, split_requests} and the key Portal.LibraryDrop.Disconnected; 05-43 dialogs::create::prefill; 05-44..05-46 the Gif, Video, Web and Application forms and the CreateDialog::dropped drop zone"
provides:
  - "library::drop::{classify, DropPlan, address_kind, read_shortcut, DropOverlay, SHORTCUT_READ_LIMIT}: the classifier, the .url reader and the overlay of a file drag over the Library page"
  - "sucrose_core::author::{shortcut_address, prefill_title, prefill_description}"
  - "dialogs::create::{prefill_file, source_extensions (pub(crate))} and a Start struct behind prefill; the open dialog moves to the dropped form"
  - "the library view takes the drop (Create Theme prefilled, or ImportThemes in the order dropped); the Theme Import dialog takes drops on its own box while it runs"
  - "keys Portal.LibraryDrop.{Title, Body}"
affects: [05-51, 05-52, 05-53, 05-54]

actuals:
  tokens: 17494
  tasks: 2
  commits: 2
plan_head_before: 34e80fee4636152c7dca5fe80a86a0ed6f9fa927
plan_head_after: ec7115eec48c2ecf7fa4e1ed6c654aff417e66fd

tech-stack:
  added: []
  patterns:
    - "a file drag is followed with on_drag_move::<ExternalPaths> on the page root and drawn while cx.has_active_drag() holds; the drop is on_drop on the same root"
    - "a modal dialog hides the page under it from a drop, so a dialog that wants one puts on_drop on its own box"

key-files:
  created:
    - apps/sucrose-portal/src/library/drop.rs
  modified:
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/dialogs/create.rs
    - apps/sucrose-portal/src/dialogs/import.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - crates/sucrose-core/src/author.rs
    - docs/FEATURES.md
    - docs/GPUI.md

key-decisions:
  - "The library page takes no drop while any dialog is open (they are modal and occlude it); the Theme Import dialog takes a drop on its own box while it waits for the service, so a drop while an import runs joins it"
  - "Only an http or https address the legacy IsUrl accepts is taken from a .url file (T-05-105); the first URL= line decides, a later usable line does not rescue an unusable first one (as the legacy reader)"
  - "The overlay also shows before the service's first answer (an empty page), with the disconnected line"

patterns-established:
  - "Overlay state lives in library::drop::DropOverlay; the view calls showing(blocked, cx) at the top of render and element(connected, cx) for the layer"

requirements-completed: []

duration: 22 min
completed: 2026-12-09
status: complete

coverage:
  - id: D1
    description: "A file drag over the Library page shows the overlay over the content area (not the header), 8 px inset outline, absent on the Store page, over a dialog and after the drag leaves"
    requirement: LIB-07
    verification:
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/app.rs#drop_overlay_shows_on_the_library_page_only_and_hides_on_leave"
        status: pass
    human_judgment: true
    rationale: "The colors, the dashed-to-solid change and the look at 900 px were not captured; a GPUI test window proves the bounds and the presence, not the look"
  - id: D2
    description: "One non-zip file opens Create Theme at step 2 (GIF, video, page, program with the legacy title and description; a .url address as Url or YouTube); everything else goes to ImportThemes in the order dropped"
    requirement: LIB-07
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/library/drop.rs#drop_one_gif_video_page_or_program_creates"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/library/drop.rs#drop_a_zip_several_files_or_an_unknown_file_imports_in_order"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/app.rs#drop_of_one_gif_opens_create_at_step_two_with_the_file_and_the_prefills"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/app.rs#drop_of_two_archives_sends_import_themes_in_order"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/app.rs#drop_of_a_url_file_opens_create_with_its_youtube_address_as_youtube"
        status: pass
    human_judgment: true
    rationale: "Proved with GPUI's in-process drop events only; no real OS drag was made (desktop safety), so the Windows OLE path is read, not run"
  - id: D3
    description: "While the service is not connected the overlay shows the disconnected line and the drop does nothing"
    requirement: LIB-07
    verification:
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/app.rs#drop_while_disconnected_shows_the_line_and_does_nothing"
        status: pass
    human_judgment: false
  - id: D4
    description: "shortcut_address reads the first URL= line (any case, trimmed, http and https only) and the prefills follow the legacy texts"
    requirement: LIB-07
    verification:
      - kind: unit
        ref: "crates/sucrose-core/src/author.rs#author_shortcut_address_reads_the_first_url_line"
        status: pass
      - kind: unit
        ref: "crates/sucrose-core/src/author.rs#author_prefills_follow_the_legacy_texts"
        status: pass
    human_judgment: false
  - id: D5
    description: "The overlay texts resolve and are centred in the outline in English, Arabic and Hebrew"
    requirement: LIB-07
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/library/drop.rs#drop_every_text_resolves"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/app.rs#rtl_drop_overlay_centres_its_text_and_reads_right_to_left"
        status: pass
    human_judgment: true
    rationale: "The Arabic and Hebrew texts of the new keys are English fallbacks until 05-52 and 05-53; reading order in a translated sentence is not tested"
---

# Phase 5 Plan 50: Drop files onto the library Summary

**Dropping files on the Library page as the legacy GridLibrary_Drop did: one non-zip file (a .url address, GIF, video, page or program) opens Create Theme prefilled, anything else goes through ImportThemes, behind a drag overlay that is absent on the Store page and over dialogs**

## Performance

- **Duration:** 22 min
- **Started:** 2026-12-09T03:12:30Z
- **Completed:** 2026-12-09T03:34:00Z
- **Tasks:** 2
- **Files modified:** 10 (one new)

## Accomplishments

- `library::drop::classify` is a pure function over the dropped paths (legacy order: `.url`, Gif, Video, Web, Application by the extension lists of the Create dialog; `.zip`, several files and unknown files import); `read_shortcut` reads at most 64 KiB on a background thread and returns only an http or https address through `author::shortcut_address`.
- A dropped `.url` opens Create Theme as YouTube when `IsYouTubeAll` accepts the address and as Url otherwise; one without a usable address (a `file:` address, no `URL=` line, an address past the cap) falls back to the import with the file.
- A dropped file opens Create Theme with the file chosen and the title `<name>` and description `<name> - <Type> Wallpaper` (`prefill_file`); a dialog that is already open is not touched by a drop (modal).
- The overlay (`DropOverlay`): dominant color at 78 %, an 8 px inset 2 px outline, 12 px radius, muted and dashed at rest and solid accent while the pointer is over the content area, the `Upload` icon, Title and Body; while disconnected the `Disconnected` line instead. Not a tab stop, not drawn on the Store page or over a dialog.
- The Theme Import dialog takes a drop on its own box while it waits, so the files join its rows and the service queues them behind the running import.

## Task Commits

1. **Task 1: classify, overlay, drop target, Create prefill, Import start** - `5967a8e0` (feat)
2. **Task 2: overlay texts test, RTL test, FEATURES row, GPUI note** - `ec7115ee` (feat)

**Plan metadata:** the docs commit that holds this SUMMARY, STATE and ROADMAP.

## What was run and what was only read

- **Run:** `cargo test -p sucrose-core author_` (10 passed); the exact-name verify of Task 1 (VERIFY_OK, eight `NAME ... ok` lines); the drop tests of the Portal looped 30 times and the drop and RTL tests 15 more times (no failure); `cargo test -p sucrose-portal` (813 passed, 0 failed, before the last two tests); the Task 2 verify including the localize gate (VERIFY2_OK); `cargo xtask ci` (fmt, clippy -D warnings, workspace tests: exit 0, 87 test binaries, all `ok`, 1004 passed in the Portal binary).
- **Only read:** the Windows OLE path (`gpui-pre-windows-0.3.16/src/window.rs` `DragEnter`, line 1187: the `FORMATETC` asks for `CF_HDROP` at line 1197 and `QueryGetData` decides; the planning line number was right). `gpui-pre` `window.rs` 6611-6660 (how `FileDropEvent` becomes the active drag, a mouse move and a mouse up) and `elements/div.rs` 3024-3050 (`on_drop` needs `hitbox.is_hovered`).
- **Not done:** no app was started, no window was captured and no real OS drag was made (desktop safety); the look of the overlay (colors, dashed to solid, 900 px, Arabic), a real `.url` from the OS and the Linux and macOS compile of the changes were not checked. The code uses no `cfg` arm, so the Linux and macOS clippy sees the same code as Windows; it was not run here.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The keys `Portal.LibraryDrop.{Title, Body}` and their `REQUIRED_KEYS` entries landed in the Task 1 commit**
- **Found during:** Task 1 (the overlay draws them; a missing key would show the key name)
- **Fix:** the English file and `REQUIRED_KEYS` in Task 1; Task 2 holds `drop_every_text_resolves`, the RTL test and the docs. `Portal.LibraryDrop.` was already in `AWAITING_TRANSLATION` (05-41), so nothing else moved.
- **Commit:** `5967a8e0`

**2. [Rule 1 - Bug] The overlay did not draw before the service's first answer**
- **Found during:** Task 2 (the RTL test: the library view returns an empty div while it has no settings)
- **Fix:** the layer is computed before that early return, so a drag over a Portal that is not yet connected still shows the disconnected line.
- **Commit:** `ec7115ee`

**3. [Rule 3 - Blocking] The library page cannot take a drop while a dialog is open, so the Import dialog takes drops itself**
- **Found during:** Task 1 (the first run of `drop_of_two_archives_sends_import_themes_in_order`: a drop while the import ran was lost because `on_drop` needs the pointer over the element and the dialog's backdrop occludes the page)
- **Issue:** the plan's edge "a drop while an import runs ... its rows join the open Import dialog" cannot come from the page under the modal dialog.
- **Fix:** `dialogs::import::show` now takes the link and wraps its content in an `on_drop::<ExternalPaths>` that calls `open_import` while the dialog is running; `import::is_running` is new. A drop beside the dialog box (on the backdrop) is refused, like a drop over any modal dialog; the overlay does not show over a dialog.
- **Commit:** `5967a8e0`

**4. [Rule 3 - Blocking] `prefill` keeps its signature; `prefill_file` is new**
- **Issue:** the plan says a `CreateFile` plan calls `prefill` with the prefills. The 05-43 tests call `prefill(kind, source, link, window, cx)` for the address case (a `.url` file) and legacy `ProcessInitialUrl` sets the address only.
- **Fix:** `prefill` stays (its `expect(dead_code)` is removed: the shortcut path calls it) and `prefill_file` opens the form with the title and description. Both go through a private `Start` struct (clippy `type_complexity`).
- **Commit:** `5967a8e0`

---

**Total deviations:** 4 (1 bug, 3 blocking). **Impact:** none on the plan's truths; deviation 3 narrows "joins the open Import dialog" to a drop on that dialog's box.

## Choices to know

- A legacy title longer than the 50-character limit (a long file name) is prefilled whole, as the legacy did; the field then shows its error until the user shortens it. No truncation was added.
- A `.url` file saved in UTF-16 is read as lossy UTF-8, finds no address and goes to the import (an Extension row). The legacy `File.ReadAllLines` detected a byte order mark; not ported.
- Create Theme does not check that a dropped file exists or is unlocked at the drop (the legacy `ProcessInitialFileAsync` returned silently for a missing file and showed the Lock and Access dialogs); the service refuses at Create, as for a picked file.
- A dropped folder with an extension such as `.html` is classified by name only (nothing is opened).

## Names later plans rely on

New public names: `library::drop::{classify, DropPlan, address_kind, read_shortcut, DropOverlay, SHORTCUT_READ_LIMIT}` (`DropOverlay::{moved, end, showing, element}`); `sucrose_core::author::{shortcut_address, prefill_title, prefill_description}`; `dialogs::create::{prefill_file, source_extensions}` (`source_extensions` is `pub(crate)` now); `dialogs::import::is_running`; the private `LibraryView::{dropped, drops_blocked}`; the changed private `dialogs::import::show(state, link, window, cx)`. Selectors: `drop-overlay`, `drop-outline`, `drop-title`, `drop-body`, `drop-disconnected`. Keys: `Portal.LibraryDrop.{Title, Body}`. Tests: `author_shortcut_address_reads_the_first_url_line`, `author_prefills_follow_the_legacy_texts`, `drop_one_gif_video_page_or_program_creates`, `drop_one_url_file_reads_its_address`, `drop_a_zip_several_files_or_an_unknown_file_imports_in_order`, `drop_every_text_resolves`, and in `app::tests` `drop_overlay_shows_on_the_library_page_only_and_hides_on_leave`, `drop_while_disconnected_shows_the_line_and_does_nothing`, `drop_of_one_gif_opens_create_at_step_two_with_the_file_and_the_prefills`, `drop_of_two_archives_sends_import_themes_in_order`, `drop_of_a_url_file_opens_create_with_its_youtube_address_as_youtube`, `rtl_drop_overlay_centres_its_text_and_reads_right_to_left` (helpers `DropFiles`, `drag_enters`, `drag_leaves`, `drop_files` there). For 05-51 (text and browser addresses): the layer is driven by `ExternalPaths` drags; a text drag needs its own payload type in `on_drag_move` and `on_drop` and a branch in `LibraryView::dropped`. No existing name was renamed or moved.

## Issues Encountered

- A test module that does `use super::*` next to a glob import of `gpui_kit::*` fails with "recursion limit reached while expanding #[test]" (`gpui_kit::test` shadows it); recorded in docs/GPUI.md.
- The `theme::tests::no_physical_edges_outside_the_allow_list` scan wants the marker `// rtl: physical` at the end of the line; the overlay's symmetric insets carry it.

## Known Stubs

None.

## Threat Flags

None. T-05-105: the `.url` file is read with a 64 KiB cap and only an http or https address passes (`drop_one_url_file_reads_its_address`, `author_shortcut_address_reads_the_first_url_line`); the address only prefills Create Theme. T-05-106: classification is by extension; nothing dropped is opened or run, archives go to the service.

## TDD Gate Compliance

Not a `type: tdd` plan.

## Next Phase Readiness

05-51 adds text and browser-address drops (the payload type and the `dropped` branch). Open for 05-54: the look of the overlay on screen (colors, dashed to solid, 900 px, Arabic), a real OS drop of a `.url` file and of a GIF, and the maintainer's check of the drop onto the Import dialog.

## Self-Check: PASSED

- `apps/sucrose-portal/src/library/drop.rs` exists; commits `5967a8e0` and `ec7115ee` are on this branch (`git rev-list --count` from the recorded base gives 2); touched text files show `i/lf w/lf`; the Portal and core tests above passed; no process was started that needs stopping.
