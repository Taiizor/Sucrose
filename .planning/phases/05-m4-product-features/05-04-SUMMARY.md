---
phase: 05-m4-product-features
plan: 04
subsystem: ui
tags: [rtl, gpui-kit, i18n, mirroring, settings, properties-editor, pseudo-locale, clipping]

requires:
  - phase: 05-m4-product-features
    provides: "theme::direction, theme::row, the Mirror helpers, flip_icon, the scan test and dialogs::footer (05-03); the live language switch (05-02)"
provides:
  - "SettingRow, footer_line and every settings page (General, Personal, Performance, Wallpaper, Other, the arguments editor) built on theme::row: title and description at the start edge, control at the end edge"
  - "The properties editor (window chrome, label rows, slider row, file, colour picker rows) on the same rule; its window corner reads theme::direction() (the editor's own is_rtl is gone)"
  - "The scan test no_physical_edges_outside_the_allow_list covers every Portal file: PENDING_05_04 is deleted"
  - "Cargo feature pseudo-locale of sucrose-portal (off by default): tr and tr_with return the English text padded to 140% between marks"
  - "Twelve clipping captures (pseudo, German, Russian x library, General, Wallpaper, Other) under target/clip/"
affects: [05-07, 05-14, 05-15, 05-16, 05-17, 05-18]

actuals:
  tokens: 14000
  tasks: 2
  commits: 3

commits: 3
plan_head_before: a8b3939acc3a6b680863603c15b831219217e680
plan_head_after: 711b3f7185d11b4d733fee195a175128814adbd5

tech-stack:
  added: []
  patterns:
    - "A row is crate::theme::row(); a packed end of a row is justify_flex_end (never justify_end); the text of a row's label column is text_start()"
    - "A cfg(feature = pseudo-locale) arm in i18n::tr and tr_with, with the padding function compiled for tests too"

key-files:
  created: []
  modified:
    - apps/sucrose-portal/src/settings/row.rs
    - apps/sucrose-portal/src/settings/general.rs
    - apps/sucrose-portal/src/settings/other.rs
    - apps/sucrose-portal/src/settings/performance.rs
    - apps/sucrose-portal/src/settings/wallpaper.rs
    - apps/sucrose-portal/src/settings/arguments.rs
    - apps/sucrose-portal/src/app/editor.rs
    - apps/sucrose-portal/src/app/editor/controls.rs
    - apps/sucrose-portal/src/background.rs
    - apps/sucrose-portal/src/theme.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/Cargo.toml
    - docs/FEATURES.md
    - docs/GPUI.md

key-decisions:
  - "The one physical line left in the converted files is the background picture's own placement (a photo never mirrors), marked // rtl: physical"
  - "The pseudo-locale pads after the placeholders are filled, so it is 140% of the text that is drawn; the template used for the English-fallback test is the padded English text"

requirements-completed: []

