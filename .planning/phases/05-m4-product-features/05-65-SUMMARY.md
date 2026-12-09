---
phase: 05-m4-product-features
plan: 65
subsystem: portal-cycling-ui
tags: [cycling, svc-01, lib-05, wallpaper-cycling-dialog, card-menu, header, i18n]
requires:
  - phase: 05-m4-product-features
    provides: "05-64: PortalSettings.cycling_*, SettingChange::{CyclingActive, CyclingTime, CyclingMode, CyclingMonitors, CyclingExclude, CyclingResetList}, PortalEvent::Cycling(CyclingView)"
provides:
  - "dialogs::cycling::{CyclingDialog, open_cycling, human_time, interval_line, remaining_seconds, status, Status, monitors_hint, TIME_RANGE}"
  - "Header::cycling() and the Wallpaper Cycling header action (Repeat)"
  - "library::menu::CycleItem and MenuActions.cycle: the Add to Cycle and Remove from Cycle card items"
  - "Portal.WallpaperCycling. locale prefix (legacy rows imported, 17 Rust-only keys, List.Reset replaced)"
affects: [05-75]
plan_head_before: 0259a48c3eb55ceb84af53d4555f5c48e09a4af5
plan_head_after: 6ff1a5f798475fc1d9a6229abed39d50b8689631
actuals:
  tokens: 27597
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A dialog model owned by the Header and fed by the app (Welcome, Changed, Runtime, Cycling); controls show only broadcast values and a rejected change re-shows the broadcast"
    - "A transparent occluding layer over a disabled select carries the row's reason tooltip (the select's own value tooltip would hide it)"
    - "Times as a number plus a unit key, one run per line (human_time), so no plural rule is needed"
key-files:
  created:
    - apps/sucrose-portal/src/dialogs/cycling.rs
  modified:
    - apps/sucrose-portal/src/header.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/library/menu.rs
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/dialogs/mod.rs
    - apps/sucrose-portal/src/dialogs/display.rs
    - apps/sucrose-portal/src/assets.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/locales/legacy.*.yml
    - xtask/src/localize.rs
    - docs/FEATURES.md
key-decisions:
  - "The Header owns the CyclingDialog entity (created in Header::new) and the app reaches it through Header::cycling(), so Header::new keeps its signature and no existing test constructor changes"
  - "The screens row is disabled by the broadcast placement mode (not PerDisplay), not by CyclingView.single_wallpaper, so the row follows the setting the Portal already holds"
  - "The status line puts a held clock before too few themes before the countdown"
requirements-completed: []
coverage:
  - id: D1
    description: "The header opens the Wallpaper Cycling dialog; the switch, interval (clamped 10..99999, empty reverts), mode, screens choice and Reset Cycle List send their change at once and show only broadcast values"
    requirement: SVC-01
    verification:
      - kind: unit
        ref: "header::tests::cycling_dialog_opens_from_the_header_and_the_switch_saves_at_once; dialogs::cycling::tests::{cycling_dialog_interval_clamps_and_shows_the_human_time, cycling_dialog_screens_row_hints_and_is_disabled_in_span_and_duplicate, cycling_dialog_reset_cycle_list_is_disabled_when_nothing_is_skipped}"
        status: pass
    human_judgment: true
    rationale: "The dialog was driven in GPUI test windows only; no Portal run showed it on screen in Round D (note 3); 05-75 covers it with the maintainer"
  - id: D2
    description: "The status line says Next change in {time} (counting down), Paused while {condition} or Add at least one more theme, only while cycling is on"
    requirement: SVC-01
    verification:
      - kind: unit
        ref: "dialogs::cycling::tests::{cycling_dialog_status_line_says_next_change_paused_or_too_few, cycling_dialog_status_line_is_drawn_only_while_cycling_is_on}"
        status: pass
    human_judgment: true
    rationale: "The one-second redraw of the countdown was not watched live; the pure countdown and the drawn line are tested"
  - id: D3
    description: "Add to Cycle and Remove from Cycle in the card menu, after Customize, only while cycling is on, labelled from the broadcast list, sending CyclingExclude without confirmation"
    requirement: LIB-05
    verification:
      - kind: unit
        ref: "library::menu::tests::{library_menu_cycle_item_shows_only_while_cycling_is_on, library_menu_add_and_remove_send_the_exclusion_change} and Round C's four menu-order tests"
        status: pass
    human_judgment: false
  - id: D4
    description: "Wallpaper Cycling is hidden on the Store page and disabled while disconnected; the dialog mirrors in Arabic and Hebrew"
    requirement: SVC-01
    verification:
      - kind: unit
        ref: "header::tests::header_wallpaper_cycling_is_hidden_on_the_store_and_disabled_while_disconnected; dialogs::cycling::tests::rtl_cycling_dialog_mirrors"
        status: pass
    human_judgment: true
    rationale: "The 900 px header width in English and German and an RTL look on screen were not checked in Round D (the window size cannot be set without input)"
