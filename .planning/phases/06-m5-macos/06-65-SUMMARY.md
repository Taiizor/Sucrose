---
phase: 06-m5-macos
plan: 65
subsystem: platform
tags: [macos, rust, mouse, nsevent, cef, input-forwarding, inputdesktop, ci]

requires:
  - phase: 06-m5-macos
    provides: "06-54's d_mouse_free and d_mouse_where, the desktop surface and event loop of Rounds A and B, CEF on macOS of Round C"
provides:
  - "The mouse of macOS as LoopEvent::Input: register_raw_input with global monitors of NSEvent, cursor_position and press_lands_on_desktop"
  - "input::{HeldButtons, ClickCounter, LateReleases, desktop_in_front, legacy_messages} and Platform::desktop_in_front"
  - "CefHost::send_input with one half per OS; sucrose_platform::macos::{screen_point, double_click_interval}"
  - "The command input of macos_fixture and two CEF mouse tests (none run yet)"
affects: [06-66, 06-67, 06-68, 06-75]

actuals:
  # chars/4 over the diff of this plan's commits; the files read and the output are not counted.
  tokens: 39500
  tasks: 2
  commits: 4

plan_head_before: ddeb1820a8eccad86adb59764b15a457dc3dbd36
plan_head_after: 2ac9837e457a290f8a6e3a512ce48cc6def22c58
commits: 4

tech-stack:
  added: []
  patterns:
    - "An OS input source is split in two: a pure reader tested on every OS (input_mac.rs) and the calls into the OS (os_macos/input.rs)"

key-files:
  created:
    - crates/sucrose-platform/src/input_mac.rs
    - crates/sucrose-platform/src/os_macos/input.rs
  modified:
    - crates/sucrose-platform/src/input.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/os_macos/display.rs
    - crates/sucrose-platform/src/os_macos/event_loop.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/tests/macos_main_thread.rs
    - crates/sucrose-platform/examples/macos_fixture.rs
    - crates/sucrose-engine-cef/src/browser.rs
    - crates/sucrose-engine-cef/src/browser/window_mac.rs
    - crates/sucrose-engine-cef/src/engine.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/tests/macos_engines.rs
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md

key-decisions:
  - "The place of a mouse event is the pointer when the monitor handles it (NSEvent.mouseLocation), as on Windows; whether a button is held comes from the events alone"
  - "A release repeats the click count of its press, so each button's count is kept beside HeldButtons and ClickCounter"

requirements-completed: []

coverage:
  - id: D1
    description: "The conversions, the reader of the mouse events, the late release, the click count, the gate's answer and the Windows messages"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/input_mac.rs: a_cocoa_point_becomes_the_pixel_of_the_virtual_screen_and_back, a_press_on_the_dock_the_menu_bar_or_a_window_is_not_the_desktops, slow_wheel_steps_add_up_to_whole_pixels, a_move_without_a_button_releases_what_is_still_held (Linux)"
        status: pass
      - kind: unit
        ref: "crates/sucrose-platform/src/input.rs: a_press_whose_release_ended_elsewhere_is_released_with_the_next_move, a_drag_names_its_button_and_a_move_after_the_release_none, a_release_without_a_press_is_dropped, two_quick_presses_at_one_place_are_a_double_click, no_window_in_front_is_the_desktop_on_macos_only, the_windows_messages_of_an_event_are_the_legacy_ones (Linux)"
        status: pass
    human_judgment: false
  - id: D2
    description: "A Web or Url wallpaper played by CEF on macOS gets moves, buttons and the wheel as real events of Chromium, without a permission"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#cef_feels_the_mouse_behind_the_desktop; crates/sucrose-platform/tests/macos_main_thread.rs event_loop_checks"
        status: unknown
    human_judgment: true
    rationale: "Not run: the macOS code is compiled by the lint alone until push 4 (06-66). Trackpad and natural scrolling need a real Mac (06-66's rows)"
  - id: D3
    description: "With InputDesktop on, a press over a window, the Dock or the menu bar stays out of the page"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#a_press_on_a_window_stays_out_of_the_page_with_the_desktop_option"
        status: unknown
    human_judgment: true
    rationale: "Not run before push 4"
  - id: D4
    description: "Windows posts what it posted before, now through CefHost::send_input"
    verification:
      - kind: unit
        ref: "input.rs: the_windows_messages_of_an_event_are_the_legacy_ones; sucrose-engine-cef: a_burst_of_mouse_moves_queues_one_marker_and_keeps_the_newest_position, a_click_keeps_its_place_between_the_moves_around_it (Linux)"
        status: pass
    human_judgment: true
    rationale: "The Windows half of send_input is linted here, not run; it builds and runs first in CI at push 4"

duration: 20min
completed: 2027-01-01
status: complete
---

# Phase 6 Plan 65: The mouse of the Mac in a CEF page Summary

**A CEF wallpaper on macOS is now given the mouse's moves, three buttons and wheel through global NSEvent monitors and CEF's own mouse calls, behind the same filters as on Windows. No Mac has run any of it yet.**

## Performance

- **Duration:** about 20 min
- **Started:** about 2027-01-01T04:56Z
- **Completed:** 2027-01-01
- **Tasks:** 2 of 2
- **Files:** 17 (2 new)

## Accomplishments