coverage:
  - id: A1
    description: "With General.Culture AR the General page opens mirrored: row titles and descriptions at the right edge, controls at the left, tab order and Back arrow mirrored, the checkbox at the start edge, the select chevron at the end edge"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/row.rs#rtl_setting_row_puts_control_at_end (English, Arabic, Hebrew; texts, control and footer control bounds; seen failing with the row built on h_flex)"
        status: pass
      - kind: other
        ref: "scratch run, debug build, General.Culture AR, PrintWindow of the Portal window only: target/rtl-b/general-ar.png; log line language applied code=\"ar\" direction=Rtl source=settings"
        status: pass
    human_judgment: true
    rationale: "The capture shows the mirrored layout with the Arabic glyphs drawn backwards (open limit, docs/GPUI.md D-23 limit 1); layout and clipping are judged, readability waits for the maintainer's dependency decision"
  - id: A2
    description: "The properties editor mirrors: label row and slider row follow the row rule, the slider's value sits before its bar, the window corner comes from theme::direction()"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/app/editor.rs#rtl_editor_controls_mirror (English, Arabic, Hebrew; seen failing with the slider row on h_flex); the existing editor_origin and placement tests"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/app/editor.rs#rtl_editor_slider_grows_from_the_start_edge (added by the post-execution review, MH-2: a pointer press a quarter of the bar in from its left edge gives a value below the middle of the range in English and 2.5 in Arabic and Hebrew, the exact value of the mirrored press since the second review round, N-2: before it any value above 0 passed, and the slider starts at 1; seen failing with the layout direction left at left-to-right)"
        status: pass
    human_judgment: true
    rationale: "The editor window was not started or captured in Arabic; the colour picker, file and checkbox controls rest on the row rule and the scan, not on a test of their own; the fill and the thumb of a slider are drawn inside the component and were not seen on screen in a right-to-left window"
  - id: B1
    description: "No Portal source keeps a physical edge or a bare h_flex outside the marked lines: the scan runs over every file with the 05-04 list removed"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/theme.rs#no_physical_edges_outside_the_allow_list (28 hits when the list was emptied, 0 after the conversion; the first marker attempt with a trailing explanation was rejected by the scan)"
        status: pass
    human_judgment: false
  - id: C1
    description: "The pseudo-locale build pads every English text by 40% with visible marks; a normal build never pads (T-05-05)"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "i18n.rs#pseudo_locale_pads_a_text_to_140_percent_between_its_marks, pseudo_locale_is_off_in_a_normal_build_and_tr_is_unpadded; with the feature: pseudo_locale_build_shows_the_padded_english_text (cargo test -p sucrose-portal --features pseudo-locale pseudo, 2 passed)"
        status: pass
      - kind: other
        ref: "target/pseudo/release/sucrose-portal.exe built with the feature and captured: target/clip/pseudo-*.png show the marks"
        status: pass
    human_judgment: false
  - id: D1
    description: "UI-SPEC E2 overflow: row titles, descriptions and footer labels wrap and a footer label of more than two lines has its control below it (as executed only descriptions wrapped: a title and a footer label were one line with an ellipsis; fixed by the post-execution review, CO-1, commit 844b3af1), a select value ends in an ellipsis with its whole text as a tooltip; German and Russian and the 40% pseudo text show no clipped row text in the visible part of the four pages"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/row.rs#settings_row_title_and_footer_label_wrap_and_the_row_grows, settings_footer_control_moves_below_a_label_that_needs_more_than_two_lines (added by the post-execution review; English, Arabic, Hebrew in a 320 px box; each seen failing with .truncate() back); settings_footer_label_of_two_lines_keeps_its_control_when_right_to_left_glyphs_are_stored_from_the_left (second review round, N-1: a Hebrew label on a test text system that stores a right-to-left line last character first; seen failing with the first measure)"
        status: pass
      - kind: other
        ref: "twelve captures target/clip/{pseudo,de,ru}-{library,general,wallpaper,other}.png, each looked at; taken again after the review fixes; findings in the SUMMARY"
        status: pass
    human_judgment: true
    rationale: "Only the rows inside the 916 x 608 window were captured; whether a row below the fold or a language other than German and Russian clips is for 05-18"
---

# Phase 5 Plan 04: RTL for the settings pages and the properties editor; the pseudo-locale and the clipping captures Summary

**The settings pages and the properties editor mirror in Arabic and Hebrew from `theme::row` and the logical helpers (the scan test now covers every Portal file), and a `pseudo-locale` cargo feature plus twelve German, Russian and pseudo captures prepare the clipping check of 05-18.**

## Performance

- **Duration:** about 27 min
- **Started:** 2026-12-03T19:07:30Z
- **Completed:** 2026-12-03T19:34:00Z
- **Tasks:** 2
- **Files modified:** 14 (no new files)

## Accomplishments

