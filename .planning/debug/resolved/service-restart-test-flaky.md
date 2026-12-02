---
status: resolved
trigger: "CI windows runners: service::tests::a_restart_of_another_engine_closes_nothing_and_one_during_a_library_move_is_refused fails with \"assertion failed: sent_to(&renderers, &logs, slot).is_empty()\" at apps/sucrose/src/service.rs:11270 (CI run 46792367485); it passes locally, and it failed once locally under build load before. Maintainer's note (translated from Turkish): we already know this test is timing-dependent; during phase 04 it failed once locally under load and passed on rerun; it probably fails on the slow runner for the same reason."
created: 2026-12-02T17:05:16.667Z
updated: 2026-12-02T17:25:27.600Z
goal: find_and_fix
symptoms_prefilled: true
---

## Current Focus

hypothesis: "CONFIRMED and fixed: stale Close sentinel left in the slot's log by the test helper sent_to; the second same-slot check was decided by thread order"
bug_class: concurrency (order violation, test harness only)
test: "done: stress loops before/after, forced writer-first order, revert-and-reconfirm, guard test, full Windows gate, Linux Docker check, targeted rerun before commit"
expecting: "Next CI run after the maintainer pushes: the test passes on windows-latest every time (it no longer depends on thread order)."
next_action: "none (archived). Fix committed in b8c3cfe9; end-to-end confirmation on GitHub's windows-latest needs the maintainer's push."
maintainer_decision: "2026-12-02 ~17:23Z: human-verify answered 'Onaylıyorum, commit et' (confirmed fixed: commit the fix, archive, add the KB entry; do not push)."

## Symptoms

expected: "The test passes on every run, locally and on every CI runner."
actual: "Intermittent: on GitHub-hosted windows-latest it failed in 3 of the last 8 CI runs (46565317611 @ e3f57bb9, 46736151756 @ 5435bf9e, 46792367485 @ a6b5b609) and passed in the other 5 (46499711050, 46576535643, 46761858841, 46910614456, 46919840887). On windows-11-arm it passed in all 8. The failing assertion is the SECOND sent_to(...).is_empty() (after restart_wallpapers(&[EngineType::MpvPlayerLive], ...) returned Err because the library has no folder); the first check (after the CefSharpLive restart, custom message 'nothing was sent to the renderer') passed every time."
errors: "panicked at apps\\sucrose\\src\\service.rs:11270:9 (10909:9 in the two older runs, same assertion): assertion failed: sent_to(&renderers, &logs, slot).is_empty()"
timeline: "Test added in 6947e46a (2026-11-26, feat(04-16): raise the shared restart prompt after the certificate switch and restart only the affected wallpapers). Failed once locally under build load during phase 04 (04-38/04-39 era, recorded in the orchestrator's notes as service.rs:6848 at the time) and passed on rerun. On CI: 3/8 runs on windows-latest since 2026-11-30."
reproduction: "cargo test --workspace on a loaded machine (or the GitHub windows-latest runner). Not reproducible on demand yet; a stress loop of the single test under CPU load is the first thing to try."

## Eliminated

- hypothesis: "Product race: the refused MpvPlayerLive restart (or something it starts) sends a message to the renderer"
  evidence: "restart_wallpapers returns Err at the legacy_root None check before plan_for/restart_with, with no send_to; in 5/5 natural failures and 20/20 forced failures the only entry was the first sent_to call's own Close sentinel."
  timestamp: 2026-12-02T17:12:05.621Z

- hypothesis: "A late message from the recording fleet's setup (writer threads started in recording_fleet)"
  evidence: "recording_fleet queues nothing; the writer closures only record what is queued later; the instrumented failures never showed any message other than the sentinel, and the first check (same slot, same writer) is empty every time."
  timestamp: 2026-12-02T17:12:05.621Z

## Evidence

