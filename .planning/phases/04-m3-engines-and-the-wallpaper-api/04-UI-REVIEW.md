# Phase 04 — UI Review

**Audited:** 2026-12-01
**Baseline:** 04-UI-SPEC.md (approved 2026-11-26) with 03-UI-SPEC.md still in force
**Screenshots:** not captured (native GPUI app, no dev server or URL; the maintainer runs GUI checks offline)
**Interaction captures:** off (workflow.ui_interaction_capture is false)

---

## Pillar Scores

| Pillar | Score | Key Finding |
|--------|-------|-------------|
| 1. Copywriting | 3/4 | Contract copy is present verbatim in sucrose.en.yml; no generic labels found in src. English only, as the spec allows until UI-06. |
| 2. Visuals | 3/4 | Structure follows the contract (Display Preferences canvas, card badges, Customize icon, editor window). No screenshot evidence to confirm focal points or hierarchy. |
| 3. Color | 3/4 | No hard-coded hex or rgb in UI code outside theme.rs and tests; tokens route through theme.rs. 60/30/10 split and accent usage are not verifiable from code. |
| 4. Typography | 3/4 | Sizes come from text_xs (12), text_sm (14), and text_size px 12, 16, 24. Two weights (SEMIBOLD, default). Stays inside the 4-size, 2-weight scale. |
| 5. Spacing | 3/4 | Fixed component sizes (editor 312, 48, 40, 56; install bar 8) fall under the spec's listed exceptions or are multiples of 4. Not all sizes checked against the token list. |
| 6. Experience Design | 2/4 | Loading, delete-confirm, Stop Download and Live/status states exist. Sound group and performance rule banner are not visibly wired in performance.rs; tooltip coverage is thin. |

**Overall: 17/24**

---

## Top 3 Priority Fixes

1. **Performance page Sound group and rule banner not confirmed wired** — the user cannot see playback-rule state or sound controls on the Performance page, which the spec lists as a Phase 4 slice-6 surface — Confirm that performance.rs renders the Sound group (currently only `sound: SoundView::default()` at line 862 is found) and the `Portal.PerformanceSettingPage.Banner` banner; add them or record them as deferred in the spec. Verify with a unit test on the view model.
2. **Tooltip coverage on icon-only controls is thin** — the spec requires tooltips on the Customize overlay, Placement radios and the disabled-with-reason selects; only 1 tooltip in dialogs/display.rs and 3 in app/editor.rs were found — Add tooltips for each icon-only or disabled-with-reason control listed in the Interaction Contract.
3. **No visual evidence of the new surfaces** — Color, Visuals and Spacing scores rest on code reading alone — The maintainer should run the release build without focus, capture Display Preferences, the install dialog and the editor window with PrintWindow, and record the captures next to this review.

---

## Detailed Findings

### Pillar 1: Copywriting (3/4)
- Contract strings found in apps/sucrose-portal/locales/sucrose.en.yml and used in src: "Separate Wallpaper per Screen", "Expand Across Screens", "Duplicate Same Wallpaper", "Remove Wallpaper", "Restore Default", "Refresh Interface", "Delete Copy", "Live", "Not running", "Download and Install", "Restart now", "Apply Color", "Stop Download", "Don't Install", "All screens", "couldn't be moved".
- Engine hints match the spec verbatim (Engine.Hint.RuntimeMissing, Hint.VcMissing, Hint.FilesMissing).
- Gap: the spec's "Not running" status line is present, but the Engine.Hint.RuntimeOutdated copy relies on %{found}/%{needed} placeholders that must be filled by the service; a missing value would render the placeholder raw. Not verified.
- Generic-label grep (Submit, OK, Cancel, Save, Click here, went wrong) returned no hits in src.
- Deviation accepted: strings are English only (spec: UI-06 Phase 5). Project rule ui.md asks that keys stay compatible with the 25 languages; this is recorded, not scored down.

### Pillar 2: Visuals (3/4)
- Structure matches the contract: Placement Mode card with three radios and Applying indicator, Monitor rows with empty caption, install dialog, editor window with Skeleton state and Live status.
- Card accessibility: aria_label and aria_description (card.rs:478, 486, 599, 641) and tab_stop on card actions (card.rs:597).
- Not verifiable: focal point of the Display Preferences dialog, icon-only buttons (Customize overlay 32x32 with 28 px circle) without a screenshot.

### Pillar 3: Color (3/4)
- Grep for `#[0-9a-fA-F]{6}` and rgb()/hsla() in apps/sucrose-portal/src: only theme.rs (token definitions and tests), an editor color picker (editor/controls.rs:211, 222, parse_color), and a theme.rs icon helper. No hard-coded UI colors.
- Warning pair (light #FBF3D6 / #C99401, dark #3A310E / #7B6508) is asserted in theme.rs tests, so the warning role is implemented.
- Not verified: 60/30/10 distribution and the accent-usage list (selected monitor outline, radio dot, primary buttons).

### Pillar 4: Typography (3/4)
- Sizes used: text_xs, text_sm (install.rs, editor.rs, tray_hint.rs), text_size(px 12/16/24) (card.rs, display.rs, grid.rs, editor.rs, settings/mod.rs). Matches the four-size scale.
- Weights: FontWeight::SEMIBOLD in card.rs, editor.rs, controls.rs; no other weight variants found.

### Pillar 5: Spacing (3/4)
- Arbitrary px values are component sizes listed as exceptions in the spec (Slider w 312, readout w 48, row h 40, banner h 56, install progress h 8, divider 1x20, Skeleton radius 6).
- Corner radius 6 in editor Skeleton (px(6.)) differs from the spec's 8 px corner radius token; minor inconsistency to confirm.

### Pillar 6: Experience Design (2/4)
- Present: Skeleton while a document loads (editor.rs:372), Delete Copy confirmation with Keep and Confirm (editor.rs:412-445), Live status (editor.rs:716-723), Stop Download (install.rs:68), CancelInstall on close (install.rs:271), tray/dialog empty and loading states in display.rs.
- Gap 1: performance.rs has no visible Sound group rendering and no banner call (only `sound: SoundView::default()` at line 862). Spec slice 6 requires both.
- Gap 2: tooltip coverage (1 in display.rs, 3 in editor.rs, 0 in wallpaper.rs) is below the spec's tooltip requirement for disabled-with-reason selects and icon-only buttons.
- Gap 3: no evidence of the 50 ms slider throttle, 300 ms debounce or the Restore Default confirmation-free path in the UI layer; these are service-side and not confirmed from the view code.

---

## Files Audited
- .planning/phases/04-m3-engines-and-the-wallpaper-api/04-UI-SPEC.md (sections: Spacing, Typography, Color, Copywriting, Interaction Contract)
- apps/sucrose-portal/locales/sucrose.en.yml
- apps/sucrose-portal/src/theme.rs, dialogs/display.rs, dialogs/install.rs, app/editor.rs, app/editor/controls.rs, library/card.rs, library/grid.rs, settings/performance.rs, settings/wallpaper.rs, settings/mod.rs
- Plans and SUMMARYs listed in the audit brief were scoped by file list; SUMMARY claims were not re-verified line by line.

Registry audit: not applicable (components.json not present).
