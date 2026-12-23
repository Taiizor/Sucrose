---
phase: 06-m5-macos
plan: 12
subsystem: platform
tags: [macos, fullscreen, cgwindowlist, nsworkspace, foreground-window, desktop-focus, objc2, runner-checks]

requires:
  - phase: 06-11
    provides: "examples/macos_fixture.rs (borderless, zoomed and native fullscreen windows) and the runner test that drives it"
  - phase: 06-09
    provides: "the probe verdict b_fullscreen_native and b_menu_bar_window (run 51208480858)"
provides:
  - "Platform::foreground_window() on macOS and Capabilities::fullscreen_detection = true, without any permission"
  - "foreground_mac.rs: the choice of the window in front, the fullscreen and notch rules, tested on every OS"
  - "display::displays() leaves out a display that mirrors another one"
  - "runner checks of the borderless, zoomed, native and closed window, and the cost of one read"
affects: [06-13, 06-14, 06-29, Round D input forwarding and desktop focus, real-Mac session]

actuals:
  tokens: 9400
  tasks: 2
  commits: 2

commits: 2
plan_head_before: bb57fc89c46d1f68230049187610226825a9c573
plan_head_after: 3f63988fed7016106da5f4d17b6f0e79cace0bbd

tech-stack:
  added: []
  patterns:
    - "A choice over OS data is a pure function over plain structs (foreground_mac.rs); the OS module only fills them"

key-files:
  created:
    - crates/sucrose-platform/src/foreground_mac.rs
    - crates/sucrose-platform/src/os_macos/foreground.rs
  modified:
    - crates/sucrose-platform/src/os_macos/display.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/tests/macos_main_thread.rs
    - apps/sucrose/src/fullscreen.rs
    - apps/sucrose/src/governor.rs

key-decisions:
  - "A window that covers a display within the 1 point tolerance (or below the notch) is widened to that whole display, so covered_monitors sees it covered"
  - "The runner test reads the list the service reads through macos::foreground_description (no title); the service never calls it"

requirements-completed: []

coverage:
  - id: D1
    description: "The window in front is chosen from the frontmost application's own visible layer-0 windows: the covering one first, the notch rule, the alpha 0 window of native fullscreen left out, Finder without a window is the desktop, mixed scales in RectPx"
    requirement: MAC-01
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-platform --lib foreground_mac (7 tests)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The fullscreen rule attributes a fullscreen window to its monitor whatever the class name is, skips Sucrose's pids, and reads no foreground window as the desktop"
    requirement: MAC-01
    verification:
      - kind: unit
        ref: "apps/sucrose fullscreen::tests::a_macos_fullscreen_app_covers_its_monitor_only, sucrose_pids_are_skipped_whatever_the_class_name_is; governor::tests::no_foreground_window_is_the_desktop_and_a_bundle_id_is_not"
        status: pass
    human_judgment: false
  - id: D3
    description: "On macOS the frontmost application and the on-screen window list are read and answer for borderless, zoomed, native fullscreen and closed windows, at a measured cost"
    requirement: MAC-01
    verification:
      - kind: e2e
        ref: "crates/sucrose-platform/tests/macos_main_thread.rs foreground_checks (GitHub macOS runners, not run yet)"
        status: unknown
    human_judgment: true
    rationale: "Runs only on the macOS runners; compiled and linted for both Apple targets here, never executed"
  - id: D4
    description: "A display that mirrors another one is not a monitor of its own"
    requirement: MAC-01
    verification: []
    human_judgment: true
    rationale: "No test makes a mirrored pair (the fixture takes its display out of a mirror set); it needs a real Mac with two displays"

duration: 11min
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 12: Fullscreen rule on macOS Summary

**macOS now answers `foreground_window()` from the frontmost application and the permission-free window list, so the fullscreen and desktop-focus rules act there; the choice is unit-tested on every OS and the macOS reads have not run yet**

## Performance

- **Duration:** 11 min
- **Started:** 2026-12-23T01:59:53Z
- **Completed:** 2026-12-23T02:10:39Z
- **Tasks:** 2
- **Files changed:** 9

## Accomplishments

- `foreground_of` picks one of the frontmost application's windows of layer 0 with alpha above 0: the front-most that covers a display, else the front-most. A window as wide as the display, down to its bottom edge, starting at most 44 points lower, counts when no menu bar (layer 24) is listed on that display.
- The macOS platform reports `fullscreen_detection`, reads `NSWorkspace.frontmostApplication` and the on-screen list (owner pid, layer, bounds, alpha only) inside an autorelease pool, and no longer lists a mirroring display.
- As a consequence (D-52 item 9) the Focus rule and "sound only when the desktop is focused" act on macOS with the approximation of D-13. The rules' poll counts, scope setting and Windows behaviour are unchanged.

## Task Commits

1. **Task 1: a borderless fullscreen window of another app covers its monitor** - `5d93491c` (feat)
2. **Task 2: the runner proves the three window kinds and what the poll costs** - `3f63988f` (test)

## What was run and what was only read

