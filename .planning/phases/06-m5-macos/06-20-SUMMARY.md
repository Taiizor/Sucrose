---
phase: 06-m5-macos
plan: 20
subsystem: ui
tags: [macos, gpui, dialogs, desktop-icons, os-wallpaper, spaces, capabilities, portal-protocol, review-fixes]

requires:
  - phase: 06-18
    provides: "IconsKeeper, Desktop/State.json and Hide desktop icons below the Portal"
  - phase: 06-19
    provides: "SpacedOps, the picture records, os_wallpaper_restorable and previous_unknown"
  - phase: 06-15
    provides: "keep_awake on macOS, so the Stay Awake row works there"
provides:
  - "The Finder restart dialog and the Background Image warning, with desktop_icons and os_wallpaper true on macOS"
  - "Capabilities::os_slideshow (Windows only) and the slideshow controls that say no on macOS"
  - "PortalEvent::BackgroundImagePreviousUnknown, sent once for each turn off"
  - "Seven review findings of 06-18 and 06-19 fixed"
affects: [06-21, 06-25, 06-27, 06-28, 06-29, Round E uninstall, Round F captures, real-Mac session]

actuals:
  tokens: 57559
  tasks: 2
  commits: 9

commits: 9
plan_head_before: 086df7fc4a51ed944fc9336a4ff6859b3300075d
plan_head_after: 27bc4ee89bdbd7a2a2cf4568e524e6cc8f0c57e9

tech-stack:
  added: ["NSColorSpace feature of objc2-app-kit (no new package; Cargo.lock stays at 976)"]
  patterns:
    - "A desktop feature that restarts or overwrites something asks in a dialog whose focus starts on the button that changes nothing (dialogs/mod.rs ask)"
    - "A Portal page is put on an OS in tests (WallpaperPage::as_on), so the macOS rows are tested on every runner"
    - "A write to a macOS Space names the picture that was read there, and the platform compares it in the same main-thread job"

key-files:
  created:
    - apps/sucrose-portal/src/dialogs/desktop_icons.rs
    - apps/sucrose-portal/src/dialogs/background_image.rs
  modified:
    - apps/sucrose-portal/src/settings/wallpaper.rs
    - apps/sucrose-portal/src/dialogs/mod.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/os_wallpaper.rs
    - apps/sucrose/src/desktop_icons.rs
    - apps/sucrose/src/desktop_state.rs
    - crates/sucrose-ipc/src/portal.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_macos/os_wallpaper.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md

key-decisions:
  - "The service ignores the stored slideshow wishes where os_slideshow is false; the stored values stay"
  - "The lost-picture toast is sent once for each time Background Image goes off after it was on: by that restore or the first later one of a Space, never by a stop or a start"
  - "A State.json that cannot be read is never written over (fail closed), so a change that needs a record is refused until the file is readable or gone"
  - "A macOS picture record is marked done and kept with its copy until the 32-record limit, because other Spaces can show the same copy"

requirements-completed: []

coverage:
  - id: D1
    description: "Hide desktop icons asks first on macOS, for hiding and showing; Escape, Enter on the focused safe button, a click outside and Keep send nothing; Windows acts at once"
    requirement: "MAC-01"
    verification:
      - kind: automated_ui
        ref: "cargo test -p sucrose-portal -- icons (apps/sucrose-portal/src/settings/wallpaper.rs, desktop_tests)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Background Image over a picture macOS cannot bring back asks first; over any other picture and on Windows the switch acts at once; the lock screen line shows on macOS only"
    requirement: "MAC-01"
    verification:
      - kind: automated_ui
        ref: "cargo test -p sucrose-portal -- background_image lock_hint"
        status: pass
    human_judgment: false
  - id: D3
    description: "The slideshow controls are off without os_slideshow, keep their values and say why; the service ignores the wishes; Windows draws the same keys and sends the same requests"
    requirement: "MAC-01"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-portal -- slideshow wallpaper_page setting_rows; cargo test -p sucrose -- the_slideshow_wishes_need_the_slideshow_capability"
        status: pass
    human_judgment: false
  - id: D4
    description: "The lost-picture event: appended on the wire, sent once for each turn off, shown as an info toast"
    requirement: "MAC-01"
    verification:
      - kind: unit
        ref: "background_image_previous_unknown_keeps_its_wire_index, a_lost_picture_is_told_once_for_each_time_the_setting_goes_off, the_lost_picture_event_shows_an_info_toast"
        status: pass
    human_judgment: false
  - id: D5
    description: "The seven review fixes: the exit wakes, no needless Finder restart, the state is not overwritten, unseen sets keep their record, writes compare the read picture, the layout comes back, done records stay"
    requirement: "MAC-01"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose -- os_wallpaper desktop_icons desktop_state service:: (fake Finder and fake shell)"
        status: pass
    human_judgment: false
  - id: D6
    description: "The macOS calls behind the fixes (the compare in the main-thread job, desktopImageOptionsForScreen, the options given back) and the look of the two dialogs on macOS"
    requirement: "MAC-01"
    verification: []
    human_judgment: true
    rationale: "Compiled and linted only (both Apple targets in the Linux container); none of it has run on a Mac. The first run is Round B push 4 (06-25), the dialogs are captured in Round F, Spaces and Aerial pictures need a real Mac."

