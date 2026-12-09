---
phase: 05-m4-product-features
plan: 59
subsystem: service-crash-reports
tags: [crash-report, panic-hook, telemetry, exception-post, svc-05, d-017, d-32, d-42, d-43]
requires:
  - phase: 05-m4-product-features
    provides: "05-55: privacy::may_write_reports, the installation ID, md-5 as a dev-dependency; 05-57/05-58: TelemetryModule, TelemetrySink, Parts, Pause; 05-58: sucrose_platform::device_names and the analytic helpers"
provides:
  - "sucrose_core::crash_report: CrashReport, AppKind, report_dir, write_report, read_reports, exception_object, exception_text_len, scrub_home, MAX_EXCEPTION_CHARS, PLACEHOLDER, the three app id constants"
  - "sucrose_http::soferity::post_exception and fake_server::exception_rules (the ThrowExceptionController rules)"
  - "apps/sucrose/src/crash.rs: install(kind), follow(settings), the panic hook"
  - "telemetry module: exists while statistics or crash reports are allowed; scans Cache/Report at its start and every 60 s; TelemetrySink::post_exception; Parts.reports"
affects: [05-61, 05-62, 05-75]
plan_head_before: cb13da57b75ae34a5104bc8a514b16b3c7ede410
plan_head_after: b597a2596f62dde215eb4f40e7a2c01643306934
actuals:
  tokens: 26000
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "The report model lives in sucrose-core without OS code; the hook gathers the computer's values and passes them as an Environment value, so every test of the report runs with fixed inputs"
    - "A real panic is proven in a child process of the test binary (marker environment variable, scratch SUCROSE_DATA_DIR), never in the test process"
    - "A process-wide guarded set remembers the reports whose delete failed, so a module made again never posts a report twice"
key-files:
  created:
    - crates/sucrose-core/src/crash_report.rs
    - apps/sucrose/src/crash.rs
  modified:
    - crates/sucrose-core/src/lib.rs
    - crates/sucrose-http/src/soferity.rs
    - crates/sucrose-http/Cargo.toml
    - crates/sucrose-http/tests/posts.rs
    - crates/sucrose-http/tests/support/fake_server.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/telemetry.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/analytic.rs
    - apps/sucrose/src/privacy.rs
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
    - Cargo.lock
key-decisions:
  - "The report's JSON order is the declaration order of the C# ThrowExceptionData class (Id, Sid, AppId, IsServer, AppName, UserName, AppVersion, Exception, ...); the plan's list put Exception before AppVersion, the class is the source of truth and the server does not read the order"
  - "The Exception text is measured like the server measures it: the indented JSON, UTF-16 units, every line break counted as two (a Windows server writes CR LF); it is cut from the end of the backtrace, then the message, then the location, by halving to the largest text that fits"
  - "The user's profile folder (USERPROFILE or HOME, either slash, any case) is replaced by ~ in the message, location and backtrace, so no account name is added by Sucrose"
  - "A renderer reads the settings file read-only at its start and again at the panic, so a switch turned off while it ran still holds"
  - "The module thread reads both gates from the settings at every turn; the host keeps one module for the pair, so a change of one switch alone is seen at the thread's next wake (60 s at most)"
requirements-completed: []
status: complete
duration: 20min
completed: 2026-12-09
coverage:
  - id: D1
    description: "A panic of the service or a renderer writes one legacy crash report only while the consent is answered and error reporting is on; the hook never panics"
    requirement: "SVC-05"
    verification:
      - kind: unit
        ref: "apps/sucrose crash::tests::a_panic_writes_one_report_only_when_reporting_is_allowed"
        status: pass
      - kind: integration
        ref: "apps/sucrose crash::tests::a_real_panic_in_a_child_process_leaves_a_report_only_when_allowed"
        status: pass
    human_judgment: false
  - id: D2
    description: "The telemetry module sends each saved report once to the Exception route of the fake server and deletes it by the rules; reports wait while reporting is off"
    requirement: "SVC-05"
    verification:
      - kind: unit
        ref: "apps/sucrose telemetry::tests::a_saved_report_is_sent_once_and_deleted"
        status: pass
      - kind: unit
        ref: "apps/sucrose telemetry::tests::an_unreadable_or_refused_report_is_deleted_and_a_network_error_keeps_it"
        status: pass
    human_judgment: true
    rationale: "No write reaches the real Soferity server in Round D (maintainer, 2026-12-09); the post was proven only against the fake server that applies the controller's rules"
---

# Phase 5 Plan 59: Crash reports of the service and the renderers Summary

**A panic of the service or a renderer leaves one legacy `ThrowExceptionData` report in Cache/Report only when the consent is answered and Automatic Error Reporting is on, and the telemetry module sends it once to the Exception route and deletes it by the controller's rules.**

