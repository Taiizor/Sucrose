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
    human_judgment: true
    rationale: "The editor window was not started or captured in Arabic; the colour picker, file and checkbox controls rest on the row rule and the scan, not on a test of their own"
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
    description: "UI-SPEC E2 overflow: row titles and descriptions wrap, a select value ends in an ellipsis with its whole text as a tooltip; German and Russian and the 40% pseudo text show no clipped row text in the visible part of the four pages"
    requirement: UI-06
    verification:
      - kind: other
        ref: "twelve captures target/clip/{pseudo,de,ru}-{library,general,wallpaper,other}.png, each looked at; findings in the SUMMARY"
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
- Task 2: the `pseudo-locale` feature (`[features] pseudo-locale = []`), `pad_pseudo`, the cfg arms of `tr` and `tr_with`, three tests. The FEATURES.md languages row is rewritten for 05-01..05-04 (D-23, D-24, D-22, D-41, the open glyph-order limit). docs/GPUI.md says which files are converted, lists the new tests, describes the clipping build and records limit 7 (slider fill direction, read not seen).

## The capture of the Arabic General page (Task 1)

Scratch data folder `target/rtl-b`, debug build, `General.Culture` "AR", service `--no-portal`, Portal `--no-focus GeneralSetting`, PrintWindow of the Portal window only (`target/rtl-b/general-ar.png`). The log has `language applied code="ar" direction=Rtl source=settings`. What the capture shows: caption buttons at the top left and the window title at the right; the settings tabs run from the right (General first) with the Back arrow at the far right pointing right; every row has its title and description at the right edge and its select or switch at the left edge, descriptions wrap and are right aligned; the select's chevron is at the left (the end) of its box; the checkbox of "Close all Sucrose applications..." is at the right edge, before its label; English fallback sentences ("Newer texts in this language ...", "Choose a light theme ...") are right aligned too. The Arabic text is drawn backwards (letters and words), the open limit of 05-03 (docs/GPUI.md "Right-to-left (D-23)" limit 1): a statement that the Arabic is shaped or readable is not made here. The Windows backdrop sliders are below the fold of the window and were not seen. The properties editor window was not started or captured in Arabic. Both processes were stopped with `taskkill.exe`; `tasklist.exe` showed none afterwards.

## Clipping findings (Task 2)

Twelve captures, each looked at (916 x 608 window, only the rows above the fold). Pseudo uses the pseudo build (the OS language is Turkish, which the pseudo build ignores); German and Russian use the normal release build with `General.Culture` "DE" and "RU".

- `pseudo-library`: none. The tab, the search hint and the status bar items with their 40% padding fit; the card description of the synthetic themes ends in an ellipsis (theme file text, not a Sucrose string, one-line rule).
- `pseudo-general`: none. Titles and descriptions wrap or fit; every select value shows its end mark (`[None~~]`).
- `pseudo-wallpaper`: one by design: the Interaction Method select shows "[Mouse & Keyboard..." with an ellipsis (the select-value rule; its whole text is the tooltip, 05-02). The row description wraps to a second line before the control, as the rule says.
- `pseudo-other`: none. The hint wraps to three lines inside its alert; the disabled Open DevTools button fits.
- `de-library`, `de-general`, `de-wallpaper`, `de-other`: none. Long German descriptions wrap in their rows; "Hintergrundbild" (Wallpaper) fits its tab.
- `ru-library`, `ru-general`, `ru-wallpaper`, `ru-other`: one by design: the Stretch Mode select shows "Заполнить с сохранением..." with an ellipsis (tooltip rule). Everything else fits; the descriptions wrap.
- No container broke a UI-SPEC clipping rule, so no layout fix was made. Not looked at: rows below the fold of any page, the Personal and Performance pages, a window narrower than 916 px, the other 22 languages (05-18 and the translation rounds).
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

**3. [Rule 2 - Doc truth] docs/GPUI.md limit 7**
- **Found during:** Task 2, reading gpui-component's source for the slider
- **Issue:** UI-SPEC wants sliders to fill from the start edge; `slider.rs` has no layout-direction code, and nothing in the docs said so.
- **Fix:** limit 7 records it as read, not seen, for 05-18.
- **Commit:** `711b3f71`

---

**Total deviations:** 3 auto-fixed (2 blocking, 1 doc truth). **Impact on plan:** none on scope.

## Issues Encountered

- `cargo xtask ci` failed once on `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` (the known load-sensitive 1.5 s exit bound); alone it passed, and a following `cargo test --workspace --no-fail-fast` passed everything.
- A `cargo clippy` with its own `--target-dir` failed to compile `sucrose-core` (exit 1, no source error shown; not investigated, out of scope); the same clippy in the normal target folder passed.
- `cargo xtask ci` stops at the first failing step, so its own fmt and clippy steps ran green before the test failure and a rerun was not repeated in full.

## What was run and what was only read

Run: `cargo fmt --all` (check exits 0), `cargo clippy -p sucrose-portal --all-targets -- -D warnings` with and without `--features pseudo-locale`, `cargo xtask ci` (fmt and clippy passed; the test step hit the flaky WebView2 test above), `cargo test --workspace --no-fail-fast`: 2719 passed, 0 failed, 71 suites (log `target/vlog/04-ws.log`; 2715 before, +4: the two RTL tests and the two pseudo tests of the normal build), `cargo test -p sucrose-portal --features pseudo-locale pseudo` (2 passed), the two RTL tests failing under a deliberate mutation, the Arabic scratch run and the twelve captures, both release builds. Read, not run: any Linux or macOS build (no `cfg(target_os)` arm was added; the new code is plain Rust), the Windows-only claim that gpui-component's slider does not mirror, the macOS title bar.

## Known Stubs

None.

## Threat Flags

None. T-05-05 (the verification feature must not ship): the feature is off by default, was built only into `target/pseudo`, no CI job or `cargo xtask ci` step enables it, and a normal-build test asserts `tr` is unpadded.

## Open items for 05-18 and the maintainer

- Arabic and Hebrew glyph order on Windows (docs/GPUI.md limit 1) is unchanged: this plan's captures show a mirrored layout with backwards text, and everything that needs readable text (the isolates, assumption A2, font fallback) waits for the maintainer's dependency decision. UI-06 stays partial.
- Slider fill direction in RTL (limit 7) and the properties editor window in Arabic were not seen on screen.
- The caption buttons stay at the left in Arabic (05-03 deviation, confirmed at 05-18).

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 05-05 onward can build rows with `theme::row` and `SettingRow`; the scan test fails on a physical edge or a bare `h_flex()` anywhere in the Portal.
- 05-18 owns the eye checks and the captures this plan could not judge (the list above).

## Self-Check: PASSED

- FOUND: apps/sucrose-portal/src/settings/row.rs, apps/sucrose-portal/src/app/editor.rs, apps/sucrose-portal/src/i18n.rs, apps/sucrose-portal/Cargo.toml, docs/FEATURES.md, docs/GPUI.md
- FOUND: target/rtl-b/general-ar.png and the twelve target/clip captures (newer than both Portal builds)
- FOUND commits: 93d12d0e, 5ff931ff, 711b3f71
- Acceptance: `grep -c 'fn is_rtl' editor.rs` 0; `grep -c PENDING_05_04 theme.rs` 0; `cargo test -p sucrose-portal rtl_` lists both new tests; `grep -c pseudo-locale Cargo.toml` 1; `grep -c D-23 docs/FEATURES.md` 1; `grep -c D-41` 1; `git ls-files --eol` shows i/lf w/lf for Cargo.toml, i18n.rs, FEATURES.md
