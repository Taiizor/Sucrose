---
phase: 05-m4-product-features
plan: 12
subsystem: platform
tags: [desktop-wallpaper, slideshow, background-image, portal, wallpaper-page, desk-09, ui-04]

requires:
  - phase: 05-m4-product-features
    provides: "05-11 the capability-driven rows on the Wallpaper page (the shared NotSupported key, the Rejected and SaveFailed toast path) and the append-only IPC under protocol 14"
provides:
  - "Capabilities.os_wallpaper and the Platform methods os_wallpapers, set_os_wallpaper, slideshow_active and disable_slideshow over IDesktopWallpaper (Windows), unsupported defaults elsewhere"
  - "Windows Slideshow (Engine.DisableSlideshowLive): an active slideshow is turned off when a wallpaper is applied, nothing is written when none is active, a slideshow that cannot be turned off refuses the change with Rejected"
  - "Background Image (Engine.BackgroundImage) with its footer checkbox Disable Windows slideshow (Engine.DisableSlideshow): the Windows picture is set from the theme thumbnail per monitor, the user's own picture is saved in Engine.BackgroundImagePath and put back when the setting goes off"
  - "apps/sucrose/src/os_wallpaper.rs: the pure rules, the OsWallpaperOps seam with a system implementation, and the single-flight Driver the service follows"
affects: [05-13, 05-14, 05-15, 05-16, 05-17, 05-18]

actuals:
  tokens: 28700
  tasks: 2
  commits: 2

commits: 2
plan_head_before: 9961b3d3a04c6e3069e3b573ac6be660e6ab6868
plan_head_after: 29b7c7023bf665c3252b4fceff7afbd23a371b2b

tech-stack:
  added: []
  patterns:
    - "Every OS write goes through a small trait (OsWallpaperOps) with a recording fake, so no test calls SetWallpaper, SetPosition, Enable, SetSlideshow or SPI_SETDESKWALLPAPER"
    - "A state-signature driver: the service compares what is wanted (settings plus placed wallpapers) with what it last started, runs one worker at a time, keeps the newest waiting request and drops a result that belongs to an older job"
    - "A blocking save callback: the worker asks the service loop (an Event with a reply channel) to store the user's picture before its first OS write, so the saved path is on disk before anything changes"

key-files:
  created:
    - apps/sucrose/src/os_wallpaper.rs
    - crates/sucrose-platform/src/os_windows/os_wallpaper.rs
    - crates/sucrose-platform/tests/os_wallpaper.rs
  modified:
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/Cargo.toml
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/src/settings/wallpaper.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
    - Cargo.lock

key-decisions:
  - "Slideshow detection reads the BackgroundType registry value first (2 means slideshow) and falls back to IDesktopWallpaper::GetStatus, as the legacy GetModeRegistry does, so the reading is the one the legacy app and the shell's own setting page use"
  - "The picture the OS reports is the original path, not TranscodedWallpaper (probe: transcoded_name=0), so the saved-picture rule needs only the library and Cache exclusions"
  - "A failed Background Image apply sets the driver's remembered value to off, so the next look at the stored off value starts no restore: a failure never rewrites the picture it left alone"
  - "The tray Close leaves the Windows picture as it is (empty targets lead to no job), as the legacy Close does; recorded in FEATURES"
  - "The two GPUI tests live in a wallpaper_rows submodule of the app tests, so the plan's cargo test -p sucrose-portal wallpaper filter runs them"

requirements-completed: []

