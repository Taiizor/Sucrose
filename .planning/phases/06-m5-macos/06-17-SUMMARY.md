---
phase: 06-m5-macos
plan: 17
subsystem: ui
tags: [macos, tray, menu-bar, nsstatusitem, tray-icon, muda, appkit, nssavepanel, span, ci]

requires:
  - phase: 06-13
    provides: "the macOS desktop steps, fixture driver and evidence upload of rust.yml"
  - phase: 06-14
    provides: "Span as one part per monitor (protocol 18) and span_shows_one_picture_over_two_displays"
  - phase: 06-15
    provides: "Stay Awake, battery and GPU reads of macOS and tests/macos_reads.rs"
  - phase: 06-16
    provides: "the save panel, Quick Look thumbnails, language, folders and clock of macOS"
provides:
  - "The macOS menu bar icon with the service's whole menu (menu_book.rs shared with Windows, os_macos/tray.rs, TrayImages)"
  - "Round B push 3: the macOS code of 06-14 to 06-17 ran on the three hosted macOS images (run 51282086036)"
  - "Review fixes to 06-14, 06-15 and 06-16, and a save panel that macOS cannot make no longer ends Sucrose"
affects: [06-25, 06-29, Round C, Round F, real-Mac session]

actuals:
  tokens: 41265
  tasks: 3
  commits: 25

commits: 25
plan_head_before: 910a1d50c9d624ccbfebf27632f4b130fdf4c8fd
plan_head_after: 38d73c404c14badfbde9beaeff8c55f32c792252

tech-stack:
  added: ["tray-icon 0.26.1 and image for sucrose-platform on macOS (both already in Cargo.lock; 976 packages)"]
  patterns:
    - "One MenuBook fills the native menu of both trays, so the two menus cannot differ"
    - "A factory that AppKit may answer with nil is asked through msg_send as an Option: a binding's panic inside a callback ends the process"
    - "AppKit objects made or listed outside a run loop callout go into an autorelease pool of their own"
    - "A runner check reads AppKit state itself and prints what it measured, so one failing run explains itself"

key-files:
  created:
    - crates/sucrose-platform/src/menu_book.rs
    - crates/sucrose-platform/src/os_macos/tray.rs
    - apps/sucrose/assets/TrayIconTemplate.png
  modified:
    - crates/sucrose-platform/src/os_windows/tray.rs
    - crates/sucrose-platform/src/os_macos/event_loop.rs
    - crates/sucrose-platform/src/os_macos/save_dialog.rs
    - crates/sucrose-platform/src/os_macos/thumbnail.rs
    - crates/sucrose-platform/src/os_macos/display.rs
    - crates/sucrose-platform/src/os_macos/gpu.rs
    - crates/sucrose-platform/src/geometry/mac.rs
    - crates/sucrose-platform/tests/macos_main_thread.rs
    - crates/sucrose-platform/tests/macos_reads.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/notices.rs
    - apps/sucrose/tests/macos_desktop.rs
    - .github/workflows/rust.yml
    - docs/FEATURES.md
    - docs/MEASUREMENTS.md
    - docs/ARCHITECTURE.md

key-decisions:
  - "The macOS menu belongs to the NSStatusItem and tray-icon's click view is taken off the button, so AppKit opens the menu for every way of pressing it"
  - "An open menu is closed when the loop is asked to stop; the tray is not dropped early"
  - "macOS builds the first tray on the loop's first turn; Windows builds it where it did"
  - "A save panel macOS cannot make is logged only and not asked for a second time: the call held the main thread for a minute"
  - "The window server check accepts that macOS 26 lists no status window under the process"

requirements-completed: []

