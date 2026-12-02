---
status: resolved
trigger: "CI run 46949207112, job 143705694380 (check (macos-latest), 77a1797d): signals::tests::the_network_source_is_read_every_tick failed with 'assertion failed: *reads.lock().unwrap_or_else(PoisonError::into_inner) >= 6' at apps/sucrose/src/signals.rs:1152:9. The maintainer asked to fix it through /gsd-debug before pushing (2026-12-02 ~20:11Z, 'evet düzelt debug ile')."
created: 2026-12-02T20:13:55.939Z
updated: 2026-12-02T20:45:57.898Z
goal: find_and_fix
symptoms_prefilled: true
---

## Current Focus

bug_class: "Heisenbug (scheduling dependent); product loop deterministic"
reasoning_checkpoint:
  hypothesis: "signals.rs tests the_network_source_is_read_every_tick and the_process_list_is_read_every_nth_tick_and_the_loads_every_tick fail because they count worker passes inside a fixed 200 ms wall-clock window; on a CPU-starved runner the 10 ms waits stretch so only 2-5 passes fit, below the >= 6 threshold. The worker itself reads every source on every pass as designed."
  confirming_evidence:
    - "Linux Docker --cpus=0.25 + 4 busy loops: 51/200 failures of the network test with the CI panic verbatim (signals.rs:1152:9); 0/100 with the quota but no competing load"
    - "Sibling failures print 'loads 2' / 'loads 3': passes stretched to about 70-100 ms each; the per-pass ratio assertion (names*2 <= loads+3) never failed, so each pass that ran read what it should"
    - "run() reads the network/load sources on every pass, holds no lock across recv_timeout, has no start-up work and no skip logic"
  falsification_test: "If after replacing the window with a bounded wait (5 s) the same --cpus=0.25 + 4 busy loop still fails, or a failure shows the count stuck below 6 for 5 s, the worker really reads too rarely (product bug) and the hypothesis is wrong."
  fix_rationale: "The tests' claims are about what each pass reads (every pass / every nth pass), not about wall-clock pace; waiting until the threshold count is reached (bounded, 5 s) removes the dependence on scheduling while the thresholds and the after-join ratio check stay as they are. The product loop is right, so the product is not changed."
  blind_spots: "macOS cannot be run here; the macOS runner's stretch mechanism (VM CPU steal, timer coalescing, parallel tests in the same binary) is inferred, the Linux CFS quota is a stand-in. If macOS stalls a thread for longer than 5 s the bounded wait fails too (would show as a count stuck below 6)."
  candidate_causes:
    - "code (test): fixed 200 ms window counting passes of a 10 ms worker — confirmed"
    - "code (product): worker skips reads or holds a lock across its wait — eliminated by reading run()"
    - "environment: CPU-starved shared macOS runner (3 vCPU VM, parallel tests in one binary) stretches waits — contributing condition, not fixable in the repo"
  and_gate: "yes: the failure needs both the wall-clock-window test (code) and a starved runner (environment); idle machines and an unloaded quota never fail. Only the code side is ours to fix."
hypothesis: "see reasoning_checkpoint"
test: "Replace the fixed sleeps with eventually(...) (5 s bound); negative tests wait for two list reads; rerun the Linux --cpus=0.25 + 4 busy loops"
expecting: "0 failures in 300 runs each at --cpus=0.25 + 4 busy; revert brings failures back"
next_action: "done: fix committed (6adf2c03), session archived; the next CI run after a push is the macOS proof"

## Symptoms

expected: "signals::tests pass on every runner, including the shared GitHub macOS runner."
actual: "the_network_source_is_read_every_tick failed once on macos-latest (run 46949207112); the same commit 77a1797d passed on macOS in the workflow_dispatch run 46945359838 (cancelled later, macOS job green), and macOS passed it in runs 46919840887 and 46933384474."
errors: "panicked at apps/sucrose/src/signals.rs:1152:9: assertion failed: *reads.lock().unwrap_or_else(PoisonError::into_inner) >= 6"
timeline: "macOS CI only reached cargo test from 2026-12-02 (clippy had failed before quick task 261202-p5l); 1 failure in the 4 macOS test runs seen since."
reproduction: "Not on demand. Candidates: run the test in a loop under CPU load locally (Windows), or in the Linux Docker harness with a CPU limit (docker run --cpus=0.5 …)."