- Task 1 (tracer): `SettingRow` (a title and description column with `text_start()` and a control at the end edge), `footer_line` and the Choice suffix row use `theme::row`; the 27 other `h_flex()` sites of the six settings files and the editor (window chrome, status line, label row, slider row and its value readout, file and colour rows, colour palette) too. `justify_end` became `justify_flex_end` where a row packs its buttons (Other page, colour picker), and the slider readout's `text_right` became `text_end`. The editor's own `is_rtl()` (a hand-written language list) is deleted: `placement` takes `theme::direction().is_rtl()`. `PENDING_05_04` is deleted. The background picture's placement keeps its physical `.left` with the marker.
- Tests `rtl_setting_row_puts_control_at_end` and `rtl_editor_controls_mirror` read the bounds of marked elements in English, Arabic and Hebrew. I made each fail on purpose (the row's top line and the editor's slider row back on `h_flex`) and both failed with the expected message, then restored the code.
- Task 2: the `pseudo-locale` feature (`[features] pseudo-locale = []`), `pad_pseudo`, the cfg arms of `tr` and `tr_with`, three tests. The FEATURES.md languages row is rewritten for 05-01..05-04 (D-23, D-24, D-22, D-41, the open glyph-order limit). docs/GPUI.md says which files are converted, lists the new tests, describes the clipping build and records limit 7 for the slider. Its first text (the pinned slider has no layout-direction code and probably fills from the left) was a misreading; the post-execution review corrected it (MH-2): the pinned slider mirrors on its own and only its look on screen is owed.

## The capture of the Arabic General page (Task 1)

Scratch data folder `target/rtl-b`, debug build, `General.Culture` "AR", service `--no-portal`, Portal `--no-focus GeneralSetting`, PrintWindow of the Portal window only (`target/rtl-b/general-ar.png`). The log has `language applied code="ar" direction=Rtl source=settings`. What the capture shows: caption buttons at the top left and the window title at the right; the settings tabs run from the right (General first) with the Back arrow at the far right pointing right; every row has its title and description at the right edge and its select or switch at the left edge, descriptions wrap and are right aligned; the select's chevron is at the left (the end) of its box; the checkbox of "Close all Sucrose applications..." is at the right edge, before its label; English fallback sentences ("Newer texts in this language ...", "Choose a light theme ...") are right aligned too. The Arabic text is drawn backwards (letters and words), the open limit of 05-03 (docs/GPUI.md "Right-to-left (D-23)" limit 1): a statement that the Arabic is shaped or readable is not made here. The Windows backdrop sliders are below the fold of the window and were not seen. The properties editor window was not started or captured in Arabic. Not said at the time (post-execution review, CO-2): in the Startup row the Arabic description stands at the left of the first line and the English note about the classic app to its right, so the parts of that composed line stand in left-to-right order. The line is one right-to-left run by code points since `bfda4bf6`; a capture taken after the fix shows the row unchanged on screen (see Post-execution review), because the order on screen waits for limit 1. Both processes were stopped with `taskkill.exe`; `tasklist.exe` showed none afterwards.

## Clipping findings (Task 2)

Twelve captures, each looked at (916 x 608 window, only the rows above the fold). Pseudo uses the pseudo build (the OS language is Turkish, which the pseudo build ignores); German and Russian use the normal release build with `General.Culture` "DE" and "RU".

- `pseudo-library`: none. The tab, the search hint and the status bar items with their 40% padding fit; the card description of the synthetic themes ends in an ellipsis (theme file text, not a Sucrose string, one-line rule).
- `pseudo-general`: none. Descriptions wrap and every title fits on one line (as executed a title could not wrap: it was one line with an ellipsis until `844b3af1`); every select value shows its end mark (`[None~~]`).
- `pseudo-wallpaper`: one by design: the Interaction Method select shows "[Mouse & Keyboard..." with an ellipsis (the select-value rule; its whole text is the tooltip, 05-02). The row description wraps to a second line before the control, as the rule says.
- `pseudo-other`: none. The hint wraps to three lines inside its alert; the disabled Open DevTools button fits.
- `de-library`, `de-general`, `de-wallpaper`, `de-other`: none. Long German descriptions wrap in their rows; "Hintergrundbild" (Wallpaper) fits its tab.
- `ru-library`, `ru-general`, `ru-wallpaper`, `ru-other`: one by design: the Stretch Mode select shows "Заполнить с сохранением..." with an ellipsis (tooltip rule). Everything else fits; the descriptions wrap.
- No capture shows a broken UI-SPEC clipping rule, and no layout fix was made during the plan. That was not the whole truth (post-execution review, CO-1): the title of a row and a footer label were single-line `.truncate()` elements, against must-have truth 5 and UI-SPEC E2, and no text in the captures was long enough to show it. Fixed in `844b3af1`, and the twelve captures were taken again (see Post-execution review). Not looked at: rows below the fold of any page, the Personal and Performance pages, a window narrower than 916 px, the other 22 languages (05-18 and the translation rounds).
- Seen in passing, not clipping: some rows are still English in German and Russian (Application Theme, the Windows backdrop family, the "Newer texts ..." note, "Wallpaper" as a group title): the Rust-only strings wait for 05-14..05-17 by plan.

