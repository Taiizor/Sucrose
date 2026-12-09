---
phase: 05-m4-product-features
plan: 62
subsystem: service-notices
tags: [service-notice, renderer-notice, start-marker, tray-tooltip, notice-banner, crash-test, svc-05, d-31]
requires:
  - phase: 05-m4-product-features
    provides: "05-59: crash_report::{AppKind::Service, read_reports, report_dir}; 05-60: PortalRequest::CreateLogBundle and the system worker; 05-61: the Portal crash dialog and the crash-test pattern"
provides:
  - "apps/sucrose/src/notices.rs: Marker, ServiceNotice, RendererNotice, Notices, tooltip_with_notice, shown_line; the marker file <data>/ServiceRunning"
  - "IPC (append-only, PORTAL_PROTOCOL_VERSION stays 17): PortalEvent::Notices(NoticesView), NoticesView, ServiceNoticeView, NoticeKindView, PortalRequest::{DismissNotice, StartWallpaperAgain}"
  - "sucrose_platform::LoopEvent::EndSession (WM_ENDSESSION with a nonzero wParam)"
  - "Portal banner::{NoticeBanner, NoticeButton, notice_banners, notice_banner, bundle_file_name, bundle_request}"
  - "service keys Portal.TrayIcon.{ServiceNotice,RendererNotice} (service.en.yml only), Portal keys Portal.Crash.{ServiceNotice,ServiceReport,RendererNotice,RendererMore,Dismiss,StartAgain,LogBundle}"
  - "the crash-test Cargo feature of the sucrose app (writes_base = https://127.0.0.1:9)"
  - "log lines: service notice pending, renderer notice monitor=, notice dismissed kind="
affects: [05-63, 05-70, 05-71, 05-72, 05-73, 05-74, 05-75]
plan_head_before: 165c8a367ce2a340b6d4fd1258d5bb41b7ea687a
plan_head_after: 4b082db161e1256c5fea134b9a4f7be795cf4e3e
actuals:
  tokens: 23000
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A start marker file that the process removes at a clean exit (Drop, skipped while panicking) and at the OS session end tells a crash or a kill from a clean exit at the next start"
    - "The tray tooltip notice line lives in a thread-local on the loop thread (notices::shown_line), so the many show_tray call sites need no new argument; the end of every Wake pass re-shows the tray when the line changed and sends the notices to the Portal when they differ from the last sent"
key-files:
  created:
    - apps/sucrose/src/notices.rs
  modified:
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/telemetry.rs
    - apps/sucrose/src/i18n.rs
    - apps/sucrose/Cargo.toml
    - apps/sucrose/locales/service.en.yml
    - crates/sucrose-ipc/src/portal.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows/event_loop.rs
    - apps/sucrose-portal/src/banner.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - xtask/src/localize.rs
    - docs/FEATURES.md
key-decisions:
  - "The marker is written only after the service endpoint was bound, so a second sucrose that finds the service running never touches it; it is removed by Drop on any normal return of run(), and a panic keeps it"
  - "A renderer notice is dropped when its slot is no longer in fleet.stopped (a Use, a new theme or a monitor change started the renderer again), so no banner outlives the condition it reports"
  - "RendererNotice carries the slot besides the monitor so Start Wallpaper Again knows which renderers to start; the monitor name is the one the status line uses"