coverage:
  - id: D1
    description: "The macOS menu bar shows the template image 18 points high with the service's menu, dims it while a rule holds the wallpaper, keeps the tooltip whole, names the button and leaves the process without a Dock icon"
    requirement: MAC-04
    verification:
      - kind: e2e
        ref: "crates/sucrose-platform/tests/macos_main_thread.rs#tray_checks (run 51282086036, three macOS legs)"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/service.rs#the_template_image_is_black_with_alpha_only; apps/sucrose/src/notices.rs#a_macos_tooltip_shows_the_status_and_the_notice_whole; crates/sucrose-platform/src/icon.rs#without_a_limit_the_tooltip_keeps_every_character"
        status: pass
    human_judgment: true
    rationale: "How the icon looks on a light, dark, pressed or dimmed bar and beside a notch is judged on a real Mac (06-UI-SPEC V10, E10)"
  - id: D2
    description: "The menu opens on a press of the status item and an open menu does not hold the loop"
    requirement: MAC-04
    verification:
      - kind: e2e
        ref: "macos_main_thread.rs#press_checks: 4 rows and 3 rows on the three legs of run 51282086036, the loop ended 10 to 140 ms after it was asked to"
        status: pass
    human_judgment: true
    rationale: "The test presses the button from code; a click, the keyboard, VoiceOver and a right click were not tried by a person"
  - id: D3
    description: "Windows keeps its icon, grey icon, menu ids, default item and tooltip"
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/os_windows/tray.rs (7 tests) and src/menu_book.rs (2 tests); apps/sucrose service::, notices:: and tray_menu:: tests; CI check (windows-latest, x86_64) and (windows-11-arm, aarch64) of run 51282086036"
        status: pass
    human_judgment: false
  - id: D4
    description: "Stay Awake's assertion, the power, GPU, language, folder, clock and thumbnail reads answer on macOS"
    requirement: MAC-01
    verification:
      - kind: integration
        ref: "crates/sucrose-platform/tests/macos_reads.rs and power::mac::tests::the_power_state_of_this_mac_can_be_read (run 51282086036, three macOS legs)"
        status: pass
    human_judgment: true
    rationale: "A real battery, a Mac with two GPUs and Stay Awake through the running service were not run"
  - id: D5
    description: "One Span picture over two displays, each part where the union puts it"
    requirement: MAC-01
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_desktop.rs#span_shows_one_picture_over_two_displays (run 51282086036, three macOS legs, 0 of 24 points differ on each display)"
        status: pass
    human_judgment: true
    rationale: "The second display is a virtual one; the seam between real displays of different scale needs a real Mac (RM-27)"
  - id: D6
    description: "A save panel that macOS cannot make gives no file and Sucrose goes on"
    requirement: MAC-04
    verification:
      - kind: e2e
        ref: "macos_main_thread.rs#save_panel_checks on macos-26-intel of run 51282086036: the panel could not be made, the asking thread got nothing"
        status: pass
    human_judgment: true
    rationale: "The main thread was blocked for 60 s on that image; whether a real Mac ever does this is open"
  - id: D7
    description: "The review fixes to 06-14, 06-15 and 06-16"
    requirement: MAC-01
    verification:
      - kind: unit
        ref: "service.rs#a_removed_split_span_leaves_no_picture_for_per_display; geometry/mac.rs#a_union_with_its_centre_on_no_display_belongs_to_the_one_it_covers_most"
        status: pass
    human_judgment: true
    rationale: "The one-window path, the panel's level and the activation going back are not proven on a Mac"
  - id: D8
    description: "FEATURES and MEASUREMENTS say what the CI record shows"
    verification:
      - kind: other
        ref: "06-17-PLAN.md Task 3 automated verify command (exit 0)"
        status: pass
    human_judgment: false

duration: 2h 25m
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 17: Sucrose in the macOS menu bar Summary

**Sucrose has its menu bar icon on macOS with the same menu as on Windows, opened by AppKit from the status item, and the macOS code of 06-14 to 06-17 ran on the three hosted macOS images (CI run 51282086036; virtual second display, debug build). The run as a whole is red because of one Windows i686 test that is known to be load sensitive.**

## Performance

- **Duration:** 2h 25m wall clock, much of it waiting for reviews and CI
- **Started:** 2026-12-23T06:20:27Z
- **Completed:** 2026-12-23T08:45:00Z
- **Tasks:** 3 of 3
- **Files:** 3 created and 25 changed, in 25 commits before the plan metadata