## Task Commits

1. **Task 1 (tracer): the settings pages and the properties editor mirror** - `93d12d0e` (feat)
2. **Task 2: the pseudo-locale build and the clipping captures; the FEATURES row** - `5ff931ff` (feat)
3. A docs commit for the slider limit - `711b3f71` (docs)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md, ROADMAP.md and REQUIREMENTS.md.

## Names later plans rely on

- Removed: `theme.rs` `PENDING_05_04` (the scan test now walks every file); `app/editor.rs` `fn is_rtl` (use `theme::direction().is_rtl()`).
- Kept as named: `theme::row`, `theme::Mirror`, `theme::flip_icon`, `SettingRow`, `footer_line`, `placement(monitor, rtl)`, `editor_origin`.
- Changed: the `Mirror` trait's `expect(dead_code)` stays, with a new reason ("kept for the surfaces of later plans"): `pad_start`, `pad_end`, `margin_start`, `margin_end`, `border_start`, `border_end`, `round_start`, `round_end` still have no caller outside the tests; when the last one gets one, the build says so and the line goes. `text_end` has one now.
- New debug selectors the tests read: `setting-texts`, `setting-control`, `property-label-text`, `property-slider-bar`, `property-slider-value`.
- New: `i18n::pad_pseudo` (private), cargo feature `pseudo-locale`, tests `rtl_setting_row_puts_control_at_end`, `rtl_editor_controls_mirror`, `pseudo_locale_pads_a_text_to_140_percent_between_its_marks`, `pseudo_locale_is_off_in_a_normal_build_and_tr_is_unpadded`, `pseudo_locale_build_shows_the_padded_english_text` (feature builds only).
- A packed end of a row is `justify_flex_end` (needs `gpui_kit::base::LogicalStyledExt as _`).
- Added by the post-execution review: `i18n::tr_label` (what `label_text` returns: the text without its trailing colon, then isolated), the debug selectors `setting-row`, `setting-title` and `footer-label`, and the scan `no_directional_icon_outside_flip_icon`. `footer_line(label, control)` keeps its signature; its label now wraps and its control may stand on a line of its own. Added by the second round of that review: the tests `settings_footer_label_of_two_lines_keeps_its_control_when_right_to_left_glyphs_are_stored_from_the_left` (with `StoredFromTheLeft`, a text system of the test module) and `other_developer_footer_labels_lose_the_trailing_colon_of_the_legacy_text`.
- `PORTAL_PROTOCOL_VERSION` is still 14; nothing here touches the wire.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The scan rejected a marker followed by an explanation**
- **Found during:** Task 1, the first run of the scan with an empty list
- **Issue:** `// rtl: physical: the picture ...` on the `.left` line is not a line that ends in the marker, so the scan still reported it.
- **Fix:** the explanation moved to a comment line above; the marker ends the line.
- **Files modified:** `apps/sucrose-portal/src/background.rs`
- **Commit:** `93d12d0e`