- timestamp: 2026-12-02T17:05:16.667Z
  checked: "Windows job logs of CI runs 46499711050, 46565317611, 46576535643, 46736151756, 46761858841, 46792367485, 46910614456, 46919840887 (gh api repos/Taiizor/Sucrose/actions/jobs/<id>/logs; the per-test result line)"
  found: "windows-latest FAILED in 46565317611, 46736151756, 46792367485; ok in the other five. windows-11-arm ok in all eight. Panic line is the bare assert!(sent_to(&renderers, &logs, slot).is_empty()) after the no-library MpvPlayerLive restart (service.rs:11270 now, 10909 in older code)."
  implication: "Not deterministic and not runner-architecture-specific in the strict sense (x64 only so far, which may just be load/scheduling). The refused restart path, or something asynchronous that lands in the sent log during it, is the place to look."

- timestamp: 2026-12-02T17:05:16.667Z
  checked: "Test body apps/sucrose/src/service.rs around lines 11250-11271"
  found: "recording_fleet(&[monitor_at(\"D1\", true, ...)]) -> (fleet, renderers, logs); SettingsHost::unsaved(Settings::default()); restart_wallpapers(&[CefSharpLive]) -> Ok(0), sent_to empty, rule_closed not closed; then restart_wallpapers(&[MpvPlayerLive]) -> is_err(), then sent_to must still be empty -> this is the check that fails."
  implication: "Find what can put a ToRenderer message into the slot's log: the refused restart itself (e.g. a close/stop sent before the job is built, depending on a timing-sensitive state such as connection/handshake), or a late message from the recording fleet's setup threads. sent_to is at service.rs:8136; recording_fleet is in the tests module."

- timestamp: 2026-12-02T17:08:23.100Z
  checked: "Knowledge base (.planning/debug/knowledge-base.md), keyword fallback (no MemPalace): flaky, timing, sent_to, recording_fleet, restart"
  found: "No entry about sent_to or the recording fleet. Nearest pattern: service-log-negative-assertion (a negative assertion that passes or fails by log timing; the product was right). The graphic-group entry lists this test as an open follow-up only."
  implication: "No known-pattern candidate; investigate the harness and the product path directly."

- timestamp: 2026-12-02T17:08:23.100Z
  checked: "restart_wallpapers (service.rs:6005) for engines=[MpvPlayerLive], legacy_root=None"
  found: "affected = [the job's folder] (the job plays on mpv); library_move is None; legacy_root is None -> returns Err(\"the library folder cannot be found\") before plan_for or restart_with. No send_to, no Link offer, no thread or channel is touched on this path. The CefSharpLive call returns Ok(0) at affected.is_empty() before anything else."
  implication: "The product path of the refused restart cannot put anything in the slot's log. Whatever the second sent_to returns must come from the harness itself."

- timestamp: 2026-12-02T17:08:23.100Z
  checked: "Harness: recording_fleet (service.rs:8110), Link::start (service.rs:811), sent_to (service.rs:8136)"
  found: "recording_fleet starts one writer thread per slot (Link::start) whose closure pushes EVERY message it receives into the slot's log, the Close sentinel included; nothing is pushed at setup. sent_to queues ToRenderer::Close as a sentinel, then polls: clones the log and, when its last entry is Close, returns everything before that last entry. It never removes the sentinel from the log. The test is the only one of the ~45 sent_to callers that calls sent_to twice for the same slot (scripted scan of every sent_to call by enclosing fn)."
  implication: "Second call: the log already ends with the FIRST sentinel. If the test thread reads before the writer thread pushed the second sentinel, last==Close is satisfied by the stale one -> returns [] (passes, vacuously, without the ordering guarantee). If the writer thread pushed the second sentinel first, the log is [Close, Close] -> returns [Close] -> the assertion fails. The outcome depends only on who wins: the test thread (continuing after try_send) or the woken writer thread. Under load / few cores (Windows boosts the woken thread) the writer wins more often."

