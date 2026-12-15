---
phase: 05-m4-product-features
plan: 79
subsystem: updater
tags: [update, check, release-list, telemetry, update-post, ipc, protocol-18, svc-03, svc-06]
requires:
  - phase: 05-m4-product-features
    provides: "05-78 (sucrose_update::release::choose, naming::this_build_arch, Extension)"
provides:
  - "sucrose_http::soferity::{UpdateTelemetry, post_update} and the fake server's update_rules (the legacy Update post)"
  - "Portal protocol 18: PortalRequest::CheckForUpdates, PortalEvent::UpdateState(UpdateView), UpdateStage, UpdateFailure"
  - "apps/sucrose/src/update.rs: the update module (check thread, Update post, release read and choice, state reports)"
affects: [05-80, 05-81, 05-82, 05-83, 05-98, 05-99]
actuals:
  tokens: 31700
  tasks: 2
  commits: 3
plan_head_before: 2d725d9174c05329fdfc085652abbb066149d2af
plan_head_after: 4371b6ac3363b965b8fc65497f9c454903855286
commits: 3
tech-stack:
  added: ["sucrose-update as a dependency of the sucrose service (one Cargo.lock dependency line, no new package)"]
  patterns:
    - "an optional module as one thread behind sink and source traits, reporting to the main loop as Event::Update; the loop is the only settings writer"
    - "the module clears its running flag before its final report, so a Portal that sees the answer can ask again at once"
key-files:
  created:
    - apps/sucrose/src/update.rs
  modified:
    - crates/sucrose-http/src/soferity.rs
    - crates/sucrose-http/tests/posts.rs
    - crates/sucrose-http/tests/support/fake_server.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/Cargo.toml
    - apps/sucrose/tests/portal.rs
    - apps/sucrose-portal/src/app.rs
    - Cargo.lock
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "No new decision entry: the plan settles nothing new (D-42, D-43 and the legacy cadence of 05-CONTEXT apply); D-063 stays the last entry"
requirements-completed: []
status: complete
duration: 15 min
completed: 2026-12-15
coverage:
  - id: D1
    description: "The legacy Update post (UpdateTelemetry, post_update) is validated like UpdateTelemetryController and reaches only the fake server, with the installation ID in the path, the legacy User-Agent and the legacy field order"
    requirement: SVC-06
    verification:
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#update_post_reaches_the_fake_server_with_the_installation_id; update_fields_outside_the_controller_rules_are_not_sent; the_fake_server_refuses_an_update_post_like_the_controller"
        status: pass
    human_judgment: false
  - id: D2
    description: "Portal protocol 18 carries CheckForUpdates, UpdateState and the two enums, round trip and kind() included"
    requirement: SVC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-ipc portal::tests::protocol_version_is_18_for_round_e; portal::tests::update_requests_and_events_round_trip"
        status: pass
    human_judgment: false
  - id: D3
    description: "A manual check saves Update.Time through the loop, posts Visible once before the read when statistics are allowed (never before the consent answer or with statistics off), reads and chooses, and ends in UpToDate, Found or Failed (NoConnection, ReleasesUnreadable, NoInstallerForArch); a second check while one runs starts nothing; two checks post twice; a check that fails before the post sends none"
    requirement: SVC-06
    verification:
      - kind: unit
        ref: "apps/sucrose update::tests (ten tests: a_manual_check_posts_visible_then_reports_up_to_date, no_post_is_sent_before_the_answer_or_with_statistics_off, a_newer_release_for_this_architecture_is_found, a_release_without_a_package_for_this_computer_fails_with_no_installer, a_release_list_that_cannot_be_read_fails_with_releases_unreadable, no_connection_fails_with_no_connection, a_check_that_fails_before_the_post_sends_none, a_second_check_while_one_runs_starts_nothing, two_checks_send_two_posts_one_each, the_check_time_is_saved_through_the_loop)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The real service answers a check against the live release list with statistics off: the list is read and parsed, no Update post line is written, and the service the test started is gone"
    requirement: SVC-03
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#live_a_check_reads_the_release_list_and_answers_up_to_date_without_a_post (ignored, run alone)"
        status: pass
    human_judgment: false
---

# Phase 05 Plan 79: The update check and the Update post Summary

**The service now answers CheckForUpdates: it saves Update.Time on its loop, sends the legacy Update post once when statistics are allowed, reads Kernel/Release, chooses with release::choose and reports Checking, UpToDate, Found or a failure over Portal protocol 18.**