Run here (Windows, and the Linux container for the other targets):

- Task 1's verify command, twice (the second time as the tracer gate, after its commit): the 7 `foreground_mac` tests, the `fullscreen::` and `governor::` tests of `sucrose`, clippy on Windows, for `aarch64-apple-darwin` and `x86_64-apple-darwin`, and natively on Linux.
- Task 2's verify command: `cargo test -p sucrose-platform` (445 passed, 0 failed; the runner test says it skipped) and the same clippy set.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings`. The workspace test run is left to the orchestrator's gate; `cargo xtask ci` was not run.
- `Cargo.lock` stays at 976 packages. No kCGWindowName anywhere under `crates/sucrose-platform/src`.

Not run: every line of `os_macos/foreground.rs`, `display::on_screen_windows`, the mirror filter and `foreground_checks`.

Read only: the locked objc2 sources for `frontmostApplication`, `processIdentifier` (feature `libc`), `CGDisplayMirrorsDisplay` (feature `CGDisplayConfiguration`) and `CFNumber::as_f64`; the probe's `round-b.json` for the window shapes of the unit tests.

## Decisions Made

- No new entry in `docs/DECISIONS.md`: the choices are those of the plan and of D-27 and D-52 item 9.
- No `docs/FEATURES.md` change: 06-13 writes the fullscreen, scope and Focus rows from what push 2 proves, and the notched display and Mission Control rows of `06-REAL-MAC.md`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing check] The runner asserts that the menu bar is in the list the service reads**
- **Found during:** Task 2
- **Issue:** the probe listed windows with the on-screen option only; the service also excludes desktop elements. If that dropped the menu bar, a zoomed window on a Mac with a hidden Dock would count as fullscreen, and the zoomed check (Dock shown) would not notice.
- **Fix:** with the borderless window up, `foreground_checks` requires a layer-24 entry.
- **Committed in:** `3f63988f`

**2. [Rule 3 - Blocking] The runner test's watchdog is 300 s instead of 180 s**
- The new checks may wait up to about 80 s on a slow runner.
- **Committed in:** `3f63988f`

### Other differences from the plan

- Features added to existing packages: `objc2-app-kit` `libc`, `objc2-core-graphics` `CGDisplayConfiguration` (removed from the dev-dependency list, where it was now redundant).
- A covering window's rectangle is the window widened to the display it covers, so a window short by a fraction of a point still covers the monitor's `RectPx`.
- `window_server_windows` and `on_screen_windows` share one list reader (`window_list`).

**Total deviations:** 2 auto-fixed (1 Rule 2, 1 Rule 3). **Impact:** no change of scope.

## Issues Encountered

- None in the build or the tests. The cargo warning `unused dependency tracing` of the Linux build is the open item already in deferred-items.md.
- Out of scope, added to deferred-items.md: `DesktopFocus::is_desktop` in `render.rs` reads macOS's desktop (no foreground window) as "not the desktop"; it matters when input forwarding comes (Round D).

## Known Stubs

None.

## User Setup Required

None.

## Names later plans rely on

- `crates/sucrose-platform/src/foreground_mac.rs`: `Listed`, `Front`, `MENU_BAR_LAYER`, `TOP_INSET_MAX`, `foreground_of`.
- `os_macos/foreground.rs`: `foreground_window`, and the new public `sucrose_platform::macos::foreground_description`.
- `display::on_screen_windows`.
- `macos_main_thread.rs`: `foreground_checks`, `show_window`, `wait_for_front`, `expect_front`; `WATCHDOG` is 300 s.
- Runner lines: `foreground checks passed`, `foreground read avg_us=`, `native fullscreen not reached on this image:`.

## Next: what is not proven yet

The code runs first at push 2 of Round B (06-13).

| Not proven | Runner line that will show it |
|---|---|
| What is in front on a runner with no window of the fixture | `in front before any window:` |
| A borderless window of another application covers the primary monitor | `borderless:` |
| The menu bar is in the service's list | `with the borderless window:` (asserted) |
| A zoomed window does not cover it | `zoomed:` |
| A native fullscreen window covers it (macos-latest, macos-15, macos-15-intel; on macos-26-intel perhaps not) | `native:` with `with the native fullscreen window:`, or `native fullscreen not reached on this image:`; the fixture's own `entered fullscreen:` line says whether AppKit got there |
| The closed window is no longer the answer | `closed:` |
| The cost of one read | `foreground read avg_us=<n>` |
| The service pausing for it | 06-13 `a_fullscreen_app_pauses_the_wallpaper_and_its_end_resumes_it` |
| A notched display, Mission Control and the app switcher over a fullscreen app, a presentation app that keeps the menu bar, a mirrored pair | real Mac (06-13 writes the rows; check that the mirrored pair has one) |

What counts that a person might not expect, by the rules of the plan: where no menu bar is on a display (hidden automatically, or a second display without separate Spaces), a window that fills it, or all of it below a gap of up to 44 points, counts as fullscreen.

## Self-Check: PASSED
