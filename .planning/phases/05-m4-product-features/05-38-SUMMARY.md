---
phase: 05-m4-product-features
plan: 38
subsystem: portal-library
tags: [gpui, library-card, context-menu, theme-review, folder-size, local-time, i18n]

requires:
  - phase: 05-m4-product-features
    provides: "05-35 title strip and card tooltips, 05-36 tooltip helpers, Round B store card menu pattern (store::card), library::card::use_state and customizable"
provides:
  - "library::menu: the card menu (Review Theme, Use, Customize, Show in Folder), the More button, MenuActions"
  - "dialogs::review: the Theme Review dialog (open_review, ReviewData, ReviewView)"
  - "sucrose_core::library::folder_size (no links followed)"
  - "sucrose_platform::local_date_time (the user's time zone and date format on Windows, UTC marked UTC elsewhere)"
affects: [05-39, 05-47, 05-48, 05-52, 05-53, 05-54, Round D cycling items]

actuals:
  tokens: 27000
  tasks: 3
  commits: 2

tech-stack:
  added: []
  patterns:
    - "A card menu spec (MenuSpec) shared by the right click menu and the More button; items are PopupMenuItem::element rows with a debug selector and their own tooltip"
    - "A test seam for what is handed to the OS (LibraryView::set_opener, cfg(test)) instead of opening Explorer"
    - "A dialog body as an Entity view with its own background task (the size), the Close button's focus handle given to the dialog builder"

key-files:
  created:
    - apps/sucrose-portal/src/library/menu.rs
    - apps/sucrose-portal/src/dialogs/review.rs
    - crates/sucrose-platform/src/local_time.rs
  modified:
    - apps/sucrose-portal/src/library/card.rs
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/dialogs/mod.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/locales/legacy.*.yml
    - crates/sucrose-core/src/library.rs
    - crates/sucrose-core/tests/library.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/Cargo.toml
    - xtask/src/localize.rs
    - docs/FEATURES.md

key-decisions:
  - "The two dates of the Review dialog come from a new sucrose_platform::local_date_time (Windows: the OS time zone and the short date and time pattern of the user's locale; other OS: UTC with the suffix UTC) because the workspace has no date crate and none may be added"
  - "The dialog has its own Close button (not dialogs::close_footer) so the button can hold the focus the UI-SPEC asks for"
  - "Review shows the cover the library already decoded (the thumbnail cache), not a second decode"

patterns-established:
  - "Library card end cluster from the end inward: More (8 px inset), Customize (40 px), the red pill (40 px, or 72 px next to Customize)"

requirements-completed: []

duration: 31 min
completed: 2026-12-08
status: complete
plan_head_before: 4c61d9e104f016866d777a2d6a332e5ecae5207e
plan_head_after: 5be3f0435c9e0ca39d59f5aeb7e8bd5dcdfc5ac1
coverage:
  - id: D1
    description: "A right click, the More button and Shift+F10 or the Menu key open the same card menu; More never starts Use"
    requirement: LIB-05
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/library/menu.rs#library_menu_opens_on_right_click_more_and_the_menu_key"
        status: pass
    human_judgment: false
  - id: D2
    description: "The menu lists Review Theme, Use, Customize, Show in Folder in the UI-SPEC order with separators and no placeholder"
    requirement: LIB-05
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/library/menu.rs#library_menu_lists_review_use_customize_and_show_in_folder_in_order"
        status: pass
    human_judgment: false
  - id: D3
    description: "Use and Customize follow the card (Selected, Unavailable, no settings tooltip); Review and Show in Folder work while disconnected; one choice opens one dialog or one folder"
    requirement: LIB-05
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/library/menu.rs#library_menu_use_and_customize_follow_the_card"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/library/menu.rs#library_menu_while_disconnected_keeps_review_and_show_in_folder"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/library/menu.rs#library_menu_one_choice_opens_one_dialog_and_one_folder"
        status: pass
    human_judgment: false
  - id: D4
    description: "The Theme Review dialog shows the legacy fields; the contact is a link only for e-mail and http(s); the size is a Skeleton until measured off the UI thread, a dash when it cannot be measured"
    requirement: THEM-03
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/review.rs#review_shows_the_theme_fields_with_the_legacy_defaults"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/review.rs#review_contact_is_a_link_only_for_mail_and_http"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/review.rs#review_size_is_measured_off_the_ui_thread"
        status: pass
    human_judgment: false
  - id: D5
    description: "How the menu, the More button and the Review dialog look on screen (spacing, the end cluster, the dialog) was not looked at on a real window"
    requirement: LIB-05
    verification: []
    human_judgment: true
    rationale: "No window was captured in this plan (no app run); layout is proved by bounds in view tests only, so the look needs the 05-54 run or the maintainer"
