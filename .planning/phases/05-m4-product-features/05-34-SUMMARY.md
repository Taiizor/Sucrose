---
phase: 05-m4-product-features
plan: 34
subsystem: portal-ui-tooltips
tags: [tooltip, rtl, own-direction, gpui, windows-text-system, gap-closure, g-05-3a, g-05-3b, properties-editor]
gap_closure: true
gap_ids: [G-05-3a, G-05-3b]
requires:
  - phase: 05-m4-product-features
    provides: "own_direction (efe584f9), composed_line, gpui-pre fork D-059, the Windows period tests of 05-21/05-33"
provides:
  - "theme::TOOLTIP_MAX_WIDTH (260 px), text_tip, text_tooltip, own_direction_tip, own_direction_tooltip"
  - "Store card title and description tooltips, the Display Preferences row tooltip, the store category tooltip and the properties editor help tooltips as 260 px wrapping tooltips with the drawn text"
  - "The properties editor draws a theme's labels, Label text, button captions and file dropdown descriptions through own_direction (drawn_label)"
  - "D-060 in docs/DECISIONS.md; the Tooltips row and the editor Controls row of docs/FEATURES.md; the changed rule and the helper bullet in docs/GPUI.md"
affects: [05-35, 05-36, 05-37, verify-work]
plan_head_before: 4a1e4f230d16d272e70a6d12fe06e19955d60c55
plan_head_after: d837c60202e50a43a6fe21d21d497a8e70946901
actuals:
  tokens: 24000
  tasks: 3
  commits: 3
tech-stack:
  added: []
  patterns:
    - "One private tip_with builder; the four public helpers sit on it, and in a test build it records the tooltip text and alignment in test_log (keys tooltip and tooltip-align)"
    - "A component's own tooltip takes a plain string and has no width, so a theme text goes on a wrapper element with its own id"
    - "Windows text-system tests drive a TestAppContext built over the real text system (hover module of theme tests) and read the painted box by a marker background"
key-files:
  created: []
  modified:
    - apps/sucrose-portal/src/theme.rs
    - apps/sucrose-portal/src/library/card.rs
    - apps/sucrose-portal/src/dialogs/display.rs
    - apps/sucrose-portal/src/store/sidebar.rs
    - apps/sucrose-portal/src/app/editor/controls.rs
    - apps/sucrose-portal/src/app/editor.rs
    - docs/GPUI.md
    - docs/FEATURES.md
    - docs/DECISIONS.md
key-decisions:
  - "D-060 (Accepted 2026-12-08, the maintainer): 260 px for every text tooltip, the drawn form in tooltips, theme texts in their own direction, overlong words broken, the editor's labels in their own direction, CJK truncation unchanged"
requirements-completed: []
coverage:
  - id: D1
    description: "Every text tooltip of the touched call sites is at most 260 px wide and wraps (G-05-3b), a word longer than the line is broken"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/theme.rs#tooltip_text_wraps_at_260_px_on_the_windows_text_system"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/theme.rs#tooltip_breaks_a_word_longer_than_the_line_on_the_windows_text_system"
        status: pass
    human_judgment: false
  - id: D2
    description: "A theme text's tooltip carries the drawn text, with an Arabic period at the left, aligned by the text's own direction (G-05-3a)"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/theme.rs#rtl_a_theme_text_tooltip_draws_its_period_at_the_left_on_the_windows_text_system"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/library/card.rs#store_card_tooltips_carry_the_drawn_text_aligned_by_its_own_direction"
        status: pass
    human_judgment: true
    rationale: "Tests read the text system's glyph order and the tooltip's alignment style, not the painted lines against the screen edge; the maintainer looks at the Arabic and the Turkish case in 05-37"
  - id: D3
    description: "Display Preferences row, store category and editor help tooltips and the editor's drawn labels use the helpers"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/display.rs#display_row_tooltip_is_the_drawn_line_as_one_run"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/store/sidebar.rs#store_sidebar_category_tooltip_is_the_drawn_name"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/app/editor.rs#editor_help_tooltips_carry_the_help_in_its_own_direction"
        status: pass
    human_judgment: true
    rationale: "Same as D2 for the on-screen edge; the Display Preferences reading order differs from the plan's wording (see Deviations)"
duration: 22min
completed: 2026-12-08
status: complete
---

# Phase 5 Plan 34: Text tooltip helpers and their call sites Summary