duration: 70min
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 20: Desktop features in the Portal, and the review fixes of 06-18 and 06-19 Summary

**On macOS the Wallpaper page now offers Hide desktop icons behind a Finder restart question and Background Image behind a warning, the slideshow controls say honestly that macOS has no switch, and the seven ways the service below could lose a picture, a setting or time are fixed.**

## Performance

- **Duration:** about 70 min
- **Started:** 2026-12-23T10:12:36Z
- **Completed:** 2026-12-23T11:22:35Z
- **Tasks:** 2 (plus seven review fixes)
- **Files modified:** 25

## Accomplishments

- `DesktopIconsDialog`: every change of the checkbox on macOS asks first; the focus starts on Keep Icons Visible or Keep Icons Hidden.
- `BackgroundImageDialog`: asks only when `os_wallpaper_restorable()` is false; a lock screen line on macOS; an info toast when the earlier picture is lost.
- `Capabilities::os_slideshow` split from `os_wallpaper`; `desktop_icons` and `os_wallpaper` are true on macOS.
- 19 new English keys, all listed in the test-only `AWAITING_TRANSLATION` filter.
- `PortalEvent::BackgroundImagePreviousUnknown` (wire index 47); `PORTAL_PROTOCOL_VERSION` stays 19.

## Task Commits

1. **Task 1 (tracer): Hide desktop icons asks first** - `2259c5c9` (feat)
2. **Task 2: Background Image with its warning, toast and slideshow split** - `27bc4ee8` (feat)

The tracer's verify command was run again after its commit and passed. The seven fixes lie between the two commits.

## Review fixes (coordinator findings on 06-18 and 06-19)

All seven claims were checked against the code and hold.

| # | Commit | What changed |
|---|--------|--------------|
| 1 | `114d077d` | `IconsKeeper::quit(hold, done)`: the keeper wakes the loop after it lets go. Test `a_quit_wakes_the_loop_once_nothing_is_left_to_wait_for` covers the keeper half; the loop half is read only. |
| 7 | `92e1eede` | A hide of hidden icons and a show of shown ones write and restart nothing; at a quit, a log out or a show, icons the user showed themselves only drop the record. A log out during a running change still writes the value. |
| 5 | `740cdb08` | `desktop_state::update` fails on a file it cannot read or parse and writes nothing over it. |
| 2 | `b83ea51e` | `Platform::set_os_wallpaper_over` tells a refused set from an unconfirmed one (`SpacePicture`); only a refused one drops the record and copy. |
| 3 | `b60dbe88` | The call takes the picture that was read and compares it in the same main-thread job (`SpacePicture::OtherSpace`); each display is read again before its write; up to 3 tries at an apply. **Also found:** `put_back` after a failed apply could set a Sucrose copy over another Space's own picture; it now writes a copy only to a display that shows one. |
| 4 | `ff609db5` | Scaling, clipping and fill colour are read with the picture, kept in the record (`PictureLayout`) and given back. |
| 6 | `bcef7438` | A restored record is marked `done` and stays with its copy; not owed; done records go first at the 32 limit. **Extended** to a copy replaced by a newer theme, which was deleted the same way. |

D-076 and D-077 got a dated addendum each; docs/ARCHITECTURE.md follows. No decision number was taken.

Row for 06-REAL-MAC.md that 06-25 should add (finding 6):

> One picture copy on several Spaces gives each its own picture back | With Background Image on, make a new Space while the theme's picture shows (and once choose "Show on all Spaces"), turn Background Image off, then open each Space, turning the setting on and off again where a Space still shows Sucrose's picture | No Space ever shows a missing or blank picture, and each Space that showed the copy gets the earlier picture at a restore that finds it open

## What was run

- Task 1 and Task 2 verify commands of the plan, exit 0 (Task 2 includes the container clippy of `sucrose-platform` and `sucrose-ipc` natively and for both Apple targets, rustc 1.100.1).
- The verify commands of 06-18 (two) and 06-19 (two) after the fixes, exit 0, both Apple targets included.
- `cargo test -p sucrose-portal -p sucrose-platform -p sucrose-ipc -p xtask --no-fail-fast` on Windows: 1873 passed, 0 failed. `cargo test -p sucrose --bin sucrose`: 1289 passed, 0 failed, 2 ignored.
- In the Linux container: `cargo clippy --workspace --all-targets -- -D warnings` exit 0; the filtered tests of `sucrose`, `sucrose-platform`, `sucrose-ipc` and the Portal pass.
- `cargo fmt --all -- --check`, exit 0.
- `cargo xtask localize --check` exits 1 with 456 missing texts (19 keys in 24 languages). Expected until 06-28.
- Not run here: `cargo test --workspace` and the integration tests of `sucrose` other than the one the 06-18 verify names. No Sucrose app was started outside the test processes, and no real desktop picture, Finder preference or setting was written.

