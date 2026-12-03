---
phase: 05-m4-product-features
plan: 03
subsystem: ui
tags: [rtl, gpui-kit, i18n, unicode-isolates, mirroring, library, dialogs]

requires:
  - phase: 05-m4-product-features
    provides: "i18n::apply_language, applied_locale, test_log, PortalApp::on_language_changed and the live switch (05-02)"
provides:
  - "theme::direction() as the one source of the layout direction; theme::row() (a flex row reversed in RTL); theme::Mirror (pad, margin, inset, border, round, text and row_dir by logical edge); theme::flip_icon for the six directional icons"
  - "In RTL, tr isolates a translated text as one RTL run and an English fallback as one LTR run; tr_with cleans and isolates every value (T-05-04); tr_plain gives the text without isolates for the clipboard"
  - "Mirrored header, banner, status bar, toast stack, library grid, card overlays, pagination and dialogs; dialogs::footer() with the primary action at the right edge in both directions"
  - "The scan test no_physical_edges_outside_the_allow_list and the PENDING_05_04 list that plan 05-04 empties"
  - "docs/GPUI.md section Right-to-left (D-23) with the GPUI limits and who checks each"
affects: [05-04, 05-07, 05-14, 05-15, 05-16, 05-17, 05-18]

actuals:
  tokens: 25000
  tasks: 2
  commits: 2

commits: 2
plan_head_before: 95e4a85ec3b3ed9ff1d9b33c015a0f32a9d62559
plan_head_after: 3e0e7339e9841fb708a5ad5ded38008f0777b573

tech-stack:
  added: []
  patterns:
    - "A row is built with theme::row(), never h_flex(); an absolute or padded edge goes through Mirror (pad_start, inset_end, ...); a line that is physical on purpose ends in `// rtl: physical`"
    - "A test reads the bounds of marked elements (debug_selector plus window.debug_bounds) in English, Arabic and Hebrew and compares them"

key-files:
  created: []
  modified:
    - apps/sucrose-portal/src/theme.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/src/header.rs
    - apps/sucrose-portal/src/banner.rs
    - apps/sucrose-portal/src/status_bar.rs
    - apps/sucrose-portal/src/toast.rs
    - apps/sucrose-portal/src/library/card.rs
    - apps/sucrose-portal/src/library/grid.rs
    - apps/sucrose-portal/src/library/layout.rs
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/library/pagination.rs
    - apps/sucrose-portal/src/dialogs/mod.rs
    - apps/sucrose-portal/src/dialogs/tray_hint.rs
    - apps/sucrose-portal/src/dialogs/display.rs
    - apps/sucrose-portal/src/dialogs/restart.rs
    - apps/sucrose-portal/src/dialogs/move_library.rs
    - apps/sucrose-portal/src/dialogs/install.rs
    - apps/sucrose-portal/src/app/editor.rs
    - docs/GPUI.md
    - docs/FEATURES.md

key-decisions:
  - "The dialog footer follows UI-SPEC over gpui-component: the primary action is at the start edge in RTL, which is the right edge, the same place as in LTR, so dialogs::footer() is a plain row flush right"
  - "The direction is read from the applied locale at call time (theme::direction), not passed around as a parameter, so a helper needs no cx and a live switch changes it with the next frame"
  - "No new dependency: the scan test is hand-written instead of using a regex crate (T-05-SC)"
  - "Arrow keys on the library grid follow the row in RTL (Arrow::along_row), because the first card of a row is at the right"

requirements-completed: []

