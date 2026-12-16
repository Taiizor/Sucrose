---
phase: 05-m4-product-features
plan: 104
subsystem: setup-update-handover
tags: [setup, installer, ipc, close-request, gap-closure, g-05-11a]
requires:
  - phase: 05-m4-product-features
    provides: "05-103 (Launch::CloseForUpdate and LaunchReply::Closing, the service keeps running and answers the setup's close request)"
provides:
  - "InstallOs::ask_sucrose_to_close and install::ask_service_to_close: the setup sends Launch::CloseForUpdate to the service endpoint at its Closing stage"
  - "close_app asks, logs the outcome and then stops the pids it found before the request, exactly as before"
  - "D-066 second Amended line, the Updates row and the ARCHITECTURE sucrose-setup line describe the legacy order"
affects: [05-105, 05-108, gsd-verify-work]
gap_ids: [G-05-11a]
plan_head_before: f88e655c7f0090ae7e478c7485ae681a41d16190
plan_head_after: b2b42d28ef177f62b835f30b7740f30d526ba044
actuals:
  tokens: 14000
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A pipe read with a bound: the exchange runs on a helper thread and the caller waits on an mpsc channel with recv_timeout (as portal_link does), with the wait as a parameter so a test uses 300 ms"
key-files:
  created: []
  modified:
    - apps/sucrose-setup/Cargo.toml
    - Cargo.lock
    - apps/sucrose-setup/src/install.rs
    - apps/sucrose-setup/tests/install.rs
    - apps/sucrose-setup/tests/migrate.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "The answer to the close request decides nothing: a failed, refused or unanswered request is logged at INFO and the stop of the pids found before the request goes on"
  - "The exchange is a pub function taking the endpoint name and the wait, so tests drive it against a per-process pipe name and RealOs only adds service_endpoint() and the 5 s bound"
requirements-completed: []
coverage:
  - id: D1
    description: "With processes under App the close request is made before their stop; with none neither happens"
    verification:
      - kind: integration
        ref: "apps/sucrose-setup/tests/install.rs#closing_asks_sucrose_to_close_before_it_stops_the_app_processes"
        status: pass
    human_judgment: false
  - id: D2
    description: "A close request that fails still stops the App processes and the install finishes"
    verification:
      - kind: integration
        ref: "apps/sucrose-setup/tests/install.rs#a_close_request_that_fails_still_stops_the_app_processes"
        status: pass
    human_judgment: false
  - id: D3
    description: "The real exchange sends Launch::CloseForUpdate, reads Closing as Ok, Refused as its reason, another answer as an error, bounds a silent service and fails fast for a missing one"
    verification:
      - kind: integration
        ref: "apps/sucrose-setup/tests/install.rs#the_close_request_is_sent_on_the_wire_and_closing_is_ok"
        status: pass
      - kind: integration
        ref: "apps/sucrose-setup/tests/install.rs#a_refusal_carries_its_reason_and_another_answer_is_an_error"
        status: pass
      - kind: integration
        ref: "apps/sucrose-setup/tests/install.rs#a_service_that_does_not_answer_ends_the_wait_and_a_missing_one_is_an_error"
        status: pass
    human_judgment: false
  - id: D4
    description: "The real hand-over with a real installer, setup and service (the setup closes Sucrose right before its swap)"
    verification: []
    human_judgment: true
    rationale: "No installer, setup or service was started (the machine is read-only); 05-108's Sandbox re-run of UAT tests 11 and 12 is the real-run proof"
duration: 9 min
completed: 2026-12-16
status: complete
---

# Phase 5 Plan 104: Setup half of the update hand-over Summary

**The setup now asks the running Sucrose to close over the service endpoint (Launch::CloseForUpdate, 5 s bound) at its Closing stage, then stops the processes it found in App before the request exactly as before, completing the legacy order of G-05-11a.**

## Performance

- **Duration:** 9 min
- **Tasks:** 2
- **Files modified:** 8

## Accomplishments

