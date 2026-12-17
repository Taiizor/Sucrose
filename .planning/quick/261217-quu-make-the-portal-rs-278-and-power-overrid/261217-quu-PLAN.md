---
phase: quick-261217-quu
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - apps/sucrose/src/test_log.rs
  - apps/sucrose/src/main.rs
  - apps/sucrose/src/power_override.rs
  - apps/sucrose/src/telemetry.rs
  - apps/sucrose/src/data_hub.rs
  - apps/sucrose/src/service.rs
  - apps/sucrose/src/notices.rs
  - .claude/rules/rust.md
  - apps/sucrose/tests/common/mod.rs
  - apps/sucrose/tests/portal.rs
autonomous: true
requirements: [FND-01]  # CI green on Windows; Complete since Phase 1. Two load-sensitive tests made Windows legs red (STATE.md Blockers line ~830); the status does not change
requirements-completed: []

estimate:
  tokens: 110000
  raw_tokens: 110000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "A thread that captures tracing events in the sucrose unit-test binary gets its own events from a callsite that another thread reached first during the capture: the child-process test a_callsite_first_reached_on_another_thread_during_a_capture_still_reaches_it fails while crate::test_log::with_subscriber only hands the subscriber to tracing's scoped default (red output kept in target/vlog/quu-red.txt, the child's captured list empty) and passes once with_subscriber installs the process-wide interest guard first"
    - "The interest guard exists only in test builds (cfg(test)), is the only global subscriber of the unit-test binary, answers Interest::sometimes() for every callsite and false from enabled, so tracing-core can no longer cache a callsite as never and a thread without a capture still logs nowhere"
    - "power_override::tests::a_request_logs_its_verb_and_never_waits_for_the_prompt and every other scoped log capture of apps/sucrose/src (power_override, telemetry, data_hub, service twice, notices) go through crate::test_log::with_subscriber with their subscribers, filters, formats and assertions unchanged; no other file of apps/sucrose/src calls tracing's scoped with_default or set_default, and every_log_capture_of_the_unit_tests_goes_through_with_subscriber fails when one does"
    - "Under CPU load on every vCPU, 300 runs of the unit-test binary filtered to power_override:: and test_log:: after the change have 0 failures; the SUMMARY gives the count of the same loop on the base commit and says plainly whether the CI failure was reproduced locally before the fix"
    - "The positive exit waits of apps/sucrose/tests/portal.rs (quick_toggles_leave_the_state_of_the_last_value, a_service_with_the_tray_hidden_and_nothing_to_play_exits_when_its_only_portal_leaves, the_setup_close_waits_for_the_portal_process_not_for_its_connection) wait common::EXIT_TIMEOUT, 10 s, a named constant whose comment says the exit has no designed delay and the bound absorbs a loaded machine; the negative waits (500 ms, 2 s, 800 ms) and the ZERO poll are unchanged; 30 runs of the four exit tests under CPU load pass"
    - "cargo fmt -p sucrose -- --check, cargo clippy --workspace --all-targets -- -D warnings, the full sucrose unit-test binary and the four portal exit tests pass; nothing is pushed and .planning/STATE.md is not edited by the executor"
  artifacts:
    - path: apps/sucrose/src/test_log.rs
      provides: "with_subscriber, the process-wide interest guard, the child-process race test and the source scan test"
      contains: "pub(crate) fn with_subscriber"
    - path: apps/sucrose/src/main.rs
      provides: "The cfg(test) declaration of test_log and the tests-module anchor of the main.rs source check"
      contains: "mod test_log;"
    - path: apps/sucrose/tests/common/mod.rs
      provides: "EXIT_TIMEOUT, the one bound of every positive exit wait"
      contains: "pub const EXIT_TIMEOUT: Duration"
  key_links:
    - from: apps/sucrose/src/power_override.rs
      to: apps/sucrose/src/test_log.rs
      via: "lines_during captures through crate::test_log::with_subscriber"
      pattern: "test_log::with_subscriber\\(collector, run\\)"
    - from: apps/sucrose/src/main.rs
      to: apps/sucrose/src/test_log.rs
      via: "the module exists only in test builds"
      pattern: "mod test_log;"
    - from: apps/sucrose/tests/portal.rs
      to: apps/sucrose/tests/common/mod.rs
      via: "service.exits_within(EXIT_TIMEOUT) in the three positive exit waits"
      pattern: "exits_within\\(EXIT_TIMEOUT\\)"
---

<objective>
Make the two load-sensitive tests of STATE.md's Blockers list stable, with proof under load:

1. power_override a_request_logs_its_verb_and_never_waits_for_the_prompt (CI run 50054245119, Windows x86_64, captured lines []). Planning read tracing-core 0.1.36 (the version Cargo.lock pins) and found the mechanism the orchestrator suspected: a callsite caches one Interest for the whole process; while exactly one dispatcher is registered, tracing-core rebuilds a newly reached callsite's interest from the default dispatcher of the thread that reached it (callsite.rs DefaultCallsite::register, Dispatchers::rebuilder returning Rebuilder::JustOne, whose for_each calls dispatcher::get_default on that thread). A test thread without a capture gets the NONE dispatch, NoSubscriber answers never, and the capturing thread's events from that callsite are dropped. Fix: one process-wide subscriber, installed once by a cfg(test) helper, whose interest is never "never"; every scoped capture of the unit-test binary goes through that helper, and a source scan keeps it so.
2. portal.rs:278 a_service_with_the_tray_hidden_and_nothing_to_play_exits_when_its_only_portal_leaves (CI run 50091136604, i686, first attempt; 04-05 under a parallel local build). The exit has no designed delay: Event::PortalGone sets check_exit, the same loop pass evaluates lifecycle::should_exit (D-13) and quits, and with nothing playing start_shutdown has no renderer to wait for and does not repaint the desktop. The 3 s bound is only too short for a loaded runner, so every positive exit wait gets one named bound.

Purpose: Windows CI legs stop going red on these two tests; cargo stops at the first failing test binary there, so one red test hides the binaries after it (STATE.md).
Output: apps/sucrose/src/test_log.rs, the six captures moved onto it, a rule line, EXIT_TIMEOUT in the portal harness, and the before/after evidence under target/vlog/ (not committed) for the SUMMARY.

Source coverage (quick task: the description and the orchestrator notes are the sources; no CONTEXT.md, no RESEARCH.md):

| Source item | Covered by |
|---|---|
| power_override test stable under load (description) | Task 1 (mechanism, guard, red/green), Task 2 (300 loaded runs) |
| portal.rs:278 stable under load (description) | Task 3 |
| Verify the tracing hypothesis against tracing-core before choosing the fix (notes 2) | Task 1 step B, stop rule if the sources disagree |
| crash.rs:590 global subscriber never meets a capture (notes 2) | Task 1 step C (crash.rs 600-615 runs that child alone) |
| Other with_default captures of the same binary (notes 2) | Task 2 moves all five, assertions unchanged |
| No designed delay, named bound with a reason, stay check kept meaningful, other exits_within bounds reviewed (notes 3) | Task 3 |
| Proof under load, red where possible, honest SUMMARY (notes 4) | Tasks 1-3 loops and the output section |
| Environment rules (notes 5) | Environment block below, every task |
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.claude/rules/rust.md
@apps/sucrose/src/power_override.rs