**2. [Rule 3 - Blocking] An unused `lookup` result under the feature**
- **Found during:** Task 2, clippy with `--features pseudo-locale`
- **Issue:** `let text = lookup(key)` was shadowed by the padded English text, so the variable was unused with the feature on.
- **Fix:** the lookup is under `cfg(not(feature = "pseudo-locale"))`.
- **Files modified:** `apps/sucrose-portal/src/i18n.rs`
- **Commit:** `5ff931ff`

**3. [Rule 2 - Doc truth] docs/GPUI.md limit 7 (the reading was wrong; corrected by the post-execution review, MH-2)**
- **Found during:** Task 2, reading gpui-component's source for the slider
- **Issue:** UI-SPEC wants sliders to fill from the start edge. The reading at the time was that `slider.rs` has no layout-direction code. That was a misreading: the pinned gpui-component 0.10.0 `src/slider.rs` does not name `LayoutDirection`, but it places the fill and the thumb with the logical helpers of gpui-base (`inset_s`, `inset_e`, `ms`), and gpui-base 0.10.0 `src/slider.rs` maps the pointer and the arrow keys from the right in a right-to-left layout (`offset_along`, `key_delta`). The slider mirrors on its own.
- **Fix:** limit 7 recorded the wrong reading for 05-18 (`711b3f71`). The review rewrote it (`ee538f8f`): the slider mirrors on its own, the Portal adds nothing and must not transform it (that would mirror it twice), and only its look on screen is still owed.
- **Commit:** `711b3f71`, corrected by `ee538f8f`

---

**Total deviations:** 3 auto-fixed (2 blocking, 1 doc truth). **Impact on plan:** none on scope. Corrected by the post-execution review: deviation 3 rested on a misreading, and four unmet items were not recorded here (the wrap of titles and footer labels of truth 5, the Restore Default icon of the Task 1 action, the composed lines of the settings pages, the colon of a footer label in Arabic and Hebrew); see Post-execution review.

## Issues Encountered

- `cargo xtask ci` failed once on `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` (the known load-sensitive 1.5 s exit bound); alone it passed, and a following `cargo test --workspace --no-fail-fast` passed everything.
- A `cargo clippy` with its own `--target-dir` failed to compile `sucrose-core` (exit 1, no source error shown; not investigated, out of scope); the same clippy in the normal target folder passed.
- `cargo xtask ci` stops at the first failing step, so its own fmt and clippy steps ran green before the test failure and a rerun was not repeated in full.

## What was run and what was only read

Run: `cargo fmt --all` (check exits 0), `cargo clippy -p sucrose-portal --all-targets -- -D warnings` with and without `--features pseudo-locale`, `cargo xtask ci` (fmt and clippy passed; the test step hit the flaky WebView2 test above), `cargo test --workspace --no-fail-fast`: 2719 passed, 0 failed, 71 suites (log `target/vlog/04-ws.log`; 2715 before, +4: the two RTL tests and the two pseudo tests of the normal build), `cargo test -p sucrose-portal --features pseudo-locale pseudo` (2 passed), the two RTL tests failing under a deliberate mutation, the Arabic scratch run and the twelve captures, both release builds. Read, not run: any Linux or macOS build (no `cfg(target_os)` arm was added; the new code is plain Rust), the direction of gpui-component's slider (read wrongly as not mirroring; the pinned slider does mirror, and `rtl_editor_slider_grows_from_the_start_edge` now runs it, see Post-execution review), the macOS title bar.

## Known Stubs

None.

## Threat Flags

None. T-05-05 (the verification feature must not ship): the feature is off by default, was built only into `target/pseudo`, no CI job or `cargo xtask ci` step enables it, and a normal-build test asserts `tr` is unpadded.

## Open items for 05-18 and the maintainer