metrics:
  duration: 22 min
  completed: 2026-12-10
status: complete
---

# Phase 5 Plan 65: Wallpaper Cycling dialog and the card cycle items Summary

**A Wallpaper Cycling header action opens a 480 px dialog (switch, interval with "= 1 h 30 min", mode, several-screens choice with hints, cycle list count and Reset Cycle List, and a counting status line), and the card menu gains Add to Cycle and Remove from Cycle driven by the broadcast skip list.**

## Performance

- **Duration:** 22 min
- **Started:** 2026-12-09T21:37Z
- **Completed:** 2026-12-09T21:59Z
- **Tasks:** 2
- **Files modified:** 37 (24 of them the generated legacy locale files)

## Accomplishments

- `dialogs/cycling.rs`: the dialog and its pure rules (`human_time`, `interval_line`, `remaining_seconds`, `status`, `monitors_hint`); a one-second ticker runs only while the dialog is open; Enter and blur commit the interval; the select options follow a live language switch.
- Header: Wallpaper Cycling (`Repeat`) after Create Wallpaper, hidden on the Store page, disabled while disconnected, tooltip `MenuWallpaperCyclingTip`; the app feeds the dialog the Welcome, every Changed and Rejected, the runtime and each `PortalEvent::Cycling` (the placeholder arm of 05-64 is replaced).
- Card menu: the cycle item (`Repeat`) after Customize, only while cycling is on; label from the broadcast skip list; an open menu keeps the list it was opened with.
- Locales: `Portal.WallpaperCycling.` imported (the legacy rows come translated in the 24 languages), `List.Reset` reworded in `sucrose.en.yml`, 17 Rust-only keys in `sucrose.en.yml` and `REQUIRED_KEYS`, `Repeat` added to the Portal's icon source.
- FEATURES: the card row, the cycling row, and the deviation from the UI-SPEC time example.

## Task Commits

1. **Task 1: header, dialog, status line, locales** - `acaa523a` (feat)
2. **Task 2: card cycle items, FEATURES** - `6ff1a5f7` (feat)

**Plan metadata:** the docs commit that follows this SUMMARY.

Task 2's `header_wallpaper_cycling_is_hidden_on_the_store_and_disabled_while_disconnected` and `rtl_cycling_dialog_mirrors` were written together with Task 1's code (same files) and are in the first commit.

## Decisions Made

See `key-decisions`. No DECISIONS.md entry was needed (D-20, D-21 and the UI-SPEC are the maintainer's).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The disabled screens select hid its reason tooltip**
- **Found during:** Task 1 (the Span and Duplicate test)
- **Issue:** the select's own value tooltip (the chosen option's text) won over a tooltip on the wrapper, so hovering the select never showed the reason
- **Fix:** an occluding transparent layer over the disabled select carries the reason
- **Files modified:** apps/sucrose-portal/src/dialogs/cycling.rs
- **Committed in:** acaa523a

**2. [Rule 3 - Blocking] Files outside the plan's list**
- `dialogs/display.rs` (`target_index` became `pub(super)` so the Target hint names the same monitor Display Preferences marks), `assets.rs` (`Repeat` must be embedded; the scan test `every_icon_the_portal_names_is_embedded` requires it), `library/mod.rs` (the library settings carry the cycling fields). All three are needed by the plan's own items.

