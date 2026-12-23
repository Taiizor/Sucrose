---
phase: 06-m5-macos
plan: 11
subsystem: platform
tags: [macos, appkit, desktop-surface, heavy-pause, cgwindowlistcreateimage, cgvirtualdisplay, objc2, runner-checks]

requires:
  - phase: 06-10
    provides: "os_macos/observers.rs (Observer, Center) and the display change delivery"
  - phase: 06-09
    provides: "the probe verdict b_virtual_display, b_virtual_display_2x and b_own_capture, and RoundB.swift's order of calls"
provides:
  - "a macOS desktop surface that puts its level, behaviour and frame back after a display or a Space change"
  - "DesktopSurface::hold_frame / raise_held_frame / release_frame / holds_frame on macOS (os_macos/hold.rs)"
  - "held_frame.rs (KEEP_SHARE, share_not_black, colour_offset), tested on every OS"
  - "examples/macos_fixture.rs: a virtual display at 1x or 2x and fullscreen windows, driven over stdin"
  - "runner checks of the window count, the put back, a second display and the held frame"
affects: [06-12, 06-13, 06-14, 06-29, real-Mac session]

actuals:
  tokens: 22300
  tasks: 2
  commits: 3

commits: 3
plan_head_before: a3389283e7427238794c78c0c97641388cfba36d
plan_head_after: 85346530253685e793e430f9990449f0700ef966

tech-stack:
  added: ["objc2-quartz-core 0.3.2 as a direct dependency of sucrose-platform (already in Cargo.lock; 976 packages unchanged)"]
  patterns:
    - "A surface's state is shared with its observers as Rc with Weak handlers; no RefCell borrow is held while AppKit is called"
    - "A runner test drives a helper example beside it over stdin and pumps its own loop while it waits for the answer"

key-files:
  created:
    - crates/sucrose-platform/src/os_macos/hold.rs
    - crates/sucrose-platform/src/held_frame.rs
    - crates/sucrose-platform/examples/macos_fixture.rs
  modified:
    - crates/sucrose-platform/src/os_macos/surface.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/tests/macos_main_thread.rs
    - crates/sucrose-platform/Cargo.toml
    - Cargo.toml
    - Cargo.lock
    - docs/DECISIONS.md

key-decisions:
  - "The surface keeps the rectangle of the last attach or set_rect in CoreGraphics points, so a change of the RectPx factor does not move it before the service sends a new one"
  - "A held picture in another layout than 32 bits per pixel and 8 per channel is refused, so the wallpaper stays at Light on such a display"
  - "D-044 amended for macOS; no new DECISIONS number taken (D-074 is still the last one)"

requirements-completed: []

coverage:
  - id: D1
    description: "A desktop surface puts itself back after a display or Space change, and five attach and drop cycles leave no window"
    requirement: MAC-01
    verification:
      - kind: e2e
        ref: "crates/sucrose-platform/tests/macos_main_thread.rs put_back_checks and cycle_checks (GitHub macOS runners, not run yet)"
        status: unknown
    human_judgment: true
    rationale: "Runs only on the macOS runners; compiled and linted for both Apple targets here, never executed"
  - id: D2
    description: "A Heavy pause on macOS holds the picture of the surface's own window above it, or nothing when it is black"
    requirement: MAC-01
    verification:
      - kind: e2e
        ref: "crates/sucrose-platform/tests/macos_main_thread.rs held_frame_checks (GitHub macOS runners, not run yet)"
        status: unknown
    human_judgment: true
    rationale: "Runs only on the macOS runners; a real Mac without the Screen Recording permission is a row of 06-REAL-MAC.md"
  - id: D3
    description: "The share of a picture that is not black, with rows, padding, short buffers and alpha-first layouts"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-platform held_frame::tests (5 tests)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The test fixture: a virtual display and borderless, zoomed and native fullscreen windows"
    verification:
      - kind: e2e
        ref: "macos_main_thread second_display_checks with SUCROSE_TEST_VIRTUAL_DISPLAY=1 (not run yet)"
        status: unknown
    human_judgment: true
    rationale: "Runs only on the macOS runners; the window commands are first used by 06-12"

duration: 19min
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 11: Surface on every display and Space, held frame on macOS Summary

