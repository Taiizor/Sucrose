---
phase: 05-m4-product-features
plan: 36
subsystem: ui
tags: [gpui, tooltip, source-scan, i18n, gap-closure]

requires:
  - phase: 05-m4-product-features
    provides: "05-34 tooltip helpers (text_tip, text_tooltip, own_direction_tip, own_direction_tooltip, TOOLTIP_MAX_WIDTH); 05-35 call sites moved to them"
provides:
  - "theme::tests::no_text_tooltip_outside_theme_text_tip: a source scan that fails on a text tooltip built in place"
  - "// tooltip: <key> markers on the 13 component tooltips that keep gpui-component's own tooltip"
  - "theme::tests::component_tooltip_labels_fit_in_260_px_in_every_language (Windows): the marked labels measured in the 25 languages"
  - "docs/GPUI.md and docs/FEATURES.md: the guard, the component rule, the G-05-4 note (closed as legacy behaviour)"
affects: [05-37]

actuals:
  tokens: 20000
  tasks: 3
  commits: 3
plan_head_before: a2e3964a554b38b38c23bc24621a12df76f715dc
plan_head_after: 4729ed98f0043c318cde476f8da262fb2b971595

tech-stack:
  added: []
  patterns:
    - "Source scan with a marker comment (like no_directional_icon_outside_flip_icon)"

key-files:
  created: []
  modified:
    - apps/sucrose-portal/src/theme.rs
    - apps/sucrose-portal/src/header.rs
    - apps/sucrose-portal/src/app/editor.rs
    - apps/sucrose-portal/src/app/editor/controls.rs
    - apps/sucrose-portal/src/settings/general.rs
    - apps/sucrose-portal/src/settings/arguments.rs
    - apps/sucrose-portal/src/store/card.rs
    - docs/GPUI.md
    - docs/FEATURES.md

key-decisions:
  - "The editor's Restore Default button moved to a wrapper element with text_tooltip because its Ukrainian label measured 263 px (box with padding), so the marker count is 13, not 14"
  - "G-05-4 closed by a docs note only; the CJK truncation is unchanged (maintainer decision 2026-12-08)"

patterns-established:
  - "A component's own tooltip with a short translated label needs a '// tooltip: <key>' marker; the width test measures it in all 25 languages"

requirements-completed: []

coverage:
  - id: D1
    description: "A text tooltip built in place (Tooltip used or imported outside theme.rs, or .tooltip(arg) without a helper or marker) fails a test"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/theme.rs#tooltip_scan_flags_plain_tooltips_and_reads_the_markers"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/theme.rs#no_text_tooltip_outside_theme_text_tip"
        status: pass
    human_judgment: false
  - id: D2
    description: "Component tooltip labels fit in 260 px in the 25 languages (GPUI Windows text system, native tooltip path)"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/theme.rs#component_tooltip_labels_fit_in_260_px_in_every_language"
        status: pass
    human_judgment: true
    rationale: "The managed overlay gpui-component uses for these components places the same Tooltip view but no test opens it; the maintainer check of 05-37 sees it on screen"
  - id: D3
    description: "docs/GPUI.md and docs/FEATURES.md name the guard, the marker rule and the G-05-4 note with the measured numbers"
    verification:
      - kind: other
        ref: "grep of the five plan patterns in docs plus cargo xtask ci"
        status: pass
    human_judgment: false

duration: 10 min
completed: 2026-12-08
status: complete
---

# Phase 05 Plan 36: Tooltip guard scan, component label measurement and the G-05-4 note Summary

**A source scan keeps every Portal text tooltip on the 05-34 helpers, the 13 allowed component tooltips are marked and measured in 25 languages, and G-05-4 (CJK ellipsis) is closed as legacy behaviour by a docs note.**

## Performance

- **Duration:** 10 min
- **Started:** 2026-12-08T16:56:00Z
- **Completed:** 2026-12-08T17:06:00Z
- **Tasks:** 3
- **Files modified:** 9

## Accomplishments
- `theme::tests::no_text_tooltip_outside_theme_text_tip` fails on gpui-component's `Tooltip` used or imported outside theme.rs and on a `.tooltip(` with an argument that builds through none of `text_tooltip(`, `text_tip(`, `own_direction_tooltip(`, `own_direction_tip(` and has no marker. It was run red first: before the markers it named exactly the 14 component call sites and nothing else, so no other plain tooltip existed on HEAD.
- Markers `// tooltip: <key>` (trailing on the `.tooltip(` line) name the label keys: 13 marker lines, 13 distinct keys (the theme toggle line carries two; the store card More shares `Portal.MainWindow.MenuOtherOptionsTip` with the header).
- `component_tooltip_labels_fit_in_260_px_in_every_language` measured 13 keys x 25 languages = 325 boxes of the tooltip gpui-component builds (no width) on GPUI's Windows text system: all within 260 px except one.
- docs/GPUI.md: scan, marker rule and measurement named in the helper bullet and in "Tests that guard it"; a G-05-4 bullet with the measured free space (zh 10.21, ko 8.59 and 5.77, ja 5.56 and 0.02, en 3.03 px at the 247 px box; sweep means en 3.4-3.8, zh 6.0, ja 4.9-5.4, ko 6.6-6.7 px), the legacy CharacterEllipsis reference and the maintainer decision. docs/FEATURES.md: Tooltips row (stays 🟨 until 05-37) and Store row.

