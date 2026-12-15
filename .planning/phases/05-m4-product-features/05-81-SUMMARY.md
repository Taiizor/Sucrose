---
phase: 05-m4-product-features
plan: 81
subsystem: updater-ui
tags: [gpui, update-window, about, ipc, i18n, rtl]

requires:
  - phase: 05-m4-product-features
    provides: "05-79 UpdateView/UpdateStage/UpdateFailure and CheckForUpdates, 05-80 StopUpdate and the verified download"
provides:
  - "The Update window (dialogs/update.rs): seven states with the UI-SPEC copy, two hosts (modal and the compact UpdateWindow mode)"
  - "About: Last Checked line and a Check for Updates button"
  - "The service keeps the latest UpdateView and sends it right after a Portal's Welcome"
  - "Legacy Update.WindowTitle imported for the 25 languages; the awaited-translation test filter"
affects: [05-82, 05-83, 05-94, 05-98, 05-99]

actuals:
  tokens: 20950
  tasks: 2
  commits: 4
plan_head_before: 50808819eda87f5021dcc5ebceb96de3a0bf0482
plan_head_after: e575b50bfb01d0f5a2e67fa4c54b1300524547c4
commits: 4

tech-stack:
  added: []
  patterns: ["one entity drawn in two hosts (modal dialog and window root) with the buttons built from the entity", "RED commit against stubs, then the implementation"]

key-files:
  created:
    - apps/sucrose-portal/src/dialogs/update.rs
  modified:
    - apps/sucrose-portal/src/dialogs/about.rs
    - apps/sucrose-portal/src/dialogs/mod.rs
    - apps/sucrose-portal/src/main.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/header.rs
    - apps/sucrose-portal/src/assets.rs
    - apps/sucrose-portal/src/settings/mod.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/locales/legacy.*.yml
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/update.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose/src/portal_link.rs
    - xtask/src/localize.rs
    - docs/FEATURES.md

key-decisions:
  - "No decision entry written (D-063 stays the last one)."
  - "The compact mode's start: Welcome, then 300 ms later a check is asked for unless the service sent a running state; until then it shows only running states, so a state of an earlier check never flashes."

requirements-completed: []

duration: 30 min
completed: 2026-12-15
status: complete
---

# Phase 05 Plan 81: The Update window and the About additions Summary

**The Update window (modal in the open Portal, or alone through `sucrose-portal.exe UpdateWindow`) draws the service's live update state with the UI-SPEC copy, and About shows Last Checked and starts a check.**

This plan marks no requirement (`requirements-completed: []`): 05-98 and 05-99 mark SVC-03 and UI-04 from these tests and their own runs.

## Performance

- **Duration:** 30 min (start 2026-12-15T03:11Z, end 03:41Z)
- **Tasks:** 2 (both TDD: a RED commit against stubs, then the implementation)
- **Files modified:** 42 (24 of them the generated `legacy.<xx>.yml`, one line each)

## Accomplishments