## Deviations from Plan

### Auto-fixed Issues

**1. [Review findings] Seven fixes in 06-18 and 06-19 code**, asked for by the coordinator during the run; see the table above. They touch files outside `files_modified` (`desktop_icons.rs`, `desktop_state.rs`, `os_wallpaper.rs` of the service and of both platforms, `sucrose-platform/Cargo.toml`, docs).

**2. [Rule 3 - Blocking] Tests that would have failed on the macOS and Linux runners**
- **Found during:** Task 2
- **Issue:** The completeness table of `settings/rows.rs` and two tests of `app.rs` took the Windows texts and requests from the machine they run on; macOS and Linux now draw other slideshow texts, and macOS now sends Background Image.
- **Fix:** they put the page on Windows with `as_on`.
- **Committed in:** `27bc4ee8`

**3. [Rule 2 - Missing Critical] The toast is sent once for each turn off**
- **Found during:** Task 2
- **Issue:** The plan sends it whenever a `Finished` says `previous_unknown`, which every later stop or start says again.
- **Fix:** `Next::tell_previous_unknown` in the driver.
- **Committed in:** `27bc4ee8`

Smaller differences: the two dialogs share one helper (`ask` in `dialogs/mod.rs`), and their buttons may wrap to a second line; docs/FEATURES.md changed in both task commits (its macOS cells stay for 06-25); one row RM-30 (VoiceOver on the two dialogs) went into 06-REAL-MAC.md, as the plan's backstop truth says.

**Total deviations:** 3 auto-fixed (the review findings, 1 blocking, 1 missing critical).

## Issues Encountered

- A few `cargo` calls failed with the WSL interop error `UtilAcceptVsock: accept4 failed 110` and passed when run again. Not a code failure.
- Out of scope, container only: 5 tests of `dialogs::create` fail in the Linux container, the same 5 on the pre-plan commit `086df7fc`, and one `lock_screen` test writes under the source tree, which is mounted read-only. CI's Linux job passed on the last pushed commit.
- Pre-existing: Cargo warns "unused dependency `tracing`" for `sucrose-platform` on Linux.

## Limits that stay

- A set that was not confirmed and never landed leaves an owed record: Spaces are watched while Background Image is off until the 32 limit pushes it out.
- A Space that still shows a done copy is restored only by a restore that finds it open; done records are not watched.
- Up to 32 copies of thumbnails now stay in `Desktop/`.
- A damaged `State.json` blocks a hide and a new picture until the file is removed.

## Names later plans rely on

- Portal: `DesktopIconsDialog`, `BackgroundImageDialog`, `WallpaperPage::{os_text, as_on}` (test only), fields `os`, `icons_confirm`, `slideshow_supported`, `restorable`; `icons_hint_key`; marks `icons-keep`, `icons-confirm`, `background-keep`, `background-confirm`.
- `Capabilities::os_slideshow`; `PortalEvent::BackgroundImagePreviousUnknown`; `Next::tell_previous_unknown`.
- Changed: `IconsKeeper::quit(hold, done)`; new `Platform::set_os_wallpaper_over(monitor, file, expected, layout)`, `SpacePicture`, `PictureLayout`, `OsWallpaper::layout`, `PictureRecord::{layout, done}`, `DesktopState::{add_picture(.., layout), finish_picture}`, `OsWallpaperOps::set_wallpaper_over`.
- `AWAITING_TRANSLATION` in xtask/src/localize.rs: 19 keys; 06-21 adds its 13.

For 06-25:

- After a picture was given back, `State.json` stays with its records marked `done`, and the copies stay. Do not assert that records or copies are gone. The state file of the icons test goes only in a data folder that never set a picture.
- A hide with the icons already hidden no longer restarts Finder (06-18's note is out of date), and a show with shown icons does not either.
- RM-30 already holds VoiceOver on the two dialogs; do not add it twice.

## Known Stubs

None.

## Next: what is not proven yet

| Unproven | Line or place that proves it |
|---|---|
| the exit after a quit with hidden icons takes as long as Finder, not 5 s | 06-25, `hidden_icons_come_back_on_toggle_quit_and_after_a_kill`: no "the desktop was not put back in time" line |
| the compare and set in one main-thread job, and the read-back after it | 06-25, `the_desktop_picture_is_set_and_comes_back_after_a_kill` |
| `desktopImageOptionsForScreen`, the values it answers and a restore with them (a fill colour among them) | the same test sets and restores; no runner line prints the options, so a real Mac: set Centre and a colour, turn Background Image on and off |
| another Space open between the read and the write; one copy on several Spaces | real Mac only (the row above) |
| the two dialogs on macOS, in Arabic too | Round F captures (V9, V12); VoiceOver is RM-30 |

## Threat Flags

None.

## User Setup Required

None.

## Next Phase Readiness

06-21 can add its thirteen keys to the filter. The Turkish texts of the 19 keys come with 06-27 and 06-28. MAC-01 and MAC-04 stay Pending: only 06-29 decides them.

## Self-Check: PASSED

The two created files exist; the nine commits above are on `develop-rust`.
