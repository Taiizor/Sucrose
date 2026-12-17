---
phase: quick-261217-quu
plan: 01
subsystem: testing
tags: [tracing, tracing-core, test-stability, portal-tests]
status: complete
requirements-completed: []
key-files:
  created: [apps/sucrose/src/test_log.rs]
  modified:
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/power_override.rs
    - apps/sucrose/src/telemetry.rs
    - apps/sucrose/src/data_hub.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/notices.rs
    - .claude/rules/rust.md
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose/tests/portal.rs
key-decisions:
  - "A cfg(test) process-wide InterestGuard subscriber (interest sometimes, enabled false) installed by crate::test_log::with_subscriber closes the tracing-core cached-never race for every scoped capture of the unit-test binary"
  - "One named EXIT_TIMEOUT (10 s) for the three positive exit waits of portal.rs"
duration: ~20min
completed: 2026-12-17
commits: 3
plan_head_before: 7bd86580aa93d83ce6beb2a1b470553aebc0fd8b
plan_head_after: d8de148d4cd866f7497dfa545999ade0a535682a
actuals:
  tokens: 5024
  tasks: 3
  commits: 3
---

# Quick 261217-quu: stable power_override capture and portal exit waits

A cfg(test) process-wide interest guard (`crate::test_log::with_subscriber`) closes a tracing-core callsite-cache race that made `power_override::tests::a_request_logs_its_verb_and_never_waits_for_the_prompt` fail with captured lines `[]`, and every positive exit wait of the portal tests now waits one named 10 s bound.

## Mechanism (tracing-core 0.1.36, as read)

- `callsite.rs` `DefaultCallsite::register` (308-345) pushes a newly reached callsite and calls `rebuild_callsite_interest(self, &DISPATCHERS.rebuilder())` (490-505).
- `dispatchers` module (520-575): `Dispatchers::register_dispatch` sets `has_just_one` to `len <= 1`; while it is true `rebuilder()` returns `Rebuilder::JustOne`, whose `for_each` calls `dispatcher::get_default` on the thread that reached the callsite.
- A test thread without a capture gets the none dispatch; `NoSubscriber::register_callsite` (subscriber.rs 676-678) answers `never`; the callsite keeps `Interest::never()` until the next dispatcher registration (`register_dispatch`, callsite.rs 484-488) rebuilds every callsite. A capture whose own dispatcher was registered earlier loses its events from that callsite.
- The sources agreed with the plan; no stop rule fired.

## Fix

- New `apps/sucrose/src/test_log.rs` (declared `#[cfg(test)] mod test_log;` in main.rs): `InterestGuard` (register_callsite -> `Interest::sometimes()`, enabled -> false), installed once through `std::sync::Once` with `set_global_default` plus one `rebuild_interest_cache()`; `with_subscriber(subscriber, run)` installs it, then calls the scoped `with_default`. A thread without a capture reaches the guard, whose enabled is false, so it logs nowhere as before.
- crash.rs check: its only `set_global_default` sits in the child `child_entry_of_the_unwind_test` (and the real-panic child), each run alone with `--exact` in a child process that never calls `with_subscriber`; the guard is the only global subscriber of the normal unit-test run.
- Moved onto `with_subscriber` with subscribers, filters, formats and assertions unchanged: power_override (`lines_during`), telemetry (`lines_during`), data_hub (`warnings_during`), service (`info_lines_during`, `log_during`), notices (`dismissing_a_notice_logs_its_kind_once`). The in-capture `rebuild_interest_cache` workarounds of telemetry.rs and notices.rs are removed (they only narrowed the window). Diff numstat: power_override 1/1, data_hub 1/1, service 2/2, telemetry 1/6, notices 1/3.
- `every_log_capture_of_the_unit_tests_goes_through_with_subscriber` scans `apps/sucrose/src` for `with_default(` / `set_default(`; red with exactly the five other captures, green after the move.
- main.rs test `elevated_is_not_an_argument_of_the_service_any_more` now cuts the source at `mod tests {` and asserts the cut holds `fn main()` (the new `#[cfg(test)]` declaration would otherwise have cut it at the module list).
- Rule bullet added to `.claude/rules/rust.md`. The scoped captures of `apps/sucrose-portal/src/ipc.rs`, `apps/sucrose-portal/src/library/mod.rs` and `apps/sucrose-setup/tests/uninstall.rs` have the same latent race and were left as they are (separate test binaries, no recorded failure; a shared helper across crates is a separate decision).

## Red and green

- RED (`target/vlog/quu-red.txt`): `a_callsite_first_reached_on_another_thread_during_a_capture_still_reaches_it` FAILED; the child's `child_entry_of_the_capture_race_test` failed with `assertion left == right failed: []`.
- GREEN (`quu-green.txt`): both test_log tests ok after the guard.
- Scan test: red (`quu-scan-red.txt`, five locations: data_hub.rs:1581, notices.rs:580, service.rs:12367, service.rs:12401, telemetry.rs:908), green after the move.