coverage:
  - id: A1
    description: "Arabic opens mirrored from one direction source: the log says direction=Rtl, the header rows and the Back and Search icons follow it"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/header.rs#rtl_header_mirrors; apps/sucrose-portal/src/theme.rs#theme_direction_follows_the_applied_locale, theme_row_is_reversed_in_rtl_and_only_there, theme_only_the_six_directional_icons_flip_and_only_in_rtl"
        status: pass
      - kind: other
        ref: "scratch run with General.Culture AR (release build, PrintWindow of the Portal window only): log line language applied code=\"ar\" direction=Rtl source=settings and a capture of the mirrored header, library, status bar"
        status: pass
    human_judgment: true
  - id: A2
    description: "In RTL a translated text is one RTL run, an English fallback one LTR run, values in a sentence are cleaned of bidi controls and isolated by their first strong character; LTR languages are untouched"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/i18n.rs#rtl_a_translated_text_is_one_rtl_run_and_an_english_fallback_one_left_to_right_run, rtl_a_value_in_a_sentence_is_isolated_by_its_first_strong_character, a_left_to_right_language_is_not_touched; theme.rs#theme_bidi_wrap_isolates_a_run_of_each_kind, theme_bidi_controls_in_a_value_are_dropped_before_it_is_isolated"
        status: pass
    human_judgment: true
  - id: B1
    description: "Card overlays swap corners (Selected pill and badges at the start corner; incompatible pill and Customize at the end corner), pagination swaps with flipped chevrons and the jump field after Next, the dialog footer keeps the primary at the right edge"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "library/card.rs#rtl_card_overlays_swap_corners; library/pagination.rs#rtl_pagination_swaps; dialogs/mod.rs#rtl_dialog_footer_puts_primary_at_start (each in EN, AR and HE, from window.debug_bounds). No test reads the flip of the chevrons (the transformation of a gpui-component Icon is private): it rests on theme.rs#theme_only_the_six_directional_icons_flip_and_only_in_rtl and on the two theme::flip_icon call sites of library/pagination.rs (finding MH-6)"
        status: pass
    human_judgment: false
  - id: B2
    description: "A text container built with text_start aligns right in RTL and left in LTR, and an English fallback sits inside it as its own LTR run"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "theme.rs#rtl_text_aligns_to_the_start_edge (a plain unit test, not a GPUI test: it reads the text_align of a container and the code points of a fallback text and draws nothing; finding MH-6)"
        status: pass
      - kind: other
        ref: "the alignment on screen rests on the capture target/rtl-a/portal-ar2.png (the card titles are right aligned in the Arabic Portal); no test draws a text container"
        status: pass
    human_judgment: true
  - id: C1
    description: "No physical edge call and no bare h_flex() outside the allow list; the scan fails on a .pl( or a bare h_flex() (shown over strings) and does not match a rectangle getter"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "theme.rs#no_physical_edges_outside_the_allow_list, theme_guard_sees_the_physical_calls_it_names_and_only_those"
        status: pass
    human_judgment: false
  - id: D1
    description: "After a switch from English to German the next draw of the library page with its pagination bar, the banner, the status bar and its quote, a new toast and a dialog opened afterwards ask for their texts in German; a toast already on screen stays"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "app/editor.rs#live_switch_relabels_library_and_chrome (GPUI test; the quote assertion was seen failing with the status bar's lookup taken out for one run). That the toast on screen stays is asserted as: the frame after the switch does not ask for the toast's key again and the count is still one; the message of a notification cannot be read from outside gpui-component (finding MH-6)"
        status: pass
    human_judgment: false
  - id: D2
    description: "GPUI's RTL limits are written down with who checks each: paragraph base direction (SetReadingDirection), caret across directions, the native tray menu, caption buttons, font fallback"
    requirement: UI-06
    verification:
      - kind: other
        ref: "docs/GPUI.md section Right-to-left (D-23); grep -c SetReadingDirection docs/GPUI.md = 1"
        status: pass
    human_judgment: true
---

# Phase 5 Plan 03: RTL foundation: the direction helpers, the window chrome, the library and the dialogs Summary

**Arabic and Hebrew open the Portal mirrored from one direction source (`theme::direction`): the header, library grid, card overlays, pagination, banner, status bar, toast stack and dialogs use `theme::row` and the logical-edge helpers, mixed-direction text is isolated with Unicode isolates, and a hand-written scan test keeps physical edges out of the converted files.**

## Performance

- **Duration:** about 30 min (the prompt file was written at 19:45 and the last code commit is at 20:07, both +03:00; the session was cut once by a context reset)
- **Completed:** 2026-12-03T17:16:00Z
- **Tasks:** 2
- **Files modified:** 18 source files, docs/GPUI.md, docs/FEATURES.md (no new files)

## Accomplishments