coverage:
  - id: A1
    description: "With no slideshow active the service checks and writes nothing; the check is logged"
    requirement: DESK-09
    verification:
      - kind: unit
        ref: "apps/sucrose/src/os_wallpaper.rs#slideshow_toggle_without_an_active_slideshow_writes_nothing"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/os_wallpaper.rs#a_service_on_default_settings_writes_nothing_to_the_windows_picture"
        status: pass
      - kind: integration
        ref: "scratch run of the real service on a scratch data folder (BackgroundType 0x0): 'os slideshow checked active=false changed=false' once, no 'os wallpaper set' line"
        status: pass
    human_judgment: true
    rationale: "A slideshow turned off on the real desktop is 05-18 step W2; no agent wrote the maintainer's slideshow"
  - id: A2
    description: "A slideshow that cannot be turned off refuses Windows Slideshow turned on and the row turns back with the SaveFailed toast"
    requirement: DESK-09
    verification:
      - kind: unit
        ref: "apps/sucrose/src/os_wallpaper.rs#slideshow_toggle_with_a_failing_disable_is_refused"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/os_wallpaper.rs#windows_slideshow_turned_on_is_checked_with_the_os_only_while_a_wallpaper_is_applied_and_passes_once_approved"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/app.rs#windows_slideshow_rejected_reverts_with_toast"
        status: pass
    human_judgment: false
  - id: A3
    description: "Background Image sets the picture per monitor in index order from the thumbnail, converts WebP only into the Cache, saves the user's picture first and only when it is theirs, and changes nothing when a thumbnail is missing or broken"
    requirement: DESK-09
    verification:
      - kind: unit
        ref: "apps/sucrose/src/os_wallpaper.rs#monitors_are_planned_in_index_order"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/os_wallpaper.rs#a_missing_thumbnail_changes_nothing"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/os_wallpaper.rs#a_broken_webp_changes_nothing"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/os_wallpaper.rs#the_previous_picture_is_saved_before_the_slideshow_is_turned_off_and_before_the_first_picture_is_set"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/os_wallpaper.rs#a_webp_thumbnail_becomes_a_png_in_the_cache_and_the_library_is_not_written"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/os_wallpaper.rs#a_missing_saved_picture_is_not_restored"
        status: pass
    human_judgment: true
    rationale: "The real SetWallpaper on the maintainer's desktop is 05-18 step W1; every write was proven against the fake only"
  - id: A4
    description: "A failed apply turns Background Image off, tells the Portal, and the Portal shows the failure toast"
    requirement: DESK-09
    verification:
      - kind: unit
        ref: "apps/sucrose/src/os_wallpaper.rs#a_failed_apply_turns_background_image_off_and_reports_it"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/app.rs#background_image_failure_reverts_with_toast"
        status: pass
    human_judgment: false
  - id: A5
    description: "The rows follow the capability and the IPC and settings keys are separate"
    requirement: UI-04
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/tests/os_wallpaper.rs#os_wallpaper_capability_follows_the_os"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/settings_host.rs#the_background_image_and_slideshow_changes_are_stored_under_their_own_legacy_keys"
        status: pass
      - kind: unit
        ref: "crates/sucrose-ipc/src/portal.rs#the_three_slideshow_and_background_changes_round_trip_and_change_only_their_own_field"
        status: pass
    human_judgment: true
    rationale: "No window of the Wallpaper page was captured or looked at"

duration: "about 1 h (start time not kept across a context reset; estimate)"
completed: 2026-12-04
status: complete
---

# Phase 5 Plan 12: The Windows desktop picture from the thumbnail and the slideshow rows Summary

**Windows Slideshow and Background Image rows on the Wallpaper page, backed by IDesktopWallpaper per monitor: an active slideshow is turned off when a wallpaper is applied, and the Windows picture is set from the theme thumbnail with the user's own picture saved first and put back when the setting goes off.**

## Performance

- 2 task commits, 17 files changed (3 new). Estimate 100000 tokens, actual about 28700 on the same chars/4 scale over the added lines.
- Tasks: 2 (Task 1 tracer "the slideshow rule end to end with no slideshow active", Task 2 "Background Image from the thumbnail per monitor").

## Accomplishments

