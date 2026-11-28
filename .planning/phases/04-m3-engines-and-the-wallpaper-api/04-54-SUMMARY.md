---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 54
subsystem: properties-editor
tags: [properties, editor, customize, display-preferences, docs, gpui, prop-01, prop-02, prop-03, prop-04, prop-05]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-48..04-53: the editor window and open_editor, the Customize icon on Web cards, EngineReportView, the editor controls and actions"
provides:
  - "library::card::{EngineChoices, customizable}: the D-19 Customize enable rule (re-exported from library)"
  - "the library cards draw the Customize icon only where the rule is true, kept current by the settings and the engine report"
  - "a Customize button on every monitor row and on the All screens row of Display Preferences, calling open_editor and leaving the dialog open"
  - "docs: the editor in FEATURES, the second-window lessons in GPUI, the editor and the audio session volume in ARCHITECTURE"
affects: [04-56, PROP-01, PROP-05]
requirements-completed: []
actuals:
  tokens: 21000
  tasks: 2
  commits: 3
plan_head_before: a03ae20c66d11b20b6302bf4d557a159eda3c647
plan_head_after: f42441dcd73feebe0f25c3689ccc85f591a82c0b
tech-stack:
  added: []
  patterns: ["a rule of the UI that depends on the service's report is a pure function of the settings' engine choices and the report (customizable), shared by the card grid and the dialog", "a dialog button opens another window straight from its click closure (the closure's window is the one that holds the dialog)"]
key-files:
  created: []
  modified:
    - apps/sucrose-portal/src/library/card.rs
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/dialogs/display.rs
    - apps/sucrose-portal/src/app.rs
    - docs/FEATURES.md
    - docs/GPUI.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "customizable takes an EngineChoices (the five engines the settings choose, Copy) instead of a whole PortalSettings: the library keeps only the settings it reads, and the dialog applies SettingChange values to the same small struct"
  - "A Video theme on libVLC or the built-in video player has no Customize: the VLC set is Round E and the built-in player has none"
patterns-established:
  - "ThemeBrief carries the wallpaper type so Display Preferences can apply the same rule as the cards"
status: complete
coverage:
  - id: D1
    description: "Customize appears on a card only for Web, Url and YouTube themes and for Gif or Video themes whose engine in effect is mpv, WebView2 or CEF; never on the built-in renderer or an Application theme (PROP-05 adjacency)"
    requirement: PROP-05
    verification:
      - kind: unit
        ref: "sucrose-portal library::card::tests customize_is_offered_for_every_web_url_and_youtube_theme_whatever_the_engine, customize_for_a_gif_or_video_theme_follows_the_engine_in_effect, customize_is_never_offered_for_an_application_theme, a_gif_configured_for_mpv_that_plays_on_the_built_in_renderer_has_no_customize_until_mpv_is_back, a_fallback_to_an_engine_with_a_set_keeps_customize_and_a_built_in_choice_that_falls_back_to_one_gets_it, the_engine_choices_follow_the_settings_the_service_applies"
        status: pass
    human_judgment: false
  - id: D2
    description: "Display Preferences has Customize on each monitor row and on All screens, enabled by the same rule, opening the editor for that theme and leaving the dialog open"
    requirement: PROP-01
    verification:
      - kind: unit
        ref: "sucrose-portal dialogs::display::tests display_customize_opens_the_editor_for_the_theme_of_the_monitor_and_leaves_the_dialog_open, display_customize_is_disabled_without_a_wallpaper_and_for_a_theme_without_properties, display_customize_follows_the_engine_in_effect_and_the_all_screens_row_has_one, display_customize_follows_an_engine_setting_the_service_applies"
        status: pass
    human_judgment: false
  - id: D3
    description: "The docs record the editor, its entry points, the enable rule and every behavior that differs from the legacy editor"
    verification: []
    human_judgment: true
    rationale: "Prose accuracy against the code was checked by hand (Delete File with one file left, the color palette, the file picker filter); a reader judges completeness"
  - id: D4
    description: "How the Customize icon and the dialog buttons look and behave under a real pointer"
    verification: []
    human_judgment: true
    rationale: "The icon shows only on hover, no input is synthesized and capture.ps1 captures only a process's first window; the maintainer's eye check is 04-56"
duration: 11min
completed: 2026-11-28
---

# Phase 4 Plan 54: Customize entry points and the editor docs Summary

**Customize now follows the D-19 rule (Web, Url, YouTube, and Gif or Video on mpv, WebView2 or CEF, by the engine in effect) on library cards and on every Display Preferences row, and FEATURES, GPUI and ARCHITECTURE describe the editor as built.**

## Performance

- **Duration:** 11 min
- **Started:** 2026-11-28T21:40:20Z
- **Completed:** 2026-11-28T21:51:30Z
- **Tasks:** 2
- **Files modified:** 7

## Accomplishments

