---
phase: 06-m5-macos
plan: 05
subsystem: platform
tags: [macos, appkit, nswindow, coregraphics, nsscreen, window-server, monitors, retina, desktop-surface, objc2]

requires:
  - phase: 06-01
    provides: "06-PROBE.md: level desktop (probe run 51064149715), a window server session on all four macOS images"
  - phase: 06-03
    provides: "the macOS EventLoop and the harness = false test binary macos_main_thread"
provides:
  - "Platform::monitors() on macOS with the display UUID as the stable id and a RectPx space of CoreGraphics points times the largest backing scale"
  - "DesktopSurface on macOS: one borderless NSWindow at the desktop window level that ignores the mouse"
  - "sucrose_platform::macos::{window_server_windows, WindowEntry, surface_level}"
  - "Capabilities::desktop_wallpaper true on macOS"
  - "D-073 (monitor identity and rectangle space)"
affects: [06-06, 06-07, 06-08, Round B, Round C engines, Round F Portal]

actuals:
  tokens: 13554
  tasks: 2
  commits: 2

commits: 2
plan_head_before: 3f6a30af152f250a3671ee0ed828101215d05a44
plan_head_after: c8d298b8faf01dcaf1d2890c3729789385df7c3a

tech-stack:
  added: []
  patterns:
    - "Geometry of an OS without OS calls lives in geometry/<os>.rs, compiled with cfg(any(target_os, test)), so its tests run on every build host"
    - "What only AppKit knows (work area, display name) is read on the main thread and left out elsewhere"
    - "Window server values are read through helpers that check the Core Foundation type before use"

key-files:
  created:
    - crates/sucrose-platform/src/geometry/mac.rs
    - crates/sucrose-platform/src/os_macos/display.rs
    - crates/sucrose-platform/src/os_macos/surface.rs
  modified:
    - crates/sucrose-platform/src/geometry.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/tests/macos_main_thread.rs
    - apps/sucrose/tests/common/mod.rs
    - docs/DECISIONS.md

key-decisions:
  - "macOS monitor identity is the display UUID; RectPx is CoreGraphics points times the largest backing scale (D-073)"
  - "The macOS surface level is the desktop window level (probe run 51064149715), one constant in os_macos/surface.rs; the real-Mac session still checks it"
  - "The frame_points of the attach log is the window frame read back, in CoreGraphics points (the space of the window server bounds)"

patterns-established:
  - "A macOS type that replaces one of unsupported.rs cfg-gates the stub off for macOS"

requirements-completed: []

coverage:
  - id: D1
    description: "The mapping between CoreGraphics points and RectPx: 1x and 2x displays, mixed scales, negative coordinates, UUID ids, display choice and the Cocoa flip"
    requirement: MAC-01
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/geometry/mac.rs (8 tests; Windows host and Linux container)"
        status: pass
    human_judgment: false
  - id: D2
    description: "macOS monitors() lists the displays with UUID ids, dpi and work area, on and off the main thread"
    requirement: MAC-01
    verification:
      - kind: integration
        ref: "crates/sucrose-platform/tests/macos_main_thread.rs monitor_checks (first run on a macOS runner at 06-08's push)"
        status: unknown
    human_judgment: true
    rationale: "Linted for both Apple targets, not run"
  - id: D3
    description: "DesktopSurface attaches, moves and closes one window at the desktop level, listed there by the window server"
    requirement: MAC-01
    verification:
      - kind: integration
        ref: "crates/sucrose-platform/tests/macos_main_thread.rs surface_checks (first run on a macOS runner at 06-08's push)"
        status: unknown
    human_judgment: true
    rationale: "Linted for both Apple targets, not run; the place of the window between Apple's wallpaper and the Finder icons needs a real Mac"
  - id: D4
    description: "macOS reports desktop_wallpaper and the service integration tests still run on Windows only"
    requirement: MAC-01
    verification:
      - kind: integration
        ref: "cargo test -p sucrose --test foundation on Windows (7 passed, none skipped)"
        status: pass
    human_judgment: true
    rationale: "The macOS skip arm of service_runs and the capability have not run on a Mac"