---

# Phase 5 Plan 38: Library card menu and Theme Review dialog Summary

**Every library card now has the legacy menu (right click, More button, Shift+F10 or the Menu key) with Review Theme, Use, Customize and Show in Folder, a Theme Review dialog with a background-measured folder size and a safe contact link, and the zip 9.9.0 package check matches the maintainer's record.**

## Performance

- **Duration:** 31 min
- **Started:** 2026-12-08T20:24:24Z
- **Completed:** 2026-12-08T20:55:51Z
- **Tasks:** 3 (Task 3 is a read-only check and has no commit)
- **Files modified:** 39 (25 of them the regenerated legacy.*.yml)

## Accomplishments

- Card menu (`library/menu.rs`): Review Theme (Eye), separator, Use (Play), Customize (SlidersHorizontal), separator, Show in Folder (FolderOpen); 200 to 280 px wide; each item has its own tooltip (the reason when unavailable, else its label for a label the width cuts). Use is `card::use_state` (the same handler as a click) with the legacy suffix; Customize is enabled exactly when the card draws its icon and otherwise says "This wallpaper doesn't offer any settings."; Review and Show in Folder need no service.
- More button (`EllipsisVertical`, 32 px hit area, drawn on hover or focus-within) is the outermost control of the end cluster; the Customize icon and the red pill moved inward (40 px and 40/72 px); the start cluster has a maximum width of card width minus end cluster minus 24 px.
- Theme Review dialog (560 px): thumbnail 192 x 120 (the card's cached cover), title (two lines, tooltip), description (four lines then scroll), type chip, Author, Theme Contact Address, Version "1.0.0.1 (26.12.3.0)", Size, Tags (five pills and "+N", or None), Creation, Modification; labels 160 px at the start edge; one Close button with the focus. The contact is a link only for `is_mail` (opened as `mailto:`) or `library::is_url`; any other text is plain.
- `sucrose_core::library::folder_size`: iterative walk with `symlink_metadata`, links and junctions not followed, a vanished entry counts zero; the dialog runs it on `background_executor`.
- `sucrose_platform::local_date_time` for the two dates (see Deviations).
- Strings: `Portal.ThemeReview.` in PREFIXES (all 25 legacy files regenerated), `MenuReview` ("Review Theme") and `MenuFind` ("Show in Folder") in REPLACED_KEYS and sucrose.en.yml, `CustomizeNone` new; REQUIRED_KEYS extended.
- zip package check: matches the 05-CONTEXT record (approved 2026-12-08): `zip` 9.9.0, MIT, https://github.com/zip-rs/zip2; `constant_time_eq` 0.6.2, CC0-1.0 OR MIT-0 OR Apache-2.0; `typed-path` 0.13.0, MIT OR Apache-2.0 (all in the deny.toml allow list); no manifest or lock file names `zip` (`git status --porcelain` on Cargo.toml, Cargo.lock and crates/sucrose-core/Cargo.toml is empty). Information only, not a difference: `cargo info` gives the repository of `constant_time_eq` as https://codeberg.org/cesarb/constant_time_eq (not GitHub); version and license match what the plan validated.

## Task Commits

1. **Task 1: card menu, Review dialog, folder_size (tracer)** - `752f7bf6` (feat). The tests of Task 2 (the rtl and text-resolves tests) live in the same files and landed in this commit too.
2. **Task 2: FEATURES rows** - `5be3f043` (docs)
3. **Task 3: zip package check** - no commit (writes only target/vlog/38-zip.txt, not committed)

**Plan metadata:** the commit that carries this SUMMARY, STATE and ROADMAP.

## What was run and what was only read

Run (all on this machine, Windows toolchain):
- `cargo test -p sucrose-core folder_size`: 1 passed. `cargo test -p sucrose-portal`: 724 passed, 0 failed. `cargo test -p sucrose-platform local_time`: 3 passed; the test binary was run 20 times in a row, all passed (note 8, the FFI call).
- The three Task automated verifies of the plan, run as written from the plan file: Task 1, Task 2 and Task 3 each exit 0 (the localize gate accepted exactly the three Round C keys as missing in the 24 Rust-only files).
- `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets -- -D warnings` clean.
- `cargo test --workspace --no-fail-fast`: 3420 passed, 1 failed, 136 ignored (the earlier gate had 3399 passed, 0 failed). The one failure is `localize::tests::the_committed_locale_files_have_no_problem`, see Issues.
- The icon test `every_icon_the_portal_names_is_embedded` and the tooltip scans (`no_text_tooltip_outside_theme_text_tip`, `component_tooltip_labels_fit_in_260_px_in_every_language`) are part of the 724 and pass; the More button carries the marker `// tooltip: Portal.LibraryCard.MoreTip`.

Not run: `cargo xtask ci` as one command (its test step fails on the localize test below, so it was not run as a unit; its three parts fmt, clippy and test were run separately as above); no app was started, no window captured, nothing sent to a server; Linux and macOS were not built (the new code has no OS `cfg` except `local_time.rs`, whose non-Windows arm and `utc_text` are checked by the tests that run everywhere; the non-Windows arm itself is not compiled here).

## Files Created/Modified

- `apps/sucrose-portal/src/library/menu.rs` - the card menu, the More button, the view tests
- `apps/sucrose-portal/src/dialogs/review.rs` - the Theme Review dialog and its tests
- `apps/sucrose-portal/src/library/card.rs` - `CardData.menu`, the end cluster, `DisabledReason::menu_label`, context menu wrap, test hosts and geometry tests updated
- `apps/sucrose-portal/src/library/mod.rs` - `review_theme`, the opener seam, menu handlers per card
- `crates/sucrose-core/src/library.rs`, `tests/library.rs` - `folder_size` and its test
- `crates/sucrose-platform/src/local_time.rs`, `lib.rs`, `Cargo.toml` - `local_date_time`, the `Win32_System_Time` feature of the already used `windows` crate
- `apps/sucrose-portal/src/i18n.rs`, `locales/sucrose.en.yml`, `locales/legacy.*.yml`, `xtask/src/localize.rs` - strings
- `docs/FEATURES.md` - the Library card row and the Review, delete row

## Names later plans rely on

New public (crate) names:
- `library::menu::MenuActions { on_review, on_folder }`, `library::menu::ActionHandler`; `card_menu(menu, &MenuSpec)` and `render_more` are `pub(super)`. **05-39 / 05-47 / 05-48 add their items inside `card_menu` (after Show in Folder, in the UI-SPEC order: Share Theme, Edit Theme, separator, Delete Theme) and their handlers to `MenuActions` and `MenuSpec`; `CardData.menu: Option<MenuActions>` is the new field every `CardData` literal must set.**
- `DisabledReason::menu_label()` (card.rs); `render_card` now returns `AnyElement`.
- `LibraryView::review_theme(folder, window, cx)`; `LibraryView::set_opener` (cfg(test); records what Show in Folder opens).
- `dialogs::review::{open_review, ReviewData::from_theme, ReviewView, Size, size_text, contact_target}`; `open_review` returns the view entity.
- `sucrose_core::library::folder_size(&Path) -> io::Result<u64>` (05-39 may reuse it for the Delete dialog's size line).
- `sucrose_platform::local_date_time(SystemTime) -> Option<String>`.
- Element marks: `library-card-{index}`, `library-more-{index}`, `library-menu-{review|use|customize|folder}-{index}`, `review-title`, `review-thumbnail`, `review-type`, `review-label-{author|contact|version|size|tags|created|modified}`, `review-value-...`, `review-size-skeleton`, `review-size-unknown`, `review-contact-link`, `review-contact-text`, `review-tags-none`, `review-close`.
- Keys: `Portal.LibraryCard.MenuReview`, `MenuFind` (REPLACED_KEYS), `CustomizeNone`; legacy `Portal.ThemeReview.*`.
- New tests: `folder_size_counts_files_and_skips_links`; `library_menu_opens_on_right_click_more_and_the_menu_key`, `library_menu_lists_review_use_customize_and_show_in_folder_in_order`, `library_menu_use_and_customize_follow_the_card`, `library_menu_use_sends_use_like_a_click_on_the_card`, `library_menu_while_disconnected_keeps_review_and_show_in_folder`, `library_menu_one_choice_opens_one_dialog_and_one_folder`, `rtl_library_menu_and_more_button_mirror`; `review_shows_the_theme_fields_with_the_legacy_defaults`, `review_dialog_draws_the_fields_in_the_legacy_layout`, `review_close_has_the_focus`, `review_contact_is_a_link_only_for_mail_and_http`, `review_contact_link_opens_the_address_and_plain_text_opens_nothing`, `review_size_is_measured_off_the_ui_thread`, `review_size_of_a_folder_that_cannot_be_measured_is_a_dash`, `review_sizes_read_like_the_legacy_line`, `review_shows_at_most_five_tags_and_counts_the_rest`, `rtl_review_puts_the_thumbnail_and_labels_at_the_start_edge`, `review_and_library_menu_every_text_resolves`; `local_time::tests::*`.
- Renamed or moved: none. Changed numbers: in `library::card::tests` `rtl_card_overlays_swap_corners` now expects the incompatible pill at 167 / 73 px and Customize at 199 / 41 px (was 231 / 9 and 193 / 47), and the two Customize click tests click at x = 183 (was 216 and 178); the geometry changed because More took the outermost place (UI-SPEC).

## Decisions Made

See key-decisions above. No entry in docs/DECISIONS.md (none needed; D-061 stays reserved for 05-51).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] A local-time facility for the two dates**
- **Found during:** Task 1 (Review dialog Creation and Modification rows)
- **Issue:** The dialog must show the folder's creation time and the write time of SucroseInfo.json (legacy: the current culture's date and time), but the workspace has no date crate and no time-zone call, and `sucrose-platform` was not in the plan's files.
- **Fix:** `sucrose_platform::local_date_time`: on Windows `FileTimeToSystemTime`, `SystemTimeToTzSpecificLocalTime`, `GetDateFormatEx` and `GetTimeFormatEx` with the user's locale (feature `Win32_System_Time` added to the already used `windows` crate, no new crate and no lock change); on another OS UTC with the suffix " UTC", never presented as local. Each unsafe block has a SAFETY comment; the test binary was looped 20 times.
- **Files modified:** crates/sucrose-platform/src/local_time.rs, lib.rs, Cargo.toml
- **Committed in:** 752f7bf6

