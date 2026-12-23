---
phase: 06-m5-macos
plan: 14
subsystem: ui
tags: [macos, span, multi-monitor, appkit, nsview, ipc-protocol, placement]

requires:
  - phase: 06-09
    provides: "06-PROBE Round B verdict (run 51208480858): b_span_one_window no, b_span_slices both on all four images"
  - phase: 06-11
    provides: "the macOS desktop surface, its put-back and held frame"
  - phase: 06-13
    provides: "apps/sucrose/tests/macos_desktop.rs, the fixture driver and the virtual-display steps of rust.yml"
provides:
  - "Span as one renderer per monitor where one window cannot show a picture over several (macOS with separate Spaces)"
  - "Assignment.picture and ToRenderer::SetPicture (PROTOCOL_VERSION 18)"
  - "a macOS surface whose engine view can be larger than its window (sucrose_platform::attach_surface, move_surface)"
  - "the runner test span_shows_one_picture_over_two_displays (not run yet: push 3)"
affects: [06-17, 06-29, Round C, Round D, real-Mac session]

actuals:
  tokens: 31127
  tasks: 2
  commits: 3

commits: 3
plan_head_before: c5c9ac5f98438b1be0d4fd26289d298973a4a073
plan_head_after: 565fe0a7b71cd819a60536f016bc322671ab2780

tech-stack:
  added: []
  patterns:
    - "A surface's engine view is a subview of its window's content view, so its size and the window's can differ"
    - "A new field of a message the service already sends to running renderers gets its own appended variant; Windows keeps receiving the old one"

key-files:
  created: []
  modified:
    - apps/sucrose/src/placement.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/render/app.rs
    - apps/sucrose/tests/macos_desktop.rs
    - crates/sucrose-ipc/src/protocol.rs
    - crates/sucrose-engine-vlc/tests/window.rs
    - crates/sucrose-engine-mpv/src/macos.rs
    - crates/sucrose-engine-mpv/tests/macos_render.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/geometry/mac.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/os_macos/display.rs
    - crates/sucrose-platform/src/os_macos/surface.rs
    - crates/sucrose-platform/tests/macos_main_thread.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md

key-decisions:
  - "D-075: Span on macOS is one part per monitor while displays have separate Spaces; Assignment.picture carries the union, PROTOCOL_VERSION 18"
  - "The engine view is always a subview of the content view, so a running engine keeps its view while a picture comes or goes"
  - "A part draws the whole picture at its window's backing scale: beside a 1x display a 2x one draws the union at 2x"

patterns-established:
  - "OS facts that decide placement are Platform methods read once by the service (one_window_spans_monitors)"

requirements-completed: []

coverage:
  - id: D1
    description: "Placement: Span gives one target per monitor where one window cannot span, one target over the union elsewhere; span_parts gives the union for two or more monitors"
    requirement: "MAC-01"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/placement.rs#span_over_separate_spaces_is_one_part_per_monitor_of_one_theme, span_with_one_window_stays_one_target, one_monitor_needs_no_parts"
        status: pass
    human_judgment: false
  - id: D2
    description: "Protocol 18: Assignment.picture and the appended SetPicture (wire index 17) survive the wire"
    verification:
      - kind: unit
        ref: "crates/sucrose-ipc/src/protocol.rs#set_picture_keeps_its_wire_index_and_survives_the_wire, an_assignment_with_a_picture_survives_the_wire"
        status: pass
    human_judgment: false
  - id: D3
    description: "Service: every part carries the union; a changed, gained or lost picture reaches running renderers without a restart and is caught up after a Hello; Windows is sent SetRect only"
    requirement: "MAC-01"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/service.rs#a_split_span_gives_every_renderer_the_same_picture, a_changed_union_reaches_every_part_without_a_restart, a_picture_comes_and_goes_without_a_restart, a_picture_changed_during_the_hello_is_caught_up"
        status: pass
    human_judgment: false
  - id: D4
    description: "macOS surface: the engine view as large as the picture, placed so that the window shows its monitor's part"
    requirement: "MAC-01"
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/geometry/mac.rs#parts_of_displays_of_uneven_height_take_their_place_from_the_pictures_bottom, parts_of_displays_of_mixed_scales_and_negative_origins_are_placed_in_points"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/macos_desktop.rs#span_shows_one_picture_over_two_displays"
        status: unknown
    human_judgment: true
    rationale: "The AppKit code was only linted for both Apple targets; it first runs on a runner at push 3, and the seam between real displays needs the real Mac"
  - id: D5
    description: "D-075, the FEATURES and ARCHITECTURE sentences and the real-Mac rows RM-27 and RM-28"
    verification:
      - kind: other
        ref: "plan 06-14 Task 2 verify command (greps of DECISIONS.md and FEATURES.md)"
        status: pass
    human_judgment: false