- `input_mac.rs` (pure, tested on every OS) and `os_macos/input.rs`: monitors that exist only for a page that takes the mouse, the pointer, and the window that would get a press.
- `input.rs`: a release that ended on another display reaches the page with the next event (macOS only), the click count, and the legacy messages as one function.
- `CefHost::send_input`: Windows posts as before; macOS sends CEF mouse events placed by the browser's own view, so 2x displays and Span parts need no arithmetic.
- For the runners: `macos_fixture input ...` (refused unless `CI` is `true`), `cef_feels_the_mouse_behind_the_desktop`, `a_press_on_a_window_stays_out_of_the_page_with_the_desktop_option`, and `raw_input_checks` in the main thread test.

## Task Commits

1. **Task 1** (tracer, TDD): `4c734846` (test), `64ff397f` (feat)
2. **Task 2:** `f5882efc` (test)
- `2ac9837e` (docs): the wording of the FEATURES sentence

**RED:** against stubs, the 10 new unit tests failed at their assertions (43 passed, 10 failed). **GREEN:** 53 passed. The main thread test's new checks are macOS only and have no failing run. The GSD RED classifier reads no `cargo test` output and was not run.

Tracer: the plan's verify of Task 1 passed on the tree that was committed as `64ff397f`, before Task 2 began.

## What was run

- **Linux (this container):** `cargo test --workspace --locked` on the code of the last commit: 4858 passed, 0 failed, 97 ignored.
- **Verify of Task 1:** exit 0 (53 tests of the platform crate, 52 of the CEF crate, the Python checks, `Cargo.lock` unchanged, clippy). Its Docker part as native `cargo clippy` calls: 5 `Finished` lines, rustc 1.100.1.
- **Verify of Task 2:** exit 0 (the Python checks, clippy; native Docker part 3 `Finished` lines).
- **Lint of all systems** (`checks/lint.sh`: rustfmt, clippy for Linux, both Apple targets and Windows): clean on the code of the last commit.
- **Node:** the script of the listening page, run with stand-ins for `document` and `fetch`.
- **Not run:** anything on a Mac or on Windows.

## Unproven until push 4 (06-66)

- **The monitors.** That the renderer's monitors hear the fixture's events, and that `mouseLocation` gives the place within a point.
- **The window under the pointer.** `windowNumberAtPoint` and the level from `CGWindowListCopyWindowInfo` with `OptionIncludingWindow` alone. Apple's text names that option together with others. If it returns nothing, every press over a desktop icon window is held back with `InputDesktop` on; the second test fails then, and the `press lands on the desktop` line shows it.
- **The Dock.** The plan says: should macOS name the Dock's window of level 20 on the free desktop too, such a window counts only outside NSScreen's visible frame. That case is not written; the runner has to show first that it is needed.
- **CEF's events.** Trusted events, `:hover`, the drag, the double click (two presses posted well within the double click time), 40 pixels for a posted line, `contextmenu` on the right press with no menu window.
- **The fixture.** `CGEventCreateKeyboardEvent` is declared by hand (Escape).

## For 06-66

- rust.yml's step "macOS engine tests (Round C)" does not know the line `left out on this image` yet. No leg's flag is set, so the tests play; the step must learn the line with the flag.
- A WKWebView renderer on macOS registers the monitors already (its page takes input); its engine ignores the events until the WebKit half exists.
- The FEATURES input row says `first run at push 4 of Round D (06-66)`; it wants the run id.
- `06-REAL-MAC.md` got no row here: the plan leaves them to 06-66.

## Decisions Made

See `key-decisions`. No new entry in docs/DECISIONS.md.

## Deviations from Plan

**1. [Rule 3] `os_macos/display.rs` changed too.** The level of one window is read there, beside the other window list reads (`window_level`). It is not in `files_modified`.

**2. [CLAUDE.md] `docs/FEATURES.md` and `docs/ARCHITECTURE.md`** got their macOS sentences with the code. 06-66 and 06-75 write more.

**3. [Rule 2] Small additions.** A release carries its press's click count; a posted release clears an owed one, so none comes twice; a wheel value that is not a number is ignored.

**4. The tests assert a little more than written.** A move without a button has `buttons` 0, and the second test ends with a desktop press that must arrive, which shows that the Dock and menu bar presses were not kept out by another window being in front.

## Issues Encountered

- `sucrose-setup` asks `cursor_position` too. On macOS it now gets pixels of the virtual screen, while GPUI's display bounds there are points. Setup is not shipped on macOS; left as it is.

## Known Stubs

None. Keys are not read yet (06-67 replaces the info line), and WKWebView gets its mouse in 06-66; both are in the round's plans.

## User Setup Required

None.

## Names later plans rely on

- `sucrose-platform`: `input::{HeldButtons, ClickCounter, LateReleases}`, `macos::{screen_point, double_click_interval}`, `Platform::desktop_in_front`
- `sucrose-engine-cef`: `CefHost::send_input(&InputEvent, origin)`; `Input::send` in `window_mac.rs`
- `macos_fixture`: `input move|press|release|drag|wheel|key`, answered `input access=<true|false>`
- `macos_engines.rs`: `mouse_open` (`SUCROSE_TEST_MOUSE`), `post`, `on`, `listening`, `hears`, `listening_page`, `BOX`, `IN_BOX`
- Log line: `press not posted, another window takes it (InputDesktop)`; run line: `macos_main_thread: press lands on the desktop: middle <bool>, menu bar <bool>`

## Next

Push 4 in 06-66. MAC-03 stays open; 06-75 decides it from its table.

## Self-Check: PASSED

- Files: `input_mac.rs`, `os_macos/input.rs` and this summary found.
- Commits: `4c734846`, `64ff397f`, `f5882efc`, `2ac9837e` are ancestors of HEAD.
- Coverage block: `uat.classify-coverage` gives no errors (4 deliverables).