## Eliminated

- hypothesis: "Product bug: the worker reads the network source less often than once per tick (a lock or source call held across the wait, start-up work before the first tick, a period computation that skips reads)"
  evidence: "run() (signals.rs:587-686) reads the network source unconditionally on every pass, drops the network lock before recv_timeout, does nothing before the first pass, and has no period computation besides interval + work; the test source is a counter increment."
  timestamp: 2026-12-02T20:15:58.020Z

## Evidence

- timestamp: 2026-12-02T20:13:55.939Z
  checked: "apps/sucrose/src/signals.rs tests: network_worker (line ~1078), the_network_source_is_read_every_tick (line ~1143), the sibling test ending at line ~1075, FAST (line 702)"
  found: "network_worker spawns SignalWorker with FAST = Duration::from_millis(10) and a 1-tick network period; the test sleeps 200 ms, drops the worker and asserts reads >= 6. The sibling test above (names/loads sources, period 3) has the same fixed 200 ms sleep and asserts loads >= 6. Lines 834 and 1138 sleep 60 ms in other tests."
  implication: "Any fixed-sleep-then-count assertion in signals.rs is exposed to scheduler stretch on loaded runners."

- timestamp: 2026-12-02T20:15:58.020Z
  checked: "Phase 0 knowledge base (keywords flaky, timing, sleep, tick, load)"
  found: "Closest entry: service-restart-test-flaky (2026-12-02) — a test-helper race in apps/sucrose/src/service.rs, reproduced with the built test exe looped under pwsh 16-thread CPU load (4-5/300). No entry about fixed-sleep-then-count tests."
  implication: "Not the same root cause; reuse its reproduction harness and its 300-run baseline."

- timestamp: 2026-12-02T20:15:58.020Z
  checked: "Product loop: SignalWorker::spawn (signals.rs:321) and run (signals.rs:587-686)"
  found: "spawn starts one thread that calls run at once (no start-up work before the first tick besides thread creation). Each loop pass calls each present source once (names gated by tick % process_every; loads, power and network every pass), stores the result (the network Mutex guard is a temporary dropped at the end of the statement at line 678, so no lock is held across the wait), then waits stopped.recv_timeout(interval). The period is interval + work (sleep after work); with the test sources (a counter increment) the work is microseconds. No path skips a network read. Production interval LOAD_POLL = 1 s, PROCESS_EVERY = 2."
  implication: "No product cause for fewer reads: in 200 ms at 10 ms the loop would read about 20 times; fewer than 6 needs an average of more than 33 ms per pass, i.e. thread start latency or wait overshoot from scheduling. Product loop eliminated as the cause (see Eliminated)."

- timestamp: 2026-12-02T20:28:22.611Z
  checked: "Windows stress loop: target/debug/deps/sucrose-17422e55813c9436.exe <test> --exact --test-threads=1 (16 logical CPUs); idle 100 runs each, then 300 runs each under pwsh ForEach-Object -Parallel 16 busy threads (self-terminating via stop file); outputs target/debug-signals/{idle,load}-{net,sib}/"
  found: "the_network_source_is_read_every_tick: idle 100/100, loaded 300/300. the_process_list_is_read_every_nth_tick_and_the_loads_every_tick: idle 100/100, loaded 300/300."
  implication: "Windows with 16 cores does not starve the worker enough (a woken thread gets a priority boost and there are spare cores). Not a disproof: the failure needs the test process itself to be CPU-starved, which a shared CI VM is and this machine is not."