## Performance

- **Duration:** 15 min
- **Started:** 2026-12-15T02:12:00Z
- **Completed:** 2026-12-15T02:27:00Z
- **Tasks:** 2
- **Files modified:** 13

## Accomplishments

- `sucrose_http::soferity::post_update` and `UpdateTelemetry` (validated like `UpdateTelemetryController`: both fields present, AppVersion at most 15, UpdateAutoType at most 25 UTF-16 code units, the zero and invalid IDs refused before any request) with the fake server's `update_rules`.
- Portal protocol 18 (the one Round E bump): `CheckForUpdates`, `UpdateState(UpdateView)`, `UpdateStage` and `UpdateFailure` appended whole, with the `kind()` arm and round-trip tests.
- `apps/sucrose/src/update.rs`: one thread per check, sink and source behind traits, `Event::Update` on the service loop, Update.Time saved there (D-032), the Portal's event arm added so the build stays exhaustive.
- FEATURES (Telemetry and Updates rows) and ARCHITECTURE (the update module) say what exists now.

## Task Commits

1. **Task 1 (tracer): a check reaches the release list and comes back**
   - RED `3f7ae1b7` (test): the http, protocol 18 and update module tests fail on their assertions against stubs. RED evidence: 3 http tests FAILED (the stub post sends nothing and the stub rules accept everything), `protocol_version_is_18_for_round_e` FAILED (17 is not 18), all 10 update module tests FAILED after the 10 s report wait. The RED run printed assertion and timeout failures, never a build error; there is no `gsd_run check tdd-red-evidence` adapter for cargo's report format, so the semantic assessment was done by reading the failures.
   - GREEN `f8d39c38` (feat): the post, the rules, version 18 and the check thread.
2. **Task 2: the real service against the live list** - `4371b6ac` (test): the ignored live test and the docs. It is an integration test of behavior that Task 1 already built, so it has no RED commit of its own (it passed on its first real run after one assertion of mine was corrected, see Issues Encountered).

**Plan metadata:** the docs commit that holds this SUMMARY.

## Names later plans rely on

- `sucrose_http::soferity::{UpdateTelemetry { app_version, update_auto_type }, UpdateTelemetry::validate, post_update(client, base, guid, payload)}`; `fake_server::update_rules`.
- IPC: `PortalRequest::CheckForUpdates`; `PortalEvent::UpdateState(UpdateView)`; `UpdateView { stage, version: Option<String>, done: u64, total: u64, failure: Option<UpdateFailure>, manual }`; `UpdateStage::{Checking, UpToDate, Found, Downloading, Verifying, Installing, Failed}`; `UpdateFailure::{NoConnection, ReleasesUnreadable, NoInstallerForArch, DownloadFailed, Stopped, VerificationFailed, InstallerNotStarted, TemporaryFolder}`; `PORTAL_PROTOCOL_VERSION` is 18 and its test is `protocol_version_is_18_for_round_e`. `UpToDate.version` is the version this build runs, `Found.version` the release, `Failed` carries `failure` and no version.
- `apps/sucrose/src/update.rs`: `MODULE` (`"update"`), `CheckKind::Manual`, `UpdateSink::post_update`, `ReleaseSource::fetch`, `UpdateDeps { sink, source }`, **`UpdateDeps::product(user_agent: &str)`** (takes `General.UserAgent`; the plan wrote `product()`), `Snapshot { identity, may_post, channel, extension, arch, running }` with `Snapshot::of(&Settings)`, `UpdateReport::{State(UpdateView), SaveTime(String)}`, `Report` (`Arc<dyn Fn(UpdateReport) + Send + Sync>`), `UpdateModule::{new, start(kind, snapshot, deps, report) -> bool}`, `handle_report(host, report) -> Option<PortalEvent>`, private `check`, `post`, `run_check`. The service holds it as `updates` and receives `Event::Update(UpdateReport)`.
- Log lines: `update check started kind="manual"`, `update post status=<code>`, `update post skipped reason="..."`, `update post failed reason=...`, `update check result=<up-to-date <version> | found <version> | failed <Failure>>`, `update check already running`. tracing writes a string field with quotes, so match on the prefix up to `=`.
- Test names: the twelve of the plan plus `a_release_without_a_package_for_this_computer_fails_with_no_installer`, `a_check_that_fails_before_the_post_sends_none`, `two_checks_send_two_posts_one_each`; the live test keeps the plan's name.
- 05-80 appends fields to `UpdateDeps` and cases to `check`; 05-82 appends `CheckKind::Automatic` (its `post_name` arm returns the stored `Update.AutoType` name) and its start-time check.