- Platform: `Capabilities.os_wallpaper` (true on Windows only); `Platform::{os_wallpapers, set_os_wallpaper, slideshow_active, disable_slideshow}` with unsupported defaults. The Windows code (`os_windows/os_wallpaper.rs`) uses `IDesktopWallpaper` (monitor paths, `SetWallpaper`, `SetPosition(DWPOS_FILL)`, `GetStatus`) behind a per-call COM guard, frees every returned string with `CoTaskMemFree`, and `disable_slideshow` writes nothing when no slideshow is active.
- IPC (append-only, protocol version stays 14): `SettingChange::{WallpaperBackgroundImage, DisableSlideshow, DisableSlideshowLive}`, the three `PortalSettings` fields, `PortalEvent::BackgroundImageFailed`; the wire-index tests pin the order. SettingsHost stores the three under `Engine.BackgroundImage`, `Engine.DisableSlideshow` and `Engine.DisableSlideshowLive`; none writes another.
- Service: `os_wallpaper.rs` holds the pure rules (`plan`, `should_save_previous`, `thumbnail_file`, `wallpaper_file`, `apply_background`, `restore_background`, `slideshow_rule`, `slideshow_toggle`, `background_failed`) and the `Driver`. After every event the service looks at the settings and placed wallpapers and starts one worker thread when they changed; the worker asks the service loop to store the user's picture before its first OS write. Windows Slideshow turned on while a wallpaper is applied is held until a worker has checked the OS, then re-sent once (approved) or answered with `Rejected`. Log lines: `os slideshow checked active= changed=`, `os wallpaper set monitor=<index|all>`, `os wallpaper restored`, `os wallpaper restore skipped reason=`, `os slideshow disable failed`.
- Portal: Windows Slideshow and Background Image (with the footer checkbox Disable Windows slideshow) between Shuffle Mode and Hardware Acceleration, disabled with the shared "Not available on {OS}." line where the capability is false; `BackgroundImageFailed` shows the toast `Portal.WallpaperSettingPage.BackgroundImage.Failed` (new key in `sucrose.en.yml` and `REQUIRED_KEYS`).
- Docs: the FEATURES row (🟨 until 05-18) and an ARCHITECTURE paragraph.

## Tracer feedback gate

The tracer verify of Task 1 ran end to end and passed (exit 0), with the BackgroundType guard read first (`0x0`: not a slideshow, so the scratch run was allowed): the five cargo test logs 12-1..12-6, the build, a 12 s run of `target/debug/sucrose.exe --no-portal` on `target/oswall-a` (scratch settings, Background Image off, `Engine.DisableSlideshowLive=true`), `taskkill.exe /IM sucrose.exe /F`, then the greps: one `wallpaper placed` line for `tone-video` and one `os slideshow checked active=false changed=false` line, no `os wallpaper set` line, no Sucrose process left, BackgroundType still `0x0` afterwards. The read-only probe printed `os wallpaper probe: monitors=2 with_picture=2 transcoded_name=0 slideshow_active=Some(false)`. The gate ran after the expansion code was already written (see Deviations), not before it.

## Task Commits

1. Task 1 (tracer): `e484dec3` feat(05-12): the slideshow rule end to end, platform and settings layers
2. Task 2: `29b7c702` feat(05-12): Windows desktop picture from the theme thumbnail and the slideshow rows

## Decisions Made

See key-decisions.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Slideshow detection order**
- **Found during:** Task 1
- **Issue:** the plan names IDesktopWallpaper::GetStatus as the reading; the legacy app reads the BackgroundType registry value.
- **Fix:** the registry decides, `GetStatus` answers when the value cannot be read.
- **Files modified:** crates/sucrose-platform/src/os_windows/os_wallpaper.rs

**2. [Rule 3 - Blocking] Clippy print_stdout in the probe test**
- **Found during:** Task 2 verify
- **Issue:** the ignored probe prints its reading, which the workspace lint refuses.
- **Fix:** `#![allow(clippy::print_stdout, reason = ...)]` in the test file, as the other platform tests do.
- **Files modified:** crates/sucrose-platform/tests/os_wallpaper.rs

### Plan-shape deviations

- **Task split.** The two commits split by layer, not by the plan's wording: the tracer commit holds the platform, IPC and SettingsHost parts; the service rule, the driver and the Windows Slideshow row of Task 1 landed in the second commit because they share service.rs, os_wallpaper.rs and wallpaper.rs with Task 2 and were written together. The tracer gate was therefore run on the finished slice, not between the tasks.
- **Files outside the plan's list:** `apps/sucrose/src/main.rs` (the module), `apps/sucrose-portal/src/app.rs` (the `BackgroundImageFailed` arm and the two GPUI tests) and `docs/ARCHITECTURE.md` (the same sentence rule as 05-11's Stay Awake paragraph).
- **GPUI tests in app.rs.** The tests need the whole Portal (the toast comes from the app), so they sit in a `wallpaper_rows` submodule of the app tests; the plan's `cargo test -p sucrose-portal wallpaper` filter still runs them. On a non-Windows OS they assert that the switch sends nothing, since the capability is false there.
- **Cargo.lock** gained only the edge `sucrose -> image` (no new package).