duration: 15 min
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 14: Span over separate Spaces Summary

**Span is one picture over all monitors on macOS too: one renderer per monitor whose engine view is as large as the union of the monitors and clipped to the monitor's part (protocol 18), proven on Windows for placement, protocol and service and not yet run on a Mac**

## Performance

- **Duration:** 15 min
- **Started:** 2026-12-23T04:44:36Z
- **Completed:** 2026-12-23T04:59:35Z
- **Tasks:** 2
- **Files modified:** 19

## Accomplishments

- Where `Platform::one_window_spans_monitors()` is false (macOS, "Displays have separate Spaces" on), Span places one renderer per monitor with the one theme; they are one group (time base and sound, D-043).
- Each assignment carries the union in `Assignment.picture`; `ToRenderer::SetPicture` changes it in a running renderer (union changed, monitor came or went, Duplicate and Span swapped). Windows is sent what it was sent before.
- The macOS surface's engine view is now a subview of the content view: it fills the window, or is as large as the picture.

## Task Commits

1. **Task 1: One Span theme becomes one part per monitor** - `e6366091` (feat, tracer)
2. **Task 2: The proof on two displays, the decision and the docs** - `fe2a7197` (test), `565fe0a7` (test)

Tracer feedback gate: the Task 1 verify command was run again after its commit and passed (interactive run, `end-of-phase`, automated verify only), so no checkpoint.

## Decision number

**D-075** (D-074 was the last one before this plan).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] The Span runner test could have passed without testing the split**
- **Found during:** Task 2
- **Issue:** the test takes its mode from the service's log; a wrong `one_window=true` on a runner would have given one renderer and a pass.
- **Fix:** in that branch the test now requires the preference `com.apple.spaces spans-displays` to be 1.
- **Committed in:** `565fe0a7`

### Other differences from the plan

- The runner test does more than the plan asked: after the two parts it removes the second display and adds it again, so that a picture is lost and gained by a running renderer on macOS, and it checks each part's first-frame size against the union times the display's scale.
- The macOS surface logs `the view of the desktop surface placed` (with `view_x`, `view_y`, `view_width`, `view_height`, `picture`) on every move, for that test; the attach line also gained `view_points=`.
- `DesktopSurface::attach_part` and `set_part` are crate-private: callers use `attach_surface` and `move_surface`.
- Files outside `files_modified`: `geometry/mac.rs` (the pure `part_frame` and its tests), `os_macos/display.rs`, comments that said "content view" in `sucrose-engine-mpv` and two macOS tests, and `06-REAL-MAC.md` (rows RM-27 and RM-28).
- One test more than the plan named: `one_window_spans_and_a_part_of_a_picture_is_unsupported_outside_macos` in `sucrose-platform`.

**Total deviations:** 1 auto-fixed (Rule 2). **Impact:** test only; no behaviour outside the plan.

## Issues Encountered

- Two of the new service tests failed once in the first run: the test helper `sent_to` returns everything sent since the start. The tests got a helper of their own; the service code did not change.
- The Linux container still warns `unused dependency tracing` for the `sucrose-platform` manifest, as in earlier rounds' logs (not this plan's).