## Task Commits

1. **Task 1: the tooltip scan and the markers (tracer)** - `c4fd760e` (feat)
2. **Task 2: component labels measured in 25 languages** - `801f2a2d` (feat)
3. **Task 3: docs** - `4729ed98` (docs)

**Plan metadata:** the SUMMARY/STATE/ROADMAP commit follows this file.

## Files Created/Modified
- `apps/sucrose-portal/src/theme.rs` - scan functions, self-test, scan test, width test, `component_tooltip_keys`
- `header.rs`, `app/editor.rs`, `app/editor/controls.rs`, `settings/general.rs`, `settings/arguments.rs`, `store/card.rs` - marker comments; editor.rs also the Restore wrapper
- `docs/GPUI.md`, `docs/FEATURES.md` - guard, rule, G-05-4

## Names later plans rely on
- Tests (theme::tests): `tooltip_scan_flags_plain_tooltips_and_reads_the_markers`, `no_text_tooltip_outside_theme_text_tip`, `component_tooltip_labels_fit_in_260_px_in_every_language` (Windows only). 05-37 runs the last two by name.
- Private test helpers: `plain_tooltip_lines`, `tooltip_marker_keys`, `component_tooltip_keys`, `marker_keys_of`, `tooltip_argument`, `code_of`, consts `TOOLTIP_HELPERS`, `TOOLTIP_MARKER`.
- New element id `property-restore-tip` (wrapper div around the Restore Default button, editor.rs); the button keeps `property-restore`.
- Marker grammar: `// tooltip: <key> [<key> ...]` at the end of the `.tooltip(` line or alone on the line above.

## Decisions Made
- A box is measured with its padding and border, so the 260 px limit applies to the box (the same box `max_w(260)` limits for the helpers).
- `settings/row.rs` select-value tooltip (the closure noting `select-tooltip` and calling `text_tip(..).build`) passes the scan unmarked: its argument contains `text_tip(`, which is a helper call.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Ukrainian Restore Default label did not fit 260 px**
- **Found during:** Task 2 (width measurement)
- **Issue:** `uk Property.RestoreTip` measured 263 px as a component tooltip with no width, so it would have been one line wider than the 260 px rule.
- **Fix:** As the plan prescribes: the editor's Restore Default button moved to a wrapper div with its own id and `text_tooltip` (the 05-34 checkbox shape); its marker was removed; the key-count assertions of the scan test and the width test were lowered from 14 to 13 (marker lines 13).
- **Files modified:** apps/sucrose-portal/src/app/editor.rs, apps/sucrose-portal/src/theme.rs
- **Verification:** the three tooltip tests pass; the 67 editor tests pass; clippy clean.
- **Committed in:** 801f2a2d

---

**Total deviations:** 1 auto-fixed (1 bug, plan-anticipated). **Impact:** the plan's "14 marker lines / 14 keys" is 13 / 13 in the final tree.

## Issues Encountered
- A first compile error (`Language::locale` is a method) was fixed in the same task. The Read hook flagged a "token in query" pattern in theme.rs: it is the existing URL string of a 05-34 test, not an injection.

## What was run and what was only read
- Run: `cargo test -p sucrose-portal tooltip` (3 new tests ok, 21 passed), `cargo test -p sucrose-portal editor` (67 passed), `cargo clippy -p sucrose-portal --all-targets -- -D warnings`, `cargo fmt --all`, `cargo xtask ci` (exit 0; 3399 passed, 0 failed across its test run). The width test ran on the real Windows text system in a test window of the test platform; no visible window, no input synthesis, no file written outside target/vlog.
- Only read: gpui-component 0.13.0 `tooltip.rs` (ComponentTooltip::apply builds `Tooltip::new(text)` with no width). The managed overlay (hover delay, placement) was not opened by any test; D2 is marked human_judgment for the 05-37 check.
- Not run: Linux/macOS builds (no new cfg arm; the new tests and helpers are used on every target, the width test is Windows-only like its 05-34 siblings and uses only imports inside it).

## Known Stubs
None.

## Threat Flags
None. T-05-77 is mitigated: a tooltip not built through the helpers, or a component tooltip without a marker, fails `no_text_tooltip_outside_theme_text_tip`. No crate or Cargo file changed (T-05-SC).

## Next Phase Readiness
05-37 (maintainer check) can run `component_tooltip_labels_fit_in_260_px_in_every_language` and `no_text_tooltip_outside_theme_text_tip` by name. UI-06 stays Pending for 05-37 to mark.

## Self-Check: PASSED
- Files exist: theme.rs, docs/GPUI.md, docs/FEATURES.md (modified); commits c4fd760e, 801f2a2d, 4729ed98 are in HEAD.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-08*
