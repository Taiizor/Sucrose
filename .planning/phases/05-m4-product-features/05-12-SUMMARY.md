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
  - "The picture the OS reports is the original path, not TranscodedWallpaper (probe: transcoded_name=0), so the saved-picture rule can judge by path. Corrected by the review (CO-1): the library and Cache exclusions alone are not enough, a picture is Sucrose's also under a library folder used earlier in the run and when an apply of the run set it (the rule Ours, see Post-execution review)"
  - "A failed Background Image apply sets the driver's remembered value to off, so the next look at the stored off value starts no restore. Corrected by the review (MH-5): an apply that fails before its first write leaves the pictures alone, and one that fails after it puts back the pictures it had changed itself. Corrected again by code round 2 (N-2): the failure itself starts one restore, so the saved picture goes back where the thumbnail of an earlier apply is still on show; the remembered off value still keeps the look at the stored off value from starting a second restore"
  - "As executed, the tray Close left the Windows picture as it was (empty targets led to no job) and this was recorded as what the legacy Close does. Corrected by the review (CO-5): the legacy app does the opposite, every stop of its engine (Kill.Stop) puts the saved picture back. While Background Image is on, the tray Close, a rule that closes every wallpaper and the exit of the service now start one restore, and a wallpaper that is placed again is applied again; recorded in FEATURES"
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
- Open edges for review: a Windows Slideshow turned on while no wallpaper is applied is stored without a check (the rule runs at the next apply and a failure there is logged, not toasted), recorded in FEATURES as a behaviour change by the docs round (RP-6, `c54ac28d`); a failed apply of the second monitor after the first was set no longer leaves the first picture set: the review closed this edge (MH-5, `38dc4a3f`), the apply puts back the pictures it had changed and then Background Image goes off.

## Post-execution review

### Code round 1

The first of two code rounds: the platform reads and the rule that saves and restores the user's own picture. Six commits; CO-1, MH-4 and MH-6 change the same lines (what counts as a picture of Sucrose's, the save condition, the restore) and share one. Ids in brackets are duplicates of the same defect.

| Finding | Title | Commit | What changed |
|---------|-------|--------|--------------|
| CO-2 (RP-7) | The GetStatus fallback of slideshow_active counts DSS_ENABLED as an active slideshow | `03f2434e` | Only the `DSS_SLIDESHOW` bit of `GetStatus` reads as a slideshow (`status_is_slideshow`), and `disable_slideshow` writes nothing unless the slideshow is known to be active (`slideshow_to_disable`), so an unknown state writes nothing, as the legacy app does. |
| CO-7 | When the shell's monitors cannot be read the picture is still written, with nothing saved first | `7ba4694e` | `Platform::os_wallpapers` and `OsWallpaperOps::monitors` return a `Result`: a monitor count, a monitor path or a `GetWallpaper` that fails is an error, and `apply_background` stops there before the save and before any write; where the shell object cannot be created the read answers with the one picture of `SPI_GETDESKWALLPAPER` under an empty monitor path, so Span and Duplicate save it before the `SPI_SETDESKWALLPAPER` fallback replaces it. Corrected by code round 2 (N-1): the apply that stops there is no failure any more, it ends as `Applied::NotReady`, the setting stays on and the request is owed. |
| CO-1 (MH-1) | A library move makes the next apply store the old-library thumbnail as the user's own picture | `dc69e215` | The rule `Ours`: a picture is Sucrose's when it lies under the library, under the Cache, under a library folder this run used before, or is a file an apply of this run set; the `Driver` keeps the earlier folders and the files (`Finished.set`) and hands them to every job. |
| MH-4 (RP-5) | Only the first monitor's picture decides what is saved; a user's picture on another monitor is overwritten unsaved, and the per-monitor loss is not recorded | `dc69e215` | One path is saved, only while no monitor shows a picture of Sucrose's: the first picture, in the shell's order, of the monitors the apply changes; the restore sets it only on the monitors that show a picture of Sucrose's, and FEATURES records the limit (one path, the legacy key). |
| MH-6 (RP-2) | Turning Background Image off restores a stale saved path over the user's current picture when no apply happened in between | `dc69e215` | `restore_background` reads the shell first and sets nothing when no monitor shows a picture of Sucrose's (or all of them show the stored one already), so on then off with no wallpaper placed writes nothing; after a restart the thumbnail of the last session still reads as Sucrose's and off still restores. |
| MH-5 (CO-8) | A failure after the first monitor was set leaves the thumbnail on it with the setting off and nothing put back; FEATURES does not say so | `38dc4a3f` | A set that fails makes `apply_background` read the shell again and give every monitor that changed the picture it showed before the first write (`put_back`), then the original error turns the setting off; a set that was refused outright causes no further write. |
| MH-7 | The per-monitor match of shell monitor paths and MonitorInfo::device_path is asserted in a doc comment only, and a failed match is a silent success | `ec77a6ed` | `apply_background` returns `Applied`: `NoMonitor` (with the counts of monitors that play and of shell monitors) saves and writes nothing, is logged once at warn, is no failure (Background Image stays on) and a change of the monitors that play tries again; the read-only probe now prints how many shell monitor paths are the device path of a connected display. Code round 2 (N-1) renamed the outcome `NotReady` and added the retry at a start of the shell and at a settled display change. |
| CO-4 (RP-4) | The saved picture is not restored when its extension is outside a list of eight | `5cf4ca1b` | The restore list gains jpe, jfif, dib, wdp, jxr, heic, heif and avif (16 endings); another type, or a path without one, is still not handed to the OS (T-05-26), and FEATURES names the endings. |