- **Tracer (Task 1):** `customizable(kind, &EngineChoices, Option<&EngineReportView>)` is a pure function: Web, Url and YouTube are always true, Gif and Video are true when the engine in effect (the service's running fallback for the type, else the configured engine) is mpv, WebView2 or CEF, Application is false. The card grid passes the result into `CardData.customize`; `LibrarySettings` carries the engine choices so a setting change redraws the icons. Display Preferences keeps the same choices (Welcome, `on_setting`) and the engine report (`set_engines`, fed from `PortalEvent::Engines`), and each monitor row and the All screens row has a Customize button that calls `editor::open_editor` and leaves the dialog open. RED was committed first (four failing tests against a stub that returned false), then GREEN.
- **Docs (Task 2):** FEATURES has a new row for the editor window, its entry points, the enable rule and the changed behaviors; the library card row and the Display Preferences row mention Customize; GPUI.md has the second-window, placement, closing, popover, debounce and dialog lessons of 04-48, 04-52, 04-53 and 04-54; ARCHITECTURE.md says the editor is a window of the Portal process, `service/properties.rs` is the single writer of the working copies and the platform layer owns the audio session volume.

## Task Commits

1. **Task 1 RED: failing tests for the enable rule** - `83b582b1` (test)
2. **Task 1 GREEN: Customize follows the rule and opens from Display Preferences** - `1107fb8f` (feat)
3. **Task 2: the editor in FEATURES, GPUI and ARCHITECTURE** - `f42441dc` (docs)

**Plan metadata:** the commit of this SUMMARY with STATE.md and ROADMAP.md.

## Files Created/Modified

- `apps/sucrose-portal/src/library/card.rs` - `EngineChoices`, `customizable` and their tests
- `apps/sucrose-portal/src/library/mod.rs` - the gated icon, `LibrarySettings.engines`, `ThemeBrief.kind`
- `apps/sucrose-portal/src/dialogs/display.rs` - the Customize buttons, `can_customize`, `set_choices`, `set_engines` and four GPUI tests
- `apps/sucrose-portal/src/app.rs` - the engine report reaches Display Preferences
- `docs/FEATURES.md`, `docs/GPUI.md`, `docs/ARCHITECTURE.md`

## Decisions Made

See key-decisions. Differences from the legacy editor now recorded in FEATURES (each checked in the code): the color picker is a fixed 48-color palette plus a hex input with no free wheel and no Eye Dropper (recorded by 04-52, kept in the controls row and the new row); the native file picker shows every file and the service refuses a file the filter does not accept (recorded by 04-53, present in the restore row); Delete File is enabled whenever a file is selected, also with one file left, where the legacy editor needed more than one file (new in this plan, checked against `FileDropDown.xaml.cs`); Web themes without their own file and Url themes now offer Customize for the Sucrose volume set (new).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] customizable takes EngineChoices, not PortalSettings**
- **Found during:** Task 1
- **Issue:** The plan's signature takes `&PortalSettings`, but the library view only keeps a `LibrarySettings` extract and the dialog receives engine changes one `SettingChange` at a time; `PortalSettings` has no Default to build in tests.
- **Fix:** a small `Copy` struct `EngineChoices` (from_portal, apply) is what the rule reads.
- **Files modified:** card.rs, mod.rs, display.rs
- **Commit:** 1107fb8f

**Total deviations:** 1 (a signature detail). **Impact on plan:** none on behavior; `grep 'fn customizable'` and `open_editor` criteria hold.

## Issues Encountered

- `cargo xtask ci` failed once on two known flaky WebView2 portal tests (`a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once`, `switching_web_themes_on_webview2_closes_each_renderer_cleanly`) and passed (exit 0) on the rerun.
- The card icon still appears on card hover and on the icon's own keyboard focus (04-48), not on the focus of the card itself; a card-level focus-within would need the window in `render_card`. Left for the 04-56 eye check to judge.
- Line endings: `cargo fmt` touched only LF files here; no CRLF file needed restoring. The three docs were edited byte-wise with Python and keep CRLF (FEATURES keeps its missing final newline; GPUI.md also has none, checked before and after).
- No visual check: the icon needs a hover and capture.ps1 does not capture the editor; 04-56 is the eye check.

## Known Stubs

None.

## Threat Flags

None. T-04-120 holds: a wrongly drawn icon opens the editor's empty state through the service's NoProperties answer; the Portal only decides whether to draw Customize.

## Next Phase Readiness

- 04-55 and 04-56 can open the editor from a card and from Display Preferences; PROP-01..05 are left for 04-56 to mark.

## Self-Check: PASSED

- `fn customizable` in card.rs: 1; `open_editor` in display.rs: 1; `second window` in GPUI.md: 3; `service/properties.rs` in ARCHITECTURE.md: 1; `Sucrose.Property` in FEATURES.md: 2.
- Commits found as ancestors of HEAD: 83b582b1, 1107fb8f, f42441dc.
- `cargo xtask ci` exit 0 on the second run; no Rust Sucrose process left (`tasklist.exe`).

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-28*