- Task 1 (tracer): with `General.Culture` "AR" the Portal starts mirrored. `theme::direction()` reads the applied locale; `theme::row()` reverses a row in RTL; the six directional icons flip through `theme::flip_icon`; `tr` and `tr_with` isolate texts and values in RTL. The header uses all of it. The tracer was verified end to end (unit tests, a scratch run and a capture) before the expansion.
- Task 2: the banner, status bar, toast action row, library grid and skeleton, card overlays, pagination, the shared dialog footer, the tray hint illustration and the chrome of Display Preferences use `theme::row()` and `Mirror`. The monitor canvas, the card's full-width strip and the tile overlays stay physical and are marked `// rtl: physical`.
- The status bar kept its quote as a text built when the bar was created; it now keeps the quote number and asks for the text at every draw, so it follows a live switch. The copy to the clipboard uses `tr_plain`, so what is copied has no isolates.
- Arrow keys on the library grid follow the row in RTL (`Arrow::along_row`).
- The scan `no_physical_edges_outside_the_allow_list` (hand-written, no regex crate) found 30 hits in the first run and none after the conversion; `PENDING_05_04` lists the files plan 05-04 converts.
- `docs/GPUI.md` has the section "Right-to-left (D-23)"; the `docs/FEATURES.md` row for languages now says what is done and what the next plans do (status 🟨).

## The `language applied` line and the capture

Scratch data folder `target/rtl-a` (a library of two synthetic themes, settings with `General.Culture` "AR"), release build, Portal started with `--no-focus`, captured with `.claude/skills/port-feature/capture.ps1 -Process sucrose-portal` (PrintWindow of the Portal's own window; no input was sent and the desktop was not captured). The Portal log of the second run of the day:

```
2026-12-03T17:14:37.213585Z  INFO sucrose_portal::i18n: language applied code="tr" direction=Ltr source=os
2026-12-03T17:14:37.257411Z  INFO sucrose_portal::i18n: language applied code="ar" direction=Rtl source=settings
```

(The first line is the OS language applied before the Welcome arrives, the second the stored language: the 05-02 behavior.) The capture shows: the caption buttons and the title at the top left (the title has since moved to the right edge: Deviations, item 7), the header mirrored (Library tab at the right, the search box next to it, the gear at the left), the first card of the library at the right with the next one to its left, the card titles right aligned, the Customize icon of the focused card at its top left corner, and the status bar mirrored (the release at the right, the quote "Saudade" right aligned in the part that reaches the left edge; the window is 916 px wide, under the 1000 px the copyright needs, so no copyright is shown). The Arabic text is not in order: the glyphs of every right-to-left run are placed from left to right, so the Library tab label and the search hint read backwards, letters and words (corrected after the review, finding MH-1: the first version of this paragraph said "shaped and in order" and named the copyright; `docs/GPUI.md` "Right-to-left (D-23)" limit 1 has the cause). Both processes were stopped with `taskkill.exe` and `tasklist.exe` showed no Rust Sucrose process afterwards. The capture of the first task (before the library was converted) is `target/rtl-a/portal-ar.png`, the second `target/rtl-a/portal-ar2.png` (both in the ignored `target/` folder).

## Task Commits

1. **Task 1 (tracer): an Arabic Portal opens with a mirrored header from one direction source** - `cc0339a2` (feat)
2. **Task 2: the library, chrome and dialogs mirror and follow a live language switch** - `3e0e7339` (feat)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md and ROADMAP.md.

## Names later plans rely on

- `theme::direction() -> Direction`, `theme::row() -> Div`, `theme::Mirror` (trait, implemented for every `Styled`): `pad_start`, `pad_end`, `margin_start`, `margin_end`, `inset_start`, `inset_end`, `border_start`, `border_end`, `round_start`, `round_end`, `row_dir`, `text_start`, `text_end`. The plan names `theme::text_start()`; it is the `Mirror` method `.text_start()`, which is the same call for the user of it. `Mirror` carries `#[cfg_attr(not(test), expect(dead_code))]`: five of its methods have no caller outside the tests until 05-04, and when all have one the unfulfilled expectation fails the build, which is the signal to delete that line.
- `theme::icon_flips(&IconName, Direction) -> bool`, `theme::flip_icon(IconName) -> Icon`, `theme::{Run, bidi_wrap, strip_bidi_controls}` (`Run::{Rtl, Ltr, FirstStrong}`).
- `i18n::tr_plain(key) -> String` (no isolates; for the clipboard and any text that leaves the window).
- `dialogs::footer()` (`DialogFooter::new().flex_row().justify_end()`): every dialog footer is built from it. The two footers of the properties editor (Delete Copy in `app/editor.rs`, Delete File in `app/editor/controls.rs`) were left for 05-04 at first, which no plan and no test would have made happen; they were converted after the review (finding MH-3), and the scan test now fails on a `DialogFooter::new()` outside `dialogs/mod.rs`, in the `PENDING_05_04` files too.
- `library::layout::Arrow::along_row(rtl)`.
- The marker `// rtl: physical` (at the end of a line) and the list `PENDING_05_04` in `theme.rs` (tests module): 05-04 empties it. The scan skips `theme.rs`, comment lines and marked lines.
- Debug selectors that tests read with `window.debug_bounds`: `window-title` (finding RP-2), `header-library-tab`, `header-settings-gear`, `card-pills`, `card-selected`, `card-badge`, `card-newer`, `card-customize`, `page-previous`, `page-next`, `page-jump-field`.
- Tests: `rtl_header_mirrors`, `rtl_card_overlays_swap_corners`, `rtl_dialog_footer_puts_primary_at_start`, `rtl_pagination_swaps`, `rtl_text_aligns_to_the_start_edge`, `live_switch_relabels_library_and_chrome`, `no_physical_edges_outside_the_allow_list`, `theme_guard_sees_the_physical_calls_it_names_and_only_those`, `arrows_follow_the_row_in_a_right_to_left_layout` and the `rtl_`/`theme_` tests of `i18n.rs` and `theme.rs`.
- Added by the post-execution review: `i18n::composed_line(line)` (a line put together from several texts, one right-to-left run in RTL), `i18n::isolated_value(value)` (a value outside `tr_with`, cleaned and isolated the same way), `theme::own_direction(text)` (a text of a theme file where it is drawn), `theme::title_text(title)` (the title of a window as the child of a title bar) and `theme::title_bar()` (the `TitleBar` a window with a `title_text` is built on: 12 px at its start edge in RTL, finding N-1 of the second round); the tests `a_welcome_after_the_window_opened_mirrors_the_portal` and `rtl_title_bar_puts_the_title_at_the_start_edge`.
- `PORTAL_PROTOCOL_VERSION` is still 14; nothing here touches the wire.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] Arrow keys on the library grid in RTL**
- **Found during:** Task 2, converting `library/grid.rs`
- **Issue:** with the row reversed, the Left key would have moved focus to the card at its right, against what is on screen.
- **Fix:** `Arrow::along_row(rtl)` swaps Left and Right in RTL, used by the card's arrow handler; a unit test `arrows_follow_the_row_in_a_right_to_left_layout`.
- **Files modified:** `library/layout.rs`, `library/mod.rs`
- **Commit:** `3e0e7339`

