---
phase: 05-m4-product-features
plan: 101
subsystem: portal-update-window
tags: [update-window, title-bar, window-buttons, gpui, gap-closure, g-05-12]
requires:
  - phase: 05-m4-product-features
    provides: "05-81 compact Update window; 05-100 (previous gap plan)"
provides:
  - "Capabilities::system_window_buttons (true on macOS, false on Windows and Linux)"
  - "theme::TitleButton and theme::title_button: a drawn Minimize or Close window button"
  - "The compact Update window draws Minimize and Close, is minimizable and not resizable"
affects: [05-102, gsd-verify-work]
gap_ids: [G-05-12]
plan_head_before: 04416ce6015819f1ef27f8ff583a4c0976fa655b
plan_head_after: 0765b1255acfac4a94d3cd7419d007a482e44eb6
actuals:
  tokens: 9000
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A window button drawn by the app inside TitleBar::window_controls(false) stops the left mouse down and acts on the click"
key-files:
  created: []
  modified:
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_macos.rs
    - apps/sucrose-portal/src/theme.rs
    - apps/sucrose-portal/src/dialogs/update.rs
    - docs/FEATURES.md
    - docs/GPUI.md
key-decisions:
  - "Buttons are drawn only while Capabilities::system_window_buttons is false; no OS check in the Portal (D-002)"
requirements-completed: []
coverage:
  - id: D1
    description: "The compact Update window's bar draws Minimize and Close and no Maximize, in English and Arabic (Close at the right edge in English, at the left edge in Arabic)"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/update.rs#update_window_title_bar_draws_minimize_and_close_without_maximize"
        status: pass
    human_judgment: false
  - id: D2
    description: "Close in the bar goes through UpdateDialog::close: a download is stopped and the window is removed"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/update.rs#update_window_title_close_stops_a_download_and_closes_the_window"
        status: pass
    human_judgment: false
  - id: D3
    description: "The window options are minimizable and not resizable"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/update.rs#update_window_minimizes_but_does_not_resize"
        status: pass
    human_judgment: false
  - id: D4
    description: "Minimize really minimizes the window and a click on a drawn button is not turned into a window move on Windows"
    verification: []
    human_judgment: true
    rationale: "GPUI's test window cannot minimize (unimplemented!()) and the Windows non-client hit test is not run by a test: the Sandbox re-run of UAT test 12 is the eye check"
duration: 15 min
completed: 2026-12-15
status: complete
---

# Phase 5 Plan 101: Compact Update window title bar Summary

**The compact Update window draws its own Minimize and Close (no Maximize), minimizes and cannot be resized, as the legacy window, through a new Capabilities::system_window_buttons and theme::title_button (G-05-12).**

## Performance

- **Duration:** about 15 min
- **Started:** 2026-12-15T22:35:00Z
- **Completed:** 2026-12-15T22:50:00Z
- **Tasks:** 2
- **Files modified:** 7

## Accomplishments
- `Capabilities::system_window_buttons`: false on Windows (explicit) and by default (Linux, unsupported), true on macOS (the traffic lights).
- `theme::title_button(kind, selector, on_click)`: a Minimize or Close button as wide as gpui-component's `TITLE_BAR_HEIGHT`, theme secondary/danger hover and active colors; the left mouse down is stopped (`prevent_default`, `stop_propagation`) and the action runs on the click.
- The compact window's bar is `theme::title_bar().window_controls(false)` with the title and the two buttons in one `theme::row()`; in right-to-left the bar's physical left padding is dropped (marked `// rtl: physical`) so Close is at the left edge. `window_options` is now `is_minimizable: true`, `is_resizable: false`. The modal host is untouched.
- docs/FEATURES.md (Updates row) and docs/GPUI.md (hit-test order, why the mouse down is stopped) updated.

## Task Commits

1. **Task 1: capability, title_button, the window's bar and options** - `941cf25d` (feat)
2. **Task 2: FEATURES Updates row and the GPUI lesson** - `0765b125` (docs)

## What was run and what was only read

- Run: `cargo test -p sucrose-portal --bin sucrose-portal` (913 passed, 0 failed, including the three new tests, `rtl_update_dialog_mirrors`, `update_dialog_closing_while_downloading_stops_the_download`, `no_physical_edges_outside_the_allow_list` and the tooltip tests); `cargo test -p sucrose-platform` (the two new tests pass, crate green); `cargo clippy -p sucrose-portal -p sucrose-platform --all-targets -- -D warnings` clean; `cargo fmt --all`.
- Only read, not run: os_macos.rs (not compiled on this machine; it builds its Capabilities with `..Capabilities::default()` and now sets `system_window_buttons: true`), os_linux.rs and unsupported.rs (they use `..Capabilities::default()`, nothing to add), every `Capabilities` literal of apps/sucrose/src/service.rs (all four use `..Default`). The two new Portal tests branch on the capability and compile and hold on every target. The Windows non-client hit-test chain in gpui-pre / gpui-pre-windows was read (window.rs on_hit_test_window_control, div.rs hitbox insert order, events.rs handle_nc_mouse_down_msg and handle_nc_mouse_up_msg), not run. No app or window was started, no screen captured.
- The workspace-wide gate (`cargo xtask ci`, `cargo test --workspace`) was not run by me; the orchestrator runs it.

## Names later plans rely on
- `Capabilities::system_window_buttons`; `theme::TitleButton` (`Minimize`, `Close`); `theme::title_button`; `dialogs::update::window_title_bar` (private); debug selectors `update-title-minimize`, `update-title-close`.
- Tests: `dialogs::update::tests::update_window_title_bar_draws_minimize_and_close_without_maximize`, `update_window_title_close_stops_a_download_and_closes_the_window`, `update_window_minimizes_but_does_not_resize`; `os_windows::tests::windows_lets_the_app_draw_its_window_buttons`; `tests::a_platform_that_says_nothing_leaves_the_window_buttons_to_the_app`.
- No renamed or moved name.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] clippy::type_complexity on the click callback**
- **Found during:** Task 1
- **Fix:** a private alias `ClickAction` in theme.rs
- **Committed in:** `941cf25d`

**2. [Rule 3 - Blocking] The RTL-padding line failed `no_physical_edges_outside_the_allow_list`**
- **Found during:** Task 1
- **Fix:** the marker `// rtl: physical` at the end of the `bar.pl(px(0.))` line, the reason in the comment above it
- **Committed in:** `941cf25d`

**Notes:** os_macos.rs used `..Capabilities::default()` (the plan expected a complete literal), so it only gained the one field. The RED step was not run as a separate failing run: the new tests name items that did not exist, so they could not compile before the code; they were written with the code and pass.

**Total deviations:** 2 auto-fixed (both blocking, no scope change).

## Open findings (out of scope)
- The setup window's close mark (apps/sucrose-setup/src/ui/mod.rs `title_bar`) is a plain gpui-component `Button` inside the bar; per the hit-test reading it may start a window move instead of a click on Windows. Not fixed here (outside G-05-12); recorded in docs/GPUI.md.
- Minimize and the click-not-move behaviour on Windows are proven only by the Sandbox re-run of UAT test 12 (eye check).
- The Linux right-to-left padding of the bar is read in the component's source, not run.

## Issues Encountered
None.

## User Setup Required
None - no external service configuration required.

## Next Phase Readiness
05-102 can follow. No blockers.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-15*

## Self-Check: PASSED