## What was run

Here, on Windows: both task verify commands (Task 1's also after its commit); `cargo test -p sucrose --no-fail-fast` (all targets 0 failed; 1247 unit tests of the bin passed, 2 ignored) and `cargo test -p sucrose-ipc` (0 failed) on the tree of `fe2a7197`; `cargo test -p sucrose-platform` (0 failed) on the tree of Task 1; `cargo fmt --all --check` and clippy of the workspace on the tree of `fe2a7197`, and of `sucrose` again after `565fe0a7`. `macos_desktop.rs` was type-checked and linted on Windows as a temporary copy with `sucrose_platform::macos` stubbed, then removed. In the Linux container: clippy of `sucrose-platform` for both Apple targets (on the final platform sources) and of `sucrose-platform` and `sucrose-ipc` natively.

Not run here: any macOS code, `cargo test --workspace` (the orchestrator's gate) and the ignored desktop tests. No Sucrose app was started outside `cargo test`. `Cargo.lock` has 976 packages.

## Names later plans rely on

No plan name was renamed.

- Platform: `Platform::one_window_spans_monitors`, `sucrose_platform::{attach_surface, move_surface}`; macOS crate-private `DesktopSurface::{attach_part, set_part}`, `geometry::mac::part_frame`
- Service and renderer: `placement::span_parts`, `Placement::targets(monitors, one_window)`, `Fleet::{one_window, picture}`, `place_message`, `render::{place_surface, rect_px}`
- Protocol: `Assignment.picture`, `ToRenderer::SetPicture { rect, picture }` (wire index 17), `PROTOCOL_VERSION` 18
- Log lines: `Span uses one renderer per monitor` (service), `picture=` on `desktop surface attached`, `the view of the desktop surface placed`
- Test: `span_shows_one_picture_over_two_displays` (helpers `union_bounds`, `attached_picture`, `wait_view`, `spaces_span_displays`), screenshots `span-1.png` and `span-2.png`; it runs in the existing "macOS desktop tests (Round B)" step, so rust.yml is unchanged
- **For Round C (web engines):** an engine that sizes itself from the assignment's `rect` must use `picture` when it is set; the renderer hands its pump `rect` only.
- **For Round D (input):** positions forwarded to a page of a part are relative to `picture`, not to `rect`.

## Requirements

MAC-01 and MAC-04 are not marked: only 06-29 decides them, from its table. `requirements-completed` is empty and REQUIREMENTS.md is unchanged.

## User Setup Required

None.

## Known Stubs

None.

## Threat Flags

None. The two rectangles cross the service's private socket (T-06-38, accepted). No new package (T-06-SC).

## Next: what is not proven yet

| Not proven | Where it will be |
|---|---|
| Two parts of one picture on two displays: the view's size, its place, both windows | push 3 (06-17): `macos desktop: span mode one_window=false renderers=2`, `span picture`, `span_shows_one_picture_over_two_displays passed`, `span-1.png`, `span-2.png` |
| A picture lost and gained by a running renderer (the view resized under the OpenGL context) | the same test: the `the view of the desktop surface placed` lines |
| `screensHaveSeparateSpaces` read by the service before it has an NSApplication | the same test: `one_window=false` |
| Every macOS surface now draws into a subview of a layer-backed, clipping content view, also without a picture: the first frame, the held frame and the Retina size | push 3: `macos_tracer`, the other `macos desktop` tests (`held frame`, `retina`), `macos_main_thread` |
| The held frame of a Heavy pause of a part (it is taken of the window, read from the code) | no runner line |
| The seam between two real displays of different scale; the one-window path with separate Spaces off | RM-27, RM-28 |

## Next Phase Readiness

06-15 can go on. Push 3 is the first run of this plan's AppKit code; the FEATURES sentence says "built, two displays not proven yet" until 06-17 puts the run id there.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-23*

## Self-Check: PASSED

The three commits are ancestors of HEAD and the files named above exist. This covers files and commits only; what has not run is listed under "Next".