- timestamp: 2026-12-02T20:28:22.611Z
  checked: "Linux Docker harness (rust:latest, 1.99.0 from rust-toolchain.toml, checkout :ro, named volumes): built /target/debug/deps/sucrose-e113eb50783150ae (only glibc/libgcc linked), then looped it in containers with a CPU quota and 4 busy shell loops in the same container (target/debug-signals/linux-loop.sh; logs target/debug-signals/lx-*.log)"
  found: "the_network_source_is_read_every_tick: --cpus=0.5 no busy loops 100/100 pass (control); --cpus=0.5 + 4 busy loops 5/200 FAIL; --cpus=0.25 + 4 busy loops 51/200 FAIL. Every failure is the CI panic verbatim: 'panicked at apps/sucrose/src/signals.rs:1152:9: assertion failed: *reads.lock().unwrap_or_else(PoisonError::into_inner) >= 6'. Sibling the_process_list_is_read_every_nth_tick_and_the_loads_every_tick at --cpus=0.25 + 4 busy: 21/200 FAIL, then 7/150 FAIL with counts captured: 'loads 2' x5, 'loads 3' x2, all at signals.rs:1074 (loads >= 6); the ratio assertion never failed."
  implication: "Reproduced on demand, same assertion and line as CI. A CPU-starved process gets only 2-3 worker passes in the test's fixed 200 ms window (each 10 ms wait stretched by CFS throttling of the whole process); the passes that do happen read every source as designed (ratio holds). Pre-fix baseline for the after-fix proof: 51/200 (net) and 21/200 (sibling) at --cpus=0.25 + 4 busy."

- timestamp: 2026-12-02T20:28:22.611Z
  checked: "The other fixed sleeps in signals.rs tests: an_empty_list_matches_nothing (line 834) and a_worker_without_a_network_source_never_reports_a_sample (line 1138), each sleep 60 ms then assert an absence"
  found: "The state they assert (no match, no network sample) is also the worker's initial state, so a starved worker that has not finished a pass within 60 ms makes them pass without testing anything. They can never fail spuriously."
  implication: "Same cause (a wall-clock window for tick-driven behaviour), opposite exposure: a vacuous pass, not a false failure. A poll-until-threshold cannot be used on an absence; the meaningful bounded wait is for evidence that the worker has finished a pass (a read counter) before asserting the absence."

- timestamp: 2026-12-02T20:41:12.174Z
  checked: "Fix applied (apps/sucrose/src/signals.rs tests module only): PATIENCE = 5 s + eventually(done) poll helper; wait_for now uses it (its 3 s bound became 5 s); counted_worker (worker + a list read counter, Release/Acquire) and a_pass_finished (waits for the second list read = first pass finished); the two count tests poll until their threshold (>= 6) instead of sleeping 200 ms, the sibling still checks loads >= 6 and names >= 2 && names*2 <= loads+3 after the join; the two absence tests wait for a finished pass instead of sleeping 60 ms. Temporary probe test (sleep 60 ms, then require 2 list reads) built once and removed; outputs target/debug-signals/lx-c025-b4-probe.log"
  found: "Probe at --cpus=0.25 + 4 busy: 50/200 runs had not finished a single pass at 60 ms (24 with 0 reads, 26 with 1), so the old absence tests asserted before the worker had looked in about a quarter of loaded runs."
  implication: "The 60 ms absence tests were vacuous under load; waiting for a finished pass is needed to keep their property meaningful."

- timestamp: 2026-12-02T20:41:12.174Z
  checked: "After-fix stress loops (same Linux harness, --cpus=0.25 + 4 busy loops), logs target/debug-signals/lx-fixed-*.log"
  found: "the_network_source_is_read_every_tick 300/300 (before 51/200 failed); the_process_list_is_read_every_nth_tick_and_the_loads_every_tick 300/300 (before 21/200 and 7/150 failed); an_empty_list_matches_nothing 200/200; a_worker_without_a_network_source_never_reports_a_sample 200/200; whole signals::tests module (15 tests, parallel) 100/100 runs."
  implication: "The fix removes the load dependence under the same stress that reproduced the failure."

- timestamp: 2026-12-02T20:41:12.174Z
  checked: "Revert-and-reconfirm (original signals.rs restored from target/debug-signals/signals.rs.orig, git diff empty; Linux rebuild; same loops), then reapply"
  found: "Reverted: network test 13/100 FAIL, sibling 2/100 FAIL. Reapplied: 100/100 and 100/100."
  implication: "This change is what removes the failure."