## Accomplishments

- `os_macos/tray.rs` puts the Brand kit's template image (copied unchanged, sha256 checked) in the menu bar; `menu_book.rs` holds the menu model both trays use; `Tray::new` takes `TrayImages` and `set_paused` replaces `set_icon`.
- The menu stays on the status item, so a press of the button opens it, an open menu does not hold up a quit, and the button has an accessible name.
- Push 3 proved Stay Awake's assertion, the reads of 06-15 and 06-16, the tray and the Span picture on the runners.
- Sixteen findings from reviews of 06-14 to 06-17 and one defect from the first push are fixed.

## Task Commits

| What | Commit |
|---|---|
| fix(06-14): stale Span union; union off-centre; separate Spaces read order; Span picture check | `f145ccb0`, `eeefcd01`, `39eece58`, `47bed899` |
| fix(06-16): QuickLookThumbnailing loaded at the first thumbnail | `36069010` |
| fix(06-16): Quick Look 30 s; save panel check 30 s; panel level; activation back | `6430bf29`, `ed4b1ab1`, `98e86a84`, `5f6fd97e` |
| fix(06-15): reads on stderr; own assertion only; no Metal on Apple silicon | `bbb487e1`, `a0dbbde9`, `fd4bb790` |
| **Task 1 (tracer):** the tray on macOS | `27028689` |
| **Task 2:** the runner check | `f11eceef`, `93dcc873` |
| test(06-17): the long reason test on macOS | `eee3c3d5` |
| fix(06-17): menu on the status item; pools; close an open menu; runner check; tray on a running loop | `5f069b1c`, `cde2eb7a`, `4fd75a9c`, `2252d406`, `358b468b` |
| fix(06-17): no save panel; screen values; the check without a panel | `40438192`, `184dd9f8`, `b9f22398` |
| **Task 3:** the record in the docs | `38d73c40` |

Tracer feedback gate (`end-of-phase`, automated verify only): Task 1's verify command was run again after its commit, exit 0, then Task 2 started. The orchestrator pushed; this executor pushed nothing.

## CI runs

Push 3 took one push and one of its two repeats. Records: `target/vlog/06-17-ci-51282086036.txt` and `target/vlog/06-17-ci.txt` (not committed).

**Run 51272336570** (push 3, `93dcc873`): red. fmt, deny, ubuntu x86_64 and aarch64, windows x86_64, i686 and arm64, macos-latest and macos-15-intel = success; check (macos-26-intel, x86_64) = failure, step Test only: `unexpected NULL returned from +[NSSavePanel savePanel]`, after which the test process died with SIGSEGV.

**Run 51282086036** (first repeat, `b9f22398`), attempt 1:

| Job | Conclusion |
|---|---|
| fmt | success |
| deny | success |
| check (ubuntu-latest, x86_64) | success |
| check (ubuntu-24.04-arm, aarch64) | success |
| check (windows-latest, x86_64) | success |
| check (windows-latest, i686) | **failure** |
| check (windows-11-arm, aarch64) | success |
| check (macos-latest, aarch64) | success |
| check (macos-15-intel, x86_64) | success |
| check (macos-26-intel, x86_64) | success |

**The run's own conclusion is failure.** The i686 job failed in step Test on `an_engine_change_restarts_the_running_wallpaper_on_the_engine_chosen` (`apps/sucrose/tests/portal.rs:1071`, "1 slot(s) had to log 1 start(s) each, seen [(0, 0)]"), the known load-sensitive CEF start on that runner (also in runs 50110085583 and 51231648717), not caused by this round. The orchestrator started a rerun of that job; it was still in progress when this was written.

Each macOS leg: 4402 passed, 0 failed, 105 ignored.

**Named lines** (the full set is in the record):