- timestamp: 2026-12-02T17:10:14.406Z
  checked: "Stress loop of the built test executable (target/debug/deps/sucrose-17422e55813c9436.exe <test> --exact --test-threads=1), outputs in target/flaky-loop/"
  found: "Idle machine (16 logical CPUs): 1 failure in 200 runs (run 45, same panic at service.rs:11270:9). Under CPU load (pwsh ForEach-Object -Parallel, 16 busy threads, 60 s, self-terminating): 4 failures in 300 runs."
  implication: "Reproduced on demand locally (about 0.5% idle, about 1.3% under load); the failure needs no CI runner. Rate is low enough that a 300-run loop is the baseline for the after-fix proof."

- timestamp: 2026-12-02T17:11:32.555Z
  checked: "Temporary instrumentation: the second check became let after = sent_to(..); assert!(after.is_empty(), \"{after:?}\"); 300 runs under the same 16-thread load"
  found: "5 failures in 300; every one printed 'second sent_to returned [Close]' (5/5). No other message ever appeared."
  implication: "What the failing check sees is the first call's own sentinel, not a message the product sent. Matches H1's prediction exactly; a product race would show Assign/LoadSource/Close-from-restart_with or similar, with more than one entry."

- timestamp: 2026-12-02T17:12:05.196Z
  checked: "Widened race window (temporary: thread::sleep(50 ms) in sent_to right after the sentinel is queued, so the writer thread always pushes the new sentinel before the first read), then the test 20x and the whole service::tests module once"
  found: "The test failed 20/20, each with 'second sent_to returned [Close]'. In the whole service::tests module (225 tests) only this test failed; 224 passed, so no other sent_to caller depends on the stale sentinel (each calls sent_to once per slot)."
  implication: "H1 confirmed as the mechanism: the result of the second check is decided only by the order in which the test thread and the recording writer thread reach the slot's log after the second sentinel is queued. Instrumentation removed (file restored byte for byte, git diff empty, 0 CR bytes)."

- timestamp: 2026-12-02T17:12:56.506Z
  checked: "Other users of the slot logs: was_told_to_close (service.rs:8843) and direct logs[&slot] reads (8755, 9924, 11131)"
  found: "None of them reads a slot after sent_to was called on the same slot; the tests that look for a product Close already avoid sent_to because it would take that Close for its sentinel."
  implication: "Taking the sentinel out of the log changes the outcome only for a second sent_to on the same slot, which only the failing test does."

- timestamp: 2026-12-02T17:17:24.572Z
  checked: "Fix applied (sent_to pops its sentinel under the log lock; doc comment says so) plus guard test service::tests::sent_to_leaves_no_sentinel_behind_so_a_second_check_of_a_slot_sees_only_what_was_sent; rebuilt and looped"
  found: "Target test: 300/300 under the same 16-thread load (was 4-5 failures per 300), 200/200 idle. Forced writer-first order (temporary 50 ms pause, removed after): 20/20 pass (was 0/20), whole service::tests 226 passed with the pause. Guard test passes."
  implication: "The outcome no longer depends on thread order."

- timestamp: 2026-12-02T17:17:24.572Z
  checked: "Revert-and-reconfirm: old sent_to body put back with the guard test kept, rebuilt; then the fix reapplied"
  found: "Reverted: guard test fails deterministically ('the sentinel was taken out of the log', service.rs:8157); target test 3 failures in 300 under load. Reapplied: guard passes, target test 300/300 under load. service.rs back to the fixed text, 0 CR bytes (w/lf before and after)."
  implication: "This change is what removes the failure; the guard test kills the revert mutant deterministically (no timing needed)."