- `dialogs/update.rs`: `UpdateDialog` with a pure `dialog_state` (icon, Heading, Label line, 8 px bar, buttons, Escape rule) for Checking, Up to date, Found/Downloading, Verifying, Installing and the eight failures. Hosts: `open_modal` (dialog of the Portal window) and `run_window` (compact window, 480 px, own process, ends with its window).
- Open Release Page goes through `dialogs::open_link` with `https://github.com/Taiizor/Sucrose/releases/tag/v<version>` of a version that is only digits and dots, else the releases list; never an asset address. A failure carries no version, so the dialog remembers the release of the last Found, Downloading, Verifying or Installing state.
- `main.rs`: `UpdateWindow` is `PortalPage::Update` (so `hello_page` names it and every "one page, no --editor-only, no --crash" rule of the parser applies). With another Portal open the service tells the newcomer AlreadyOpen and passes the page on; the open Portal gets `Focus { page: Update }` and opens the dialog and starts a check.
- Service: `update::LatestState` (note on every update event, `follow_up` after the Welcome when a Portal registers).
- About: Last Checked line (legacy `Portal.OtherAbout.Update.Description`) and the Check for Updates button; the click sends `CheckForUpdates`, closes About and opens the Update window.
- Strings: 18 `Portal.Update.*` keys and `Portal.OtherAbout.CheckForUpdates` in `sucrose.en.yml` and `REQUIRED_KEYS`; `Update.WindowTitle` imported through the PORTAL target of `cargo xtask localize`; the test-only `AWAITING_TRANSLATION` filter re-added in `xtask/src/localize.rs` (stricter than Round D's: only an "is missing" line of `sucrose.<xx>.yml` or `setup.<xx>.yml` with a two-letter `<xx>` other than `en`).

## Task Commits

1. **Task 1 RED:** `e23d910b` (test) - **GREEN:** `d95e96ba` (feat)
2. **Task 2 RED:** `fa780f2c` (test) - **GREEN:** `e575b50b` (feat)

**Plan metadata:** the docs commit that follows this SUMMARY.

## What was run and what was only read

Run (this machine, Windows toolchain):
- `cargo xtask ci` exits 0 after the last commit's code (fmt, `clippy --workspace --all-targets -D warnings`, `cargo test --workspace`).
- The named tests, each with its "... ok" line: the seven `update_dialog_*` and `rtl_update_dialog_mirrors` tests, `tests::update_window_is_a_mode_of_its_own`, `the_update_page_and_update_time_round_trip`, `update::tests::a_portal_that_connects_during_a_check_gets_the_running_state`, `localize::tests::an_awaited_translation_is_told_from_any_other_problem`, `localize::tests::the_committed_locale_files_have_no_problem`, the two `about_*` window tests and `settings_host::tests::the_view_carries_the_update_time`. Extra tests added: `update_window_asks_for_a_check_unless_the_service_sent_a_running_state`, `update_a_dialog_starts_on_a_running_state_or_on_checking`, `update_dialog_release_page_is_the_tag_page_of_a_checked_version`, `update_a_check_stamps_the_last_checked_time_and_other_states_do_not`, `about_last_checked_text_is_the_stored_time_as_local_text`.
- The new GPUI tests (`update_`, `about_`, `rtl_update`) and the service test were run 60 times each in a loop: 0 failures. (No COM, registry or pipe FFI was added, so no 20-run FFI loop applies.)
- The live gate of Task 1: scratch settings (consent answered, statistics, exceptions, Discord and automatic update off, 1 Kilobyte limit), the service started with `--no-portal` (pid recorded and logged), then `sucrose-portal.exe --no-focus UpdateWindow` (pid recorded). The Portal log has `update dialog state=Checking` and then `update dialog state=UpToDate`; the service log has `update check result=up-to-date 26.11.22.1`, `update post skipped reason="statistics are not allowed"` (no `update post status=` line) and one `service started` line. I looked at the capture of Sucrose's own window: the heading "Sucrose is up to date. Version 26.11.22.1.", the CircleCheck icon and Close at the end edge. Both processes were stopped by pid (the service had already ended on its own when the Portal went, as it does when nothing needs it) and `tasklist` lists neither id. The live read of `/v8/Kernel/Release` was one read; nothing else left the machine.

Only read, not run: the Linux and macOS builds (no new `cfg` arm: `architecture()` uses `cfg!` with a fallback, so nothing is unused on another target); the tray path (05-83); the Stopped, Verifying and Installing states in the real window (covered by the GPUI tests only: no Rust `.sig` exists on the live list, so a real check never gets there).

## Names later plans rely on

- `dialogs::update::{UpdateDialog, Host::{Window, Modal}, Action, Glyph, Line, DialogState, dialog_state(&UpdateView, architecture), initial_view, release_page, open_modal(link, window, cx), on_state(view, window, cx), remember_time(text, cx), last_checked(cx), run_window(no_focus, link, early, events, settings), WINDOW_WIDTH}`; `UpdateDialog::{new, set_view, check_unless_running, press, close_requested, close, on_escape, on_link_event}`.
- `dialogs::about::{open(link, window, cx), last_checked_text, last_checked_line}` (`open` takes the link now; the header passes it).
- `dialogs::urls::RELEASES`; `PortalPage::Update` (wire index 7); `PortalSettings::update_time` and `sucrose_ipc::portal::LEGACY_MIN_TIME`; `portal_args(Some(PortalPage::Update))` is `["UpdateWindow"]` (what a service launch for the tray, 05-83, starts).
- `sucrose::update::LatestState::{note, follow_up}` (the service variable `last_update`).
- Element ids for tests: `update-icon`, `update-heading`, `update-line`, `update-progress`, `update-close`, `update-stop`, `update-release`, `update-retry`, `about-version`, `about-last-checked`, `about-check-updates`.
- Keys: `Portal.Update.{Checking, UpToDate, Downloading, Progress, Verifying, Installing, TryAgain, OpenReleasePage, StopDownload, Close}`, `Portal.Update.Error.{NoConnection, ReleasesUnreadable, NoInstallerForArch, DownloadFailed, Stopped, VerificationFailed, InstallerNotStarted, TemporaryFolder}`, `Portal.OtherAbout.CheckForUpdates`, legacy `Update.WindowTitle`. Log line `update dialog` with fields `state=` and `failure=`.
- `xtask/src/localize.rs` tests module: `AWAITING_TRANSLATION` (entries `"Portal.Update."`, `"Portal.OtherAbout.CheckForUpdates"`; 05-83 appends its three keys), `is_awaiting_translation`, `an_awaited_translation_is_told_from_any_other_problem`; 05-98 removes them.
- The Update window takes a Portal's one registration (the service has one registered Portal): while it is open, a normal Portal launch gets AlreadyOpen and the Focus goes to the window (it activates itself). The UI-SPEC rule "remember a second launch and open the Portal normally afterwards" is not in this plan.

## Decisions Made

None new (no D entry; D-063 remains the last).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `ShieldCheck` was not an embedded icon**
- **Found during:** Task 1 (the plan names the verifying icon)
- **Fix:** added `ShieldCheck` to the icon list of `assets.rs`.
- **Committed in:** e23d910b

**2. [Rule 3 - Blocking] `PortalSettings::update_time` belongs to Task 1's tests**
- **Found during:** Task 1 (the plan's ipc test `the_update_page_and_update_time_round_trip` runs in Task 1's verify while the field is listed under Task 2)
- **Fix:** the field, its default (`LEGACY_MIN_TIME`) and `view_of` came with Task 1; Task 2 added the settings_host test and the About use.
- **Committed in:** e23d910b

**3. [Rule 3 - Blocking] The Portal learns the check time without a new settings broadcast**
- **Found during:** Task 2
- **Issue:** the service saves `Update.Time` without sending `PortalEvent::Settings` (that event reloads every page and asks the consent again), so a Portal opened earlier would keep an old time.
- **Fix:** the Portal keeps the time of the Welcome or of a new settings view (`remember_time`) and stamps the local time (the same `local_date_time` call the service uses) when a Checking state arrives. No IPC change.
- **Committed in:** e575b50b

### Open finding

- The compact window sets `is_minimizable: false`, but the shared `TitleBar` component still draws Minimize and Maximize (the capture shows them; the crash window uses the same component). The UI-SPEC says the window never has them. Hiding them means turning the component's `window_controls` off and drawing a close button by hand, which I left out of this plan. Recorded for /gsd-verify-work and the maintainer's check.

### Choices the plan left open

- Found reads as the start of the download (Downloading heading, indeterminate bar, Stop Download); Installing uses the RefreshCw icon.
- The Stop Download button only sends `StopUpdate`; the window then shows the Stopped state with Try Again (the UI-SPEC has that error copy), instead of closing as the install dialog does. Closing the compact window or the X while downloading sends `StopUpdate` first.
- Escape is ignored while downloading as well as while verifying and installing (as the install dialog does); it closes in Checking, Up to date and the failures.
- The modal replaces About: Check for Updates closes About and opens the Update window.
- Architecture name in the "no installer" text: x64, ARM64 or x86 for this build.

**Total deviations:** 3 auto-fixed (all blocking-type), 1 open finding. **Impact:** none on the plan's goal.

## Issues Encountered

- The first GPUI run of `update_dialog_open_release_page_opens_the_tag_page_never_an_asset` failed because the test sent a Failed state to a compact window that had not decided its check yet (it takes only running states then). The test now sends a running state first, which is the real order.
- `cargo xtask ci` failed once on an unused `ButtonVariants` import in about.rs; removed.

## Known Stubs

None.

## Threat Flags

None: T-05-170 (only the built-in releases address with a checked version), T-05-223 (the run stopped only the two recorded ids) and T-05-260 (the filter passes only the "is missing" line of a `sucrose.<xx>.yml` or `setup.<xx>.yml` file for a listed key; tested both ways) hold.

## Next Phase Readiness

05-82 (the hand-over and the automatic check) can use `UpdateDialog`, `open_modal` and `LatestState`. 05-83 (tray) starts the window with `portal_args(Some(PortalPage::Update))` and appends its keys to `AWAITING_TRANSLATION`.

## Self-Check: PASSED

- Created file `apps/sucrose-portal/src/dialogs/update.rs` exists; commits `e23d910b`, `d95e96ba`, `fa780f2c`, `e575b50b` are ancestors of HEAD; `cargo xtask ci` exit 0.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-15*