| Line | macos-latest | macos-15-intel | macos-26-intel |
|---|---|---|---|
| `SIGTERM is taken only on request`, `notification`, `power-off`, `surface`, `display`, `held frame`, `foreground checks passed` | yes | yes | yes |
| `foreground read avg_us=` | 381 | 1358 | 815 |
| `tray checks passed` | yes | yes | yes |
| status item on macOS, listed by the window server | 26, no | 15, yes | 26, no |
| `status button views [], accessibility label Some("Sucrose")` | yes | yes | yes |
| a press opened `Some(4)`, then `Some(3)` rows; loop ended after | 17, 11 ms | 140, 50 ms | 20, 11 ms |
| `windows after one tray`, `after five more` | 3, 3 | 4, 4 | 3, 3 |
| `tray measurement` rss KiB before, shown | 36544, 44784 | 15376, 21496 | 18104, 24776 |
| `save panel checks passed` | yes | yes | **no**: `the save panel could not be made on this image`, the call took 60 s and answered nothing |
| `macos_reads`: nine tests ok, and the power state test | yes | yes | yes |
| `tone video thumbnail` | 480x270 | none (OS error 0) | none (OS error 0) |
| `macos desktop: span mode one_window=false renderers=2` | yes | yes | yes |
| `span_shows_one_picture_over_two_displays passed`, 0 of 24 points wrong on each display | yes | yes | yes |

**Span: two displays were seen** on all three legs (the second one virtual). The orchestrator looked at both pictures of macos-latest of run 51272336570, this executor at those of run 51282086036: a block starts on the first display and ends on the second.

**Not run, with its reason:**

- macos-26-intel: `native fullscreen not reached on this image, its rule is not tested` (as in 06-13; RM-25).
- macos-26-intel: the save panel itself.

## Decisions Made

See `key-decisions`. No entry was added to `docs/DECISIONS.md` (D-075 is still the last one).

## Deviations from Plan

### Asked by the orchestrator: fixes to earlier plans

All were checked against the code first; none of the claims was wrong.

**1. [Rule 1 - Bug] 06-14: a split Span left its union behind.** After Remove wallpaper with no per-display assignment left, the mode change applies no snapshot, and the next Per display Use showed a slice. The test fails without the fix. `f145ccb0`

**2. [Rule 1 - Bug] 06-14: a union with its centre on no display did not attach.** The display covered most holds it now. `eeefcd01`

**3. [Rule 1 - Bug] 06-14: separate Spaces was read before NSApplication existed.** Whether that mattered on a Mac is unproven. `39eece58`

**4. [Rule 2 - Missing] 06-14: the Span test could pass with the same half or black on both displays.** It compares each view's place with the union and samples both screenshots. `47bed899`

**5. [Rule 2 - Missing] 06-16: QuickLookThumbnailing was loaded into every process.** `dlopen` at the first thumbnail. `36069010`

**6. [Rule 1 - Bug] 06-16: a cold Quick Look could exceed 10 s.** 30 s, and the error domain is logged. Stop Creating is looked at only after Quick Look answered, so it can now wait up to 30 s. `6430bf29`

**7. [Rule 1 - Bug] 06-16: the save panel check failed a panel later than 10 s.** `ed4b1ab1`, replaced by `b9f22398`.

**8. [Rule 1 - Bug] 06-15, 06-16: libtest swallowed the runner values.** They go to stderr (the power line is `macos_reads: power state`), and the crash report filter takes `macos_reads`. `bbb487e1`

**9. [Rule 1 - Bug] 06-16: the panel of an accessory application could get lost behind windows.** Modal panel level. `98e86a84`

**10. [Rule 1 - Bug] 06-16: the service stayed the active application after the panel.** The application that was in front gets the activation back. `5f6fd97e`

**11. [Rule 2 - Missing] 06-15: every service start loaded Metal on Apple silicon.** It answers false without Metal there. On Intel the devices are still listed once, at the first read of the capabilities, which are one struct built whole; deferring that is not simple. `fd4bb790`

**12. [Rule 1 - Bug] 06-15: the assertion test counted any assertion of its process.** `a0dbbde9`

### Asked by the orchestrator: fixes to this plan