duration: 19min
completed: 2026-12-22
status: complete
---

# Phase 6 Plan 05: macOS monitors and desktop surface Summary

**macOS lists its displays (display UUID as the stable id, one rectangle factor for mixed Retina scales), can put one click-through NSWindow at the desktop window level on one of them, and reports desktop_wallpaper; the macOS code is linted for both Apple targets and has not run on a Mac**

## Performance

- **Duration:** 19 min
- **Started:** 2026-12-22T15:45:18Z
- **Completed:** 2026-12-22T16:03:20Z
- **Tasks:** 2
- **Files modified:** 11 in the two task commits

## Accomplishments

- `geometry::mac` maps CoreGraphics points to `RectPx` and back with one factor, the largest backing scale, and flips to Cocoa's origin against the main display's height. It has no OS call; its 8 tests run on Windows and Linux.
- `monitors()` on macOS reads CoreGraphics (any thread, no NSApplication); the work area and name come from NSScreen on the main thread only.
- `DesktopSurface::attach` and `set_rect` place a borderless, black, shadowless window that ignores the mouse, joins all Spaces and is ordered in without activation; `set_rect` reads the frame back and returns a placement verdict.
- `sucrose_platform::macos` exports the window server list of a process and the surface level; `desktop_wallpaper` is true and no other capability changed.
- `service_runs` answers true only on Windows; on macOS it names `macos_tracer.rs` (06-08).

## Task Commits

1. **Task 1: one window at the probe's level on the main display (tracer)** - `de76136a` (feat)
2. **Task 2: desktop_wallpaper, the window server list, the runner test, the test gate** - `c8d298b8` (feat)

Tracer feedback gate (`end-of-phase`, automated verify only): the Task 1 verify command was run again on the committed tree, exit 0, then Task 2 started.

## What was run