**The macOS desktop surface now puts itself back after display and Space changes and holds its last picture for a Heavy pause, with a test-only virtual display to prove it; all of it is compiled and linted for both Apple targets and none of it has run on a Mac yet**

## Performance

- **Duration:** about 19 min
- **Started:** 2026-12-23T01:28:40Z
- **Completed:** 2026-12-23T01:47:00Z
- **Tasks:** 2 of 2
- **Files:** 11 (1499 insertions, 57 deletions)

## Accomplishments

- `surface.rs`: two observers (screen parameters, active Space) call `reassert`; it sets only what differs, orders the surface in front, keeps the held window above it and logs `desktop surface put back` when something differed.
- `os_macos/hold.rs`: the own window is copied with `CGWindowListCreateImage` (found with `dlsym`) and, from 1 % not black, shown in a second borderless window above the surface; window number 0 is refused, so no other picture can be asked for.
- `examples/macos_fixture.rs`: the private `CGVirtualDisplay` classes are used there only (`grep -rl CGVirtualDisplay crates apps xtask/src` prints only that file).
- The held picture costs about 4 bytes per pixel of the display (some 60 MB on a 5K one) until it is released; reading it for the share takes one more copy for that moment. Not measured.

## Task Commits

1. **Task 1: the surface puts itself back, attach and drop cycles, fixture** - `48ba013d` (feat)
2. **Task 2: the held frame of a Heavy pause** - `ba881e5f` (feat), then `85346530` (fix)

Tracer feedback gate (automated verify only): Task 1's verify command was run again after its commit, exit 0, then Task 2 started.

## What was run