**13. [Rule 2 - Missing] The menu opened only for a mouse on tray-icon's overlay view.** tray-icon 0.26.1 gives the status item a menu only during a click of its own view, so the keyboard and VoiceOver could not open it. The view is taken off and the menu set on the item. This also removes the view's mouse handlers. `5f069b1c`

**14. [Rule 1 - Bug] The status item's window stayed after a drop.** Run 51272336570 printed "4 after one tray, 9 after five more"; with pools around the tray and the test's window lists it is 3 and 3 or 4 and 4. `cde2eb7a`, `2252d406`

**15. [Rule 1 - Bug] A quit waited for an open menu.** The loop closes the menu when it stops. `4fd75a9c`

**16. [Rule 1 - Bug] The first tray was built before the loop ran**, against tray-icon's documentation. `358b468b`

**17. [Rule 1 - Bug] A nil save panel ended the process** (run 51272336570). Asked for as an optional: a warning, the activation back, no file. The service logs `Create Log File: the save dialog gave no file`. The log bundle's failure path needs a destination, so there is none to use: log only. No second attempt. `40438192`, `b9f22398`

**18. [Rule 2 - Missing] `NSScreen` `deviceDescription` and `localizedName` are read as optional**, for the same class of panic. `184dd9f8`

### Found while executing

**19. [Rule 1 - Bug] tray-icon keeps every icon event in a channel unless a handler is set.** The plan said no `TrayIconEvent` handler; macOS sets one that drops them. Since fix 13 the view that sends them is off the button; the handler stays.

**20. [Rule 3 - Blocking] muda panics off the macOS main thread.** The `MenuBook` tests run on Windows only.

**21. [Rule 1 - Bug] An older test (02-09) would have failed on macOS** (`a_long_reason_is_cut_to_127_utf16_units_in_the_tooltip`), which the plan did not list. It names the limit. `eee3c3d5`

### Other differences from the plan

- On macOS 26 the window server lists no status window under the process (I take it that Control Center draws the items there; not verified), so the runner check accepts that from macOS 26 on and says so.
- Files outside `files_modified`: those of the fixes above, `.github/workflows/rust.yml`, the root `Cargo.toml` (a comment), `docs/ARCHITECTURE.md` and `deferred-items.md`.

**NULL check of this round's macOS code** (calls whose objc2 binding panics on NULL): guarded `+[NSSavePanel savePanel]` and the two `NSScreen` values. Already optional: frontmost application, bundle id, URLs, content view and layer, the Quick Look request, generator and image, the window list, display mode and UUID, power sources, status button and image. Left non-optional because they are judged unable to be nil: the screen list, the shared singletons, string, array, window and view constructors, the Metal device list and names, `NSError.domain`. Inside tray-icon, not guardable without a fork: the unwrap of the status item's button and of the image of our PNG. The check was a search by method name and reading, not a proof.

**Total deviations:** 21. **Impact:** Windows behaviour is unchanged; one log line of the service is worded differently on every OS.

## Issues Encountered

- The first run of push 3 was red on macos-26-intel (above).
- The i686 job of the repeat failed on the known CEF start (above).

## What was run

Here, on Windows: the Task 1 verify (twice), the Task 2 verify (again after the last code change), the Task 3 verify (exit 0); `cargo test -p sucrose-platform -p sucrose-sysinfo -p sucrose --no-fail-fast` on `b9f22398` (1938 passed, 0 failed, 96 ignored); `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings`; the `sucrose` unit tests once with the tooltip limit forced off, as on macOS. `macos_desktop.rs` was type-checked and linted as a temporary copy with the macOS items stubbed, and its screenshot check was run on synthetic pictures. In the Linux container: clippy for both Apple targets (`sucrose-platform`, `sucrose-sysinfo`) and of the workspace natively.