- timestamp: 2026-12-02T20:41:12.174Z
  checked: "Mutation check (manual; no Rust mutation tool configured): combined temporary product mutant in run() — M1 network read only on tick 0; M2 list read every tick (process_every ignored); M3 a network sample published when there is no network source; M4 an empty list matches a remote tool. Windows idle (target/debug-signals/mutant-win-*.txt) and Linux --cpus=0.25 + 4 busy (lx-mutant-*.log). Mutant removed, signals.rs identical to signals.rs.fixed afterwards"
  found: "Windows: all four target tests fail — network 'reads 1' (after the 5 s bound), sibling 'names 6 loads 6' (ratio), both absence tests assertion left == right. Linux under load, new absence tests: 50/50 and 50/50 killed. Same mutant with the ORIGINAL tests under load: an_empty_list_matches_nothing missed it 9/50, a_worker_without_a_network_source_never_reports_a_sample missed it 5/50."
  implication: "The bounded waits did not make the tests vacuous: every mutant is killed deterministically, and the absence tests are now stronger than before (the old ones let real defects pass under load)."

- timestamp: 2026-12-02T20:45:57.898Z
  checked: "Gates on the final bytes (cargo fmt --all fixed one closing brace left by the probe removal; the stress-tested code is otherwise identical): cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings (target/debug-signals/clippy.txt); cargo test --workspace --no-fail-fast (target/debug-signals/workspace-tests.txt); Linux final (target/debug-signals/linux-final.log): cargo clippy -p sucrose --all-targets --locked -- -D warnings, cargo test -p sucrose --bin sucrose -- signals::tests, then 100+100 loaded runs (lx-final-*.log)"
  found: "fmt clean after that brace; clippy exit 0; Windows workspace 2627 passed, 0 failed over 36 test binaries (sum of every 'N passed; M failed' line; the load-sensitive portal.rs WebView2 tests passed this time). Linux: clippy clean, signals::tests 15 passed, network 100/100 and sibling 100/100 at --cpus=0.25 + 4 busy. signals.rs LF (i/lf w/lf)."
  implication: "No neighbour broke; the fix holds on the final code."

- timestamp: 2026-12-02T20:45:57.898Z
  checked: "Same shape in other files (out of scope, not changed): rg for fixed sleeps followed by assertions in apps/ and crates/"
  found: "No other fixed-window count-above-threshold test. Fixed sleeps before an ABSENCE assertion (can only pass vacuously under load, never fail): apps/sucrose/src/service.rs:12164 (100 ms 'time for an event that must not exist' after a bounded wait); apps/sucrose/src/sound.rs:534 (30 ms after drop/join, harmless: no probe can run after the join); crates/sucrose-sysinfo/src/network.rs:1045 and :1078 (30 ms after the first reading, then sends == 0 and resolves == 0); crates/sucrose-engine-vlc/tests/player.rs:274-280 (ignored desktop test, 400/600 ms then the paused position holds)."
  implication: "Listed for the maintainer; none has the false-failure exposure that broke CI."

## Resolution