**Text tooltips of the Portal are built by four helpers (260 px, wrapping, a theme text drawn and aligned in its own direction), used on the store card, Display Preferences row, store category and properties editor help, with the editor's own texts drawn in their direction and D-060 recording the rules**

## Performance

- **Duration:** 22 min
- **Started:** 2026-12-08T16:08:54Z
- **Completed:** 2026-12-08T16:31Z
- **Tasks:** 3
- **Files modified:** 9

## Accomplishments

- Tracer: `theme::own_direction_tooltip` on the store card's title and description lines, proven on GPUI's real Windows text system (a 260 px box that wraps, long words broken, the Arabic period left of every letter) before the other call sites were touched.
- Display Preferences row tooltip is `composed_line("name: detail")` through `text_tooltip`; the store category tooltip is the drawn name (`Item.plain` stays for the accessible name and the sort).
- The properties editor: help icon and checkbox help use `own_direction_tooltip` (the 280 px width is gone; the checkbox help sits on a `property-checkbox-help` wrapper); labels, Label text, button captions and the file dropdown description are drawn through `own_direction`; accessible labels, the native picker title and service values stay plain.
- docs: the rule "tooltips keep the plain text" is replaced in `own_direction`'s doc comment and docs/GPUI.md; helper bullet, Tooltips row, editor Controls row and D-060 written.

## Task Commits

1. **Task 1 (tracer): helpers + store card tooltips** - `7a925786` (feat)
2. **Task 2: Display Preferences row and store categories** - `d1bfe853` (feat)
3. **Task 3: properties editor, docs, D-060** - `d837c602` (feat)

**Plan metadata:** the docs commit that adds this SUMMARY (docs: complete plan).

## Names later plans rely on

New public names (all in `apps/sucrose-portal/src/theme.rs`):