## Performance

- **Duration:** 20 min
- **Started:** 2026-12-09T18:29:00Z
- **Completed:** 2026-12-09T18:49:00Z
- **Tasks:** 2
- **Files modified:** 15 (2 new)

## Accomplishments

- `sucrose_core::crash_report` (no OS code): the legacy model in its declared order, the three fixed AppIds, `validate` with the controller's rules (UTF-16 limits, the three GUIDs, the Exception object and its 50,000-character text), the exception cut, `scrub_home`, the atomic write (`<id>.json.tmp` then rename; an id that is not a GUID never names a file) and the folder scan that tells reports, corrupt files and busy files apart.
- `soferity::post_exception` and the fake server's Throw route, written from `ThrowExceptionController.cs` and `ThrowExceptionData.cs`; `the_app_ids_are_the_legacy_md5_guids_of_the_app_names` proves the constants with the 05-55 `md5_guid` helper, so `md-5` is still a dev-dependency only (checked with `cargo metadata`: kind `dev`).
- `apps/sucrose/src/crash.rs`: the panic hook of the service and the renderers. It logs `panicked` with the source location (never the text) always, and writes the report only while reporting is allowed; it uses `try_lock`, no `unwrap`, and swallows its own errors.
- The telemetry module exists while statistics or crash reports are allowed; the thread follows each switch on its own: Online and Analytic only with statistics, the report scan at its start and every 60 s only with error reporting. Each valid report is posted once; 200 deletes, an unreadable file, a rule failure or a 4xx deletes with one `crash report deleted reason=...` line, a network error or a 5xx keeps it and ends the scan; a report whose delete failed is remembered and never sent again in the run.
- FEATURES (crash row, the Analytic sentences the plan names, the Watchdog opt-out problem) and ARCHITECTURE (the module's gate and the two halves of the crash report).

## Task Commits

1. **Task 1 (tracer): panic, hook, Cache/Report, module scan, post_exception, fake server, delete** - `3675397f` (feat)
2. **Task 2: FEATURES rows and md-5 still test-only** - `b597a259` (docs; it also corrects the telemetry sentence of ARCHITECTURE)

**Plan metadata:** the commit that carries this SUMMARY, STATE.md and ROADMAP.md.

The tracer gate: the tracer's `<verify>` is automated only; it passed (the three verify command lines, every named test with its `... ok` line) and expansion (Task 2) followed. No separate RED commit was made: the tests and the code were written together and committed as the task; I only read the TDD rule, I did not produce RED evidence.

## Files Created/Modified

See the front matter.

## Decisions Made

See `key-decisions`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The sent-reports set pruned another folder's entries**
- **Found during:** Task 1, the 25-run loop of the sucrose test binary (7 of 25 runs failed `a_report_whose_delete_failed_is_not_sent_twice_in_one_run`)
- **Issue:** the process-wide set of reports whose delete failed was pruned against the files of the folder being scanned, so a scan of one folder forgot the entries of another (only tests scan two folders in one process, but the rule was wrong)
- **Fix:** an entry is pruned only when its parent folder is the one being scanned
- **Files modified:** apps/sucrose/src/telemetry.rs
- **Verification:** 60 runs of the crash and telemetry tests, 0 failures

### Other deviations from the plan text

- `crash::set_reporting(bool)` is not a separate public function: the service's `crash::follow(settings)` carries the whole answer (the switch, the ID, the language) under one lock, and an extra setter would be dead code (clippy -D warnings). Nothing in this plan or in Round D's later plans calls it by name (the Portal is another binary).
- The JSON field order follows the C# class, not the plan's list (see key-decisions).
- A renderer re-reads the settings file at the panic as well as at its start (the plan says once at start); this is stricter and keeps the prohibition true for a switch turned off while a renderer runs.
- `TelemetryModule::start` is now test-only; the real start is `start_scanning(..., reports)`, so no existing test call changed. `Parts` gained `reports: Option<PathBuf>`.
- The plan's `record_panic` signature is `record_panic(facts, context, dir, environment)` (private), so a test passes fixed device values and a scratch folder.
- Extra tests beyond the thirteen: `the_app_ids_are_fixed_guids_that_differ_per_app`, `the_folder_scan_tells_reports_from_corrupt_files_and_leaves_a_temporary_alone`, `the_home_folder_is_scrubbed_in_either_slash_and_any_case`, `a_report_whose_delete_failed_is_not_sent_twice_in_one_run`, `the_module_exists_while_statistics_or_crash_reports_are_allowed`, `a_real_panic_in_a_child_process_leaves_a_report_only_when_allowed` (with its child entry `child_entry_of_the_real_panic_test`, which does nothing without its marker variable).
- No AWAITING_TRANSLATION entry: this plan adds no Portal or service string.

**Total deviations:** 1 auto-fixed (Rule 1), 5 plan-text differences. **Impact:** none on scope.

## Issues Encountered

- A change of only one switch while the module exists (for example error reporting turned on while statistics stay on) is seen at the thread's next wake, at most 60 s later, not at once; statistics and the answer toggling together create or drop the module at once as before.
- A leftover `<id>.json.tmp` of a write that was killed is ignored by the scan and never deleted (no stale-temporary sweep in this plan).
- The Clear Cache of 05-6x will delete `Cache/Report`; whether that should spare unsent reports is for that plan.
- The backtrace of a debug build holds the build machine's source paths (accepted by the plan); the profile folder is scrubbed.

## Verification

What I ran: the three verify command lines of Task 1 (every named test shows its `... ok` line) and the Task 2 command (md-5 kind `dev`, the four FEATURES sentences present); `cargo fmt --all --check` clean; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace --no-fail-fast`: 3719 passed, 0 failed, 138 ignored in 87 binaries by my own sum of the log lines (3698 before, 21 new); the crash and telemetry tests of `sucrose` run 60 times after the fix, 0 failures (25 before it, 7 failures, found the bug above); acceptance criteria: `post_exception` count 1, `crash::install` count 2 in main.rs. Only read: the legacy C# Watchdog, the server controller, the macOS and Linux arms (not compiled here; the new code has no cfg arm, and `device_names` and `os_ui_language` exist on every OS). Not run: `cargo xtask ci` as one command (its three parts were run separately), Linux clippy in Docker, any app, any desktop capture, any write to sucrose.soferity.com (the Exception post went only to the local fake server). The child-process test panics only in a child of the test binary with a scratch `SUCROSE_DATA_DIR`; the real %APPDATA%\Sucrose was never written. No value of this computer was printed, logged or written to a committed file.

## Known Stubs

None.

## Threat Flags

None beyond the plan's register: the new surface is the planned post to the existing Soferity Exception route, behind the consent answer and the error-reporting switch, and a read-only read of `Setting/Sucrose.json` by a renderer. T-05-123 (profile folder scrubbed, `-`, random Sid, written only when allowed), T-05-124 (parse and validate before sending, never the file as it is) and T-05-125 (no unwrap, try_lock, `.tmp` then rename) are mitigated and tested.

## Requirements

SVC-05 is not marked: this plan builds its report half for the background processes and marks nothing; 05-75 marks it from these tests and its run, with the real-server part of it as case 2 (maintainer, 2026-12-09). `requirements-completed` is empty.

## Names later plans rely on

New public names: `sucrose_core::crash_report::{CrashReport, AppKind, Reports, report_dir, write_report, read_reports, exception_object, exception_text_len, scrub_home, MAX_EXCEPTION_CHARS, PLACEHOLDER, PORTAL_APP_ID, SERVICE_APP_ID, RENDERER_APP_ID}`; `sucrose_http::soferity::post_exception`; `fake_server::exception_rules`; in `apps/sucrose`: `crash::{install, follow}`, `crash::test_support::{Scratch, sample_report, INSTALLATION_ID}` (test only), `telemetry::{TelemetrySink::post_exception, Parts.reports, TelemetryModule::start_scanning}`, `analytic::{cut, name_or_default, operating_system, operating_system_build, architectures, FRAMEWORK}` now `pub(crate)`.

Changed signatures: `TelemetryModule::start` is `#[cfg(test)]` (use `start_scanning(settings, sink, pause, device, schedule, reports)`); `Parts` gained `reports`; the private `run` takes the report folder; `TelemetrySink` has a third method every fake must implement. `privacy::may_write_reports` lost its dead-code allow.

New test names: the thirteen of the plan plus the six listed under deviations. The 05-61 Portal crash report should reuse `sucrose_core::crash_report` (`AppKind::Portal`) and write through `write_report`; the report id there can use `privacy::new_installation_id`'s method (it lives in the service crate, so the Portal needs its own copy or a move to core).

Log lines: `panicked` (field `location`), `crash report saved`, `crash report not saved` (with `reporting=off`, or a reason), `crash report switch`, `exception post` (`status=`), `crash report deleted` (`reason=sent|unreadable|invalid|refused`), `crash report cannot be deleted`.

## Next Phase Readiness

05-60 onward can use the saved-report folder and the module; 05-61 writes the Portal's report with the same model; 05-62 can point `writes_base()` at a crash-test server. No blocker.

## Self-Check: PASSED

The created files exist (`crates/sucrose-core/src/crash_report.rs`, `apps/sucrose/src/crash.rs`, i/lf), commits `3675397f` and `b597a259` are in HEAD, the named tests pass, and no file of the plan is left uncommitted.