Environment (orchestrator rules, binding for every task):
- cargo and rustc are the Windows toolchain behind a WSL wrapper; build and test with -j 4 (os error 1455 under full-width builds). Never install a Linux toolchain.
- LF everywhere (D-051); never write CRLF.
- Run every command from the repository root: no cd into subdirectories, no bash -c wrappers. Windows test executables run directly by their relative path (target/debug/deps/...).
- Every test output goes to a file under target/vlog/ and is parsed there; never trust a truncated console.
- The portal tests start the real sucrose.exe with --no-portal on scratch folders under target/tmp/portal/: allowed. Never capture the screen, never minimize, move or focus another window, never send an elevating request (the power_override tests use recording fakes only). End every process and load task you start.
- Commit messages: several -m flags or git commit -F with a file; never a literal \n in a subject. Commit per task on the current branch. Never push (CI proof needs the maintainer's push). Do not edit .planning/STATE.md (the orchestrator does).
- Before the last commit: cargo fmt -p sucrose, cargo clippy --workspace --all-targets -j 4 -- -D warnings, and the affected test targets (the orchestrator runs the full workspace test afterwards).
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: One capture survives a callsite another thread reached first: crate::test_log::with_subscriber with the process-wide interest guard, a deterministic child-process reproduction (red, then green), and the power_override capture on it</name>
  <files>apps/sucrose/src/test_log.rs, apps/sucrose/src/main.rs, apps/sucrose/src/power_override.rs</files>
  <precondition>Cargo.lock pins tracing-core 0.1.36 and tracing 0.1.44 (the versions planning read); with other versions, read that version's callsite.rs before writing the module doc.</precondition>
  <read_first>tracing-core 0.1.36 in the Windows cargo registry (%USERPROFILE%\.cargo\registry\src\index.crates.io-*\tracing-core-0.1.36\src): callsite.rs DefaultCallsite::register (308-345), register_dispatch (484-488), rebuild_callsite_interest (490-505), the std dispatchers module (520-575: has_just_one, rebuilder, register_dispatch, Rebuilder::for_each with JustOne calling dispatcher::get_default); dispatcher.rs set_global_default (299), get_default (379-400), get_global (446), Entered::current (869); subscriber.rs the default register_callsite (175-181, never when enabled is false) and NoSubscriber (676-678). apps/sucrose/src/power_override.rs tests module (151-355); apps/sucrose/src/crash.rs 505-630 (the child-process test pattern and the child that sets its own global subscriber); apps/sucrose/src/main.rs module list (12-52) and elevated_is_not_an_argument_of_the_service_any_more; apps/sucrose/src/telemetry.rs 870-915 (the earlier in-capture rebuild workaround)</read_first>
  <behavior>
    - In a process that runs only this check: inside a capture, a spawned thread reaches a fresh info callsite first, then the capturing thread reaches it: the capture holds "reached by both threads" exactly once (the spawned thread's event is not this capture's).
    - Red: with with_subscriber only handing the subscriber to tracing's scoped default, the child's captured list is empty and the parent test fails.
    - Green: with the guard installed first, the parent test passes; the five power_override tests keep passing with their assertions unchanged.
  </behavior>
  <action>Start: mkdir -p target/vlog; write git rev-parse HEAD to target/vlog/quu-base.txt (BASE; every diff gate of this plan compares with it).

Step A, the before-loop on BASE (no edit yet). Build the unit-test binary: cargo test -p sucrose --bin sucrose --no-run -j 4 into target/vlog/quu-build-before.txt (stdout and stderr); take the path from its "Executable unittests src/main.rs (target\debug\deps\sucrose-HASH.exe)" line, backslashes to slashes, and write it to target/vlog/quu-unit-exe.txt (EXE below). Time one unloaded run of EXE with the arguments power_override:: --test-threads=8 (shell time, output to /dev/null) and record the real time. Start the CPU load as one background shell task (the shell tool's background mode; never nohup or setsid) that starts timeout 1200 sha256sum /dev/zero once per vCPU (nproc, recorded) and waits for them; pgrep -c sha256sum shows them; time one loaded run the same way (record both times: the load is real when the loaded run is slower). Run a plain shell for-loop of 300 iterations, each appending EXE power_override:: --test-threads=8 with stdout and stderr to target/vlog/quu-po-before.txt. Stop the load (pkill -f with the pattern sha256sum /dev/zero; pgrep -c sha256sum prints 0). Write target/vlog/quu-po-before-counts.txt: the number of lines starting with "test result: ok", of lines starting with "test result: FAILED", of lines naming a_request_logs_its_verb_and_never_waits_for_the_prompt with FAILED, and the panic text of the first failure if any.

Step B, the mechanism and RED. Read the tracing-core sources of read_first and confirm what planning found before writing code: DefaultCallsite::register pushes a newly reached callsite and rebuilds its interest from DISPATCHERS.rebuilder(); while exactly one dispatcher is registered (has_just_one, which Dispatchers::register_dispatch sets to len at most 1 after dropping dead registrars) the rebuilder is JustOne, and its for_each asks dispatcher::get_default on the thread that reached the callsite; a test thread without a scoped subscriber gets NONE, NoSubscriber::register_callsite answers never, and the callsite keeps Interest::never until the next dispatcher registration rebuilds every callsite, so a capture whose own Dispatch::new already ran loses its events from that callsite. If the sources say otherwise, stop and report what they say instead of going on.

Create apps/sucrose/src/test_log.rs. Module doc: this mechanism in plain words with the tracing-core version and the functions above; CI run 50054245119 (lines []); why the workaround in telemetry.rs and notices.rs (asking tracing-core to rebuild every callsite inside the capture) only narrowed the window (a callsite first reached on another thread after that rebuild is still cached as never); and the rule that every scoped log capture of the sucrose unit-test binary goes through with_subscriber. The function: pub(crate) fn with_subscriber, generic over the subscriber type S (tracing::Subscriber + Send + Sync + 'static) and the value type T, taking the subscriber and a closure run once (FnOnce) and returning its value; at this step it only hands both to tracing's scoped with_default. Its tests module: a small collecting subscriber in the shape of power_override's Collector (a shared, mutex-guarded list of String lines; enabled always true; one line per event holding the message); fn reached_by_both_threads with one tracing::info!("reached by both threads") that nothing else in the crate logs; #[test] child_entry_of_the_capture_race_test, which returns at once unless the environment variable SUCROSE_CAPTURE_RACE_CHILD is set, and otherwise, inside with_subscriber with a fresh collector, spawns a std::thread running reached_by_both_threads, joins it with expect, then calls reached_by_both_threads on its own thread, and asserts the captured lines contain "reached by both threads" exactly once (message: the whole captured list); #[test] a_callsite_first_reached_on_another_thread_during_a_capture_still_reaches_it, which runs std::env::current_exe() with the arguments --exact test_log::tests::child_entry_of_the_capture_race_test --test-threads=1 --nocapture and that variable set (the pattern of crash.rs a_real_panic_in_a_child_process_leaves_a_report_only_when_allowed) and asserts the child succeeded, with the child's stdout and stderr in the message. Doc comments of the two tests say why a child process: it runs this one test, so no other dispatcher exists there and the spawned thread reaches the callsite while the capture is the only registered dispatcher, every time, instead of by timing.

Declare the module in apps/sucrose/src/main.rs as #[cfg(test)] mod test_log; in the alphabetical module list, after mod telemetry;. The main.rs test elevated_is_not_an_argument_of_the_service_any_more cuts the source at its first cfg(test) attribute to read only the non-test code; with the new declaration that cut would end at the module list and its run_verb check would read almost nothing. Anchor the cut on the tests module instead (the line mod tests {) and add an assertion that the cut text contains fn main(), so the check reads all of main's code and cannot shrink silently again; the run_verb assertion and its message stay as they are.

Run cargo test -p sucrose --bin sucrose -j 4 -- test_log:: into target/vlog/quu-red.txt: the parent test must FAIL with the child's captured list empty in its message. If it passes, stop and report: the mechanism is not what the sources said.

Step C, GREEN. In test_log.rs add a private unit struct InterestGuard implementing tracing::Subscriber: register_callsite returns Interest::sometimes() for every callsite (it must override the trait default, which turns enabled == false into never); enabled returns false; new_span returns tracing::span::Id::from_u64(1); record, record_follows_from, event, enter and exit do nothing; max_level_hint keeps the trait default (None, so the global max level never drops below what a live capture asks). A private function installs it once per process through a static std::sync::Once: tracing::subscriber::set_global_default(InterestGuard) with an expect message saying it is the only global subscriber of the sucrose unit-test binary (crash.rs sets its own only in a child process that runs child_entry_of_the_unwind_test alone with --exact, crash.rs 600-615: read it and confirm), then tracing::callsite::rebuild_interest_cache() once, so a callsite another thread was registering while the guard went in is evaluated again. with_subscriber calls that function first, then tracing's scoped with_default as before. Doc comments say why this closes the race: the guard stays registered for the whole process, so from the first capture on tracing-core rebuilds a new callsite's interest from every registered dispatcher, the guard's sometimes keeps the combined interest from being never, and the capturing thread's own subscriber decides per event; a thread without a capture reaches the guard, whose enabled is false, so its events go nowhere as before (render.rs line 686, tracing::enabled! at DEBUG, still reads false there). Re-run test_log:: into target/vlog/quu-green.txt: both tests pass.

Then change only lines_during in power_override.rs: its scoped call becomes crate::test_log::with_subscriber(collector, run); the Collector, the five tests and their assertions stay as they are. Commit (fix(quick-261217-quu): ...) with a body naming the tracing-core mechanism and the red/green test.</action>
  <!-- planner-discipline-allow: rebuild_interest_cache -->
  <verify>
    <automated>cargo test -p sucrose --bin sucrose -j 4 -- power_override:: test_log:: elevated_is_not_an_argument_of_the_service_any_more > target/vlog/quu-t1.txt 2>&1 && grep -E "^test result: ok\. [0-9]+ passed; 0 failed" target/vlog/quu-t1.txt && grep -q "a_request_logs_its_verb_and_never_waits_for_the_prompt \.\.\. ok" target/vlog/quu-t1.txt && grep -q "a_callsite_first_reached_on_another_thread_during_a_capture_still_reaches_it \.\.\. ok" target/vlog/quu-t1.txt && grep -q "a_callsite_first_reached_on_another_thread_during_a_capture_still_reaches_it \.\.\. FAILED" target/vlog/quu-red.txt && [ "$(grep -c 'mod test_log;' apps/sucrose/src/main.rs)" -ge 1 ] && [ "$(grep -cF 'crate::test_log::with_subscriber(collector, run)' apps/sucrose/src/power_override.rs)" -ge 1 ] && [ "$(grep -cF 'code.contains("fn main()")' apps/sucrose/src/main.rs)" -ge 1 ]</automated>
  </verify>
  <acceptance_criteria>
    - grep -c 'mod test_log;' apps/sucrose/src/main.rs [HEAD=0 EXPECT>=1], and grep -n shows #[cfg(test)] on the line above it
    - grep -cF 'crate::test_log::with_subscriber(collector, run)' apps/sucrose/src/power_override.rs [HEAD=0 EXPECT>=1]
    - git diff --numstat BASE -- apps/sucrose/src/power_override.rs written to target/vlog/quu-po-numstat.txt reads added [HEAD=0 EXPECT==1] and deleted [HEAD=0 EXPECT==1]: only the capture call changed
    - grep -cF 'code.contains("fn main()")' apps/sucrose/src/main.rs [HEAD=0 EXPECT>=1]
    - grep -c 'set_global_default' apps/sucrose/src/test_log.rs [HEAD=0 EXPECT>=1] and grep -c 'Interest::sometimes()' apps/sucrose/src/test_log.rs [HEAD=0 EXPECT>=1] (the file does not exist at HEAD)
    - target/vlog/quu-red.txt shows the parent test FAILED with an empty captured list; target/vlog/quu-green.txt shows both test_log tests ok; target/vlog/quu-po-before-counts.txt exists with the 300-run counts
  </acceptance_criteria>
  <done>The race is reproduced deterministically (red) and closed (green) by with_subscriber; the power_override capture uses it with nothing else changed; the base-commit loop counts are recorded; the load task is gone; one commit.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Every other scoped capture of the unit-test binary moves onto with_subscriber, a source scan keeps it so, and 300 loaded runs prove the power_override capture stable</name>
  <files>apps/sucrose/src/test_log.rs, apps/sucrose/src/telemetry.rs, apps/sucrose/src/data_hub.rs, apps/sucrose/src/service.rs, apps/sucrose/src/notices.rs, .claude/rules/rust.md</files>
  <read_first>apps/sucrose/src/telemetry.rs 870-915 (Collector, lines_during with the rebuild workaround); apps/sucrose/src/data_hub.rs 1540-1585 (WarningCollector, warnings_during); apps/sucrose/src/service.rs 12325-12410 (InfoCollector, info_lines_during, LogBuffer, log_during); apps/sucrose/src/notices.rs 560-600 (dismissing_a_notice_logs_its_kind_once with the rebuild workaround); apps/sucrose/src/test_log.rs as Task 1 left it; .claude/rules/rust.md</read_first>
  <behavior>
    - The scan test lists every line of apps/sucrose/src (subfolders included, test_log.rs excluded) that calls tracing's scoped with_default or set_default; red before the move with exactly the five other captures, green after.
    - Every moved capture test passes with its subscriber, filter, format and assertions byte-identical.
  </behavior>
  <action>RED: add #[test] every_log_capture_of_the_unit_tests_goes_through_with_subscriber to test_log.rs. It walks every .rs file under the src folder of env!("CARGO_MANIFEST_DIR") recursively (the service and render folders included) except test_log.rs itself, and collects file:line for each line that calls tracing's scoped with_default or set_default through either the subscriber or the dispatcher module (the global form set_global_default, which crash.rs uses in its child, does not match and stays allowed). It asserts the list is empty, with a message that names crate::test_log::with_subscriber and the reason in one sentence. Run cargo test -p sucrose --bin sucrose -j 4 -- test_log:: into target/vlog/quu-scan-red.txt: the scan fails listing exactly data_hub.rs warnings_during, notices.rs dismissing_a_notice_logs_its_kind_once, service.rs info_lines_during and log_during, and telemetry.rs lines_during.

GREEN: move each onto the helper and change nothing else in them. data_hub.rs warnings_during, service.rs info_lines_during and service.rs log_during: the scoped call becomes crate::test_log::with_subscriber with the same subscriber and run. telemetry.rs lines_during: the call becomes crate::test_log::with_subscriber(collector, run); the closure that asked tracing-core to rebuild every callsite and the two comment lines above it go (the guard replaces that workaround; test_log.rs's module doc says why it was not enough). notices.rs dismissing_a_notice_logs_its_kind_once: the call becomes crate::test_log::with_subscriber(subscriber, ...) around the same array of the three dismiss calls; its rebuild line and the comment line above the call go. Collector types, level filters, fmt settings, line formats and every assertion stay byte-identical. Re-run test_log:: (green) and the moved tests (telemetry::, data_hub::, notices::, and the service tests that call info_lines_during or log_during, found with grep) into target/vlog/quu-moved.txt.

Rule: add one bullet to .claude/rules/rust.md: in apps/sucrose unit tests, capture tracing output only through crate::test_log::with_subscriber, because a scoped subscriber alone can miss a callsite another test thread reached first (tracing-core caches it as never; quick 261217-quu), and the scan test every_log_capture_of_the_unit_tests_goes_through_with_subscriber enforces it; the scoped captures of other crates (apps/sucrose-portal/src/ipc.rs, apps/sucrose-portal/src/library/mod.rs, apps/sucrose-setup/tests/uninstall.rs) have the same latent race and were left as they are (separate test binaries, no recorded failure, a shared helper across crates is a separate decision).

AFTER loop: rebuild with cargo test -p sucrose --bin sucrose --no-run -j 4 into target/vlog/quu-build-after.txt and write the (possibly new) EXE path to target/vlog/quu-unit-exe.txt as in Task 1. Start the same CPU load as in Task 1 (background task, timeout 1200 sha256sum /dev/zero per vCPU), time one loaded run, then a plain 300-iteration shell loop appending EXE power_override:: test_log:: --test-threads=8 with stdout and stderr to target/vlog/quu-po-after.txt (each run also re-runs the child-process reproduction). Stop the load and check pgrep -c sha256sum prints 0. Write target/vlog/quu-po-after-counts.txt with the same counts as before. Any failure: stop and report the failing output; never retry until green or lower the count. Then run the whole unit-test binary unloaded: cargo test -p sucrose --bin sucrose -j 4 into target/vlog/quu-unit-full.txt; it passes. Commit (test(quick-261217-quu): ...).</action>
  <verify>
    <automated>cargo test -p sucrose --bin sucrose -j 4 > target/vlog/quu-unit-full.txt 2>&1 && grep -E "^test result: ok\. [0-9]+ passed; 0 failed" target/vlog/quu-unit-full.txt && grep -q "every_log_capture_of_the_unit_tests_goes_through_with_subscriber \.\.\. ok" target/vlog/quu-unit-full.txt && grep -q "every_log_capture_of_the_unit_tests_goes_through_with_subscriber \.\.\. FAILED" target/vlog/quu-scan-red.txt && [ "$(grep -c '^test result: ok' target/vlog/quu-po-after.txt)" -ge 300 ] && [ "$(grep -c '^test result: FAILED' target/vlog/quu-po-after.txt)" = 0 ] && [ "$(grep -rnF 'subscriber::with_default(' apps/sucrose/src | grep -vc 'apps/sucrose/src/test_log.rs:')" = 0 ] && [ "$(grep -rlF 'crate::test_log::with_subscriber(' apps/sucrose/src | wc -l)" = 5 ] && ! grep -q 'rebuild_interest_cache' apps/sucrose/src/telemetry.rs && ! grep -q 'rebuild_interest_cache' apps/sucrose/src/notices.rs</automated>
  </verify>
  <acceptance_criteria>
    - grep -rnF 'subscriber::with_default(' apps/sucrose/src | grep -vc 'apps/sucrose/src/test_log.rs:' [HEAD=6 EXPECT==0]
    - grep -rlF 'crate::test_log::with_subscriber(' apps/sucrose/src | wc -l [HEAD=0 EXPECT==5] (power_override, telemetry, data_hub, service, notices)
    - grep -c 'rebuild_interest_cache' apps/sucrose/src/telemetry.rs [HEAD=1 EXPECT==0] and apps/sucrose/src/notices.rs [HEAD=1 EXPECT==0]
    - The five moved files change only their capture calls and the two workarounds: git diff --numstat BASE -- apps/sucrose/src/power_override.rs apps/sucrose/src/telemetry.rs apps/sucrose/src/data_hub.rs apps/sucrose/src/service.rs apps/sucrose/src/notices.rs, written to target/vlog/quu-moved-numstat.txt first, sums to added [HEAD=0 EXPECT==6] and deleted [HEAD=0 EXPECT==13] lines (power_override 1/1, data_hub 1/1, service 2/2, telemetry 1/6, notices 1/3), so no assertion line can have changed
    - The added lines are the capture calls: the diff of the same five files against BASE is saved to target/vlog/quu-moved.diff by its own command (exit status checked), then grep -E '^\+[^+]' target/vlog/quu-moved.diff | grep -c 'crate::test_log::with_subscriber(' [HEAD=0 EXPECT>=6]
    - target/vlog/quu-po-after.txt: 300 lines starting with "test result: ok", 0 with "test result: FAILED"
    - grep -c 'test_log::with_subscriber' .claude/rules/rust.md [HEAD=0 EXPECT>=1]
  </acceptance_criteria>
  <done>No scoped capture of apps/sucrose/src bypasses the guard, the scan test fails if one does, the moved tests pass unchanged, 300 loaded runs of power_override:: and test_log:: pass with 0 failures, the full unit-test binary passes, the load task is gone; one commit.</done>
</task>

<task type="auto">
  <name>Task 3: Every positive exit wait of the portal tests waits one named bound a loaded runner meets, proven by 30 loaded runs with the disconnect-to-exit timeline read from the service log</name>
  <files>apps/sucrose/tests/common/mod.rs, apps/sucrose/tests/portal.rs</files>
  <read_first>apps/sucrose/tests/common/mod.rs (START_TIMEOUT 34, exits_within 175-187, the scratch folder under CARGO_TARGET_TMPDIR/portal/NAME 86-89); apps/sucrose/tests/portal.rs 175-300 (quick_toggles_leave_the_state_of_the_last_value with its exit wait at 214, the stay check at 273, a_service_with_the_tray_hidden_and_nothing_to_play_exits_when_its_only_portal_leaves at 279, a_service_with_the_tray_visible_stays_when_its_only_portal_leaves at 295), 365-425 (the_setup_close_waits_for_the_portal_process_not_for_its_connection, waits at 394 and 402), 505-530 (the ZERO poll of the ignored desktop test), its local service_log (1736); apps/sucrose/src/service.rs Event::PortalGone (4608-4630), the exit check (4975-5002), start_shutdown (5826-5863); apps/sucrose/src/lifecycle.rs should_exit (27-29)</read_first>
  <action>Confirm from the code read above that the exit has no designed delay: PortalGone sets check_exit, the same loop pass evaluates should_exit (D-13) and quits the tray loop, and start_shutdown waits for renderers only when there are some, refreshes the desktop only when it had renderers, and waits for the Windows-picture worker only while that worker holds work. Note the lines for the SUMMARY.

BEFORE loop on the current tree (the bounds still 3 s and 5 s): build with cargo test -p sucrose --test portal --no-run -j 4 into target/vlog/quu-portal-build-before.txt and write the path of its "Executable tests/portal.rs (...)" line, backslashes to slashes, to target/vlog/quu-portal-exe.txt (PEXE). The four exit tests use four different scratch folders (tray-quick, exit-hidden, stay-visible, setup-close-portal-process), so one process runs them in parallel; never start two PEXE processes at once (they would share those folders). Time one unloaded run of PEXE quick_toggles_leave_the_state_of_the_last_value a_service_with_the_tray_hidden_and_nothing_to_play_exits_when_its_only_portal_leaves a_service_with_the_tray_visible_stays_when_its_only_portal_leaves the_setup_close_waits_for_the_portal_process_not_for_its_connection --test-threads=4 (FOUR below). Start the CPU load as in Task 1, time one loaded run, then a plain 20-iteration shell loop: PEXE FOUR appending stdout and stderr to target/vlog/quu-portal-before.txt, and after each iteration copy target/tmp/portal/exit-hidden/Log/Service.*.log to target/vlog/quu-exit-hidden-before-N.log. Stop the load (pgrep -c sha256sum prints 0). From the copied logs, the time from the line "the portal disconnected" to the last line of the log (the service's exit) for each iteration: min, median and max into target/vlog/quu-exit-timeline.txt; if the log lines carry no time stamps, write that instead. Count ok and FAILED runs and which test failed into target/vlog/quu-portal-before-counts.txt.

Stop rule: if any loaded log shows more than 5 s from the disconnect to the exit (half the new bound), stop and report: that is a slow exit, not load, and a bigger bound would hide it.

Edit apps/sucrose/tests/common/mod.rs: after START_TIMEOUT add pub const EXIT_TIMEOUT: Duration = Duration::from_secs(10); with a doc comment saying: how long a test waits for the service to end once nothing needs it; the exit itself has no designed delay (the exit rule, D-13, runs on the event that ends the Portal's connection, and with nothing playing the shutdown has no renderer to wait for), so this bound only absorbs a loaded machine: the earlier 3 s bound failed on CI's Windows i686 leg (run 50091136604) and under a parallel local build (04-05), and the timeline measured here (cite the median and max of target/vlog/quu-exit-timeline.txt, unloaded and loaded); a passing run returns as soon as the process has ended (exits_within polls every 50 ms), so the bound costs time only when the service fails to exit; the same budget START_TIMEOUT gives a start. In apps/sucrose/tests/portal.rs add EXIT_TIMEOUT to the use common::{...} list and make the three positive exit waits service.exits_within(EXIT_TIMEOUT): quick_toggles_leave_the_state_of_the_last_value (3 s now), a_service_with_the_tray_hidden_and_nothing_to_play_exits_when_its_only_portal_leaves (3 s now) and the_setup_close_waits_for_the_portal_process_not_for_its_connection (5 s now; its log assertions after the wait still prove the exit followed the process end and not the close grace, so the longer bound proves nothing less). The first two keep their message text and add the service log after it in the form of the 402 message (text, colon, then service_log(&service)), so a future CI failure shows where the time went. Leave unchanged, with the reason in the SUMMARY: the stay checks at 273 (500 ms, the Portal still connected), 295 (2 s, tray visible) and 394 (800 ms, the Portal's process still running) are negative waits, which load cannot fail by making the service exit early (a longer wait would only make them stricter and slower); the ZERO poll at 522 sits inside its own 12 s loop of an ignored desktop test. Record as an observation only, not changed: under heavy starvation of the test thread the 394 window could overlap the 2 s close grace, a different weakness from a short exit bound.

AFTER loop: rebuild (cargo test -p sucrose --test portal --no-run -j 4, PEXE path again), load as before, a plain 30-iteration shell loop of PEXE FOUR appending to target/vlog/quu-portal-after.txt, copying the exit-hidden service log after each iteration to target/vlog/quu-exit-hidden-after-N.log; stop the load; counts into target/vlog/quu-portal-after-counts.txt; all 30 runs ok. Any failure: stop and report its output and service log. At the end check that no process started by these tests is left: pwsh.exe -NoProfile -c with Get-Process sucrose filtered to a Path under target\debug lists nothing (end only such processes, by Id, never another Sucrose), and pgrep -c sha256sum prints 0. Then cargo fmt -p sucrose, cargo fmt -p sucrose -- --check, cargo clippy --workspace --all-targets -j 4 -- -D warnings into target/vlog/quu-clippy.txt. Commit (test(quick-261217-quu): ...).</action>
  <verify>
    <automated>cargo test -p sucrose --test portal -j 4 -- quick_toggles_leave_the_state_of_the_last_value a_service_with_the_tray_hidden_and_nothing_to_play_exits_when_its_only_portal_leaves a_service_with_the_tray_visible_stays_when_its_only_portal_leaves the_setup_close_waits_for_the_portal_process_not_for_its_connection > target/vlog/quu-t3.txt 2>&1 && grep -E "^test result: ok\. 4 passed; 0 failed" target/vlog/quu-t3.txt && [ "$(grep -c 'exits_within(EXIT_TIMEOUT)' apps/sucrose/tests/portal.rs)" -ge 3 ] && [ "$(grep -cF 'exits_within(std::time::Duration::from_secs(3))' apps/sucrose/tests/portal.rs)" = 0 ] && [ "$(grep -c '^test result: ok' target/vlog/quu-portal-after.txt)" -ge 30 ] && [ "$(grep -c '^test result: FAILED' target/vlog/quu-portal-after.txt)" = 0 ] && cargo fmt -p sucrose -- --check && cargo clippy --workspace --all-targets -j 4 -- -D warnings > target/vlog/quu-clippy.txt 2>&1</automated>
  </verify>
  <acceptance_criteria>
    - grep -c 'pub const EXIT_TIMEOUT: Duration = Duration::from_secs(10);' apps/sucrose/tests/common/mod.rs [HEAD=0 EXPECT>=1]
    - grep -c 'exits_within(EXIT_TIMEOUT)' apps/sucrose/tests/portal.rs [HEAD=0 EXPECT>=3]
    - grep -cF 'exits_within(std::time::Duration::from_secs(3))' apps/sucrose/tests/portal.rs [HEAD=2 EXPECT==0]; grep -cF 'exits_within(std::time::Duration::from_secs(5))' [HEAD=1 EXPECT==0]
    - Only the three positive waits changed, the negative waits (500 ms, 2 s, 800 ms) and the ZERO poll did not: the diff of apps/sucrose/tests/portal.rs against BASE is saved to target/vlog/quu-portal.diff by its own command (exit status checked), then grep -E '^[-+][^-+]' target/vlog/quu-portal.diff | grep 'exits_within(' | wc -l [HEAD=0 EXPECT==6] (three removed, three added)
    - target/vlog/quu-portal-after.txt: 30 lines starting with "test result: ok", none with "test result: FAILED"; target/vlog/quu-exit-timeline.txt exists
    - cargo fmt -p sucrose -- --check and cargo clippy --workspace --all-targets -j 4 -- -D warnings exit 0
  </acceptance_criteria>
  <done>The three positive exit waits use EXIT_TIMEOUT with its reason written down, the negative waits are as they were, 30 loaded runs pass, the timeline and before counts are recorded, nothing started is left running, fmt and clippy are clean; one commit.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| test process to tracing's process-wide state | a cfg(test) global subscriber changes how every callsite of the unit-test binary caches its interest |
| test harness to real sucrose.exe | the portal tests start the real service on scratch folders on the maintainer's desktop |
| executor to the maintainer's machine | CPU load and stress loops run on the maintainer's PC |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-quu-01 | Tampering | apps/sucrose/src/test_log.rs (a helper that hides real failures, a false green) | medium | mitigate | The child-process test is red without the guard (kept in target/vlog/quu-red.txt) and green with it; the moved captures change only their capture call (diff gate: added lines are with_subscriber calls only, no assert line touched) |
| T-quu-02 | Elevation of privilege | the guard reaching a product build | medium | mitigate | test_log is declared under cfg(test) in main.rs (Task 1 gate); set_global_default sits only in that module and in crash.rs's child test; the product binary keeps sucrose_log as its only subscriber |
| T-quu-03 | Repudiation | a longer exit bound hiding a real exit regression | medium | mitigate | One named EXIT_TIMEOUT with its reason and measured timeline; stop rule when a loaded exit takes more than 5 s; the exit is still asserted, 402's log assertions still prove the process-end path, and the failure messages now carry the service log |
| T-quu-04 | Elevation of privilege | power_override tests raising a UAC prompt | high | mitigate | No test change touches the injection: every power_override test keeps its recording fake, run_elevated stays passed only by service.rs's run; the executor sends no elevating request |
| T-quu-05 | Denial of service | load tasks or test processes left running on the maintainer's PC | low | mitigate | Every load process runs under timeout 1200 and is killed and checked gone (pgrep) after each loop; leftover sucrose.exe processes are looked up by a Path under target\debug only and ended by Id; the maintainer's own Sucrose is never touched |
| T-quu-06 | Information disclosure | service logs copied to target/vlog | low | accept | Scratch-folder logs of scratch settings under target/ (gitignored, never committed); no user data is read |
| T-quu-SC | Tampering | npm/pip/cargo installs | high | mitigate | No install: tracing is already a dependency and tracing-subscriber already a dev-dependency of apps/sucrose; Cargo.toml and Cargo.lock are not changed (a git diff BASE -- Cargo.toml Cargo.lock must be empty) |
</threat_model>

<verification>
- Task 1 verify exits 0: red recorded, green, power_override tests pass, main.rs anchor fixed; base loop counts recorded.
- Task 2 verify exits 0: scan red then green, five captures moved with assertions untouched, 300 loaded runs with 0 failures, the full sucrose unit-test binary passes.
- Task 3 verify exits 0: three positive waits on EXIT_TIMEOUT, negative waits unchanged, 30 loaded runs pass, fmt and clippy clean.
- git diff BASE -- Cargo.toml Cargo.lock .planning/STATE.md is empty; no push; no load task or test-started sucrose.exe left.
</verification>

<success_criteria>
- a_request_logs_its_verb_and_never_waits_for_the_prompt can no longer lose its line to a callsite cached as never: the mechanism is reproduced deterministically and closed for every capture of the unit-test binary, and 300 loaded runs pass.
- portal.rs:278 and the two other positive exit waits have a bound a loaded runner meets, stated with its reason and measured timeline, while the stay checks are as strict as before.
- CI proof follows the maintainer's push (not part of this plan).
</success_criteria>

<output>
Create .planning/quick/261217-quu-make-the-portal-rs-278-and-power-overrid/261217-quu-SUMMARY.md when done: the tracing-core mechanism with file, function and line references as read; the red and green output of the child-process test; nproc, the load command and the unloaded and loaded run times; the power_override loop counts before (on BASE) and after, saying plainly whether the CI failure (lines []) was reproduced locally before the fix and that the deterministic reproduction stands in for it; the moved captures and the removed rebuild workarounds; the crash.rs child check; the other crates' scoped captures left as they are and why; the no-designed-delay code references for the portal exit, the disconnect-to-exit timeline (min, median, max, before and after), the portal loop counts before and after, the decision for every exits_within call (changed: 214, 279, 402; unchanged: 273, 295, 394, 522, with reasons, and the 394 observation); gate results with test counts; commit shas; and that CI proof needs the maintainer's push.
</output>