- `pub const TOOLTIP_MAX_WIDTH: f32 = 260.0`
- `pub fn text_tip(text: impl Into<SharedString>) -> Tooltip` (aligned to the UI's start edge; direction read when built)
- `pub fn text_tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static`
- `pub fn own_direction_tip(text: &str) -> Tooltip` (draws `own_direction(text)`, aligned by the first letter, any UI language)
- `pub fn own_direction_tooltip(text: &str) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static` (keeps the plain text and calls `own_direction_tip` on each hover)
- private `tip_with(text: SharedString, right: bool) -> Tooltip`; in test builds it notes `("tooltip", text)` and `("tooltip-align", "right" | "left")` in `crate::i18n::test_log`.
- `dialogs::display::row_tooltip(name: &str, detail: &str) -> SharedString`; `row_detail` now returns the drawn `SharedString` (the `RowDetail` struct is gone).
- `PropertiesEditor::drawn_label(&self, key: &str, control: &Control) -> SharedString` (`label_of` is unchanged and stays plain).
- Debug selectors: `card-strip-title`, `card-strip-description` (title_strip), `property-help` (editor help icon), `property-checkbox-help` (wrapper of a checkbox with help); the wrapper id is `("property-checkbox-help", position)`.
- Test-only helpers in `theme::tests` (`pub(crate)`): `glyph_xs`, `marks_of`, `Marks` (Windows only).

New test names: `tooltip_text_wraps_at_260_px_on_the_windows_text_system`, `tooltip_breaks_a_word_longer_than_the_line_on_the_windows_text_system`, `rtl_a_theme_text_tooltip_draws_its_period_at_the_left_on_the_windows_text_system`, `tooltip_alignment_follows_the_ui_for_portal_texts_and_the_text_for_theme_texts` (all in `theme::tests`), `store_card_tooltips_carry_the_drawn_text_aligned_by_its_own_direction` (`library::card::tests`), `display_row_tooltip_is_the_drawn_line_as_one_run`, `rtl_the_windows_text_system_reads_the_display_row_tooltip_from_the_right` (`dialogs::display::tests`), `store_sidebar_category_tooltip_is_the_drawn_name` (`store::sidebar::tests`), `editor_help_tooltips_carry_the_help_in_its_own_direction`, `editor_draws_labels_in_their_own_direction`, `rtl_the_windows_text_system_draws_an_editor_label_with_its_period_at_the_left` (`app::editor::tests`).

Removed: the test `display_row_detail_keeps_the_theme_title_plain_for_the_tooltip_and_in_its_own_direction_for_the_drawn_line` (its gap is the thing removed; replaced by `display_row_tooltip_is_the_drawn_line_as_one_run`).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug in the plan's arithmetic] The wrap test asserts 1.5x, not 2x, a one-line box**
- **Found during:** Task 1
- **Issue:** the English Startup description wraps to two lines: a 45 px box against the 25 px one-line box. A box has padding and a border around its lines, so two lines are never more than twice a one-line box.
- **Fix:** `tooltip_text_wraps_at_260_px_on_the_windows_text_system` asserts the height is over 1.5 times the one-line box (the width is asserted 260 +- 0.5 px as planned); the long-word test derives its line count from `shape_text` as planned.
- **Files modified:** apps/sucrose-portal/src/theme.rs
- **Committed in:** 7a925786

**2. [Rule 1 - Measured fact differs from the plan] Display Preferences row: the title is not left of the resolution**
- **Found during:** Task 2
- **Issue:** the plan expected the monitor name right of the resolution's digits and those right of the title. On GPUI's Windows text system, in Hebrew and Arabic, the composed line puts the monitor name at the right end, but the resolution and the title stay one left-to-right chunk, "1920 x 1080, Rain": neutrals between two left-to-right runs take the left-to-right direction (UAX #9 N1), and the row's own detail line has the same order. Probed with four variants (nested, flat, plain, the old form).
- **Fix:** `rtl_the_windows_text_system_reads_the_display_row_tooltip_from_the_right` asserts the name is rightmost and the detail has the same order in the tooltip as in its row, and for ar that the old form had the name left of the title. The order is recorded in the FEATURES.md Tooltips row. Whether it reads right to the maintainer is for 05-37.
- **Files modified:** apps/sucrose-portal/src/dialogs/display.rs, docs/FEATURES.md
- **Committed in:** d1bfe853, d837c602

**3. [Rule 3 - Blocking] `own_direction_tooltip` recomputes the drawn text on each hover**
- **Found during:** Task 1
- **Issue:** the plan says it works its text out once; keeping that left `own_direction_tip` used only by tests, which clippy -D warnings rejects as dead code.
- **Fix:** it keeps the plain text and calls `own_direction_tip` per hover (a cheap string pass).
- **Files modified:** apps/sucrose-portal/src/theme.rs
- **Committed in:** 7a925786

**4. [Rule 3 - Blocking] Fixed debug selector names in the editor**
- **Found during:** Task 3
- **Issue:** `debug_bounds` takes a `&'static str`, so per-position selectors cannot be looked up.
- **Fix:** `property-help` and `property-checkbox-help`; the tests use documents with one of each, and a second document with only a plain checkbox proves a checkbox without help has no wrapper.
- **Files modified:** apps/sucrose-portal/src/app/editor/controls.rs, apps/sucrose-portal/src/app/editor.rs
- **Committed in:** d837c602

---

**Total deviations:** 4 (2 Rule 1, 2 Rule 3). **Impact:** none on scope; deviation 2 changes what the Display Preferences tooltip is expected to look like and is flagged for the maintainer's look.

## What was run and what was only read

Run on this machine (Windows toolchain, debug build): `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` (clean), `cargo xtask localize --check`, and `cargo test --workspace --no-fail-fast`: 3392 passed, 0 failed. The first `cargo xtask ci` stopped on two known load-sensitive tests of `apps/sucrose/tests/portal.rs` (`store_settings_round_trip_through_the_service`, a Memory report arriving before the expected change, and `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once`, the 1.5 s exit bound); both passed in the full `--no-fail-fast` run that followed, and neither touches code of this plan. A mutation check (removing `max_w`) made the three width tests fail. The Windows text-system tests ran for real (cargo here is the Windows toolchain). Only read, not run: the code under non-Windows `cfg` (the Windows-only tests are `#[cfg(target_os = "windows")]` and their helpers are gated with them); Linux and macOS CI is not run here. Nobody looked at a window: no capture was taken, the on-screen edge of wrapped tooltip lines is 05-37's maintainer check.

## Issues Encountered

None beyond the deviations above.

## Known Stubs

None.

## Next Phase Readiness

- 05-35 can use `text_tooltip`, `own_direction_tooltip` and the library card's `title_strip(.., None)` (left untouched here); 05-36's source scan can name `Tooltip::new` outside theme.rs; 05-37 runs the tests above by name and holds the maintainer's look.
- UI-06 stays Pending (`requirements-completed: []`).

## Self-Check: PASSED

All nine modified files exist and the three task commits are ancestors of HEAD.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-08*