requirements-completed: []
coverage:
  - id: D1
    description: "A killed service leaves the ServiceRunning marker and the next start logs 'service notice pending' once and keeps a service notice; a clean exit and the OS session end remove the marker"
    requirement: SVC-05
    verification:
      - kind: unit
        ref: "apps/sucrose notices::tests::a_marker_left_by_a_run_that_did_not_end_cleanly_gives_the_service_notice, a_clean_exit_and_a_session_end_remove_the_marker"
        status: pass
      - kind: other
        ref: "scratch run: start, taskkill, start on target/round-d-62, one 'service notice pending' line"
        status: pass
    human_judgment: false
  - id: D2
    description: "A renderer that used up its budget gives one notice per monitor, merged in one banner with the count; Start Wallpaper Again and Dismiss Notice send their requests"
    requirement: SVC-05
    verification:
      - kind: unit
        ref: "notices::tests::a_renderer_that_used_up_its_budget_gives_one_notice_per_monitor, banner::tests::notice_* (4), app::tests::the_notices_of_the_service_draw_as_banners_and_their_buttons_send_their_requests"
        status: pass
    human_judgment: true
    rationale: "The real renderer crash (three crashes in a minute) and the look of the banners on screen were not run; 05-75's crash step proves them with the maintainer"
  - id: D3
    description: "The tray tooltip keeps the rule line first and drops the notice line before the rule would be cut at 127 UTF-16 units"
    requirement: SVC-05
    verification:
      - kind: unit
        ref: "notices::tests::the_tooltip_keeps_the_rule_first_and_drops_the_notice_before_cutting_the_rule"
        status: pass
    human_judgment: true
    rationale: "No tray was shown (desktop safety); the text and its cut are proven through the pure function only"
  - id: D4
    description: "The crash-test feature points the telemetry writes at https://127.0.0.1:9; the default build writes to Soferity"
    requirement: SVC-05
    verification:
      - kind: unit
        ref: "telemetry::tests::the_default_build_writes_to_soferity; cargo build -p sucrose --features crash-test --target-dir target/crash-test"
        status: pass
    human_judgment: false
duration: 26 min
completed: 2026-12-09
status: complete
---

# Phase 5 Plan 62: The service and renderer notices Summary

**A ServiceRunning start marker, a service crash notice and a renderer budget notice that reach the Portal as two Warning banners and the tray as one more tooltip line, and a crash-test address for the service's telemetry writes.**

## Performance

- **Duration:** 26 min (2026-12-09T20:12Z to 20:38Z)
- **Tasks:** 2
- **Files modified:** 17 (1 new)

## Accomplishments

- `notices.rs`: the marker `<data>/ServiceRunning` (the pid only), written after the endpoint was bound, removed by `Marker::end`, by Drop on a normal return of the service and at the OS session end; a panic keeps it. A start that finds it logs `service notice pending`; `report_saved` is true only for a valid `Sucrose.Service` report newer than the marker.
- The service adds a renderer notice when `Decision::GiveUp(Exhausted::Crashes)` is taken (one per slot, log `renderer notice monitor=`), sends `PortalEvent::Notices` after the Welcome and whenever the notices change, handles `DismissNotice` and `StartWallpaperAgain` (`Fleet::restart_stopped`: fresh budget, spawn), and drops a renderer notice once the renderer runs again.
- The Portal draws at most two Warning banners under the connection banner (service banner with Create Log Bundle and Dismiss Notice; renderer banner with Start Wallpaper Again as primary and Dismiss Notice, several monitors merged with "Monitors affected: {count}"). Create Log Bundle opens the Portal's save dialog with `sucrose_log_yyyyMMdd_HHmmss.zip` and sends `CreateLogBundle`.
- The tray tooltip adds the notice line after the rule or status line with " · " and drops it before the rule line would be cut.
- The `crash-test` feature of the sucrose app; FEATURES holds the three new sentences.

## Task Commits

1. **Task 1: marker, notices, IPC, tooltip, crash-test address** - `e2f2db22` (feat)
2. **Task 2: banners, buttons, keys, FEATURES** - `4b082db1` (feat)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] A shutdown or log off left the marker, so every Windows shutdown would give a false crash notice**
- **Found during:** Task 1
- **Issue:** The plan's edge (SVC-05) says a session end leaves no notice and calls on "the platform's end-session notification that already ends the service at logoff", but the platform did not handle `WM_ENDSESSION` at all (the loop window is top-level and receives it; `DefWindowProc` lets the OS end the process).
- **Fix:** `LoopEvent::EndSession` (a nonzero `wParam` only), handled by the service (`Marker::end`) and ignored by the renderer's loop; test `a_posted_end_of_session_arrives_as_the_end_session_event_and_a_cancelled_one_does_not` posts the message to the test loop's own hidden window.
- **Files modified:** crates/sucrose-platform/src/lib.rs, crates/sucrose-platform/src/os_windows/event_loop.rs, apps/sucrose/src/render.rs, apps/sucrose/src/service.rs
- **Commit:** e2f2db22