## Issues Encountered

- A first run of the long verify through a single inline command stalled before it started; it was stopped (nothing had started) and run again from a script file with the same text. No other cause.

## Verification (what ran, what was only read)

Ran (Windows toolchain, logs in `target/vlog/12-*.log`): the Task 1 and Task 2 verify commands as the plan writes them (both exit 0); `cargo fmt --all --check`; `cargo clippy --workspace --all-targets -- -D warnings` (clean); `cargo test --workspace --no-fail-fast`: 3026 passed, 0 failed, 78 suites (the gate after 05-11 was 3010 and 77 suites). New tests: 23 in `os_wallpaper` of the service, 1 settings_host, 1 IPC, 1 platform (plus 1 ignored read-only probe, run with `--ignored`), 2 GPUI.

Not run: no Linux or macOS build (the Windows code is under `os_windows`; the trait defaults and the service module are cfg-free); no screenshot or look at the Wallpaper page; the real `SetWallpaper`, `SetPosition`, `Enable` or `SetSlideshow` and the real slideshow turn-off (05-18 steps W1 and W2).

Machine safety: no test and no scratch run called a write method of `IDesktopWallpaper` or `SystemParametersInfo(SPI_SETDESKWALLPAPER)`; the apply and restore paths ran against the fake only, and the scratch service ran with Background Image off (default) and no slideshow active, so the log holds no `os wallpaper set` line. `Engine.BackgroundImagePath` was written only in tests' temp settings. BackgroundType read `0x0` before and after; the one Sucrose process of the scratch run was killed and none was left.

## Names later plans rely on

- New: `Capabilities.os_wallpaper`; `sucrose_platform::OsWallpaper`; `Platform::{os_wallpapers, set_os_wallpaper, slideshow_active, disable_slideshow}`; `SettingChange::{WallpaperBackgroundImage, DisableSlideshow, DisableSlideshowLive}`; `PortalSettings.{wallpaper_background_image, disable_slideshow, disable_slideshow_live}`; `PortalEvent::BackgroundImageFailed`; `apps/sucrose/src/os_wallpaper.rs` (`OsWallpaperOps`, `SystemOps`, `plan`, `should_save_previous`, `thumbnail_file`, `wallpaper_file`, `apply_background`, `restore_background`, `slideshow_rule`, `slideshow_toggle`, `background_failed`, `Driver`, `Wanted`, `Job`); service `Event::{OsPicture, OsPictureSave, OsSlideshow}`; `WallpaperPage::{request_windows_slideshow, request_background_image, request_disable_slideshow}`; the key `Portal.WallpaperSettingPage.BackgroundImage.Failed`; the cache folder `Cache/Wallpaper`.
- Changed: none renamed.
- Removed: none.

## Threat Flags

| Flag | File | Description |
|------|------|-------------|
| threat_flag: desktop-picture-write | crates/sucrose-platform/src/os_windows/os_wallpaper.rs | Writes the user's Windows picture and slideshow state through IDesktopWallpaper; only on a service decision (Background Image or an active slideshow with Windows Slideshow on), never at start with the defaults |
| threat_flag: untrusted-image-decode | apps/sucrose/src/os_wallpaper.rs | A theme's WebP thumbnail is decoded in the service process (limits 16384 px a side, 256 MiB) on a worker; the file name is checked to stay inside the theme folder and the result goes only into Cache/Wallpaper |

## Known Stubs

None. macOS and Linux report `os_wallpaper` false on purpose (Phases 6 and 7), and the rows say so.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 05-18 marks DESK-09 (this plan marks none): step W1 (the real picture change on the maintainer's desktop with their consent, the saved picture put back when Background Image goes off) and step W2 (the slideshow turned off on the real desktop). UI-04 stays partial until Round E.
- Open edges for review: a Windows Slideshow turned on while no wallpaper is applied is stored without a check (the rule runs at the next apply and a failure there is logged, not toasted); a failed apply of the second monitor after the first was set leaves the first picture set (the failure turns Background Image off and puts nothing back, by decision).

## Self-Check: PASSED

The three new files and both task commits (`e484dec3`, `29b7c702`) exist.