**2. [Rule 2 - Missing critical functionality] `i18n::tr_plain` for the copied quote**
- **Found during:** Task 2, making the status bar quote render-time
- **Issue:** the text copied to the clipboard would have carried the U+2067/U+2069 isolates that `tr` adds in RTL.
- **Fix:** `tr_plain` returns the lookup unchanged; `copy_quote` uses it.
- **Files modified:** `i18n.rs`, `status_bar.rs`
- **Commit:** `3e0e7339`

**3. [Rule 3 - Blocking] dead-code error for the Mirror helpers**
- **Found during:** Task 2, clippy `-D warnings`
- **Issue:** `pad_start`, `margin_end`, `border_start`, `border_end`, `round_start`, `round_end` and `text_end` have no caller outside tests until 05-04.
- **Fix:** `#[cfg_attr(not(test), expect(dead_code, reason = ...))]` on the trait (see "Names later plans rely on").
- **Files modified:** `theme.rs`
- **Commit:** `3e0e7339`

**4. [Rule 3 - Scope] the other dialog footers use the shared footer**
- **Found during:** Task 2
- **Issue:** the plan lists `dialogs/mod.rs` and `tray_hint.rs`; Restart, Move Library and Install build the same footer and would have kept gpui-component's RTL order, so the dialogs would have disagreed.
- **Fix:** `dialogs/restart.rs`, `move_library.rs` and `install.rs` call `dialogs::footer()` too. The editor's own footers were left for 05-04 in this commit and converted after the review (finding MH-3).
- **Commit:** `3e0e7339`

**5. Debug selectors in production code**
- The tests read bounds through `debug_selector` on the header tab and gear, the card overlays and the pagination parts. The call costs nothing at run time in a release build (the closure is only evaluated for tests and the inspector).