## Decisions Made

None new (no D entry written; D-063 remains the last).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `UpdateDeps::product` takes the User-Agent**
- **Found during:** Task 1
- **Issue:** the plan writes `UpdateDeps::product()`, but the HTTP client sends only the stored `General.UserAgent` (the same input `HttpSink::new` takes), so a no-argument builder would send a different agent than the other posts.
- **Fix:** `product(user_agent: &str)`; the service passes `host.settings().general.user_agent`.
- **Files modified:** apps/sucrose/src/update.rs, apps/sucrose/src/service.rs
- **Committed in:** 3f7ae1b7, f8d39c38

**2. [Rule 1 - Bug] The live test asserted a log line with an unquoted field**
- **Found during:** Task 2 (first real run)
- **Issue:** tracing writes `kind="manual"`, my assertion looked for `kind=manual`.
- **Fix:** the assertion matches `update check started kind=`.
- **Committed in:** 4371b6ac

### Choices the plan left open

- **Timer id 14** is not used: the module is one thread that ends on its own and needs no loop timer; nothing was added for it (it stays free for 05-80/05-82 if they need one).
- **A build for an architecture without a package** ends the check with `Failed(NoInstallerForArch)` before the post and before the read (this is the "a check that fails before the post sends none" case).
- **UpToDate version** is the version this build runs (the UI-SPEC line is "Sucrose is up to date. Version {version}"); `choose` answers UpToDate only when nothing newer exists, so the running version is the latest installable one.
- **`choose` answers UpToDate for an empty channel or an unreadable newest tag** (05-78 has no variant for it). I left `choose` unchanged, so such a list shows "up to date"; only a list that does not parse is `ReleasesUnreadable`. If a later plan wants "unreadable" for those two cases, `choose` needs a new variant.
- **Any HttpError of the read** (unreachable, TLS, status, too large) is reported as `NoConnection`; the UI-SPEC has no separate case. The log line before it carries the error text.
- **The module is switched off (flag cleared, "module off" logged) before its last report**, so the answer and a following request cannot race.

**Total deviations:** 2 auto-fixed (1 blocking, 1 bug). **Impact:** none on scope.

## Issues Encountered

The first run of the live test failed on my own assertion (see deviation 2); the service had already read the list and answered up-to-date with no post. I ran the corrected test a second time, so the live Kernel/Release was read twice (reads only; no write of any kind left the machine).

## What was run and what was only read

Run: `cargo test` of the three http tests, the two ipc tests and the ten update module tests (RED failing, GREEN passing); the ten update module tests 60 times in a loop (0 failures); `cargo clippy --workspace --all-targets -- -D warnings` (exit 0); `cargo xtask ci` (fmt, clippy, workspace tests; exit 0, 90 test binaries reported passed); the live test alone by its exact name with the plan's scratch settings (ConsentAnswered true, TelemetryData false, ExceptionData false, DiscordConnect false, Update.Auto false, 1 KiB/s limit, library location pinned by the harness): result `update check result=up-to-date 26.11.22.1`, `update post skipped`, no `update post status=` line, and the test itself asserts the pid it started is gone through `wait_until_gone`.
Only read, not run: Linux and macOS builds (no cfg-gated code was added; the new code uses only cross-platform APIs; CI runs them); the legacy C# controller and updater (reference).
Not touched: any real Update post, SignPath, a real installer, HKLM, the maintainer's settings or library.

## Known Stubs

None. (The Portal's `UpdateState` arm only logs at debug level on purpose: 05-81 draws the Update window.)

## Threat Flags

None beyond the plan's register: T-05-164 (consent gate, ID never logged), T-05-165 (4 MiB cap, one check at a time) and T-05-220 (1 KiB/s limit in the live test, own service ended) are implemented as written.

## User Setup Required

None.

## Next Phase Readiness

05-80 can add the download, verification and install stages to `check`/`UpdateDeps` and fill the Downloading, Verifying and Installing stages; 05-81 draws `UpdateState`; 05-82 adds `CheckKind::Automatic`.

## Self-Check: PASSED