- Both task verify commands, exit 0. Windows `cargo test -p sucrose-platform`: 423 passed, 0 failed, `macos_main_thread: skipped, macOS only`.
- Linux container (rustc 1.100.1): the 8 mapping tests; clippy `-D warnings` of sucrose-platform (all targets, so also the macOS test binary) for aarch64-apple-darwin and x86_64-apple-darwin, and for Linux.
- Windows: `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all -- --check` clean; `cargo test -p sucrose --test foundation` 7 passed. Cargo.lock stays at 976 packages and did not change.
- Acceptance criteria of both tasks: checked, all pass (greps, probe run id in surface.rs, `i/lf w/lf`).
- Not run: `cargo test --workspace` (the orchestrator's gate) and any macOS code. The AppKit calls were read against the locked crate sources. Two behaviors rest on Apple's documented behavior only: AppKit does not move a borderless window out of the menu bar area, and closing and releasing the window removes it from the window server list.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Cargo features (file not in the plan's list)**
- **Found during:** Tasks 1 and 2
- **Fix:** enabled the NSWindow, NSScreen, NSView, NSColor, NSGraphics, Foundation, CoreGraphics and CoreFoundation features the new code needs in `crates/sucrose-platform/Cargo.toml`; no new package.
- **Committed in:** `de76136a`, `c8d298b8`

**2. [Rule 3 - Blocking] unsupported.rs (file not in the plan's list)**
- **Fix:** its `DesktopSurface` and the imports only it used are cfg-gated off for macOS.
- **Committed in:** `de76136a`

**3. [Rule 2 - Missing Critical] The rectangle space and the monitor identity were not in docs/DECISIONS.md**
- **Fix:** D-073 (CLAUDE.md: decisions are written down; D-48 items 5 and 6).
- **Committed in:** `de76136a`

**4. [Rule 2 - Missing Critical] Guards the plan did not name**
- "Hide Others" could hide the wallpaper: `setCanHide(false)`.
- Two monitors could share a stable id: a UUID already given is not given again, as `attach_display_ids` does for Windows.
- An empty or absurd rectangle: no display holds an empty one, and the arithmetic cannot overflow.
- **Committed in:** `de76136a`

**5. [Rule 2] The runner test is a little wider and more patient**
- It waits up to 5 s (in 0.5 s steps) for the window to leave the list instead of exactly 0.5 s, and also checks the level's owner pid, that a rectangle on no display is refused and that off the main thread the work area equals the rectangle.
- **Committed in:** `c8d298b8`

**Total deviations:** 5 auto-fixed (2 Rule 3, 3 Rule 2).
**Impact on plan:** no scope change.

## Issues Encountered

- The container lint of Task 2 found an unused `CFArray` import (invisible to the Windows build); removed before the commit.
- The Linux container build still warns `unused dependency \`tracing\`` for sucrose-platform (recorded in `deferred-items.md` by 06-03).

## Requirements

MAC-01 stays partial (Round B completes it); `requirements-completed` is empty by the plan's Complete rule, and REQUIREMENTS.md is unchanged. Unproven until a Mac runs it, for /gsd-verify-work:

- every macOS behavior of this plan (first run at 06-08's push);
- a monitor keeps its stable id across a reconnect (real-Mac session);
- a 2x display beside a 1x display (unit tests only; hosted runners have one 1x screen);
- the window level between Apple's wallpaper and the Finder icons on a real desktop, and macOS 14.x (real-Mac session).

## Known Stubs

Intentional, as the plan says: on macOS `hold_frame` returns `Unsupported("holding a frame")`, `raise_held_frame`, `holds_frame`, `destroyed_externally` and `has_keyboard_focus` answer false, `release_frame` does nothing and `wait_for_shell_press` answers `NotShared`. Display changes are not announced yet (Round B).

## Names later plans rely on

- `sucrose_platform::macos::window_server_windows(owner_pid) -> Vec<WindowEntry>`, `WindowEntry { number: u32, owner_pid: u32, layer: i32, bounds: [f64; 4] (x, y, w, h), onscreen: bool }`, `sucrose_platform::macos::surface_level() -> i32`.
- `DesktopSurface::window_number() -> u32` (macOS); `native_handle()` is the content `NSView *` with exposed provenance (read it back with `std::ptr::with_exposed_provenance_mut`).
- Log line `desktop surface attached`, target `sucrose_platform::os_macos::surface`, fields `window`, `level`, `frame_points=PointRect { x: .., y: .., w: .., h: .. }` (CoreGraphics points, top-left origin, the space of `WindowEntry::bounds`), `scale`, `rect=RectPx { .. }`. 06-08 compares `w` and `h`.
- Monitor ids `CGDisplay<CGDirectDisplayID>`; `device_path` is the display UUID.
- Crate-private `geometry::mac::{PointRect, DisplayGeom, virtual_factor, pixel_rect, points_of, cocoa_frame, monitors_from, display_for}`; `os_macos::display::{monitors, displays, main_height, point_rect}`.
- Tests: `one_display_at_1x_is_its_own_pixels`, `a_retina_display_reports_physical_pixels_and_dpi_192`, `a_2x_display_beside_a_1x_display_does_not_overlap`, `a_display_above_the_main_one_has_a_negative_top`, `a_rectangle_maps_back_to_the_same_points`, `the_display_uuid_is_the_stable_id_and_its_absence_falls_back_to_the_id`, `a_rectangle_belongs_to_the_display_that_holds_its_centre`, `the_cocoa_frame_flips_against_the_main_display_height`.
- `macos_main_thread`: `surface_checks`, `monitor_checks`, `run_loop_for` and the line `macos_main_thread: surface checks passed`.

## Next Phase Readiness

- **06-06 to 06-08:** macOS now has monitors and reports `desktop_wallpaper`, so a macOS service with a theme selected starts a renderer that shows a black window; no engine draws there until 06-07.
- **06-08:** the runner test also creates the event loop a second and third time in one process (`run_loop_for`), which calls `finishLaunching` again; this has not run.
- **Round F (Portal):** beside a 2x display, a 1x display's `rect` and `work` count twice its pixels, so code that turns them into logical sizes with `dpi / 96` is wrong there (`apps/sucrose-portal/src/app/editor.rs`, the editor's start height).

---
*Phase: 06-m5-macos*
*Completed: 2026-12-22*

## Self-Check: PASSED

The created files exist and the task commits de76136a and c8d298b8 are ancestors of HEAD.