root_cause: "Test design, not product (AND-gate: test code + starved runner). signals::tests::the_network_source_is_read_every_tick and the_process_list_is_read_every_nth_tick_and_the_loads_every_tick counted worker passes inside a fixed 200 ms wall-clock window (FAST = 10 ms ticks) and required >= 6. On a CPU-starved runner (the shared macOS VM; reproduced with a Linux CFS quota) each 10 ms wait stretches to 70-100 ms, so only 2-5 passes fit and the assertion fails. The worker's loop is right: every pass reads every source (the list every nth pass), no lock is held across recv_timeout, nothing runs before the first pass. The two 60 ms absence tests in the same module had the opposite exposure: under the same load the worker often had not finished a pass when they asserted, so they passed vacuously."
fix: "6adf2c03 (apps/sucrose/src/signals.rs, tests module only): PATIENCE (5 s) + eventually(done) poll helper; the two count tests poll until their threshold (>= 6) instead of sleeping 200 ms, the sibling still checks loads >= 6 and names >= 2 && names*2 <= loads+3 after the join (per pass, no clock); counted_worker (worker + a list read counter, Release/Acquire) and a_pass_finished (second list read = first pass finished) replace the 60 ms sleeps of an_empty_list_matches_nothing and a_worker_without_a_network_source_never_reports_a_sample; wait_for uses eventually (bound 3 s -> 5 s). What changes in what the tests prove: the count tests no longer assert the wall-clock pace (about 6 passes per 200 ms, i.e. at least one pass per ~3 nominal ticks), only that the source keeps being read pass after pass and, for the list, the every-nth ratio; the absence tests now prove the absence after a finished pass instead of possibly before the first. Not changed: the network test still uses process_every = 1, so it never distinguished 'every tick' from 'every nth tick' (pre-existing, noted). No product code, no ignore, retry, CI-only flag or longer sleep."
verification:
  target_test: { result: pass, detail: "Linux Docker --cpus=0.25 + 4 busy loops: network 300/300 (before 51/200 failed with the CI assertion), sibling 300/300 (before 21/200 and 7/150), absence tests 200/200 each, whole signals::tests 100/100 runs; final bytes 100/100 + 100/100. Windows 16-thread pwsh load did not reproduce before the fix (300/300) and is not used as proof." }
  mutation_check: { result: pass, reason_if_skipped: "no Rust mutation tool configured; manual mutants instead", mutant_killed: "M1 network read only on tick 0 (killed: reads 1 after 5 s), M2 list read every tick (killed: names 6 loads 6), M3 sample published without a network source (killed 1/1 idle, 50/50 loaded), M4 empty list matches a remote tool (killed 1/1 idle, 50/50 loaded); old absence tests missed M3/M4 in 5/50 and 9/50 loaded runs" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: true, detail: "test-only diff; thresholds and the ratio assertion kept; the only removed claim is the wall-clock pace, which the RCA shows is the load-dependent part and not a product contract (production interval LOAD_POLL is 1 s)" }
  adjacent_tests: { result: pass, suites_run: ["cargo test --workspace --no-fail-fast (Windows): 2627 passed, 0 failed", "cargo clippy --workspace --all-targets -- -D warnings (Windows)", "cargo clippy -p sucrose --all-targets --locked + cargo test -p sucrose --bin sucrose -- signals::tests (Linux): 15 passed"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, detail: "revert: network 13/100 and sibling 2/100 failed; reapply: 100/100 and 100/100" }
  macos: "not runnable here; the next CI run after a push (macos-latest check job) is the real proof"
  guardrail_verdict: accepted
  human_verify: "not needed: maintainer pre-approved a test-only fix verified by the automated proof (orchestrator rules, 2026-12-02)"
files_changed: ["apps/sucrose/src/signals.rs (tests module only)"]
oracle_type: "specified (per-pass read counts and the every-nth ratio; absence after a finished pass)"

## Prevention

five_whys:
  - branch: "code (test)"
    chain: "The test failed on macOS -> it counted passes inside a fixed 200 ms window -> the window assumes the 10 ms worker gets the CPU on time -> the module's later tests were modelled on a sleep-then-count pattern although wait_for (a bounded poll) already existed for state checks -> no helper existed for 'wait until a count is reached' or 'wait until a pass finished', so the shortcut was a sleep."
  - branch: "environment"
    chain: "The window was enough on the maintainer's 16-core PC and on Windows/Linux runners -> macOS CI only reached cargo test from 2026-12-02 (clippy had failed before), so the slower shared macOS VM exercised these tests for the first time this week -> 1 failure in 4 macOS runs."
why_not_caught: "No gate exercises tests under CPU starvation: local runs on a 16-core machine and the Windows/Linux runners give the worker enough CPU, and a 16-thread Windows load did not reproduce it either. Review accepted fixed sleeps in tests because the absence tests and the count tests both passed everywhere they ran."
recurrence_guard: "apps/sucrose/src/signals.rs tests: eventually() / PATIENCE, counted_worker() and a_pass_finished() are the module's helpers for counts and absences (no fixed sleep remains in signals::tests); the regression is the stress command in this session (Linux Docker --cpus=0.25 + 4 busy loops, target/debug-signals/linux-loop.sh) that failed 51/200 before; and this KB pattern (fixed-window count tests fail on starved runners; fixed-sleep absence tests pass vacuously)."