- Both verify commands of the plan, exit 0: `cargo test -p sucrose-platform` on Windows (the unit tests 379 passed, 0 failed; `macos_main_thread` prints `skipped, macOS only`), clippy on Windows, and in the Linux container (rustc 1.100.1) clippy native, `aarch64-apple-darwin` and `x86_64-apple-darwin` with `--all-targets`. Task 2's command was run again after `85346530`.
- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check` on Windows (before `85346530`, which changes a macOS-only file).
- The fixture on Windows prints `macOS only`. No Sucrose app was started, and no window was opened on this machine by these runs.
- Only read, not run: every macOS path (observers, put back, cycles, virtual display, fixture windows, capture, held window).

## Names later plans rely on

- Fixture commands and replies: `display add <w> <h> <scale>` → `display added <id>`; `display remove` → `display removed`; `window borderless <index>` | `window zoomed` | `window native` → `window shown pid=<pid>`; `window close` → `window closed`; `quit` → `quitting`; a failure → `error <reason>`. The end of stdin ends it.
- `window native` answers `window shown` also when fullscreen was not reached (stderr says `macos_fixture: entered fullscreen: false`); 06-12 decides by what covers the display.
- The fixture's path: `target/<profile>/examples/macos_fixture`.
- `SUCROSE_TEST_VIRTUAL_DISPLAY=1` asks for the second display checks; without it the line is `macos_main_thread: second display not tested`.
- `tests/macos_main_thread.rs`: `display_checks`, `second_display_checks`, `held_frame_checks`, `Fixture` (`start`, `send`), `wait_for_window_at`, `view_of`, `window_of`; the watchdog is 180 s.
- Runner lines: `macos_main_thread: display checks passed`, `macos_main_thread: held frame checks passed share=<n>`, `macos_main_thread: second display at <n>x checked`. Log line: `desktop surface put back`.
- `held_frame.rs`: `KEEP_SHARE`, `share_not_black`, `colour_offset`. `os_macos/hold.rs`: `Held`, `hold`, `raise`. `surface.rs`: `wallpaper_window`.

## For 06-13: the row "a Heavy pause without the capture permission" (06-REAL-MAC.md, not edited here)

- **Step:** Sucrose has no entry under System Settings > Privacy & Security > Screen Recording, the pause type is Heavy and a performance rule pauses the wallpaper.
- **Expected:** macOS asks for no permission, the desktop keeps the picture, and the renderer log says `heavy pause` with its `frame` share, not `heavy pause keeps the picture: no frame captured`.

This is expected, not proven: the hosted images allow every capture already.

## Decisions Made

See `key-decisions`. The D-044 amendment records the macOS way of holding the frame.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] A layer needs objc2-quartz-core**
- **Found during:** Tasks 1 and 2
- **Issue:** the layer whose contents are the picture, the backing scale of a screen or window and the event read of the fixture are behind crates or features that were not enabled.
- **Fix:** `objc2-quartz-core` added to the workspace dependencies (already in `Cargo.lock`, still 976 packages); the features `objc2-core-foundation` and `objc2-quartz-core` of objc2-app-kit, `CFData`, `CGDataProvider`, `CGImage`; a macOS dev-dependency block for what only the fixture and the test call. The root `Cargo.toml` was not in `files_modified`.
- **Committed in:** `48ba013d`, `ba881e5f`

**2. [Rule 1 - Bug] Alpha in the first byte would read a black picture as full of colour**
- **Found during:** Task 2
- **Issue:** `share_not_black` looks at the first three bytes of a pixel; where CoreGraphics stores alpha first, an opaque black pixel would count, and a black picture would be held.
- **Fix:** `colour_offset` picks the start of the colour bytes from the image's alpha and byte order; unit test `the_alpha_of_a_pixel_is_never_taken_for_colour`.
- **Committed in:** `ba881e5f`

**3. [Rule 1 - precaution] A newer CoreGraphics call replaced by the old one**
- **Found during:** second reading of `hold.rs`
- **Issue:** `CGImageGetByteOrderInfo` is newer than the other calls of the file, and its binding imports it without a weak link. Which macOS added it was not checked, so it may or may not exist at the 14.2 minimum.
- **Fix:** the byte order comes from `CGImageGetBitmapInfo`.
- **Committed in:** `85346530`

**4. [Rule 2 - Docs kept true] D-044 amended**
- `docs/DECISIONS.md` was not in `files_modified`; the amendment is appended to D-044. The `docs/FEATURES.md` rows are left to 06-29.
- **Committed in:** `ba881e5f`

### Other differences from the plan

- The second display checks run at 1x and at 2x, and also check that the window goes back when the same display returns. If the display comes back at another place, the test prints that and does not check the return.
- The order of the held window and the surface is read from `CGWindowListCreate` with the on-screen option, because `window_server_windows` lists off-screen windows too and does not promise an order.
- The held frame checks also move the surface and post a display change while a frame is held.
- A fifth share test (alpha order) beside the four named ones.

**Total deviations:** 4 auto-fixed (2 Rule 1, 1 Rule 2, 1 Rule 3). **Impact:** no change of scope.

## Issues Encountered

- A picture that is not 32 bits per pixel with 8 per channel is refused, so Heavy stays at Light there. Whether a wide-colour or HDR display of a real Mac gives such a picture for an ordinary window is not known; the renderer log would say `the picture of the desktop surface cannot be captured` with the format.
- The cargo warning `unused dependency tracing` of the Linux build is the open item already in deferred-items.md.

## Known Stubs

None.

## User Setup Required

None.

## Next: what is not proven yet

The code runs first at push 2 of Round B (06-13). The second display part also needs `SUCROSE_TEST_VIRTUAL_DISPLAY=1` in rust.yml, which 06-13 adds.

| Not proven | Runner line that will show it |
|---|---|
| A moved window comes back after a posted display and Space change | `moved away:`, `put back after a display change:`, `put back after a Space change:` |
| Five attach and drop cycles leave no window | `windows before the cycles <n>, after <n>` |
| The virtual display through the fixture at 1x and 2x, dpi and rectangles | `fixture: display add 1920 1080 <n> -> display added <id>`, `second display at <n>x checked` |
| A window AppKit moved goes back when the same display returns | `back on the returned display:` (or `the display came back at`) |
| The capture and the held window, and their order | `held frame share of a red surface <n>`, `held:`, `held frame share of a black surface <n>`, `held frame checks passed` |
| The fixture's borderless, zoomed and native windows | first used by 06-12 |
| A Heavy pause with mpv drawing under the held window, and its resume | 06-13 `a_heavy_pause_holds_the_picture_and_releases_it` |
| macOS posting the notifications by itself, two real displays, the capture without the permission | real Mac |

## Self-Check: PASSED

Commits `48ba013d`, `ba881e5f` and `85346530` are ancestors of HEAD; `hold.rs`, `held_frame.rs`, `macos_fixture.rs` and this file exist.