- timestamp: 2026-12-02T17:21:15.724Z
  checked: "Gates: cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace --no-fail-fast (target/flaky-loop/workspace-tests.txt); Linux pair in Docker (rust:latest, 1.99.0, checkout :ro, named volumes): cargo clippy -p sucrose --all-targets --locked -- -D warnings and cargo test -p sucrose --bin sucrose -- service::tests (target/linux-check/sent-to.log)"
  found: "fmt: no change beyond the edit (service.rs stays LF, 0 CR bytes). clippy: exit 0. Workspace tests: 2625 passed, 2 failed: apps/sucrose/tests/portal.rs a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once and switching_web_themes_on_webview2_closes_each_renderer_cleanly (the known load-sensitive WebView2 exit-bound tests); rerun alone: 2 passed. Linux: clippy clean, service::tests 226 passed (both the failing test and the guard test ok)."
  implication: "No neighbour broke; the two portal failures are the known load-sensitive pair and unrelated to a test-only helper in service.rs."

- timestamp: 2026-12-02T17:25:27.600Z
  checked: "Maintainer verdict and pre-commit rerun: working-tree diff (git diff --stat), then cargo test -p sucrose --bin sucrose sent_to and cargo test -p sucrose --bin sucrose a_restart_of_another_engine_closes_nothing_and_one_during_a_library_move_is_refused (output in target/debug-session-rerun.txt)"
  found: "Maintainer confirmed the fix (2026-12-02 ~17:23Z). Diff still only apps/sucrose/src/service.rs, 26+/4-, LF (i/lf w/lf, 0 CR bytes). Guard test: 1 passed; target test: 1 passed. Committed as b8c3cfe9 (only service.rs staged); after the commit service.rs is still i/lf w/lf and git status is clean."
  implication: "Fix is in history; session archived."

## Resolution

