---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 52
subsystem: properties-editor
tags: [properties, editor, controls, localization, culture, validation, gpui, rust-i18n, prop-01, prop-03]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-48: PropertiesEditor, ChangeProperty, PropertiesHost, PropertiesView.culture; 04-49..04-51: the property kinds and working copies"
provides:
  - "sucrose_core::properties::localized_text (D-21: the culture's table without regard to case, then the first table, then the control's own text)"
  - "apps/sucrose-portal/src/app/editor/controls.rs: the ten control views, the 300 ms text cadence, the colorpicker popover, escape_action, commit_number, parse_color, palette"
  - "service type checks in PropertiesHost::change: text at most 4096 characters, colorpicker #RRGGBB or #AARRGGBB, numberbox rounded to its places, filedropdown value one of its listed files, a button press passed on without a write; the served document lists each filedropdown's files"
  - "xtask localize reads Locales/Property as a second root (Property.* prefix); REPLACED_KEYS Property.ColorPicker.Cancel, Property.ColorPicker.Confirm, Property.Type.NotSupport"
  - "fixture crates/sucrose-core/tests/fixtures/properties/all-controls.json; icons Eye, EyeOff, Pipette, RefreshCw, RotateCcw, Trash registered"
affects: [04-53, 04-54, 04-56, PROP-01, PROP-03]
requirements-completed: []
actuals:
  tokens: 25750
  tasks: 3
  commits: 5
plan_head_before: 77ac29a99818c9b06fd508e2555758359e113598
plan_head_after: fc85fd0c48e08a821be89f12b0354fdf236fadff
tech-stack:
  added: []
  patterns: ["a text field's 300 ms is a spawned timer task held in the field: a new key replaces (cancels) it, Enter and Blur commit at once, and the commit compares with the stored value so the same text is never sent twice", "pure helpers (commit_number, parse_color, escape_action) next to the GPUI views, so the rules are unit tests and the views only call them", "the service serves run-time data (the file lists) in the document it sends and never writes it to the working copy"]
key-files:
  created:
    - apps/sucrose-portal/src/app/editor/controls.rs
    - crates/sucrose-core/tests/fixtures/properties/all-controls.json
  modified:
    - apps/sucrose-portal/src/app/editor.rs
    - apps/sucrose-portal/src/assets.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/legacy.en.yml
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose/src/service/properties.rs
    - crates/sucrose-core/src/properties.rs
    - crates/sucrose-core/tests/properties.rs
    - xtask/src/localize.rs
    - docs/FEATURES.md
key-decisions:
  - "localized_text follows the legacy Localization.Convert exactly: a key the chosen culture lacks is looked up in the first table before the control's own text is used (the plan's wording 'falls back to the control's own text' holds when no table has it)"
  - "The service lists a filedropdown's files when it serves the document; the editor does no file I/O and the working copy never holds the list"
  - "A button press is accepted by the service (the page gets the key) and writes nothing"
  - "The colorpicker popover is a fixed palette plus the hex input with Discard Color and Apply Color; the color sent is always #AARRGGBB"
status: complete
coverage:
  - id: D1
    description: "A Turkish text and a dropdown choice of the all-controls fixture reach the service as whole controls with the letters byte-exact (PROP-01, PROP-03)"
    requirement: PROP-03
    verification:
      - kind: unit
        ref: "sucrose-core tests/properties.rs the_all_controls_fixture_..., turkish_letters_and_an_emoji_reach_the_page_call_byte_exact, a_text_comes_from_the_culture_then_the_first_culture_then_the_control_itself, a_file_with_en_and_de_shows_the_first_culture_for_tr"
        status: pass
      - kind: unit
        ref: "sucrose-portal editor::tests a_label_comes_from_the_culture_table_and_falls_back_to_the_first_table, a_dropdown_choice_sends_one_whole_control_with_the_turkish_items_byte_exact"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs a_property_change_reaches_the_running_web_wallpaper (ignored test run for this plan: ok in 4.0 s)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The service checks every change against its type before it writes or forwards it (T-04-114)"
    requirement: PROP-01
    verification:
      - kind: unit
        ref: "sucrose service::properties::tests (text limit, colorpicker hex, numberbox places and bounds, dropdown and checkbox kinds, filedropdown membership, button press, served file lists)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The live apply cadence: text, number and password fields send 300 ms after the last key or on Enter; a numberbox clamps, shows its places and reverts when emptied; the passwordbox starts masked each time; Apply Color sends one change and Discard Color none"
    requirement: PROP-01
    verification:
      - kind: unit
        ref: "sucrose-portal editor::tests a_text_field_sends_once_300_ms_after_the_last_key_and_at_once_on_enter (fake clock), a_numberbox_commits_inside_its_bounds_..., a_passwordbox_starts_masked_every_time_..., the_colorpicker_applies_a_color_only_with_apply_color, escape_closes_a_popup_first_..."
        status: pass
    human_judgment: false
  - id: D4
    description: "How the ten controls look in the editor window (spacing, wrapping, the popover) matches the UI contract"
    requirement: PROP-01
    verification: []
    human_judgment: true
    rationale: "UI Considerations E7 visual backstop: capture.ps1 captures only a process's first window, so the editor cannot be captured automatically; the maintainer's eye compares the all-controls fixture theme in 04-56"
  - id: D5
    description: "Editor strings come from the legacy Property.* keys and the new keys, each defined once"
    requirement: PROP-03
    verification:
      - kind: unit
        ref: "xtask localize tests (the Property root, the replaced keys); cargo xtask localize --lang EN --check; sucrose-portal i18n tests (every required key resolves, no key in both files, every new key required)"
        status: pass
    human_judgment: false