- `InstallOs::ask_sucrose_to_close` (trait method, no default) and `install::ask_service_to_close(endpoint, wait)`; `RealOs` resolves `sucrose_ipc::service_endpoint()` and uses `CLOSE_REPLY_WAIT` (5 s). `Closing` is Ok, `Refused { reason }` is Err(reason), any other reply or a timeout is Err.
- `close_app` takes the pid list, asks, logs `setup asked Sucrose to close` or `setup could not ask Sucrose to close` (with the reason), then calls `os.stop` with that same list. `Undo::roll_back` keeps its plain stop.
- sucrose-setup depends on the workspace crate sucrose-ipc; `git diff Cargo.lock` shows exactly one added line, `"sucrose-ipc",` in sucrose-setup's dependency list, no new package. No OS `cfg` and no `unsafe` in the setup (interprocess handles the platform split inside sucrose-ipc).
- D-066 has its second Amended line, the FEATURES Updates row describes the setup's side, ARCHITECTURE's sucrose-setup line names the close request and no longer says the window and the uninstaller are planned.

## Task Commits

1. **Task 1: setup asks Sucrose to close before the stop** - `40b43294` (feat)
2. **Task 2: D-066 amended, Updates row, ARCHITECTURE** - `b2b42d28` (docs)

**Plan metadata:** the SUMMARY and state commit (docs: complete plan)

The plan marks Task 1 `tdd="true"`. The fakes needed the new trait method to compile, so the tests and the code were written and committed together; no separate RED commit exists (a build failure is not a valid RED), the same as 05-103.

## Files Created/Modified

- `apps/sucrose-setup/src/install.rs` - trait method, `RealOs` impl, `ask_service_to_close`, `exchange_close`, `CLOSE_REPLY_WAIT`, `close_app`
- `apps/sucrose-setup/tests/install.rs` - fake close request with an ordered event list, five new tests (two fake-OS, three against a per-process pipe)
- `apps/sucrose-setup/tests/migrate.rs` - its fake answers Ok to the new method
- `apps/sucrose-setup/Cargo.toml`, `Cargo.lock` - the sucrose-ipc edge
- `docs/DECISIONS.md`, `docs/FEATURES.md`, `docs/ARCHITECTURE.md`

## Names later plans rely on

New: `InstallOs::ask_sucrose_to_close`, `install::ask_service_to_close`, `install::CLOSE_REPLY_WAIT`. Log lines: `setup asked Sucrose to close` (05-108 greps the built setup for it), `setup could not ask Sucrose to close`. Tests (integration binary `install`): `closing_asks_sucrose_to_close_before_it_stops_the_app_processes`, `a_close_request_that_fails_still_stops_the_app_processes`, `the_close_request_is_sent_on_the_wire_and_closing_is_ok`, `a_refusal_carries_its_reason_and_another_answer_is_an_error`, `a_service_that_does_not_answer_ends_the_wait_and_a_missing_one_is_an_error`. Any other `InstallOs` implementation must now add `ask_sucrose_to_close`. Nothing was renamed or moved. D-066 gained its second Amended line; no new decision id was taken.

## Decisions Made

See key-decisions; both are within the plan.

## Deviations from Plan

None - plan executed as written. Additions inside scope: three tests against a real per-process pipe (the plan's behavior list named two fake-OS tests); the exchange is a public function with the wait as a parameter so the timeout test needs 300 ms, not 5 s.

## Verification (what ran, what was only read)

Ran: `cargo fmt --all`; `cargo clippy -p sucrose-setup --all-targets -- -D warnings` (clean); `cargo test -p sucrose-setup --test install` (21 passed, every new test and `only_processes_under_the_app_folder_are_stopped` `... ok`); `--test migrate` (12 passed); `cargo test -p sucrose-setup --no-fail-fast` (47 unit, 21, 12, 14 doc, 0 failed); the install and migrate binaries together 20 times, 0 failures; the Cargo.lock diff gate (only the one added edge); the Task 2 gate (the Amended line inside D-066, 2 Amended lines, 05-104 in FEATURES, CloseForUpdate in ARCHITECTURE, all three files i/lf w/lf).

Only read, not run: the real `RealOs::ask_sucrose_to_close` against the real service endpoint (never connected: tests use pipe names of the form `Sucrose.Setup.Test.<tag>.<pid>`); Linux and macOS clippy (no cfg added; the orchestrator's CI runs it). No installer, sucrose.exe, sucrose-setup.exe, Discord pipe or desktop capture was started.

## Issues Encountered

None.

## Open findings (out of scope)

None.

## Threat Flags

None. T-05-286: the answer decides nothing, the stop runs in every case. T-05-SC: only the workspace edge was added to Cargo.lock.

## Known Stubs

None.

## Self-Check: PASSED

Commits 40b43294 and b2b42d28 exist on develop-rust; the named files exist; the named tests ran `ok`.