### Recorded after the review

**6. The A2 capture of the plan's Flagged assumptions was not made (finding MH-2)**
- **Plan:** "Task 2 captures one Arabic and one Hebrew sentence that end in a period and a number; if the isolates are ignored, `bidi_wrap` switches to the embeddings U+202B/U+202A ... U+202C and the capture is repeated" (05-RESEARCH step A-03 names the same capture as the proof of assumption A2).
- **What happened:** neither capture was made. The two captures of this plan show the library page in Arabic, which has no sentence that ends in a period or a number, and Hebrew was never drawn on screen. The tests of the isolates compare code points in the string, so they cannot show what DirectWrite does with U+2066 ... U+2069. The first version of this SUMMARY listed the step only under "Not run, only read or reasoned".
- **Why it is still open:** it was not caught up after the review. While the glyphs of a right-to-left run are placed from left to right (finding MH-1, `docs/GPUI.md` "Right-to-left (D-23)" limit 1) a capture cannot show whether the isolates are honoured, so no run was made for it. The capture, in Arabic and in Hebrew, waits for the maintainer's decision on the glyph order; until then A2 stays an assumption, the whole isolate design of `tr`, `tr_with` and `bidi_wrap` rests on it, and eye check R1 of 05-18 (the General page in Arabic only) does not settle it for Hebrew.

**7. The title bar mirrors as a whole (finding RP-2; a deviation from the 05-UI-SPEC Mirroring table)**
- **Contract:** the Mirroring table of 05-UI-SPEC lists "window caption buttons (they stay where the OS puts them ...)" under "Does not mirror", and limit (4) of the plan's Task 2 says the same.
- **What the Portal does:** gpui-component's title bar follows the layout direction, so in Arabic and Hebrew the three caption buttons are at the top left, close outermost. Keeping them at the right would need a fork of the component's title bar or a title bar of our own. The legacy title bar mirrored as a whole (D-23: full mirroring "as the legacy WPF `FlowDirection` did"), so parity decided: the buttons stay where the component draws them.
- **Fixed after the review:** the window title stood beside the buttons, at the end edge (the capture above shows it). `theme::title_text` puts it at the start edge, the right in RTL, in the Portal window and in the properties editor window; the test `rtl_title_bar_puts_the_title_at_the_start_edge` reads the bounds of the Portal's title in English, Arabic and Hebrew. A capture of a scratch Arabic Portal after the fix (debug build, `--no-focus`, a synthetic library of two themes, `target/rtl-fix/portal-ar-title.png`, 916x608) shows the title at the right edge of the title bar and the three buttons at the left; the editor window and Hebrew were not captured.
- **Second round (finding N-1):** on macOS the component pads the bar at the left only (80 px for the window buttons of the OS), so the title moved to the start edge would have ended at the very edge of a right-to-left window there. Both windows now build their bar with `theme::title_bar`, which gives it 12 px at its start edge in RTL: what the component already sets on Windows and Linux, where nothing moves. This side is read in the pinned gpui-component source, not run.
- **Open:** the Mirroring table was not edited. The maintainer confirms the mirrored caption buttons at the 05-18 checkpoint or decides otherwise; `docs/GPUI.md` "Right-to-left (D-23)" limit 5 says the same.

### Interpretation notes