## Proof under load

- Environment: WSL nproc = 16, Windows logical processors = 16.
- Deviation: the plan's load (16 x `sha256sum /dev/zero`) runs inside the WSL VM and did not slow the Windows test executable (unloaded 0.201 s, with that load 0.205 s), so it was not a real load. Replaced by a Windows-side load: 16 x `pwsh.exe -NoProfile -File target/vlog/quuload.ps1` (busy loop, 1200 s deadline), ended by command-line match through Get-CimInstance / Stop-Process. With it the same run took 0.29-0.56 s (the load is real). Every loop below used this load.
- power_override loop on BASE (7bd86580, 300 runs of `power_override:: --test-threads=8`): 299 ok, 1 FAILED, the failure being `a_request_logs_its_verb_and_never_waits_for_the_prompt` panicking at power_override.rs:344 with `[]`. So the CI failure WAS reproduced locally before the fix (1 in 300), in addition to the deterministic child-process reproduction.
- After the fix (300 runs of `power_override:: test_log:: --test-threads=8`, each also re-running the child reproduction): 300 ok, 0 FAILED (`target/vlog/quu-po-after-counts.txt`).
- Whole unit-test binary, unloaded: 1234 passed, 0 failed, 2 ignored (`quu-unit-full.txt`).

## portal.rs exit waits

- No designed delay (code read): `Event::PortalGone` (service.rs 4608-4630) logs "the portal disconnected" and sets `check_exit`; the exit check in the same loop pass (4975-5002) evaluates `lifecycle::should_exit` (lifecycle.rs 27-29, D-13) and quits the tray; `start_shutdown` (5826-5863) waits for renderers only when there are some and calls `refresh_desktop` only when it had renderers.
- Disconnect-to-exit timeline from the exit-hidden service log (`quu-exit-timeline.txt`), CPU load on every logical processor: BEFORE (20 runs, 3 s bound) min 0.007 s, median 0.018 s, max 0.121 s; AFTER (30 runs, 10 s bound) min 0.005 s, median 0.014 s, max 0.119 s. The stop rule (more than 5 s) never came near.
- Honest note: the original portal failures (CI i686, 04-05 under a parallel build) were NOT reproduced locally: BEFORE loop 20 of 20 ok on the old 3 s bound. The change is therefore a bound that cannot be shown red locally; the evidence is the measured 0.12 s worst case against a 3 s bound that failed on a slower runner.
- AFTER: 30 loaded runs of the four exit tests, 30 ok, 0 FAILED (`quu-portal-after-counts.txt`).
- Decision for every `exits_within` call: changed to `EXIT_TIMEOUT` (10 s): 214 (quick_toggles..., was 3 s), 279 (tray hidden ... exits when its only portal leaves, was 3 s), 402 (the_setup_close_waits_for_the_portal_process..., was 5 s; its log assertions after the wait still prove the exit followed the process end, not the 2 s close grace). The first two now also put `service_log` in the failure message. Unchanged: 273 (500 ms), 295 (2 s), 394 (800 ms) are negative stay checks that load cannot fail by making the service exit early (a longer wait would only be stricter and slower); 522 (`Duration::ZERO`) is a poll inside its own 12 s loop of an ignored desktop test. Observation only: under heavy starvation of the test thread the 394 window could overlap the 2 s close grace, a different weakness from a short exit bound.

## Deviations from Plan

**1. [Rule 3 - Blocking] The CPU load of the plan did not load the Windows test executables.** 16 x `sha256sum /dev/zero` runs in the WSL VM and left the Windows exe's time unchanged (0.201 s vs 0.205 s). Replaced by 16 busy `pwsh.exe` processes (see above); all loops ran under it and were ended (`Get-CimInstance` count 0, `pgrep -c sha256sum` 0, no sucrose.exe of target\debug left).

No other deviations. Cargo.toml and Cargo.lock are unchanged; .planning/STATE.md was not edited; nothing was pushed.

## Gates

- `cargo fmt -p sucrose -- --check` exit 0; `cargo clippy --workspace --all-targets -j 4 -- -D warnings` exit 0 (`quu-clippy.txt`).
- Four portal exit tests: 4 passed (`quu-t3.txt`); `apps/sucrose/tests/portal.rs` diff against BASE: three `exits_within` lines removed, three added.
- The orchestrator runs the full workspace test afterwards.

## Commits

- f64d9178 fix: with_subscriber and the interest guard, red/green race test, power_override capture
- 4ff8471e test: remaining five captures moved, scan test, rule line
- d8de148d test: EXIT_TIMEOUT and the three positive exit waits

CI proof needs the maintainer's push (the Windows legs, x86_64 and i686). Evidence files are under `target/vlog/quu-*` (not committed).

## Known Stubs

None.

## Self-Check: PASSED

test_log.rs, EXIT_TIMEOUT and the three commits exist (`git log` above); `rev-list --count` of the plan range is 3.
