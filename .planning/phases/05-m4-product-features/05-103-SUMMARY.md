---
phase: 05-m4-product-features
plan: 103
subsystem: service-update-handover
tags: [service, update, ipc, installer, close-request, gap-closure, g-05-11a]
requires:
  - phase: 05-m4-product-features
    provides: "05-102 (the setup half of the end-of-update rules: it starts the intact Sucrose after an end before its swap when no process runs from App)"
provides:
  - "Launch::CloseForUpdate and LaunchReply::Closing on the launcher wire (postcard index 2 and 3, no protocol bump)"
  - "The service answers a setup close request with Closing (Refused during a library move) and runs Close Applications"
  - "update::hand_over keeps the service running and watches the installer process; UpdateReport::Exit is gone"
  - "An installer that ends before Sucrose was closed leaves Sucrose running with the update shown as Installer Not Started"
affects: [05-104, 05-105, 05-108, gsd-verify-work]
gap_ids: [G-05-11a]
plan_head_before: e9d7995ec1643e5fd055a923335894daf641f962
plan_head_after: 2a838d1421b065634e47ed9c2dd4cd0d062aca24
actuals:
  tokens: 21000
  tasks: 3
  commits: 3
tech-stack:
  added: []
  patterns:
    - "A process seam (InstallerProcess::try_wait) next to the runner seam; the fake process runs until the test releases it or a 20 s lifetime ends"
    - "A launcher's first message is mapped by a pure function (launch_route) before anything is sent"
key-files:
  created: []
  modified:
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/update.rs
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "The update thread polls try_wait every 250 ms while holding the run guard, so a second check cannot start during an installer run; nobody joins it and the service's exit does not wait for it"
  - "setup_close_reply answers Closing also when the service is already quitting, so the setup's wait ends the same way"
requirements-completed: []
coverage:
  - id: D1
    description: "Launch::CloseForUpdate and LaunchReply::Closing keep the existing wire indices and append at 2 and 3"
    verification:
      - kind: unit
        ref: "crates/sucrose-ipc/src/portal.rs#portal::tests::launch_and_its_reply_keep_their_wire_index"
        status: pass
    human_judgment: false
  - id: D2
    description: "A setup close request routes to Close Applications and is answered Closing or Refused during a library move"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/service.rs#service::tests::a_setup_close_request_routes_to_close_applications"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/service.rs#service::tests::a_setup_close_request_is_answered_closing_or_refused_during_a_library_move"
        status: pass
    human_judgment: false
  - id: D3
    description: "The service stays after it started the installer; an installer that ends first leaves it running with Installer Not Started shown"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/update.rs#update::tests::a_verified_package_goes_to_the_runner_and_the_service_stays_while_it_runs"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/update.rs#update::tests::an_installer_that_ends_before_it_closes_sucrose_reports_installer_not_started"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/update.rs#update::tests::an_installer_that_does_not_start_reports_installer_not_started"
        status: pass
    human_judgment: false
  - id: D4
    description: "The real behavior with a real installer and a real service (the service stays, the setup closes it, an early end leaves Sucrose running)"
    verification: []
    human_judgment: true
    rationale: "No installer, service or setup was started in this plan (machine is read-only); 05-108's Sandbox re-run of UAT tests 11 and 12 is the real-run proof"
duration: 14 min
completed: 2026-12-15
status: complete
---

# Phase 5 Plan 103: Service half of the update hand-over Summary

**The service no longer closes when the installer process merely exists: it watches the installer, closes through Close Applications on the new `Launch::CloseForUpdate` request, and stays running with the update shown as failed when the installer ends first.**

## Performance

- **Duration:** 14 min
- **Started:** 2026-12-15T23:32:00Z
- **Completed:** 2026-12-15T23:46:00Z
- **Tasks:** 3
- **Files modified:** 5

## Accomplishments

- `Launch::CloseForUpdate` and `LaunchReply::Closing` are appended to their enums (postcard index 2 and 3); the wire-index test locks all indices; `PORTAL_PROTOCOL_VERSION` stays 18.
- `service.rs`: `launch_route` maps a launcher's first message, `setup_close_reply` answers (Closing, also when quitting; Refused with "a library move is under way" during a move), `Event::SetupClose` joins the Close Applications branch next to the tray's Exit item and logs "the setup asked Sucrose to close for its install".
- `update.rs`: `InstallerProcess` (`try_wait`), `InstallerRunner::start` returns it, `DetachedRunner` keeps the `Child`; `hand_over` polls every 250 ms (`INSTALLER_POLL`) holding the run guard, then logs WARN "the update installer ended before it closed Sucrose" with the code, frees the module and reports Failed with InstallerNotStarted. `UpdateReport::Exit` and every arm on it are gone (0 matches under apps and crates).
- FEATURES Updates row and ARCHITECTURE describe the service half; the setup's side of the request is 05-104.

## Task Commits

1. **Task 1: close request on the wire and the service route** - `c1971823` (feat)
2. **Task 2: the service stays and watches the installer** - `1e612038` (feat)
3. **Task 3: Updates row and ARCHITECTURE** - `2a838d14` (docs)