root_cause: "Test harness, not product: sent_to (apps/sucrose/src/service.rs, mod tests) queues ToRenderer::Close as a sentinel and returns what precedes the log's last Close, but never took that sentinel out of the slot's recorded log. The failing test is the only caller that checks the same slot twice. On its second check the log already ends with the first sentinel, so the result depends on which thread reaches the log first after the second sentinel is queued: the test thread (stale sentinel matched -> [] -> pass, vacuously) or the recording writer thread (log [Close, Close] -> returns [Close] -> assertion fails). The refused MpvPlayerLive restart sends nothing (returns Err at the legacy_root check). Load and few cores make the writer win more often, hence the windows-latest runner."
fix: "sent_to now pops its sentinel from the log under the lock when it finds it (doc comment says why), so a later call for the same slot waits for its own sentinel; the failing test's second check again means 'nothing was sent so far' and stays strict. Guard test service::tests::sent_to_leaves_no_sentinel_behind_so_a_second_check_of_a_slot_sees_only_what_was_sent (no sentinel left after a call; a second call returns exactly the message sent in between). No product code changed, no sleep, no retry, no ignore."
oracle_type: "specified (the guard asserts sent_to's documented contract: the sentinel is left out of the result and the log; the result is exactly what the service queued). Boundary neighbours: zero messages (first call) and one message between two calls (second call)."
verification:
  target_test: { result: pass, detail: "300/300 under 16-thread CPU load (before: 4/300 and 5/300 failed), 200/200 idle (before: 1/200 failed); forced writer-first order (temporary 50 ms pause after queuing the sentinel): 20/20 pass (before: 0/20)" }
  mutation_check: { result: pass, reason_if_skipped: "Stryker does not apply to Rust; a manual mutant was used", mutant_killed: "reverting the pop (old body) fails the guard test deterministically: 'the sentinel was taken out of the log'" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: n/a, detail: "the diff adds the pop and a test; the clone-and-slice read is replaced, nothing is skipped or weakened; the failing assertion is unchanged" }
  adjacent_tests: { result: pass, suites_run: ["sucrose service::tests (226, Windows; also with the forced order)", "cargo test --workspace --no-fail-fast: 2625 passed, 2 failed = known load-sensitive portal.rs WebView2 exit-bound tests, 2/2 pass alone", "Linux Docker: clippy -p sucrose --all-targets -D warnings clean, service::tests 226 passed"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, detail: "reverted: guard test fails, target test 3/300 fail under load; reapplied: guard ok, 300/300 under load" }
  guardrail_verdict: accepted
  pre_commit_rerun: { result: pass, detail: "guard test 1 passed, target test 1 passed (target/debug-session-rerun.txt)" }
  maintainer_verdict: "confirmed fixed, 2026-12-02 ~17:23Z"
  commits: [b8c3cfe9 (sent_to pops its sentinel; guard test)]
files_changed: ["apps/sucrose/src/service.rs (tests module only: sent_to, new guard test)"]
why_not_caught: "review/test: sent_to's passing case on a second same-slot call was vacuous (it stopped at the stale sentinel), so the test was green whenever the test thread won the race; no gate exercised a second sent_to on one slot until this test (6947e46a), and no harness test pinned sent_to's own contract"
recurrence_guard: "apps/sucrose/src/service.rs service::tests::sent_to_leaves_no_sentinel_behind_so_a_second_check_of_a_slot_sees_only_what_was_sent (deterministic, kills the revert); KB pattern: a sentinel pushed through a recorded queue must be consumed when found, or a later wait stops at the stale one and the result depends on thread order"

## Prevention (blameless)

5-Whys, branched:
- code (test harness): why did the second check fail? sent_to left its Close sentinel in the recorded log, so a second call on the same slot could match the stale sentinel or return it as a 'sent' message, depending on which thread reached the log first. Why was the sentinel left there? sent_to was written for one check per slot (every caller until 6947e46a), where a leftover sentinel is harmless; its doc comment said the Close is left out of the result but said nothing about the log.
- code (test): why did the test look green most of the time? When the test thread won, the second check stopped at the first sentinel and returned [] without waiting for the second one, so the pass was vacuous (it no longer proved ordering), which made the failure look like a load-only flake rather than a harness defect.
- environment: why mostly windows-latest? The race window is the gap between try_send and the test thread's first lock; a loaded or few-core machine (and Windows' boost of a woken thread) lets the writer thread win more often. Reproduced locally at about 0.5% idle and 1.3% under CPU load.
- process: why was it tolerated? It was recorded as 'known timing-dependent' after a single local failure in phase 04 and a passing rerun; nobody instrumented the failing check's content until this session, which showed it was always the sentinel itself.

Why not caught: review/test: no gate pinned sent_to's own contract, and the first test to check one slot twice (6947e46a) passed vacuously whenever the test thread won the race; the one local failure was rerun instead of instrumented.

Recurrence guard:
- apps/sucrose/src/service.rs service::tests::sent_to_leaves_no_sentinel_behind_so_a_second_check_of_a_slot_sees_only_what_was_sent (deterministic; fails on the old sent_to body with 'the sentinel was taken out of the log').
- sent_to's doc comment now states that the sentinel is taken out of the log so a later call waits for its own.
- KB pattern: a sentinel pushed through a recorded queue must be consumed when it is found; otherwise a later wait stops at the stale sentinel (vacuous pass) or returns it as data (failure), decided by thread order. When a 'timing' flake fails, print what the failing check saw before calling it load-sensitive.

## Orchestrator notes (environment)

- Maintainer machine: Windows 11; tests run from WSL (cargo is the Windows toolchain behind a wrapper). Write cargo test output to a file under target/ and parse it.
- apps/sucrose/src/service.rs is very large (11k+ lines) and likely CRLF in the working copy: check git ls-files --eol and preserve line endings.
- Do not paper over a real product race: if the refused restart can really send something to a renderer (a product bug), fix the product; if only the test harness is racy, fix the harness. No sleeps-as-fixes, no #[ignore], no CI-only flags.
- .planning/debug is gitignored by [Dd]ebug/: commit the session file with git add -f. Do not push.