duration: 26min
completed: 2026-11-28
---

# Phase 4 Plan 52: The ten editor controls and the texts in the user's language Summary

**The properties editor now draws and drives all ten legacy control types with the theme's own texts for the migrated culture (TR first, then the file's first culture), and the service refuses any value that does not fit its control's type before it writes or forwards it.**

## Performance

- **Duration:** 26 min
- **Tasks:** 3 (plan task 3 was done before task 2, see Deviations)
- **Files modified:** 12 (2 new)
- **Commits:** 5 (a RED test commit, three feature commits, one docs commit)

## Accomplishments

- **Tracer (Task 1):** `localized_text` in the core, the all-controls fixture (ten types, an unknown `knob`, EN and TR texts with İ, ı, ş, ğ and an emoji), the service checks for every type, and the editor's label, button, checkbox and dropdown. A dropdown choice sends exactly one whole control whose Turkish items stay byte-exact; 04-48's ignored integration test still passes.
- **Controls (Task 2):** textbox, numberbox (min and max, its decimal places, an empty field reverts), passwordbox (masked, Eye and EyeOff, masked again every time the window shows a theme, the text never reaches a log line), filedropdown (a select of the listed files at width minus 72 px, `desc` muted under the label, the add and delete buttons drawn and disabled), colorpicker (24 px swatch, hex input for #AARRGGBB and #RRGGBB, a palette popover with Discard Color and Apply Color). Text, number and password fields send 300 ms after the last key (a new key cancels the wait), on Enter and when the field loses focus; Escape closes an open popup first, then the window when no field has the focus.
- **Strings (Task 3):** `cargo xtask localize` reads `Locales/Property` as a second root (481 keys), the color buttons read Discard Color and Apply Color, the unsupported-control line keeps its `%{type}` placeholder, and the new keys (password reveal labels, Delete Copy and file delete confirmations, Volume and its help) are defined once.

## Task Commits

1. **RED:** `d64d3f0e` (test) the culture rules, the fixture and the service checks fail first
2. **Task 1:** `78ddb7c1` (feat) the theme's texts in the user's language and the service type checks
3. **Task 3:** `0059b3fb` (feat) the legacy Property strings and the editor's own keys
4. **Task 2:** `0951b4b1` (feat) the remaining controls and the live apply cadence
5. **Docs:** `fc85fd0c` (docs) FEATURES rows for the controls and the culture texts

**Plan metadata:** the commit of this SUMMARY with STATE.md, ROADMAP.md and REQUIREMENTS.md.

## Files Created/Modified

- `apps/sucrose-portal/src/app/editor/controls.rs` - the ten views, the cadence, the popover, the pure helpers
- `apps/sucrose-portal/src/app/editor.rs` - the fields state, Escape, the label rows, 14 new tests
- `apps/sucrose/src/service/properties.rs` - the type checks, the served file lists, 7 new tests
- `crates/sucrose-core/src/properties.rs`, `tests/properties.rs`, `tests/fixtures/properties/all-controls.json` - `localized_text` and its tests
- `xtask/src/localize.rs`, `apps/sucrose-portal/locales/*.yml`, `src/i18n.rs`, `src/assets.rs` - the strings and icons
- `docs/FEATURES.md` - the Controls and Per-language texts rows (status left open until 04-56)

## Decisions Made

See `key-decisions`. None reopens an Accepted entry of docs/DECISIONS.md.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Task 3 (strings) was done before Task 2**
- **Found during:** starting Task 2
- **Issue:** the controls' tooltips and labels use legacy `Property.*` keys and the i18n test fails for a required key that resolves nowhere, so Task 2 could not be committed green before Task 3.
- **Fix:** commit order is RED, Task 1, Task 3, Task 2; the contents of each task are as planned.
- **Commits:** 0059b3fb, 0951b4b1

**2. [Rule 2 - Missing critical] The service accepts a button press**
- **Found during:** Task 1
- **Issue:** 04-48's `merged` refused every Button change as NotEditable, so "a click sends the key" could never reach the page.
- **Fix:** a Button change returns the stored control for the renderers and writes nothing (a different incoming type is still refused).
- **Files modified:** apps/sucrose/src/service/properties.rs
- **Committed in:** 78ddb7c1

**3. [Rule 2 - Missing critical] The served document carries the filedropdown file lists**
- **Found during:** Task 2
- **Issue:** the editor must not do file I/O and nothing else gave it the files of a theme folder (the file list is run-time data, absent in the file).
- **Fix:** `PropertiesHost::open` lists each filedropdown's files (`js::filedropdown_files`) into the copy it serves; the working copy never holds them (test).
- **Committed in:** 0951b4b1

**4. [Interpretation] The culture fallback follows the legacy code**
- The plan's edge says a key missing from the chosen culture falls back to the control's own text. The legacy `Localization.Convert` (and D-21 "as in the legacy app") looks the key up in the first table next, and 04-48's test pinned that. Kept: the control's own text is used when no table has the key. Tests cover both.

**5. [Rule 3 - Blocking] Trash, not Trash2**
- This Lucide set has no `Trash2`; the delete icon is `Trash` (registered in assets.rs). UI-SPEC names Trash2 for the header and file buttons; 04-53 should use `Trash` too.

**6. [Interpretation] The colorpicker popover**
- gpui-component's own ColorPicker popover has no Discard and Apply buttons and its palette code is private, so the popover is built here: a fixed palette (48 colors) plus the hex input. There is no free color wheel; recorded in FEATURES as a changed behavior. The Eye Dropper is not drawn (no capability), as the plan says.

---

**Total deviations:** 6 (2 missing critical, 2 blocking, 2 interpretations). **Impact on plan:** none on the architecture; all the plan's truths hold except the free color wheel of UI-SPEC's "color picker", which the maintainer's eye in 04-56 can accept or ask for.

## Issues Encountered

- A first run of the ignored integration test failed with "no properties document arrived" when it ran right after a build in the same command; the rerun passed (4.0 s). `cargo xtask ci` failed once on the known-flaky `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` and on `switching_web_themes_on_webview2_closes_each_renderer_cleanly`; both passed on a rerun and `cargo test --workspace --no-fail-fast` then passed in full.
- Line endings: `xtask/src/localize.rs` was `w/crlf` and restored to CRLF after `cargo fmt`; `docs/FEATURES.md` kept CRLF and its missing final newline; every other file touched is `w/lf` and was left LF (the new files are LF).
- No passwordbox value appears in a log line, a test name or this SUMMARY; the tests use the fixture's `hunter2` only inside the test process.

## Known Stubs

- `apps/sucrose-portal/src/app/editor/controls.rs`, `render_field` (filedropdown): the FolderOpen and Trash buttons are drawn and disabled. Intentional: their actions are plan 04-53's.

## Threat Flags

None beyond the plan's register: T-04-114 (the service checks each value by type), T-04-115 (masked by default, reveal reset on open, never logged) and T-04-116 (texts are plain text) are implemented.

## Lessons for docs/GPUI.md (04-54 owns that file)

- `InputState::step(..)`, `.min` and `.max` make `NumberInput` step inside the input and emit `InputEvent::Change`; without them it emits `NumberInputEvent::Step` and changes nothing.
- A `Popover::content` closure is stateless and rebuilt on every render of its owner: hold the open flag and the draft in the owner and rebuild the Popover each frame (`.open(flag).on_open_change(..)`).
- A debounce is a `cx.spawn_in` task kept in the field: replacing it cancels the earlier timer; in tests `window.executor().advance_clock(..)` plus `run_until_parked()` runs it, and `InputState::set_value` emits no `Change`, so a test calls the editor's own handler.
- `Button::disabled` needs the `Disableable` trait in scope; this Lucide set has `Trash`, not `Trash2`.

## Next Phase Readiness

- 04-53 can wire the header buttons and the file add and delete actions to the drawn controls; 04-56's eye check opens the all-controls fixture (made into a Web theme by 04-53).

## Self-Check: PASSED

- Files found: controls.rs, all-controls.json (`passwordbox` in it: 1), `pub fn localized_text` in properties.rs (1), `EyeOff` in assets.rs (1), `Apply Color` in sucrose.en.yml (1), `Property.WindowTitle` in legacy.en.yml (1) and in sucrose.en.yml (0).
- Commits found as ancestors of HEAD: d64d3f0e, 78ddb7c1, 0059b3fb, 0951b4b1, fc85fd0c.
- `cargo xtask ci` ran (fmt and clippy passed; the two known flaky WebView2 tests passed on rerun); `cargo test --workspace --no-fail-fast` passed in full; `cargo xtask localize --lang EN --check` is current; no Rust Sucrose process is left (`tasklist.exe`).

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-28*