**2. [Rule 3 - Blocking] The new PortalEvent variant broke the Portal build in Task 1**
- **Found during:** Task 1 (clippy over the workspace)
- **Fix:** a log-only arm in `app.rs` in Task 1, replaced by the real handling in Task 2.
- **Commit:** e2f2db22, 4b082db1

**3. [Orchestrator instruction 15] AWAITING_TRANSLATION in xtask/src/localize.rs**
- Appended `Portal.TrayIcon.ServiceNotice` and `Portal.TrayIcon.RendererNotice`; the Portal keys are covered by the existing `Portal.Crash.` prefix. `cargo xtask localize --check` still prints them as missing in the Rust-only language files, as expected until 05-71..05-74.

**Smaller differences from the plan text:** `RendererNotice` carries `slot` besides `monitor`; the notice view is `NoticesView { service: Option<ServiceNoticeView>, monitors: Vec<String> }`; `notices::shown_line` and `Notices::retain_slots` are new; `Marker::begin` takes the report folder as a parameter so a test can use a scratch folder.

**Total deviations:** 1 auto-added (Rule 2), 1 auto-fixed (Rule 3), 1 orchestrator instruction.

## Names later plans rely on

- `notices::{Marker, Notices, ServiceNotice, RendererNotice, tooltip_with_notice, shown_line}`, marker file `ServiceRunning`
- `PortalEvent::Notices`, `NoticesView`, `ServiceNoticeView`, `NoticeKindView`, `PortalRequest::{DismissNotice, StartWallpaperAgain}`
- `LoopEvent::EndSession`
- Portal: `banner::{NoticeBanner, NoticeButton, notice_banners, notice_banner, bundle_file_name, bundle_request}`, `PortalApp::on_notice_button`; debug selectors `notice-banner-0` and `notice-banner-1`
- Tests: `round_d_notice_messages_round_trip` (sucrose-ipc), the five `notices::tests` and `telemetry::tests::the_default_build_writes_to_soferity` (sucrose), `banner::tests::notice_*` and `app::tests::the_notices_of_the_service_draw_as_banners_and_their_buttons_send_their_requests` (sucrose-portal)
- The crash-test feature of the sucrose app: `cargo build -p sucrose --features crash-test --target-dir target/crash-test` (the 05-75 crash step uses it for the service)

## What was run and what was only read

- Run: the six Task 1 tests, the four banner tests, the app-level banner test, the IPC round-trip test, the end-session platform test; each of the platform test and the notices tests 20 times (0 failures); the scratch service run (start, taskkill, start: marker present after the first run, exactly one `service notice pending` line over both runs, no Rust Sucrose process left); the crash-test build into `target/crash-test`; `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo xtask ci` (exit 0, 3778 passed, 0 failed).
- Only read, not run: a real renderer crash loop (`GiveUp` handling in the Exited event, `Fleet::restart_stopped`, the end-of-pass re-show of the tray and the send of the notices have no test of their own; the pure parts and the Portal side are tested); the real tray tooltip on screen (no tray was shown); the real `WM_ENDSESSION` of a shutdown or log off (the posted message is tested); a clean exit removing the marker in a running service (Drop is unit-tested); the look of the banners on screen. The crash step of 05-75 should cover the first three with the maintainer.
- The crash-test-only test (`the_crash_test_build_writes_to_the_closed_local_address`) compiles only with the feature and was not run (it would need a second test build into target/crash-test).

## Issues Encountered

- The Create Log Bundle result (the toast "The log bundle was saved to {path}.") is not shown yet: the plan names no key for it and the System page toasts come with 05-70, so the `PortalEvent::System` answer is still only logged. A user who saves a bundle sees no confirmation until 05-70.
- The monitor in both the banner and the tray line is the id the status line uses, not a friendlier display name.

## Known Stubs

None.

## Threat Flags

None. The marker holds only a pid (T-05-131 accepted); the crash-test address is compiled into the feature only (T-05-132).

## Next Phase Readiness

05-63 can build on the notices and the crash-test service build; 05-70 should show the `PortalEvent::System` result of Create Log Bundle with its toasts; 05-71..05-74 translate the nine new keys (seven Portal, two service).

## Self-Check: PASSED

- Files: notices.rs, banner.rs, the changed files exist.
- Commits: e2f2db22 and 4b082db1 are ancestors of HEAD.