- Arabic and Hebrew glyph order on Windows (docs/GPUI.md limit 1) is unchanged: this plan's captures show a mirrored layout with backwards text, and everything that needs readable text (the isolates, assumption A2, font fallback) waits for the maintainer's dependency decision. UI-06 stays partial.
- The properties editor window in Arabic and a slider in a right-to-left window were not seen on screen. By the pinned source and the test `rtl_editor_slider_grows_from_the_start_edge` a slider grows from the right edge on its own (limit 7 as corrected), so only its look is owed. 05-18-PLAN.md has no step that shows a slider: the question whether the fill starts at the right edge still has to be added to its look at the properties window in Arabic (L2).
- The three composed lines of the settings pages (the Startup description with its notes, the engine alert with its hint, a select option with its suffix) are one right-to-left run by code points only; their order on screen waits for limit 1 like every other text.
- The caption buttons stay at the left in Arabic (05-03 deviation, confirmed at 05-18).

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 05-05 onward can build rows with `theme::row` and `SettingRow`; the scan test fails on a physical edge or a bare `h_flex()` anywhere in the Portal.
- 05-18 owns the eye checks and the captures this plan could not judge (the list above).

## Post-execution review

A review of the plan's commits (a8b3939a..50f85533) reported five findings. Each was checked against the code again, confirmed and fixed in its own commit on 2026-12-03; the statements of this SUMMARY that they concern are corrected in place above.

