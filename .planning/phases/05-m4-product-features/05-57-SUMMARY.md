---
phase: 05-m4-product-features
plan: 57
subsystem: service-telemetry
tags: [telemetry, online-post, optional-module, consent, svc-06, d-008, d-42]
requires:
  - phase: 05-m4-product-features
    provides: "05-55: privacy::may_send_statistics, the installation ID; 05-56: the consent window"
provides:
  - "soferity::{OnlineTelemetry, post_online} and the fake server's online_rules (the OnlineTelemetryController rule)"
  - "apps/sucrose/src/telemetry.rs: TelemetryModule, TelemetrySink, Pause, Schedule, TelemetryHost, writes_base"
  - "modules::wanted_action (tray_action calls it)"
affects: [05-58, 05-59, 05-62, 05-75]
plan_head_before: dcbd57d0165b3509d8abb73e22439a4e16117545
plan_head_after: ede801d5a377511f0ecda607ba3de44d9f20c186
actuals:
  tokens: 28000
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "An optional module that owns one thread and a stop channel: the wait is the stop channel's recv_timeout, so there is no timer"
    - "Test seams as trait objects (TelemetrySink for the writes, Pause for the clock); the owner takes a fn pointer that builds them"
key-files:
  created:
    - apps/sucrose/src/telemetry.rs
  modified:
    - crates/sucrose-http/src/soferity.rs
    - crates/sucrose-http/tests/posts.rs
    - crates/sucrose-http/tests/support/fake_server.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/modules.rs
    - apps/sucrose/src/service.rs
    - docs/ARCHITECTURE.md
    - docs/FEATURES.md
key-decisions:
  - "The owner (TelemetryHost) acts only when the wanted answer changes, so a module that failed to start is not retried and logged on every loop event, and a second identical change starts nothing"
  - "A new installation ID is passed to the running module through a shared slot (set_identity) instead of restarting it, so the interval of the run is kept"
requirements-completed: []
status: complete
duration: 12min
completed: 2026-12-09
coverage:
  - id: D1
    description: "post_online refuses before any request what the server's controller refuses, and the fake server applies the same rule"
    requirement: "SVC-06"
    verification:
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#online_time_outside_1_to_150_is_not_sent"
        status: pass
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#the_fake_server_refuses_an_online_post_like_the_controller"
        status: pass
    human_judgment: false
  - id: D2
    description: "The module sends Online with Time 1 at its start and then every interval drawn once in 120..149 s, the ID in the path"
    requirement: "SVC-06"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/telemetry.rs#the_first_online_post_says_1_and_the_next_come_at_one_interval_drawn_once_in_120_to_149_seconds"
        status: pass
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#online_post_reaches_the_fake_server_with_the_installation_id"
        status: pass
    human_judgment: false
  - id: D3
    description: "The module exists only with the answer stored and statistics on; switching off stops it before the next post; a stop during a post ends it after that post"
    requirement: "SVC-06"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/telemetry.rs#the_telemetry_module_exists_only_while_answered_and_on"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/telemetry.rs#switching_statistics_off_stops_the_module_before_the_next_post"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/telemetry.rs#a_stop_during_a_post_ends_the_module_after_that_post_and_nothing_after_it"
        status: pass
    human_judgment: false
  - id: D4
    description: "A failed post is not repeated and the next tick still comes"
    requirement: "SVC-06"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/telemetry.rs#a_failed_online_post_is_not_repeated_and_the_next_tick_still_comes"
        status: pass
    human_judgment: false
  - id: D5
    description: "The scratch service with the answer stored and both switches off logs module off for telemetry and sends no Online post"
    requirement: "SVC-06"
    verification:
      - kind: other
        ref: "scratch run of target/debug/sucrose.exe --no-portal, Service log: one module off name=telemetry line, zero online post lines"
        status: pass
    human_judgment: false
---

# Phase 5 Plan 57: The telemetry module and the Online heartbeat Summary

**An optional telemetry module (own thread, stop by channel message, no timer) that exists only while the consent answer is stored and Share Usage Statistics is on, and sends the legacy Online post with Time 1 at its start and then every interval drawn once per run in 120..149 s.**

## Performance

- **Duration:** about 12 min
- **Tasks:** 2
- **Files modified:** 9 (1 created)

## Accomplishments

- `sucrose_http::soferity::{OnlineTelemetry, post_online}`: validates what `OnlineTelemetryController` validates (Time 1..=150, AppVersion at most 15 UTF-16 units, a valid non-zero ID) before any request; the fake server's `online_rules` applies the same rule (415 without JSON, 422 for the zero GUID, an invalid User-Agent, a missing field, Time or AppVersion out of range).
- `telemetry.rs`: `TelemetryModule` (thread posts, then waits on its stop channel with the interval as the timeout; the stop is looked at before every post), `Schedule::draw` (one value of 120..=149 s from a randomly keyed `RandomState`), `HttpSink` over one `sucrose_http::Client` and `writes_base()`, and `TelemetryHost`, which the service creates at its start (`module off` logged once when statistics are not allowed) and calls after every loop event.
- The module logs `online post status=<code>`, `online post not sent what=...` or `online post failed kind=...`; the ID is never in a log line.
- ARCHITECTURE (the telemetry module line) and FEATURES (the Online post in the telemetry row) are true to the code.