**3. [Orchestrator note 15] `xtask/src/localize.rs`**
- `"Portal.WallpaperCycling."` joined `AWAITING_TRANSLATION` (the Rust-only keys and the reworded Reset wait for 05-71..05-74); the keep-key test moved `Portal.WallpaperCycling.Title` from "dropped" to "kept".

**4. [Plan wording] The interval test**
- The numeric box accepts at most five digits, so "100000" cannot be typed; the test types 99999 and checks `commit_number("100000", 10, 99999, ..)` for the clamp rule.

**Total deviations:** 1 bug, 1 blocking, 2 notes. **Impact:** no scope growth.

## Issues Encountered

None that remain.

## Names later plans rely on

- `dialogs::cycling::{CyclingDialog (new, load, set_connected, set_runtime, set_view, on_setting, rebuild_labels), open_cycling, human_time, interval_line, remaining_seconds, status, Status, monitors_hint, TIME_RANGE}`
- `Header::cycling()`; `Header::set_connected` now takes the window (`set_connected(connected, window, cx)`)
- `library::menu::{CycleItem, MenuActions.cycle}`; debug selector `library-menu-cycle-<index>`; header selector `header-cycling`; dialog selectors `cycling-switch`, `cycling-interval`, `cycling-human`, `cycling-mode`, `cycling-monitors`, `cycling-monitors-hint`, `cycling-reset`, `cycling-status`
- Keys: `Portal.WallpaperCycling.{List.Reset, Monitors, Monitors.Description, Monitors.Own, Monitors.Same, Monitors.Target, Monitors.HintOne, Monitors.HintTarget, Monitors.HintSame, Monitors.Disabled, Status.Next, Status.Paused, Status.Few, List.Count, List.None, Unit.Hours, Unit.Minutes, Unit.Seconds}`
- Tests: `cycling_dialog_opens_from_the_header_and_the_switch_saves_at_once`, `cycling_dialog_interval_clamps_and_shows_the_human_time`, `cycling_dialog_screens_row_hints_and_is_disabled_in_span_and_duplicate`, `cycling_dialog_status_line_says_next_change_paused_or_too_few`, `cycling_dialog_status_line_is_drawn_only_while_cycling_is_on`, `cycling_dialog_reset_cycle_list_is_disabled_when_nothing_is_skipped`, `library_menu_cycle_item_shows_only_while_cycling_is_on`, `library_menu_add_and_remove_send_the_exclusion_change`, `header_wallpaper_cycling_is_hidden_on_the_store_and_disabled_while_disconnected`, `rtl_cycling_dialog_mirrors`

## What was run and what was only read

Run: the ten named tests (each "... ok", counted from a log file), Round C's four menu-order tests, `cargo test -p sucrose-portal` (864 passed before Task 2's two menu tests), `cargo test -p xtask`, `cargo fmt --all`, `cargo clippy -p sucrose-portal -p xtask --all-targets -- -D warnings`, and `cargo xtask ci` (exit 0; `3814 passed, 0 failed` summed over 87 binaries). `cargo xtask localize --check` still prints the missing Rust-only keys (expected until 05-71..05-74).

Only read, not run: the dialog and the header button on screen (no Portal run in this plan, note 3: nothing was captured, no app was started, no Sucrose process left), the 900 px header width in English and German, an Arabic or Hebrew look (mirroring is proven by a geometry test only), the countdown redrawing live each second (the pure countdown and the ticker's notify are tested, the ticker's one-second timer is not), Linux and macOS builds (no `cfg` arm was added). No COM, shell or pipe FFI was added, so the test binary was not looped 20 times.

## Known Stubs

None.

## Threat Flags

None beyond the plan's register: T-05-136 holds (the card sends its own library folder name; the service validates it, 05-64).

## Next Phase Readiness

05-75 can drive the dialog and the card items with the maintainer and mark SVC-01 and LIB-05 from this plan's tests and that run.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-10*

## Self-Check: PASSED

- Files present: apps/sucrose-portal/src/dialogs/cycling.rs and the modified files listed above.
- Commits present: acaa523a, 6ff1a5f7 (ancestors of HEAD).