Not run here: any macOS code, `cargo test --workspace` (the orchestrator's gate), `cargo deny check` locally. Read, not run: the job logs, artifacts and screenshots. No Sucrose app was started on the maintainer's machine outside `cargo test`. `Cargo.lock` has 976 packages.

## Names later plans rely on

No plan name was renamed.

- Platform: `TrayImages { ico, ico_paused, template_png }`, `Tray::new(images, paused, tooltip, entries, on_action)`, `Tray::set_paused`, `menu_book::{MenuBook, install_handlers, wire, rewire, unwire}`, `icon::{tooltip_limit, truncate_to}`, macOS `tray::close_menu`
- Service: `TRAY_IMAGES`, `tray_paused`, `notices::tooltip_within`
- Tests: `a_paused_tray_takes_the_grey_icon_file`, `without_a_limit_the_tooltip_keeps_every_character`, `a_macos_tooltip_shows_the_status_and_the_notice_whole`, `the_template_image_is_black_with_alpha_only`; `tray_checks` and `press_checks` in `macos_main_thread.rs`
- Runner lines: `tray checks passed`, `tray measurement rss_kib_before=... rss_kib_shown=...`, `a press of the status item opened ...`, `windows after one tray ...`, `save panel checks passed` or `the save panel could not be made on this image`

## Rows for 06-REAL-MAC.md (06-25 enters them)

From this plan:

1. The menu bar icon on a light and on a dark bar, pressed, and dimmed while a rule holds the wallpaper; a notched or full menu bar that hides it (06-UI-SPEC V10, E10).
2. The menu by click, also over a fullscreen application.
3. The menu by keyboard (move focus to the menu bar) and with VoiceOver; the item is read as "Sucrose".
4. A click at the very top edge of a notched display opens the menu.
5. A right click opens the menu (expected from AppKit for an item with a menu; no runner check).
6. With the menu open after a click, quit Sucrose from outside (`kill`): the service ends at once.
7. With a right-to-left system language the menu is mirrored.

From 06-15:

8. Stay Awake through the running service: with the setting on and a wallpaper playing, `pmset -g assertions` lists "Sucrose: a wallpaper is playing"; with it off, or a rule pausing, it does not.
9. (RM-29, the real battery and Low Power Mode, is already entered.)

From 06-16:

10. The save panel of Create Log File comes in front of other windows, a name can be chosen, and afterwards typing goes back to the application that was in front.
11. **The log bundle question:** the bundle is written to `<chosen>.zip.tmp` and renamed, and the panel's consent may cover only the chosen file. Create Log File onto the Desktop: expected no question or one question about the Desktop folder, and a finished file.
12. The panel appears at once; if macOS makes none, the log says so and how long the menu bar icon did not answer.
13. An https address opens in the browser, and macOS accepts the Login Items pane address.
14. A theme created from a GIF and from a video gets its cover (the hosted Intel images drew none for the tone AVI).

## Requirements

MAC-01 and MAC-04 are not marked: only 06-29 decides them, from its table. `requirements-completed` is empty and REQUIREMENTS.md is unchanged.

## User Setup Required

None.

## Known Stubs

None. `Tray::set_rtl` does nothing on macOS by design: macOS mirrors native menus by the system language.

## Threat Flags

None. A system framework is opened by its fixed absolute path; no new package (T-06-SC); the menu answers only for the items it holds (T-06-42).

## Open points

- A save panel macOS cannot make holds the service's main thread for a minute (`deferred-items.md`, row 12 above).
- The windows i686 CEF start test (`deferred-items.md`).
- Quick Look drew no thumbnail of the tone AVI on the two Intel images.

## Next: what is not proven yet

| Not proven | Where it will be |
|---|---|
| The look of the icon and the menu reached by a person | rows 1 to 7 |
| Stay Awake through the service; a real battery; a Mac with two GPUs | row 8, RM-29; no machine for two GPUs (D-01) |
| Span over real displays; the one-window path with separate Spaces off | RM-27, RM-28 |
| The save panel on a real Mac, choosing a name, the activation going back | rows 10 to 12 |
| A screen whose values are nil | no runner line: not seen anywhere |

## Next Phase Readiness

06-18 can go on. 06-25 enters the rows above.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-23*

## Self-Check: PASSED

The three new files and this file exist, and the 25 commits from `f145ccb0` to `38d73c40` are ancestors of HEAD. This covers files and commits only; what has not run is listed under "Next".