Names this round changed: `Platform::os_wallpapers` and `OsWallpaperOps::monitors` return a `Result`; `should_save_previous(path, &Ours)`; `BackgroundRequest.ours` replaces `library` and `cache`; `apply_background` returns `Result<Applied, _>`; `restore_background(ops, saved, &Ours)`; `run_job` returns `Ran` (`failed`, `set`); `Finished.set`; `Job.ours`. New: `Ours`, `Applied`, `Ran`. The log line `os wallpaper skipped` now is a warning with `targets=`, `monitors=` and `reason=`; `os wallpaper restored` carries `monitors=`; new `os wallpaper rolled back` and `os wallpaper rollback failed`; `os wallpaper restore skipped reason=` gains `not ours` and `already shown`.

The doc comment of `Ours` in `apps/sucrose/src/os_wallpaper.rs` is the contract of the rule (what is a picture of Sucrose's, what is saved and when, what a restore touches, how long the memory lasts), and each of its statements has a test on the recording fake, which now shows what it was given like the real shell.

Verification (Windows toolchain, logs in `target/vlog/fix12-r1-*.log`): `cargo fmt --all --check` clean; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test -p sucrose-platform` 301 passed, 0 failed, 10 ignored; `cargo test -p sucrose --no-fail-fast` 922 passed, 0 failed, 70 ignored (37 in `os_wallpaper`, 23 before the round; one new in `service.rs`); `cargo test -p sucrose-portal --no-fail-fast` 552 passed, 0 failed. Read-only on the real desktop: the probe printed `os wallpaper probe: monitors=2 with_picture=2 transcoded_name=0 displays=2 matched_device_paths=2 slideshow_active=Some(false)`, and the new ignored read of `SPI_GETDESKWALLPAPER` passed (it prints nothing). Not run: no Linux or macOS build (the changed `Platform` method keeps a default body and neither `os_linux` nor `os_macos` overrides it; the service module is cfg-free), no service or Portal start, no Explorer restart.

Machine safety: no test and no run of this round called `IDesktopWallpaper::SetWallpaper`, `SetPosition`, `Enable`, `SetSlideshow`, `SystemParametersInfo(SPI_SETDESKWALLPAPER)`, `set_os_wallpaper` or `disable_slideshow`; every write path ran against the fake. The defaults (Background Image off, both slideshow settings off, read from `Settings::default()`) are proven to hand out no job and reach no OS call at start, while running, at a tray Close and at exit: `a_service_on_default_settings_writes_nothing_to_the_windows_picture` (on the fake) and `the_default_settings_ask_nothing_of_the_windows_picture_at_start_while_running_at_a_tray_close_and_at_exit` (through the service's `os_picture_wanted`). BackgroundType read `0x0` afterwards and no Sucrose process was left.

The Explorer restart edge of CO-7, by reading (not by a run): the recovery after an Explorer restart starts no apply by itself, because it changes nothing the driver compares (the settings, the mode, the monitors that play with their device paths, the library, the Cache). An apply does fall into that window when something else changes what is wanted at the same moment (a display change, a Use, a settings change) or when the service makes its first apply before the shell is up (a logon with Priority or Scheduler startup). The registration of the shell's desktop wallpaper class holds no server path, only an application id that runs as the interactive user (read from the registry), so a running process has to offer the class; that this process is Explorer, and that creating the object fails while Explorer is down, is the expected reading and was not established by a run. If the object cannot be created, the read falls back to the old call and nothing fails: Per display sets nothing (`NoMonitor`, a warning, the setting stays on, and as of this round nothing tried again until what is wanted changed), Span and Duplicate save and set through the old call. As of this round the setting was turned off, with the toast, when the object could be created and one of its calls then failed (Explorer just coming up or going down), so in that narrower window an apply could turn the user's setting off, and no retry was designed. Corrected by code round 2 (N-1, `dc6f2632`): a read that fails is the same outcome as no matching monitor (`Applied::NotReady`: nothing saved or set, one warning, the setting stays on), and the request is tried once more when the shell starts or a display change has settled.

Open after this round, for the second round or the maintainer:

- No retry: after `NoMonitor`, or after an apply that fell into a window without the shell, nothing runs again until what is wanted changes. A service that starts before the shell with Background Image on in Per display leaves the Windows picture unset for that session. Closed in code round 2 (N-1, `dc6f2632`).
- A failed apply while a thumbnail of an earlier apply is on show turns the setting off and leaves that thumbnail (the driver starts no restore after a failure). Now that a restore touches only monitors that show a picture of Sucrose's, running it after a failure would be safe; it reverses the key decision above and needs the maintainer's word. Closed in code round 2 (N-2, `214a8a25`): the failure starts one restore.
- The memory of earlier library folders and of the files that were set lasts for one run. Stored nowhere, so a thumbnail under a folder the library left before the last restart reads as the user's own; the move itself starts an apply in the same run, which covers the usual case.
- By the Windows documentation `GetMonitorDevicePathCount` also counts monitors that are detached. Whether `GetWallpaper` fails for such a monitor is not established; if it does, the read now fails as a whole (before the round it read as "no picture"). The probe read 2 of 2 on this machine; 05-18 shows it on the real desktop before W1. Closed in code round 2 (N-3, `6a4deed0`): a monitor that is not attached is left out of the list.
- A monitor that showed no picture (a colour) keeps the thumbnail after a rollback and is restored like any other monitor that shows a picture of Sucrose's: "no picture" is never put back, because nothing here calls `Enable`. Recorded in FEATURES as a limit by the docs round (N-4, `c6a7f5c9`).
- `SetPosition(DWPOS_FILL)` is set with every picture, also by a restore and a rollback; the fit the user had is not saved or put back. Recorded in FEATURES as a limit by the docs round (N-4, `c6a7f5c9`), with what the legacy code shows.
- Outside this plan, noticed: the Phase 2 desktop repaint at Quit (`refresh_desktop`, 02-09) re-applies the one picture of `SPI_GETDESKWALLPAPER` through `SPI_SETDESKWALLPAPER` with no flags whenever renderers ran. With different pictures per monitor set by Background Image, what that does to them is not established. No default test reaches it (the test services select nothing, so they run no renderer). Code round 2 (CO-5, `3db22bf5`): at the exit the saved picture is put back before this repaint, so with Background Image on the repaint no longer meets the thumbnails, unless the restore did not end within its bound, which is logged.
- Not started, as instructed: CO-3, MH-3, CO-5, RP-3, RP-6. Code round 2 fixed CO-3, MH-3 and CO-5; RP-3 and RP-6 are left to the docs round, which recorded both in FEATURES (`e9e84405`, `c54ac28d`).

### Code round 2

The second code round: what the driver remembers after each outcome of a job (CO-3, N-1, N-2), a wallpaper that stops and the exit (CO-5), the platform's monitor list (N-3) and the cache file of a converted thumbnail (MH-3). One commit per finding, in that order; CO-5 has a second, comment-only commit. Ids in brackets are duplicates of the same defect.

| Finding | Title | Commit | What changed |
|---------|-------|--------|--------------|
| CO-3 | A failed apply loops forever when the turned-off value cannot be stored | `b7df4ee6` | The driver remembers the request whose apply failed as it was asked (`failed_for`) and hands out nothing while the same is asked, whether or not the off value could be stored; any other request forgets it, so a real change tries once more. |
| N-1 | An apply that meets a shell that is not ready is never tried again, and a failed read can turn the user's setting off at logon | `dc6f2632` | A read of the shell that fails and a shell with no monitor that plays are one outcome, `Applied::NotReady`: nothing is saved or set, one warning, Background Image stays on, and `Finished.not_ready` makes the request owed, which the driver hands out once more after `Driver::shell_changed` (the shell's `TaskbarCreated`, or a display change that has settled), without the slideshow rule and never by a timer. |
| N-2 | A failed apply leaves the thumbnail of an earlier apply on show with the setting off | `214a8a25` | `Driver::done` hands out one restore job together with `turn_off` when an apply failed and still is what is asked; by the rule `Ours` it sets the saved picture where the thumbnail of an earlier apply is still on show and writes nothing where none is, and the look at the stored off value starts no second restore. |
| CO-5 (MH-2, RP-1) | FEATURES and the code say the legacy Close leaves the Windows picture; the legacy Stop restores it | `3db22bf5`, `aac636d8` | Option A, the legacy rule: while Background Image stays on, a wallpaper that stops (the tray Close, a rule that holds the wallpaper of every monitor closed, the service closing) asks for one restore and one that is placed again for an apply; at the exit the shutdown worker waits for that restore, for at most 5 s after the renderers are gone (`OS_PICTURE_EXIT_WAIT`), before it repaints the desktop and reports the end, and the loop does not exit while that hold is there. The false parity sentence is corrected in FEATURES, the doc comment of `os_picture_wanted`, the key decision above and STATE.md; the second commit corrects one sentence of the driver's contract. |
| N-3 | The strict read may fail on a machine with a detached monitor | `6a4deed0` | The platform's monitor list asks `GetMonitorRECT` for each monitor and leaves out one that is not attached (the call fails, or answers with an empty rectangle: the pure `is_attached`), so it is never read, set or restored; a list with no attached monitor in it is an error of the read, not "no monitor". |
| MH-3 (CO-6, RP-8) | The converted PNG is named after the thumbnail's parent folder, not the theme folder, and reused by modification time only: two themes can share one cache file | `7be61e8a` | `wallpaper_file(thumbnail, folder, cache)` names the PNG after the theme folder and keeps `<folder>.key` next to it (the thumbnail's path, length and modification time); the converted file is used again only while that key matches, so two themes never share a file and a replaced thumbnail is converted again. |

Names this round changed: `Applied::NotReady { targets, monitors }` replaces `NoMonitor`; `Ran.not_ready` and `Finished.not_ready`; `Next.job` can be the restore that follows a failed apply; `os_picture_wanted` takes `closing`; `exit_work_done` takes `picture_held`; `start_shutdown` takes the receiver the loop lets go of; `wallpaper_file` takes the theme folder name. New: `Driver::shell_changed`, `Driver::busy`, `os_picture_stopped` (also what the Windows Slideshow gate calls "a wallpaper is applied"), `OS_PICTURE_EXIT_WAIT`, `wait_for_os_picture`; in the platform `listed`, `Listed`, `is_attached`. Log lines: `os wallpaper skipped` now also carries `reason="the shell cannot be read"`; new warning `the Windows picture was not put back in time, the service exits without waiting for it`; new debug line for monitors left out as not attached. With Background Image on, `os wallpaper restored` now also follows a tray Close, a rule Close of every monitor and the exit (05-18 G6 reads that line).

The doc comment of `Driver` in `apps/sucrose/src/os_wallpaper.rs` is the contract of what the service remembers between two looks (a look, one job at a time, and what is remembered after a job that set, was not ready or failed); each statement has a test on the recording fake: `a_failed_apply_is_not_tried_again_while_the_same_is_asked`, `an_apply_the_shell_was_not_ready_for_is_owed_until_the_shell_starts_or_the_displays_change`, `a_failed_apply_turns_the_setting_off_and_one_restore_follows_only_when_nothing_newer_was_asked`, `a_wallpaper_that_stops_gets_the_users_picture_back_and_one_that_is_placed_again_is_applied_again` and `a_service_on_default_settings_writes_nothing_to_the_windows_picture`. Through the service's `os_picture_wanted`: `with_background_image_on_every_stop_asks_for_one_restore_and_a_wallpaper_placed_again_for_an_apply` (the tray Close, a rule Close of every monitor, the exit; a rule Pause and a rule Close of one monitor of two ask for nothing) and `the_exit_waits_for_the_windows_picture_until_it_is_put_back_and_no_longer_than_the_bound`.

Decisions of this round, recorded in the FEATURES row:

- A rule that closes the wallpaper of some monitors only (the fullscreen rule with the scope of one screen) leaves the pictures as they are while another monitor plays. The legacy app had one engine and one picture for every monitor, so its rule Close always stopped everything; "no monitor plays any more" is the simplest rule that is true for both.
- The restore at a stop runs only where a picture of Sucrose's is on show and only while Background Image is on. The legacy `ResetDefault` ran at every stop whatever the setting and set the saved picture over any other.
- The off toggle does not store the picture on show again (the legacy `SetSetting` before `ResetDefault`). A picture set by hand while the row was on is kept because it is not Sucrose's, and becomes the saved one at the next apply.
- The bound of the exit is a wait on the shutdown worker, not a loop timer (timer ids 1 to 10 stay as they are): the repaint has to wait for the restore on that worker anyway, and the loop's exit check follows the same hold. 5 s was chosen, not measured: the restore is one read of the shell and one set per monitor and runs while the renderers close; the 20 s of the startup wait is for a person at a prompt.

Verification (Windows toolchain, logs in `target/vlog/fix12-r2-*.log`): `cargo fmt --all --check` clean; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test -p sucrose-platform` 302 passed, 0 failed, 11 ignored; `cargo test -p sucrose` 929 passed, 0 failed, 70 ignored (875 unit tests, 42 of them in `os_wallpaper`); `cargo test -p sucrose-portal` 552 passed, 0 failed. The first full run of `cargo test -p sucrose` on the final code had one failure, `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` of `tests/portal.rs` (the WebView2 browser process did not exit in time; one of the two known sporadic WebView2 tests, not touched by this plan); it passed alone and in the second full run, which is the one counted. Read-only on the real desktop, once: `os wallpaper probe: listed=2 left_out=0` (the new ignored probe next to the platform code) and `os wallpaper probe: monitors=2 with_picture=2 transcoded_name=0 displays=2 matched_device_paths=2 slideshow_active=Some(false)`. Not run: no Linux or macOS build (the changed code of the service is cfg-free, the platform change is inside the Windows module and the `Platform` trait changed in a doc comment only), no service or Portal started by hand, no Explorer restart, no logon, no detached monitor.

Machine safety: no test and no run of this round called `IDesktopWallpaper::SetWallpaper`, `SetPosition`, `Enable`, `SetSlideshow`, `SystemParametersInfo(SPI_SETDESKWALLPAPER)`, `set_os_wallpaper` or `disable_slideshow`; every write path ran against the recording fake. The services the integration tests of `cargo test -p sucrose` start run on default settings in scratch folders; that the defaults (Background Image off, both slideshow settings off) hand out no job at start, while running, at a tray Close, at a rule Close of every monitor and at the exit, and so hold the exit for nothing, is proven by `a_service_on_default_settings_writes_nothing_to_the_windows_picture` (on the fake) and `the_default_settings_ask_nothing_of_the_windows_picture_at_start_while_running_at_a_tray_close_and_at_exit` (through `os_picture_wanted`). No Sucrose process was left after the runs.

`TaskbarCreated` for a service that started before the shell at logon, by reading (not by a run): Windows documents the message as broadcast to every top-level window whenever the shell creates the taskbar, which includes the first time at logon, and the service's hidden window is a top-level window that has registered the message, so the service should get it and try the owed apply then. The second chance is a display change that has settled, which the service only follows while a wallpaper has a job. Whether either arrives at a real logon with Priority or Scheduler startup was not established.

Open after this round, for the docs round or the maintainer:

- The wiring in the service loop has no test of its own: the two `shell_changed()` calls (the shell restart event, the settled display change) and the hold of the exit (made at the two points that start the shutdown, let go when no job runs or when the shutdown worker reports). Their pure parts are tested (`Driver`, `os_picture_wanted`, `wait_for_os_picture`, `exit_work_done`).
- Only an apply is owed. A restore the shell was not ready for (at off, at a stop, at the exit) is logged and not tried again. Recorded in FEATURES as a limit by the docs round (N-5, `8eb0a6b0`).
- A Windows session that ends (log off, shut down) does not go through the exit path, by reading: the event loop handles no end-of-session message. The thumbnail then stays the Windows picture; the next start applies the thumbnails again, and a later stop or the off toggle puts the saved picture back (corrected by the docs round, which records the limit in FEATURES, N-5, `8eb0a6b0`: this line said "until the next start").
- The answer of `GetMonitorRECT` for a detached monitor was read from the Windows documentation and the `windows` crate source, not seen: this machine listed 2 attached monitors and none left out.
- The key of a converted thumbnail holds the thumbnail's path as given, not its name inside the theme: a library move costs one conversion.
- Turning Windows Slideshow on while a rule holds every wallpaper closed is stored without a check, like turning it on with no wallpaper applied (the rule runs when the wallpaper is placed again). Recorded in 05-UI-SPEC.md (the E2 error row) and FEATURES by the docs round (N-6, `43d382fa`).
- Left alone for the docs round, as instructed: RP-3, RP-6, the fit and solid-colour limits, the sample path. All four are done in the docs round below.

### Docs round

The third round changes no behaviour. Five findings are records in `docs/FEATURES.md` and `05-UI-SPEC.md`; the one source edit is the sample path of a unit test (N-7). One commit per finding, in the order below, then one commit that orders the DESK-09 row.

| Finding | Title | Commit | What changed |
|---------|-------|--------|--------------|
| RP-3 | Background Image ends an active Windows slideshow even when "Disable Windows slideshow" is off; not recorded | `e9e84405` | The DESK-09 row records, as following from the mechanism and not observed, that a Background Image apply is expected to end an active slideshow whether or not the box is ticked (the thumbnail is set with the call the slideshow-off routine relies on), what is left to the box, and that off puts back the one slide that was saved, not the slideshow. |
| RP-6 | Windows Slideshow turned on with no wallpaper applied does not turn the slideshow off (legacy did so at once); the difference is not in FEATURES | `c54ac28d` | The row says that the OS is asked, and the change can be refused, only while a wallpaper is applied, that otherwise the value is stored with no OS call and a failure at the next placed wallpaper is only logged, and records the legacy difference (the legacy switch called `DisableSlideshow()` at once, with or without a wallpaper, and ignored the result). |
| N-4 | FEATURES does not record the limits for a monitor that showed no picture and for the fit | `c6a7f5c9` | Two limits in the row: a monitor that showed no picture gets the thumbnail and at a restore the saved picture when one is stored ("no picture" is never put back, nothing calls `Enable`), and `SetPosition(DWPOS_FILL)` follows every picture set through the shell object, so the user's fit is not saved or put back, which is the legacy behaviour as far as the code in the repository shows. |
| N-5 | Limits of code round 2 are not in FEATURES | `8eb0a6b0` | Three limits in the row: only an apply is owed while the shell is not ready (a restore is logged and not tried again by itself), a Windows session that ends does not run the exit path, and the 5 s bound of the exit was chosen, not measured. The sentence on a rule that closes the wallpaper of some monitors only was already in the row (`3db22bf5`) and is unchanged. |
| N-6 | 05-UI-SPEC E2 "wallpaper applied" no longer covers a wallpaper every monitor's rule holds closed | `43d382fa` | The E2 error row of `05-UI-SPEC.md` says when Windows Slideshow turned on is checked with the OS and what "applied" means (placed on at least one monitor, not closed from the tray, not held closed on every monitor by a performance rule), with the remark "changed by the 05-12 review"; the FEATURES row carries the same definition. |
| N-7 | A unit test uses a sample library path that equals a real library root | `3aae6b02` | The five literals of the sample library root in `the_users_picture_is_saved_unless_it_is_empty_or_one_of_ours` use a neutral root of the same length; the assertions and the formatting are unchanged. |

The DESK-09 row as a whole (`c3c484aa`): read once against the code at HEAD and ordered as what the two rows do, the five behaviour changes against the legacy app, the six limits, and the proof with what waits for 05-18 W1 and W2. Dropped: the parenthesis on a monitor without a picture in the sentence on a set that fails, which the limit of N-4 now says once. Reworded: "rollback" in the two limits of N-4 (the row does not use the word elsewhere) and the closing sentence, which now names what W1 and W2 check. No other sentence changed and no recorded behaviour change or limit was removed; `docs/FEATURES.md` still has no final newline.

What the new statements rest on (reading only, nothing was run on the real desktop):

- RP-3: `apply_background` sets every planned monitor whatever `disable_slideshow` says; the platform's `set_wallpaper` and `disable_slideshow` both call `IDesktopWallpaper::SetWallpaper`, and `disable_slideshow` fails when the background still is a slideshow afterwards. Legacy: `SetWallpaper` in `Background.cs` calls `SetPathSystemParameters` and then `DisableSlideshow` only when the box is ticked. The effect on a real slideshow was not observed.
- RP-6: legacy `DisableSlideshowLiveChecked` in the Portal's `WallpaperSettingViewModel.cs` stores the value and calls `DisableSlideshow()` when it is on, with no check that a wallpaper runs and without using the result.
- N-4: `put_back` skips a monitor that showed no picture and `restore_background` sets the stored path on every monitor that shows a picture of Sucrose's; the platform has no `Enable` and no `GetPosition` call. Legacy: `SetWallpaper` and `ResetDefault` both call `SetStyleRegistry(Refresh: false)` and `SetTileRegistry(Refresh: false)`, and nothing in `src/` reads the style. The defaults of the two helpers are in Skylark.Wing, outside the repository; the Skylark source the plan names as a read-only reference has the style "10" and the tile "0".
- N-5: `run_job` logs a restore that fails as a warning and `Driver::done` makes only an apply owed. No `WM_QUERYENDSESSION` or `WM_ENDSESSION` is handled in `apps/` or `crates/`, and `src/` has no end-of-session handler either; the legacy `ResetDefault` is called from `Kill.Stop` and the Portal's Background Image toggle only. In both apps a log out rule set to Close stops the wallpaper when its notification comes (legacy `SessionSwitchReason.SessionLogoff`, Rust `WTS_SESSION_LOGOFF`); whether it comes before the process ends at a real sign out was not observed.
- N-6: `os_slideshow_gate` calls a wallpaper applied when `fleet.has_jobs()` and not `os_picture_stopped`. `05-UI-SPEC.md` had no "wallpaper applied" wording before this round (the phrase is the code's and the plan's), so the remark adds the condition to the E2 error row.

Verification (Windows toolchain, logs in `target/vlog/fix12-docs-*.log`): `cargo fmt --all --check` clean, and `cargo fmt --all` changed nothing; `cargo test -p sucrose --bin sucrose os_wallpaper` 42 passed, 0 failed, 0 ignored (835 filtered out), with `the_users_picture_is_saved_unless_it_is_empty_or_one_of_ours ... ok`; `cargo clippy -p sucrose --all-targets -- -D warnings` clean. The round's instructions name `cargo test -p sucrose --lib os_wallpaper`; the package has no library target, so the filter ran on the unit tests of its binary, which start no service. Not run: the workspace tests (a docs round; the orchestrator runs the gate), no Linux or macOS build (the source change is five string literals inside a test), no service, no Portal, no probe.

Machine safety: no test and no run of this round called `IDesktopWallpaper::SetWallpaper`, `SetPosition`, `Enable`, `SetSlideshow`, `SystemParametersInfo(SPI_SETDESKWALLPAPER)`, `set_os_wallpaper` or `disable_slideshow`: the 42 tests of the filter run on the recording fake, and nothing else was started. No Rust Sucrose process ran before or after. That the defaults reach no write at start, while running, at a tray Close and at exit stays proven by `a_service_on_default_settings_writes_nothing_to_the_windows_picture` (part of this round's filter) and `the_default_settings_ask_nothing_of_the_windows_picture_at_start_while_running_at_a_tray_close_and_at_exit` (`service.rs`, unchanged and not run this round).

Open after this round, for the maintainer or the 05-18 checkpoint:

- RP-3: the reading that would show the effect (the background type after a Background Image apply with a slideshow active and the box off; in Per display also when only some monitors get a thumbnail) is not a step of `05-18-PLAN.md`, which this round does not edit; it has to be carried to W2. If the maintainer wants the legacy meaning of the box instead, `apply_background` has to leave the picture alone, or fail with the toast, while a slideshow is active and the box is off: a product decision, not taken here.
- RP-6: the row records the difference. Legacy parity (every turn-on is checked with the OS, with or without a wallpaper) would be a small change in `Driver::hold_toggle` and is the maintainer's choice.
- N-7: the same test keeps a made-up cache path under the profile of a user named `x`; it names no real folder and was left as it is, because the finding asks for the library root and nothing else.

## Self-Check: PASSED

The three new files and both task commits (`e484dec3`, `29b7c702`) exist.