**Plan metadata:** the SUMMARY and state commit (docs: complete plan)

The plan marks Tasks 1 and 2 `tdd="true"`. The tests and the code of each task were written together and committed once: Task 1's extended wire-index test does not compile before the variants exist (a build failure is not a valid RED), and Task 2's change replaces a test and the trait it fakes. No separate RED commit exists.

## Files Created/Modified

- `crates/sucrose-ipc/src/portal.rs` - the two appended variants, the extended wire-index test
- `apps/sucrose/src/service.rs` - `LaunchRoute`, `launch_route`, `setup_close_reply`, `Event::SetupClose`, the Close Applications branch, two tests
- `apps/sucrose/src/update.rs` - the process seam, the watched hand-over, `Exit` removed, the fake process and three tests
- `docs/FEATURES.md`, `docs/ARCHITECTURE.md` - the service half described

## Names later plans rely on

New: `Launch::CloseForUpdate`, `LaunchReply::Closing`, `update::InstallerProcess` (`try_wait`), `update::INSTALLER_POLL`, `service::Event::SetupClose`, `LaunchRoute`, `launch_route`, `setup_close_reply`. Log lines: `the setup asked Sucrose to close for its install` (05-108 greps the built service for it), `the update installer ended before it closed Sucrose`. Tests: `portal::tests::launch_and_its_reply_keep_their_wire_index` (extended), `service::tests::a_setup_close_request_routes_to_close_applications`, `service::tests::a_setup_close_request_is_answered_closing_or_refused_during_a_library_move`, `update::tests::a_verified_package_goes_to_the_runner_and_the_service_stays_while_it_runs` (replaces `..._then_the_service_is_asked_to_exit`), `update::tests::an_installer_that_ends_before_it_closes_sucrose_reports_installer_not_started`. Removed: `UpdateReport::Exit`, the log line "the update installer started, Sucrose closes for it". Test helpers in update.rs: `RecordingRunner::release`/`release_on_drop`, `start_with`, `read_until_installing`, `assert_quiet`; `collect_all` now also returns when nothing follows an Installing state for 1 s (a check whose fake installer runs stays alive).

For 05-104: the setup connects to the service endpoint (a launcher connection), sends `ToService::Launch(Launch::CloseForUpdate)` as its first message and reads one `LaunchReply`: `Closing` (the service is closing; wait for the processes to end), `Refused { reason }` (library move or "Sucrose is stopping" is not used for this message: a quitting service answers Closing), or no answer within `LAUNCH_REPLY_WAIT` (5 s, `Refused { "the service did not answer in time" }`). After the answer the connection ends; the launcher sends nothing more.

## Decisions Made

None beyond the plan.

## Deviations from Plan

None - plan executed exactly as written. Additions inside the plan's scope: the fake process also expires after 20 s (`FAKE_PROCESS_LIFETIME`) so a test that never releases it leaves no thread polling for ever, and `collect_all` got its quiet rule so the existing tests that end at the Installing state (`run_against`, the publisher cases, the trial-check test) keep their assertions.

## Verification (what ran, what was only read)

Ran: `cargo fmt --all --check`; `cargo clippy -p sucrose -p sucrose-ipc --all-targets -- -D warnings` and the same with `--features update-trial` for sucrose (clean); the plan's three exact-name groups (each `... ok`); the update module run (34 passed); `cargo test -p sucrose -p sucrose-ipc --no-fail-fast` (1184 + 120 unit tests and the integration binaries, 0 failed); the gate greps (0 `UpdateReport::Exit`, 0 "Sucrose closes for it", `PORTAL_PROTOCOL_VERSION: u16 = 18`); the Task 3 gate (both docs LF). Loop: `cargo test -p sucrose-ipc --lib` and `cargo test -p sucrose --bin sucrose -- update::tests:: service::tests::a_setup` 20 times each, 0 failures. Cross-platform: no new `cfg`; `spawn_detached` returns a `Child` on every target, so Linux and macOS compile the same code (Linux/macOS clippy is the orchestrator's CI, not run here).

Only read, not run: the real `DetachedProcess::try_wait` on a real installer, the real service answering a real launcher, `Close Applications` through the new route (the route is covered by its pure functions; the branch itself has no test with a live loop). No installer, sucrose.exe, sucrose-setup.exe or Discord pipe was started; no desktop capture. 05-108's Sandbox re-run is the real proof.

## Issues Encountered

None.

## Open findings (out of scope)

- Until 05-104 the setup does not send the request: its stop after `install::STOP_WAIT` still ends the service, as before this plan.
- The library-move refusal keeps the service open; the setup's own stop decides then (recorded in FEATURES).

## Threat Flags

None. The new message goes through the existing current-user endpoint (T-05-285), is appended on the wire (T-05-287), and the watching thread polls and is never joined (T-05-288); no crate or Cargo file changed (T-05-SC).

## Known Stubs

None.

## Self-Check: PASSED

Commits c1971823, 1e612038 and 2a838d14 exist on develop-rust; the five files listed exist; the named tests ran `ok`.