- **CO-1: Row titles and footer labels are cut with an ellipsis instead of wrapping (must-have truth 5 / UI-SPEC E2 is met only on paper)** - `844b3af1`. The title of a `SettingRow` wraps like its description, and `footer_line` is a wrapping row whose label takes the width of its best two-line split as its flex basis (the label is measured in a `RenderOnce` component, because GPUI text reports its one-line width to the layout; as fixed here the measure read `x_for_index` of one shaped line, which is the width of the text before a space only where a line's glyphs are stored first character first, and N-1 below replaced it), so a label wraps to two lines beside its control and a longer one has its control below it at the start edge of its own line; nothing is cut. Tests `settings_row_title_and_footer_label_wrap_and_the_row_grows` and `settings_footer_control_moves_below_a_label_that_needs_more_than_two_lines` (English, Arabic and Hebrew in a 320 px box). Four deliberate mutations each failed one of them: `.truncate()` back on the title, `.truncate()` back on the label, `flex_1` in place of the measured basis, and the basis at the full width.
- **CO-3: Footer labels keep their trailing colon in Arabic and Hebrew (label_text strips after the isolate was added)** - `fe3bc722`. `label_text` returns the new `i18n::tr_label`, which removes the colon from the looked-up text before the text is isolated (the untrimmed text still decides whether it is an English fallback). `settings_label_loses_the_trailing_colon_of_the_legacy_text` now also runs in Arabic and Hebrew and failed with the old body; `rtl_a_label_loses_its_trailing_colon_before_it_is_isolated` covers the English fallback inside a right-to-left language.
- **CO-2: Sentences glued from separate tr() results on the settings pages are not one right-to-left line (the 05-03 review class CO-1), visible in this plan's own Arabic capture** - `bfda4bf6`. The Startup description with its notes, the engine alert with its hint and a select option with its suffix are wrapped once with `i18n::composed_line` (nothing changes in a left-to-right language). Tests `rtl_the_startup_description_and_its_notes_are_one_right_to_left_line`, `rtl_the_engine_alert_with_its_hint_is_one_right_to_left_line` and `rtl_a_choice_with_a_suffix_reads_as_one_right_to_left_line` compare the code points in Arabic and Hebrew and were each seen failing without the wrap. This is tested on code points only: the order on screen waits for limit 1.
- **MH-3: The editor's Restore button shows RotateCcw without flip_icon** - `e00697c7`. The button builds its icon through `theme::flip_icon`, and the new scan `no_directional_icon_outside_flip_icon` fails on any of the six directional icons that a Portal source builds without it (it named that line before the change; `IconName::SearchX` does not count as `Search`).
- **MH-2: docs/GPUI.md limit 7 is false: the pinned slider does mirror; the slider clause of truth 1 has no test and no capture** - `ee538f8f`. Limit 7 now says that the pinned slider mirrors on its own (gpui-component 0.10.0 `src/slider.rs` places the fill and the thumb by the logical edges, gpui-base 0.10.0 `src/slider.rs` maps the pointer and the arrow keys from the start edge), that the Portal adds nothing and must never transform it, and that only its look on screen is owed. The test `rtl_editor_slider_grows_from_the_start_edge` presses the mouse a quarter of the bar in from its left edge in the properties editor and reads a value below the middle of the range in English and above it in Arabic and Hebrew (since N-2 below: exactly 2.5 there); it failed (value -2.5 in Arabic) with the layout direction left at left-to-right.

Checks after the fixes: `cargo fmt --all -- --check` exits 0; `cargo clippy --workspace --all-targets -- -D warnings` and `cargo clippy -p sucrose-portal --features pseudo-locale --all-targets -- -D warnings` exit 0; `cargo test -p sucrose-portal`: 506 passed, 0 failed (log `target/vlog/fix-portal.log`); `cargo test -p sucrose-portal --features pseudo-locale pseudo`: 2 passed; the three new GPUI tests with `rtl_editor_controls_mirror` and `rtl_setting_row_puts_control_at_end` ran 20 times in a row, 5 passed and 0 failed each time. No Linux or macOS build was run here; the new code has no `cfg(target_os)` arm.

The captures again (the layout changed, so the plan asks for it): both Portal builds were rebuilt after the last fix and the twelve captures were taken the same way (scratch data under `target/clip/data-<lang>`, the release service `--no-portal`, the Portal `--no-focus`, PrintWindow of the Portal's own window; both processes stopped after every capture, none left at the end). Each settings capture was looked at next to the one of the plan run, and all twelve were compared pixel by pixel above the status bar (its greeting is random):

- Eight are identical: all three library pages, `pseudo-general`, `pseudo-other`, `de-other`, `ru-wallpaper`, `ru-other`.
- `pseudo-wallpaper` differs in one text: the footer label "Interaction Module" has lost its colon, because `label_text` now removes it before the pseudo build pads the text (CO-3).
- `de-general`, `de-wallpaper` and `ru-general` differ in one or two single pixels at the left edge of a row title (x = 36), which fits a first glyph that is no longer cut by the hidden overflow of `.truncate()`.
- No settings row of the default 916 px window is laid out differently: no title wraps that fitted before and no control stands below its label. Every title and footer label in these captures fits on one line, so a wrapped title and a control below its label are still not seen on screen; they rest on the two bounds tests.
- Seen in passing, not changed: the two footer labels of the Developer group on the Other page ("Default Developer Tools:", "Debugging Port:") are built with `tr`, not `label_text`, and keep their colon in every language. That is older than this plan and outside finding CO-3. Fixed by the second round (N-3 below); the three captures of the Other page were taken before that and still show the two colons.

The Arabic General page was captured once more after the fixes (`target/review-04/general-ar.png`, release build, its own scratch folder, log line `language applied code="ar" direction=Rtl source=settings`). It shows the picture of the plan's capture; only four pixel rows in two row titles differ. The layout is mirrored, the Arabic text is still drawn backwards, and in the Startup row the Arabic description still stands at the left of the English note. So the CO-2 fix shows nothing on screen while limit 1 holds, and nothing is claimed here about readable Arabic or Hebrew, about the isolates (assumption A2) or about fonts.

Second round (2026-12-04). The checker of the fixes above reported N-1 and N-2 (against `844b3af1` and `ee538f8f`), and their fixer had reported N-3. Each was checked against the code again, confirmed and fixed in its own commit:

- **N-1: The two-line measure of a footer label depends on the storage order of glyphs: wrong for right-to-left text outside today's Windows text system (minor, read not run)** - `e2f82086`. `two_line_width` no longer reads `x_for_index` of one shaped line: it lays out the whole label and the part after each space on their own (`layout_line`) and takes the part before the space as what that leaves of the whole, so only line widths are read and the order in which a text system stores the glyphs of a right-to-left run does not matter; for a line stored first character first the result is what it was, and the two bounds tests pass unchanged. The new test `settings_footer_label_of_two_lines_keeps_its_control_when_right_to_left_glyphs_are_stored_from_the_left` draws the footer line with a text system of its own (`TestAppContext::build_with_text_system` around the test platform's `NoopTextSystem`) that stores a Hebrew line last character first, as the pinned gpui-pre-apple is read to store a right-to-left run; with the first measure it failed (the label one line of 254 px, its control below it). docs/GPUI.md (text expansion) says what the measure reads and why. Read in the pinned sources, not run: no macOS or Linux build exists here, so the measure there rests on that reading and that test.
- **N-2: The Arabic and Hebrew assertion of rtl_editor_slider_grows_from_the_start_edge would also pass when the press changed nothing** - `b91a47e7`. The assertion is the value of the mirrored press, 2.5 (to 1e-9), instead of "above 0": the slider of the fixture starts at 1, so a press that changed nothing passed before. It failed ("got 1") with the press left out in Arabic and Hebrew.
- **N-3: Two Developer footer labels on the Other page keep their trailing colon in every language** - `e7a11315`. "Default Developer Tools" and "Debugging Port" are built with `label_text` like every other footer label: both are legacy texts that end in a colon beside a control, no comment or decision keeps the colon, and the switch already took its accessible name from `label_text`. The new GPUI test `other_developer_footer_labels_lose_the_trailing_colon_of_the_legacy_text` draws the Other page in English, Arabic and Hebrew and compares every text built from the two keys with its label; it failed with `tr` back ("Default Developer Tools:").

Checks after the second round: `cargo fmt --all -- --check` exits 0; `cargo clippy --workspace --all-targets -- -D warnings` and `cargo clippy -p sucrose-portal --features pseudo-locale --all-targets -- -D warnings` exit 0; `cargo test -p sucrose-portal`: 508 passed, 0 failed (log `target/vlog/fix2-portal.log`; 506 before, +2: the two new tests); `cargo test -p sucrose-portal --features pseudo-locale pseudo`: 2 passed; the two new GPUI tests, the changed slider test and the two bounds tests of the footer line ran 20 times in a row, 5 passed and 0 failed each time; the three mutations named above ran in one build, where exactly the three tests failed. No capture was taken in this round and no release build was made. Read, not measured in a running Portal: in the pinned Windows text system the width of a line is the sum of its glyph advances, so the measure gives a left-to-right label and, while limit 1 holds, an Arabic or Hebrew one the width it gave before. The only text that changes on screen is the two labels of the Other page, which lose their colon; the captures under `target/clip` and `target/review-04` are older than that. No Linux or macOS build was run; the new code has no `cfg(target_os)` arm.

Still open after the review:

- Limit 1 (the glyph order of right-to-left runs in the pinned gpui-pre-windows 0.3.12) is unchanged and remains a maintainer decision; UI-06 stays partial.
- The look of a slider in a right-to-left window is owed, and 05-18 has no step for it yet (see the open items above).
- Whether a wrapped footer label or a control below its label looks right on screen in a real language is for 05-18 and the translation rounds; at the default width no row of the captured pages needs it.
- The footer label measure on macOS and Linux was read, not run (N-1); a wrapped Arabic or Hebrew label has been seen on no screen.

## Self-Check: PASSED

- FOUND: apps/sucrose-portal/src/settings/row.rs, apps/sucrose-portal/src/app/editor.rs, apps/sucrose-portal/src/i18n.rs, apps/sucrose-portal/Cargo.toml, docs/FEATURES.md, docs/GPUI.md
- FOUND: target/rtl-b/general-ar.png and the twelve target/clip captures (newer than both Portal builds)
- FOUND commits: 93d12d0e, 5ff931ff, 711b3f71
- Acceptance: `grep -c 'fn is_rtl' editor.rs` 0; `grep -c PENDING_05_04 theme.rs` 0; `cargo test -p sucrose-portal rtl_` lists both new tests; `grep -c pseudo-locale Cargo.toml` 1; `grep -c D-23 docs/FEATURES.md` 1; `grep -c D-41` 1; `git ls-files --eol` shows i/lf w/lf for Cargo.toml, i18n.rs, FEATURES.md