- The plan expected the library view, banner, status bar and cards to move "labels kept from construction" into `render`. Only the status bar quote was built at construction; the library page, the banner, the pagination bar and the cards already asked for every text at draw time, so no change was needed there and `PortalApp::on_language_changed` did not have to be extended (05-02's note that 05-03 would extend it is not needed: `live_switch_relabels_library_and_chrome` shows the first frame after the switch is in the new language without it).
- For that reason the live-switch test was green on its first run. The one assertion that would catch a regression (the quote of the status bar is asked for again) was seen failing once with the status bar's lookup replaced; the other assertions fail when their key is missing from the draw log, but they were not each taken out.
- The plan says the toast stack goes to "the bottom start corner". UI-SPEC says bottom left in RTL; the stack's anchor is written for LTR (`Anchor::BottomRight`) and gpui-component's notification layer mirrors it with `gpui_base::logical_anchor`. That is a read, not a run (see below).
- Card overlay positions in the tests are 1 px larger than the 8 px of the code: the card has a 1 px border, and an absolute child is placed inside it.

## What was run and what was only read

Run on this machine (Windows toolchain through WSL):
- `cargo test -p sucrose-portal` (482 passed, 0 failed; log `target/vlog/03-4.log`), `cargo test -p sucrose-portal rtl_` (8 passed), `... no_physical_edges_outside_the_allow_list` (1 passed), `... live_switch_relabels_library_and_chrome` (1 passed).
- RED steps seen: the three layout tests (`rtl_card_overlays_swap_corners`, `rtl_dialog_footer_puts_primary_at_start`, `rtl_pagination_swaps`) failed on their assertions before the conversion (the footer in AR had its primary at the left, Previous in AR was at the left); the scan failed with 30 hits before the conversion; the quote assertion failed with the lookup taken out.
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` (exit 0) and `cargo xtask ci` (fmt, clippy, tests; exit 0, 2704 passed, 0 failed, log `target/vlog/03-ci.log`). The first `cargo xtask ci` of the session stopped on `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` in `apps/sucrose/tests/portal.rs` (a service test, no file of this plan is involved); it passed when run alone (1 passed) and the next full `cargo xtask ci` passed. The same test is in the 05-02 reruns, so it is timing sensitive under load, not caused by this plan.
- The scratch run in Arabic with a capture (above), then the process check.

Not run, only read or reasoned:
- No Linux or macOS build; the new code has no `cfg(target_os)` arm (only `cfg(test)` and `cfg_attr(not(test))`).
- The room between the window title and the right edge of a right-to-left window on macOS (finding N-1): what the component does there is read in its pinned source; the test that would show it runs on macOS in CI only.
- Toasts mirror through gpui-component's `logical_anchor` (read in its source and its tests), no GPUI test of the toast position was written and none was captured.
- Hebrew was only run in the unit tests (bounds), not captured; the dialogs, the pagination bar and the card overlays in Arabic were measured by bounds, not captured (the capture shows the library, the hover ring and one Customize icon).
- Open assumption A2: that DirectWrite honours the Unicode isolates for a sentence that ends in a period or a number. No such sentence was on screen, and the capture shows the Arabic text drawn backwards (finding MH-1), so it says nothing about the isolates; eye check R1 of step 05-18 decides, and `bidi_wrap` switches to the embeddings U+202B/U+202A ... U+202C if it does not. The capture the plan named for this in Task 2 was not made: Deviations, item 6.
- Caret and selection across direction boundaries (R2), the native tray menu (05-07) and font fallback on the other pages (05-18) are not measured.
- The fill direction of the install dialog's `Progress` bar in RTL was not looked at (UI-SPEC lists progress bars; the settings sliders are 05-04).
- Windows RTL taskbar: the tray hint illustration puts the icon at the end of a mirrored row; whether a real RTL Windows taskbar has the tray at the left was not checked.

## Issues Encountered

One open, found by the post-execution review (finding MH-1): on Windows the pinned gpui-pre-windows 0.3.12 places the glyphs of a right-to-left run from left to right, so Arabic and Hebrew text reads backwards in the mirrored Portal. The cause is in the dependency (`DrawGlyphRun` in its `src/direct_write.rs`), the fix changes a pinned dependency and is a maintainer decision; `docs/GPUI.md` "Right-to-left (D-23)" limit 1 records it. The pre-existing flaky service test above is recorded, not fixed (out of scope).

## Known Stubs

None. The Rust-only keys still have English texts in the 24 other languages until 05-14..05-17; that is the plan order, not a stub of this plan.

## Threat Flags

None beyond the plan's register. T-05-04 (theme texts and paths inside translated sentences) is mitigated in `tr_with` (bidi controls dropped, each value isolated) and covered by the tests named in coverage A2.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 05-04 converts `settings/`, `app/editor.rs`, `app/editor/controls.rs` and `background.rs`, empties `PENDING_05_04` and removes the `expect(dead_code)` line of `Mirror` once every helper is used. The editor's two dialog footers already use `dialogs::footer()` (finding MH-3).
- 05-07 checks the native tray menu; 05-18 has the eye checks R1 (a sentence ending in a period or a number, the isolates) and R2 (caret and selection across directions) and the font fallback captures.
- Before 05-04 builds on this plan the maintainer decides how the glyph order of right-to-left runs is fixed (`docs/GPUI.md` "Right-to-left (D-23)" limit 1, finding MH-1); the 05-18 eye checks of Arabic and Hebrew text cannot pass before that.
- UI-06 is partial: this SUMMARY marks nothing complete.

## Post-execution review

The review after execution listed nine findings, one blocker and eight minor. Each has its own commit; a statement of this SUMMARY that a finding was about is corrected in place, and what stays open is under Deviations, items 6 and 7, and under Issues Encountered.

- **MH-1** (blocker), "Arabic text is drawn in reversed letter order at HEAD, while docs/GPUI.md and the SUMMARY record it as measured correct", `379f1926` (docs only): `docs/GPUI.md` "Right-to-left (D-23)" has the backwards glyph order of right-to-left runs on Windows as its first limit, the statements that said the opposite as a measurement are corrected (here, in the `docs/FEATURES.md` row and by one sentence each in 05-RESEARCH and 05-UI-SPEC); the defect itself is in the pinned gpui-pre-windows 0.3.12 and is not fixed, it waits for the maintainer's decision.
- **MH-2**, "The A2 proof the plan put in Task 2 was not made: no capture of an Arabic and a Hebrew sentence ending in a period and a number", `9aeed03d` (docs only): the capture that was not made is listed as Deviations item 6 and `docs/GPUI.md` limit 2 says "not measured"; it was not caught up, because a capture cannot show the isolates while the glyphs are placed backwards.
- **RP-3**, "docs/GPUI.md says the first frame is already mirrored; on a cold start the OS language (LTR) is applied first and RTL only arrives with the Welcome", `817bc21f`: `docs/GPUI.md` describes the first frame as it is (mirrored when the service is already there, the language of the OS until the Welcome on a cold start), and the test `a_welcome_after_the_window_opened_mirrors_the_portal` covers the late path, which had no test.
- **MH-3**, "Two dialog footers of the editor still mirror the gpui-component way; the hand-over to 05-04 is in no plan and no guard", `b1c40c05`: the Delete Copy and Delete File dialogs of the properties editor use `dialogs::footer()`, and `no_physical_edges_outside_the_allow_list` fails on a `DialogFooter::new()` outside `dialogs/mod.rs`, in the `PENDING_05_04` files too.
- **CO-1**, "A sentence glued together from separate tr() results is laid out left to right in Arabic and Hebrew (card tooltip "Use (Selected)")", `66011e7e`: `i18n::composed_line` makes a line put together from several texts one right-to-left run in Arabic and Hebrew, the tooltip of a disabled Use action is built through it, and a sentence whose template has no letter of its own follows the layout direction instead of counting as an English fallback.
- **MH-5**, "Values put into translated text outside `tr_with` are not isolated (About version line, memory tooltip, disabled-card tooltip)", `c59f370a`: each line of the memory tooltip is one right-to-left run with its size in an isolate of its own (`i18n::isolated_value`, which `tr_with` uses for its values too); the version in the About line and the port in the developer-tools hint are left without an isolate on purpose, because an isolate there would move the digits away from the `v` and from `localhost:` (worked out with the Unicode bidirectional algorithm in a scratch program, pinned by `rtl_the_version_stays_one_token_with_its_v`), which is not what the review suggested.
- **RP-5**, "Theme titles and descriptions on cards are not drawn in their own direction (legacy auto-detect, UI-SPEC Mixed-direction text); not implemented, not deferred, not recorded", `41aed805`: `theme::own_direction` draws the title and the description of a library card and the theme title in Display Preferences in a first-strong isolate in every language, while tooltips, accessible names and search keep the plain text; the `docs/FEATURES.md` row says how this differs from the legacy card.
- **RP-2**, "Title bar in RTL: caption buttons move to the left against the UI-SPEC, and the window title is left at the end edge beside them", `76e37932` and `e1931d6c`: `theme::title_text` puts the window title at the start edge of the title bar (the right in Arabic and Hebrew) in the Portal window and in the properties editor window, with a bounds test and a capture; the caption buttons stay at the left, where gpui-component draws them, which is Deviations item 7 for the maintainer to confirm at the 05-18 checkpoint.
- **MH-6**, "Three behaviours of Task 2 are asserted more weakly than the plan states", `a7b40aa0`: the two English-fallback assertions ask the sentence rule directly instead of relying on a key that only English has, the live-switch test asserts that the toast on screen is not asked for again, and coverage B1, B2 and D1 say what no test reads (the flip of a chevron, the alignment of a drawn line, the text of a toast).

Second round: the checker of these fixes found two more minor points, in the commits for RP-2 and RP-5.

- **N-1**, "On macOS the window title is flush with the right window edge in Arabic and Hebrew (no padding)", `3013bd99`: `theme::title_bar` builds the `TitleBar` of the Portal window and of the properties editor window and gives it 12 px at its start edge in a right-to-left language (what gpui-component sets there itself on Windows and Linux, and leaves out on macOS, where it pads only the left) and nothing in a left-to-right one, so the 80 px of macOS are never replaced; the Arabic and Hebrew assertion of `rtl_title_bar_puts_the_title_at_the_start_edge` has a lower bound of 12 px, `theme_title_bar_is_inset_at_its_start_edge_in_rtl_and_sets_nothing_in_ltr` reads the padding the bar sets, and `docs/GPUI.md` limit 5 says that the macOS side is read, not run.
- **N-2**, "The Display Preferences test added for RP-5 does not test what its name says (minor, same class as MH-6)", `3034334d`: `row_detail(size, title)` returns both forms of a row's second line (`tooltip` with the plain title, `drawn` with the title in its own direction), the row and the row of a monitor that is not connected take their texts from it, and the test, now `display_row_detail_keeps_the_theme_title_plain_for_the_tooltip_and_in_its_own_direction_for_the_drawn_line`, asserts both forms and says that handing the two fields to the tooltip and to the line rests on the code.

Run after the fixes (Windows toolchain through WSL): `cargo fmt --all` (the check exits 0), `cargo clippy --workspace --all-targets -- -D warnings` (exit 0), `cargo test -p sucrose-portal` (492 passed, 0 failed, log `target/vlog/fix-portal.log`), and the three GPUI tests that are new or changed (`a_welcome_after_the_window_opened_mirrors_the_portal`, `rtl_title_bar_puts_the_title_at_the_start_edge`, `live_switch_relabels_library_and_chrome`) 20 times in a row, 20 of 20 passed. Seen failing before their fix: the footer scan (on the two editor footers), the card tooltip test and the sentence without a letter, the memory tooltip test, and the title bar test in Arabic (the title ended 746 px from the right edge). The late-Welcome test, the own-direction tests and the tests changed for MH-6 passed from their first run. One scratch run of the Arabic Portal for the title bar capture (item 7), then both processes were checked gone. Not run: `cargo test --workspace`, `cargo xtask ci`, any Linux or macOS build; the changes add no `cfg(target_os)` arm.

Not done, and why: no check was added to the 05-18 plan (a Hebrew title that ends in a number for R1, the glyph order of Arabic and Hebrew text), because a fix of this plan does not edit another plan; the row detail and the tooltip of Display Preferences are still lines put together from several texts without `i18n::composed_line` (the same class as CO-1, not a regression of this plan, left as the review allowed).

Run after the second round (Windows toolchain through WSL): `cargo fmt --all` (the check exits 0), `cargo clippy --workspace --all-targets -- -D warnings` (exit 0), `cargo test -p sucrose-portal` (493 passed, 0 failed, log `target/vlog/fix2-portal.log`), and `rtl_title_bar_puts_the_title_at_the_start_edge` 20 times in a row, 20 of 20 passed. Seen failing with the code changed for the check and then put back: the padding test with a bare `TitleBar::new()` (no padding in Arabic) and with the inset set in every direction (12 px at the left in English); the bounds test with the inset set to 4 px (the Arabic title ended 4 px from the right edge, so the padding set on the bar wins over the component's own); the row detail test with the two forms swapped and with `own_direction` taken out. On Windows the bounds test passes with and without the fix of N-1, because the component pads the start edge there itself: its lower bound can only fail on macOS, where it runs in CI and was not run here. Not run: `cargo test --workspace`, `cargo xtask ci`, any Linux or macOS build; the changes add no `cfg(target_os)` arm.

## Self-Check: PASSED

- FOUND: apps/sucrose-portal/src/theme.rs, banner.rs, library/card.rs, library/pagination.rs, dialogs/mod.rs, app/editor.rs, docs/GPUI.md
- FOUND commits: cc0339a2, 3e0e7339
