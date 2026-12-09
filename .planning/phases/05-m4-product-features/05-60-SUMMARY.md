---
phase: 05-m4-product-features
plan: 60
subsystem: service-system-worker
tags: [log-bundle, clear-logs, system-worker, save-dialog, tray, svc-07, tray-02, d-008]
requires:
  - phase: 05-m4-product-features
    provides: "05-59: the log folder and report folder layout, the module logging convention (start_module / module_off); Round C: the worker-with-queue shape of theme_ops"
provides:
  - "apps/sucrose/src/logs.rs: write_bundle, BundleOutcome, BundleFailure, default_bundle_name, SaveRequest, save_request, choose_destination, utc_date, current_run_files, clear_plan, ClearPlan, ClearEntry, clear_logs, Cleared, OBJECTIONABLE_FILE"
  - "apps/sucrose/src/system_ops.rs: SystemWorker (queue, submit, stop), SystemJob::{Bundle, ClearLogs}, Queued, bundle_job, clear_job, accepted_destination, refused"
  - "IPC (protocol 17, appended): PortalRequest::{CreateLogBundle, ClearLogs}, PortalEvent::System, SystemResultView, SystemActionView, SystemOutcomeView, SystemFailureView"
  - "sucrose_platform: pick_save_path, Capabilities::save_dialog, TrayAction::CreateLogFile, LocalStamp, local_stamp"
  - "tray: Report Issue submenu with Create Log File and Report an Issue; TrayCommand::CreateLogFile"
affects: [05-68, 05-69, 05-70, 05-75]
plan_head_before: 87c5ca8fa8e5b21c031dda0388bc65ac65da2da0
plan_head_after: 47d2e0762b54daf990b2fcda9ad0a38f2d2c3c32
actuals:
  tokens: 40000
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A worker that exists only while a job is queued: the thread ends in the same locked step that finds the queue empty and logs module off name=system"
    - "A native dialog runs on a thread of its own and tells the service loop the chosen path through the notifier; its texts and default name are built by a pure function the tests drive through a fake picker"
key-files:
  created:
    - apps/sucrose/src/logs.rs
    - apps/sucrose/src/system_ops.rs
    - crates/sucrose-platform/src/os_windows/save_dialog.rs
  modified:
    - apps/sucrose/Cargo.toml
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/tray_menu.rs
    - apps/sucrose/src/i18n.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose-portal/src/app.rs
    - crates/sucrose-ipc/src/portal.rs
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/local_time.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_windows/known_folders.rs
    - crates/sucrose-platform/src/os_linux.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/unsupported.rs
    - docs/FEATURES.md
    - Cargo.lock
key-decisions:
  - "The bundle skips every file named Objectionable.json (any case, any depth) and every .tmp file; a file that cannot be opened is skipped, a log file the logger writes is copied up to the length it had when it was opened"
  - "The files of the current run are named by the sucrose-log daily appender, which dates in UTC (tracing-appender 0.2.5 uses OffsetDateTime::now_utc), so Clear Logs computes today in UTC while the bundle name uses local time"
  - "The keep list of Clear Logs is made when the request is accepted (Portal connected, supervisor.slots()), not when the job runs"
requirements-completed: []
status: complete
duration: 24min
completed: 2026-12-09
coverage:
  - id: D1
    description: "A Portal's CreateLogBundle makes the system worker write a zip of the Log and Setting folders without Objectionable.json at the chosen path and answers System Done"
    requirement: "SVC-07"
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#system_log_bundle_reaches_the_chosen_path"
        status: pass
      - kind: unit
        ref: "apps/sucrose logs::tests::the_bundle_holds_the_log_and_setting_folders_without_objectionable_json"
        status: pass
    human_judgment: false
  - id: D2
    description: "Clear Logs deletes every log file except those of the running processes and the plan size equals the freed size"
    requirement: "SVC-07"
    verification:
      - kind: unit
        ref: "apps/sucrose logs::tests::clear_logs_keeps_the_files_of_the_running_processes_and_the_plan_size_equals_the_freed_size"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#system_clear_logs_keeps_the_log_of_the_running_service"
        status: pass
    human_judgment: false
  - id: D3
    description: "The system worker exists only while a job is queued, runs jobs one after the other and ends after the last"
    requirement: "SVC-07"
    verification:
      - kind: unit
        ref: "apps/sucrose system_ops::tests::two_jobs_run_one_after_the_other_and_the_worker_ends_when_idle"
        status: pass
    human_judgment: false
  - id: D4
    description: "The tray's Report Issue is a submenu with Create Log File and Report an Issue; Create Log File opens the native save dialog and queues the bundle"
    requirement: "TRAY-02"
    verification:
      - kind: unit
        ref: "apps/sucrose tray_menu::tests::report_issue_is_a_submenu_with_create_log_file_and_report_an_issue"
        status: pass
      - kind: unit
        ref: "apps/sucrose logs::tests::the_save_dialog_is_asked_for_the_legacy_title_filter_and_name_and_a_cancel_does_nothing"
        status: pass
    human_judgment: true
    rationale: "The native IFileSaveDialog was never opened by an automated run (note 3); that it opens, keeps the default name and writes where chosen is a desktop step of 05-75 (UI-SPEC E4)"