## Task Commits

1. **Task 1: Online heartbeat, module and wiring** - `e1df2885` (feat)
2. **Task 2: docs and the scratch run** - `ede801d5` (docs)

**Plan metadata:** the SUMMARY commit follows this file.

## Files Created/Modified

- `apps/sucrose/src/telemetry.rs` - the module, its seams, the owner and 6 tests
- `apps/sucrose/src/service.rs` - `TelemetryHost::start` beside the keep-awake start, `follow` after `refresh_keep_awake`, dropped after the loop
- `apps/sucrose/src/modules.rs` - `wanted_action`; `tray_action` calls it
- `apps/sucrose/src/main.rs` - `mod telemetry`
- `crates/sucrose-http/src/soferity.rs`, `tests/posts.rs`, `tests/support/fake_server.rs` - the post, its three tests and `online_rules`
- `docs/ARCHITECTURE.md`, `docs/FEATURES.md`

## Names later plans rely on

- New: `soferity::OnlineTelemetry { app_version, time }`, `soferity::post_online(client, base, guid, payload)`, `fake_server::online_rules`.
- New: `telemetry::{MODULE, writes_base, TelemetrySink, HttpSink, Schedule, Wake, Pause, RealPause, TelemetryModule, Parts, real_parts, TelemetryHost}`; `TelemetryHost::{start, follow}`; `TelemetryModule::{start, set_identity, stop}`; `modules::wanted_action`.
- `TelemetrySink` has one method now (`post_online(&mut self, identity, payload)`); 05-58 adds the Analytic post and 05-59 the report upload to the same trait and to `TelemetryHost::follow`, which today follows only `privacy::may_send_statistics` (05-59 widens "wanted" to `may_send_statistics || may_write_reports` and must then gate each post kind itself).
- New tests: `soferity` side `online_post_reaches_the_fake_server_with_the_installation_id`, `online_time_outside_1_to_150_is_not_sent`, `the_fake_server_refuses_an_online_post_like_the_controller`; service side `telemetry::tests::{the_first_online_post_says_1_and_the_next_come_at_one_interval_drawn_once_in_120_to_149_seconds, the_telemetry_module_exists_only_while_answered_and_on, switching_statistics_off_stops_the_module_before_the_next_post, a_stop_during_a_post_ends_the_module_after_that_post_and_nothing_after_it, a_failed_online_post_is_not_repeated_and_the_next_tick_still_comes, a_new_installation_id_reaches_the_next_post}`.
- The loop timer id 13 reserved for telemetry in the plan is not used: the module has no loop timer (its thread waits on its own channel).

## Decisions Made

See key-decisions. The plan's `TelemetryModule::start(settings snapshot, sink)` became `start(identity, sink, pause, schedule)` so the interval and the clock are seams; the settings snapshot is read by `TelemetryHost`.

## Deviations from Plan

None in scope. Two small additions inside the plan's files: a sixth test (`a_new_installation_id_reaches_the_next_post`) and the extra test `a_stop_during_a_post_ends_the_module_after_that_post_and_nothing_after_it` for the plan's concurrency truth. No new i18n key was added, so nothing was appended to `AWAITING_TRANSLATION`.

## What was run and what was only read

- Run: the three `posts.rs` online tests (exact names, ok); the six `telemetry::tests` (ok); the `telemetry::tests` binary 60 times in a loop with 0 failures (threads, channels); `cargo test -p sucrose-http` (all passed, 0 FAILED); `cargo clippy -p sucrose -p sucrose-http --all-targets -- -D warnings`; `cargo xtask ci` (fmt, clippy, workspace tests) exit 0; the debug service on a scratch data folder with `ConsentAnswered=true`, both data switches off and Discord off: the Service log (non-empty) has one `module off name="telemetry"` line and no `online post` line; `sucrose.exe` stopped with taskkill and no Sucrose process left.
- Not run: the module against a real server (note 17: no real write), and a run with statistics on (it would only reach the fake server through test code; the service has no address override by design, D-03). The posts of the module reach the fake server only in the `sucrose-http` tests through `post_online`; the module-to-fake-server path is covered by fake sinks. The comparison of the 05-75 case 2 (real-server acceptance of the Online payload) stays with the maintainer.
- The COM/shell/pipe loop of note 4 does not apply: no FFI was added.

## Issues Encountered

None.

## Known Stubs

None.

## Threat Flags

None: the only new network write is the Online post named in the plan's threat model (T-05-119, T-05-120), gated by `may_send_statistics`, one thread, one request per tick, the ID never logged.

## Requirements

This plan builds its part and marks nothing: `requirements-completed: []` (SVC-06 is marked by 05-75 from these tests and its run, with the case 2 server acceptance).

## Next Phase Readiness

05-58 can add the Analytic post to `TelemetrySink` and the run loop; 05-59's report upload joins the same host.

## Self-Check: PASSED

- apps/sucrose/src/telemetry.rs exists; commits e1df2885 and ede801d5 are in HEAD (develop-rust); the plan's acceptance grep `pub fn post_online` in soferity.rs is 1.