**2. [Rule 3 - Blocking] Existing card geometry tests changed**
- **Found during:** Task 1
- **Issue:** The plan asks for the More button as the outermost control of the end cluster and for the existing card tests to stay green, but `rtl_card_overlays_swap_corners` and the two Customize click tests assert the old positions, which cannot hold with More at the corner.
- **Fix:** Only the expected numbers changed (see "Names later plans rely on"); every other card test is untouched and green.
- **Committed in:** 752f7bf6

**3. [Rule 3 - Blocking] Own Close button instead of `dialogs::close_footer`**
- **Found during:** Task 1
- **Issue:** `close_footer` gives the button no focus handle, but the UI-SPEC says Close has the focus.
- **Fix:** `review.rs` builds its footer from `dialogs::footer()` with a Close button that tracks a focus handle (the pattern of `priority.rs`); `review_close_has_the_focus` proves it.

---

**Total deviations:** 3 auto-fixed (1 missing critical, 2 blocking). **Impact:** no scope creep beyond the one platform function; no dependency, lock or protocol change.

## Issues Encountered

- **`cargo test --workspace` and `cargo xtask ci` are red by design until 05-52 and 05-53:** `xtask localize::tests::the_committed_locale_files_have_no_problem` fails because the 24 Rust-only files lack the three Round C keys (`MenuReview`, `MenuFind`, `CustomizeNone`); `cargo xtask localize --check` exits 1 with exactly those 72 "is missing" lines and the generated legacy files are current. This is the state the plan's own localize gate accepts ("expected until 05-52 and 05-53"); it conflicts with the orchestrator note that `cargo xtask ci` must pass, so it is flagged for the orchestrator: every later Round C plan that adds a key will keep that test red until the translations land. I did not change the test or add English text to the translations.
- A disabled menu item is not reached by the arrow keys (gpui-component skips disabled items), so the UI-SPEC's "disabled items are focusable and announce their reason" holds only for the pointer (tooltip) and the accessibility label, not for keyboard focus. Recorded in docs/FEATURES.md.
- The start cluster is clipped at its maximum width, not yet collapsed into "+N" first and an icon-only Selected pill (UI-SPEC Overlay layout); with the end cluster at its widest (More, Customize, pill) a very long row of monitor badges is cut rather than collapsed. Not seen in a window.
- Out-of-scope observation: `PopupMenu` items do not give the keyboard a way to the tooltip text of a disabled item; the `Moving` and `UnsupportedType` reasons share the label "Use (Unavailable)" in the menu (their full sentence is the tooltip).

## User Setup Required

None - no external service configuration required.

## Known Stubs

None. (Edit, Share and Delete are absent from the menu on purpose until the plans that back them.)

## Threat Flags

None beyond the plan's threat model: T-05-80 (the contact link rule) is covered by `review_contact_is_a_link_only_for_mail_and_http` and the click test; T-05-81 (Show in Folder hands only the folder the scan listed, `LibraryTheme.dir`) by `library_menu_while_disconnected_keeps_review_and_show_in_folder`; T-05-SC: no manifest names `zip`.

## Next Phase Readiness

- 05-39 (Delete) can add its item to `card_menu` and reuse `folder_size`, `ReviewData` and the Review layout helpers; the card's disabled Delete tooltip text goes through `text_tooltip`.
- The look of the menu and the dialog on screen is for 05-54 or the maintainer; nothing here was captured.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-08*

## Self-Check: PASSED

The three created source files exist and the commits 752f7bf6 and 5be3f043 are ancestors of HEAD. The one failing workspace test is the known localize case under Issues Encountered.