---

# Phase 5 Plan 60: The log bundle, Clear Logs, the system worker and the tray Create Log File Summary

**A Portal (or the tray's native save dialog) bundles the Log and Setting folders without Objectionable.json into one zip through a system worker that exists only while a job is queued, and Clear Logs deletes every log file the running processes are not writing.**

## Performance

- **Duration:** 24 min
- **Tasks:** 2
- **Files modified:** 21

## What ran and what was only read

- Ran: the eight plan tests and the whole sucrose bin test set (1059 passed), the three integration tests in tests/portal.rs (`system_log_bundle_reaches_the_chosen_path`, `system_log_bundle_refuses_a_relative_destination_and_writes_nothing`, `system_clear_logs_keeps_the_log_of_the_running_service`; each starts a real service on a scratch SUCROSE_DATA_DIR with `--no-portal`), the IPC round-trip test, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo xtask ci` (fmt, clippy, all tests: exit 0, 0 failed).
- Loops: the sucrose-platform lib test binary 20 times (0 failures) after the COM code, and the logs, system_ops and tray_menu unit tests 60 times (0 failures). The COM dialog is not called by any test, so the loop proves the binary, not the dialog.
- Not run: the native save dialog itself (never opened, note 3); Linux and macOS builds of the new cfg arms (no Linux toolchain here, CI runs them: `unsupported.rs` gets `pick_save_path`, `Capabilities::save_dialog` stays false, `local_stamp` falls back to UTC).
- Privacy and safety: every bundle and clear test works in a per-process scratch folder; nothing touched the real `%APPDATA%\Sucrose`; no Explorer, browser or other window was opened; no sucrose process was left running (checked with tasklist).

## Task Commits

1. **Task 1: the log bundle, Clear Logs, the system worker, the IPC and the integration tests** - `44b46ca1` (feat)
2. **Task 2: the Report Issue submenu, Create Log File, the native save dialog and the FEATURES rows** - `47d2e076` (feat)

## Names later plans rely on

- `logs::clear_plan(log_dir, keep) -> ClearPlan { files, bytes }` and `logs::clear_logs(&ClearPlan) -> Cleared { bytes, failed }`: 05-68 and 05-69 show `ClearPlan.bytes` in the Clear Logs question; the deletion uses the same plan type.
- `logs::current_run_files(today, portal_connected, running_slots)`, `logs::utc_date(SystemTime)`, `system_ops::clear_job(now, portal_connected, slots)`, `system_ops::bundle_job(path_text)`.
- `system_ops::SystemWorker` (`new(report)`, `queue(job) -> Queued`, `submit(Option<SystemJob>, SystemActionView) -> Option<PortalEvent>`, `stop()`); it is created in service.rs as `system` next to `themes`, and the later System page jobs (back up, restore, reset, cache, store cache, library clears) add variants to `SystemJob` and arms to `execute`.
- IPC under PORTAL_PROTOCOL_VERSION 17: `CreateLogBundle { path }`, `ClearLogs`, `PortalEvent::System(SystemResultView { action, outcome })`, `SystemActionView::{LogBundle, ClearLogs}`, `SystemOutcomeView::{Done { bytes, path }, Failed(SystemFailureView)}`, `SystemFailureView::{Access, Busy, Other}`. A Clear Logs "size" request for the System page question is not an IPC message yet: 05-68/05-69 add it using `clear_plan`.
- Tests: `logs::tests::the_bundle_holds_the_log_and_setting_folders_without_objectionable_json`, `system_ops::tests::two_jobs_run_one_after_the_other_and_the_worker_ends_when_idle`, `tray_menu::tests::report_issue_is_a_submenu_with_create_log_file_and_report_an_issue`, `portal::tests::round_d_log_messages_round_trip`.
- `sucrose_platform::pick_save_path(title, filter, default_name)`, `Capabilities::save_dialog`, `TrayAction::CreateLogFile`, `LocalStamp` / `local_stamp`.
- Log lines: `log bundle written bytes=`, `log bundle failed reason=`, `logs cleared bytes= failed=`, `module started name="system"` / `module off name="system"`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Local time parts for the bundle name**
- **Found during:** Task 1
- **Issue:** the platform crate only exposed `local_date_time` as display text; `sucrose_log_yyyyMMdd_HHmmss.zip` needs the numbers.
- **Fix:** added `LocalStamp` and `local_stamp` to `crates/sucrose-platform/src/local_time.rs` (Windows: the same OS conversion as `local_date_time`; elsewhere UTC) and exported them from `lib.rs`. `local_time.rs` is not in the plan's `files_modified`.
- **Committed in:** 44b46ca1

**2. [Rule 3 - Blocking] Two Cargo/known-folders touches in the platform crate**
- **Found during:** Task 2
- **Issue:** `COMDLG_FILTERSPEC` needs the `Win32_UI_Shell_Common` feature of the already-used `windows` crate, and the Desktop path helper `folder_path` was private.
- **Fix:** added the feature to `crates/sucrose-platform/Cargo.toml` (no new package, Cargo.lock unchanged by it) and made `known_folders::folder_path` `pub(super)`. Neither file is in `files_modified`.
- **Committed in:** 47d2e076

**3. [Rule 3 - Blocking] Service-side files outside the list**
- **Found during:** Task 2
- **Issue:** `apps/sucrose/src/i18n.rs` needed the four Launcher keys (`CreateLogText`, `OpenReportText`, `SaveDialogTitle`, `SaveDialogFilter`) in the service `REQUIRED_KEYS`; the Portal's event match needed an arm for `PortalEvent::System`; the platform `os_linux.rs`, `os_macos.rs` and `unsupported.rs` needed `pick_save_path`. No new locale key was added (the four keys already exist in the 25 legacy Launcher files), so the `AWAITING_TRANSLATION` list of note 15 needed no entry.
- **Files modified:** apps/sucrose/src/i18n.rs, apps/sucrose-portal/src/app.rs, the three platform files above
- **Committed in:** 44b46ca1 (app.rs), 47d2e076 (the rest)

**4. [Process] Task 1's commit carries dead-code warnings**
- The Task 1 commit alone builds and its tests pass, but `logs::{default_bundle_name, SaveRequest, save_request, choose_destination}` are only used by Task 2, so a bare `cargo build` at 44b46ca1 prints four dead-code warnings (clippy `-D warnings` would fail there). HEAD is clean.

---

**Total deviations:** 4 (3 blocking, 1 process). **Impact:** no scope change; no new crate or package.

## Decisions and observations for later plans

- Clear Logs' "today" is the UTC date because `tracing-appender` names its daily files in UTC; a process that crosses UTC midnight keeps writing yesterday's file until its next write after midnight, and a Clear Logs run in that gap would remove that one file (the logger then rolls to the new day). The keep list is made when the request is accepted, so a renderer that starts between the request and the job could lose a log file that was just created; both are narrow races and are not guarded.
- On service shutdown `system.stop()` drops queued jobs; a bundle that is already running is not waited for (its `.tmp` file may be left if the process ends first).
- A tray-made bundle has no Portal to tell: the `PortalEvent::System` answer goes to a connected Portal if there is one and otherwise only the log line (`log bundle written`) records it. A toast or notice for the tray case is not in this plan.
- The Portal currently only logs `PortalEvent::System` at debug; the System page (05-70) shows it.

## Known Stubs

None.

## Threat Flags

None beyond the plan's register: the destination is the person's own native-dialog or Portal choice, must be absolute and at most MAX_PATH_TEXT bytes (T-05-127, tested by `a_destination_must_be_an_absolute_path_of_reasonable_length` and `system_log_bundle_refuses_a_relative_destination_and_writes_nothing`), and the bundle holds only Log and Setting (T-05-126; no redaction, as legacy and as the maintainer confirmed).

## Self-Check: PASSED

- Created files exist: apps/sucrose/src/logs.rs, apps/sucrose/src/system_ops.rs, crates/sucrose-platform/src/os_windows/save_dialog.rs.
- Commits 44b46ca1 and 47d2e076 are on develop-rust; the working tree was clean before this SUMMARY.
- The three FEATURES sentences, `grep -c Objectionable.json apps/sucrose/src/logs.rs` and `grep -c SAFETY save_dialog.rs` are all at least 1; `cargo xtask ci` exits 0.
