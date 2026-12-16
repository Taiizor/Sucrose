---
status: resolved
trigger: "system_backup_reset_and_restore_round_trip CI'da Busy veriyor (system_ops worker report-before-decrement)"
created: 2026-12-16T02:04:01.103Z
updated: 2026-12-16T02:59:14.871Z
---

## Current Focus

bug_class: Concurrency (order violation)
status_note: "resolved: fixes 8475c9d6 and 00a2cfea pushed (77d27e18..02ec9223 develop-rust -> origin); CI run 49704256592 green on every leg; human-verify checkpoint answered with the CI result"
hypothesis: CONFIRMED (see Evidence: temporary RED tests failed 3 of 3 in 6 of 6 runs on the old order; the reset gap test was RED with the old None; CI green on both fixes)
next_action: "none - resolved; session archived to .planning/debug/resolved/"
open_items:
  - "Search posts have no answer: their hold ends when the post ends (unchanged semantics)."

## Symptoms

expected: After a system job's answer reaches the Portal, the next Restore, Reset or Clear request is not answered Busy (SVC-08 Busy means another job still runs or waits). apps/sucrose/tests/portal.rs system_backup_reset_and_restore_round_trip passes every time.
actual: On CI the test fails at apps/sucrose/tests/portal.rs:6476: the RestoreSettings(ClassicFolder("Setting")) request sent right after the refused RestoreSettings(Zip(missing.zip)) answer gets Failed(Busy) instead of Failed(Other).
errors: "thread 'system_backup_reset_and_restore_round_trip' panicked at apps\\sucrose\\tests\\portal.rs:6476:5: assertion `left == right` failed / left: Failed(Busy) / right: Failed(Other)"
reproduction: CI only, intermittent. Run 49685164846 (2b4f95a2, job 153044478127, check (windows-11-arm, aarch64)) and run 49691574244 (b6aac288, job 153066348638, check (windows-latest, i686)); one Windows leg each, the other legs green. Full job logs via gh api repos/Taiizor/Sucrose/actions/jobs/<job-id>/logs.
started: First seen on 2026-12-16 (runs for 2b4f95a2 and b6aac288); the runs before were green. The code is from 05-67/05-68 (commits 869a099c, 8bd1b12e), so the race is pre-existing and only became visible on these runs.

## Eliminated

## Evidence

- timestamp: 2026-12-16T02:04:01.103Z
  checked: CI job logs 153044478127 and 153066348638 (fetched by the orchestrator)
  found: both fail only system_backup_reset_and_restore_round_trip in the sucrose portal test binary (57 passed, 1 failed, 44 ignored), same assertion at portal.rs:6476, left Failed(Busy), right Failed(Other)
  implication: one deterministic assertion point with a timing-dependent outcome; consistent with a race between the answer and the busy counter

- timestamp: 2026-12-16T02:04:01.103Z
  checked: apps/sucrose/src/system_ops.rs run() (lines 542-577) and the service loop's RestoreSettings/ResetSettings arms (service.rs:3741-3760)
  found: run() calls report(answer) and only afterwards takes the lock again to lower working; the service loop answers Busy when system.busy() (working > 0) before it even builds the restore job (the ClassicFolder("Setting") job would be refused as Other by submit)
  implication: the window between report and decrement is exactly the window in which the test's next request sees Busy

- timestamp: 2026-12-16T02:04:01.103Z
  checked: sibling workers apps/sucrose/src/theme_ops.rs run() (working = false at :603, after the job's reports) and apps/sucrose/src/store_ops.rs run() (working = false at :780, after report(PortalEvent::StoreCard ...))
  found: the same order (answer first, busy flag cleared afterwards); clean::gate / clear_busy (service.rs:1201) reads both flags for Clear Cache
  implication: candidates for the same class of bug; the maintainer asked to examine all three in this session

- timestamp: 2026-12-16T02:11:10.214Z
  checked: how each worker's answer reaches the Portal (service.rs:2770-2795 report closures; loop arms Event::Store :4090-4116, Event::System :4117-4153, Event::Theme :4328-4356)
  found: all three workers send every answer through notifier -> Event::{System,Theme,Store} -> the main loop, which calls portals.send; no worker writes to the Portal itself
  implication: the answer is delivered on the loop; the loop is single-threaded, so a busy state that ends when the loop has handled the answer cannot be seen by any later Portal request

- timestamp: 2026-12-16T02:11:10.214Z
  checked: what the loop does with a final answer besides forwarding it
  found: system Restore(Ok) is applied on the loop (service.rs:4151-4260) and a Clear Cache / Clear Library answer runs end_clear, which restarts the wallpapers before the answer goes out (:4121-4141, :1000-1031); theme CreateProgress(Done) runs create_auto_start -> handle_use (:4331-4342, :8431); store StoreInstall Done runs store_auto_start -> handle_use (:4091-4101, :8388)
  implication: a worker that cleared its busy state before sending the answer would let a request already waiting in the loop's channel ahead of that answer start a second job while the first one's result is still unapplied (design point b); clearing in the worker before the send is not enough

- timestamp: 2026-12-16T02:11:10.214Z
  checked: theme_ops.rs run() and busy(); store_ops.rs run(), start_install, InstallMark and busy()
  found: theme busy() = working || queue (:449-452), working = false after the job's reports (:603); publishing = None (:585) and running_create = None (:600) also after the last report. store busy() ORs working, the lists and installing (:499-510); working = false after the reports (:780); an install's card leaves installing only when InstallMark drops at the install thread's end, after run_install's final report (:813-815, :871). store Report already clears reporting before its last answer (:744-746, "the next report is accepted before the dialog hears how this one ended")
  implication: theme and store have the same order (answer first, busy state cleared afterwards); the store's reporting flag shows the intended order already used once in the code base

- timestamp: 2026-12-16T02:11:10.214Z
  checked: ResetSettings (service.rs:3754-3759)
  found: a reset is not a worker job: the loop sends Event::System(SystemReport::Reset) to itself and system.busy() stays false while that event waits in the channel
  implication: a Restore, Reset or Clear handled between the Reset request and its own event is not answered Busy though the reset is still unapplied; same design point (b), pre-existing, not the CI failure

- timestamp: 2026-12-16T02:14:52.611Z
  checked: temporary RED unit tests red_busy_system / red_busy_theme / red_busy_store (cargo test -p sucrose --bin sucrose red_busy, 6 runs), whose report closure plays the service loop and reads the worker's busy() the moment it gets the job's last answer (SystemReport::Answer, ThemeDeleted, StorePreview)
  found: 3 failed on every run, each with left [true] right [false]: busy() is true while the answer is already with the loop (the worker thread is still inside report(), its clearing step has not run). The tests were removed again (git checkout of the three files)
  implication: hypothesis confirmed for all three workers, deterministically: any Portal request the loop handles after forwarding that answer and before the worker thread runs its clearing step is refused Busy (system: Restore/Reset at service.rs:3744/3755 and the clears; theme/store: the clears through clear_busy). This is exactly the CI failure for the system worker (refused restore answer, then the next restore answered Busy)

- timestamp: 2026-12-16T02:26:50.314Z
  checked: fix applied (apps/sucrose/src/busy.rs new; system_ops.rs, theme_ops.rs, store_ops.rs, service.rs, main.rs) and the new tests, cargo test -p sucrose --bin sucrose -- system_ops:: theme_ops:: store_ops:: busy::
  found: 114 passed, 0 failed; the 8 new tests pass (busy: 1, system: 2, theme: 3, store: 2); cargo clippy -p sucrose --all-targets -D warnings clean
  implication: the hold-carrying design compiles and the existing worker tests stay green

- timestamp: 2026-12-16T02:26:50.314Z
  checked: mutation runs at the fix sites (guardrail signal "bug returns on revert"): A = old order restored (answer sent with no hold, busy state cleared after report) in system run(), theme Delete and store Preview; B = theme publishing cleared after the end is sent; C = system hold dropped in the worker before the answer (the clear-before-report design)
  found: A killed 6 of 6 busy tests (system 2, theme 2, store 2); B killed theme_ops_a_publish_is_taken_again_once_its_end_is_sent; C killed both system tests (a_job_is_busy_until_the_main_loop_has_handled_its_answer fails: busy false after the worker ended with the answer unhandled). Files restored byte for byte afterwards
  implication: the tests pin both sides of the chosen end point: (a) not Busy once the answer is handled, (b) still Busy until then; a worker-side clear in either order is caught

- timestamp: 2026-12-16T02:26:50.314Z
  checked: store_ops test store_ops_install_a_failed_install_can_be_asked_for_again (old code)
  found: it clicks the same card again right after the first Failed answer; in the old code the card left installing only when InstallMark dropped after that answer, so the second click could be ignored as "already queued" (same race, latent flake). The fix drops the mark before the last answer
  implication: one more symptom of the same order, now covered by the store test's no_install check

- timestamp: 2026-12-16T02:31:54.687Z
  checked: gates after the fix: cargo fmt --all -- --check; cargo clippy --workspace --all-targets -j 4 -- -D warnings; cargo test --workspace -j 4 --no-fail-fast; 10 x cargo test -p sucrose --test portal system_backup_reset_and_restore_round_trip; 10 x the system_ops/theme_ops/store_ops/busy unit tests
  found: fmt clean; clippy clean; workspace 96 test binaries, 4232 passed, 0 failed, 141 ignored (system_backup_reset_and_restore_round_trip ok); portal round trip 10 of 10 ok; worker modules 114 passed 10 of 10 runs
  implication: no regression; the CI-only race cannot be forced on this machine through the portal test, the deterministic unit tests carry the proof and CI on the pushed commit is the remaining check

- timestamp: 2026-12-16T02:31:54.687Z
  checked: docs (FEATURES.md SVC-08 rows at :161 and :213, ARCHITECTURE.md, DECISIONS.md)
  found: they say Busy "during a library move or while another system job runs" and a clear is Busy "while the store worker, the theme worker, the library maintenance, another system job or a library move holds work"; nothing describes when a job stops counting
  implication: a pure race fix; no doc change needed

- timestamp: 2026-12-16T02:31:54.687Z
  checked: commit
  found: 8475c9d6 fix(debug): end a worker's Busy where the service delivers the job's last answer (6 files: busy.rs new, main.rs, service.rs, system_ops.rs, theme_ops.rs, store_ops.rs); not pushed (the orchestrator pushes and watches CI)
  implication: ready for the CI run on all legs

- timestamp: 2026-12-16T02:43:12.091Z
  checked: scope item 2 (maintainer decision 2026-12-16, "Şimdi düzelt"): ResetSettings arm (service.rs, notifier.send(Event::System(SystemReport::Reset, None))), SystemWorker::busy() (system_ops.rs), the System arm's drop(hold) at its end, docs/FEATURES.md SVC-08 row
  found: the self-sent reset carried no hold, so busy() (read by the Restore and Reset gates and clear_busy) was false while the reset waited in the loop's channel; the arm end drops whatever hold the System event carries after the reset is applied and Settings/Done went out; FEATURES.md already says Failed(Busy) "while another system job runs" and a clear is Busy while "another system job" holds work
  implication: one missing hold; carrying Some(system.hold()) with the reset makes it count exactly like a restore job, and the documented SVC-08 meaning already covers it (no doc change)

- timestamp: 2026-12-16T02:43:12.091Z
  checked: fix (SystemWorker::hold() in system_ops.rs; reset_event(&system) in service.rs builds Event::System(SystemReport::Reset, Some(system.hold())), used by the ResetSettings arm) and the new test service::tests::a_reset_keeps_the_system_worker_busy_until_the_main_loop_has_handled_it (no thread, no sleep: busy() false before, true while the event lives, false after it is dropped)
  found: RED first with reset_event returning the old None: the test failed at "a reset the loop has not applied yet holds the system worker" (busy false); GREEN with the hold. Release-side mutation (reset hold leaked: mem::forget(system.hold()) with None): portal system_backup_reset_and_restore_round_trip failed (the zip Restore after the Reset got no Settings/answer of its own action within 15 s, portal.rs:6360 whole_settings_answer), file restored byte for byte, test green again
  implication: the unit test pins the busy side at the fix site, the portal round trip pins the release side (a reset that never stops counting fails it deterministically)

- timestamp: 2026-12-16T02:43:12.091Z
  checked: gates after the Reset fix: cargo fmt --all -- --check; cargo clippy --workspace --all-targets -j 4 -- -D warnings; cargo test --workspace -j 4 --no-fail-fast (output in the scratchpad ws-test.txt); 5 x portal system_backup_reset_and_restore_round_trip + a_restore_or_a_reset_keeps_the_library_of_the_data_folder; 5 x the new test with system_ops::
  found: fmt clean; clippy clean; workspace 96 test binaries, 4233 passed, 0 failed, 141 ignored (one more than at 8475c9d6: the new test); portal 2 of 2 passed 5 of 5 runs; unit 10 passed 5 of 5 runs
  implication: no regression; the reset gap is closed and the CI run on the pushed commits is the remaining check for both fixes

- timestamp: 2026-12-16T02:43:31.631Z
  checked: commit
  found: 00a2cfea fix(debug): hold the system worker busy until a reset is applied (apps/sucrose/src/service.rs, apps/sucrose/src/system_ops.rs); not pushed (the orchestrator pushes and watches CI)
  implication: ready for the CI run on all legs together with 8475c9d6

- timestamp: 2026-12-16T02:59:14.871Z
  checked: CI after the push 77d27e18..02ec9223 develop-rust -> origin (commits 8475c9d6, d0986160, 00a2cfea, 02ec9223; the maintainer approved the push before the session), relayed at the human-verify checkpoint
  found: run 49704256592 (Rust workflow, push, head 02ec9223ea29c82365df972e4a340820880ff944) concluded success; every job success: fmt, deny, check (macos-latest, aarch64), check (ubuntu-24.04-arm, aarch64), check (ubuntu-latest, x86_64), check (windows-latest, i686) job 153108851921, check (windows-11-arm, aarch64) job 153108851931, check (windows-latest, x86_64) job 153108852044. The job logs (gh api .../actions/jobs/<id>/logs) of all three Windows legs show "test system_backup_reset_and_restore_round_trip ... ok", "test busy::tests::a_count_is_busy_while_a_hold_lives ... ok" and "test service::tests::a_reset_keeps_the_system_worker_busy_until_the_main_loop_has_handled_it ... ok"; no FAILED or panicked lines
  implication: both fixes pass on every leg, including the two legs where the race showed (windows-11-arm aarch64, windows-latest i686). The race was intermittent, so one green run is supporting evidence only; the deterministic unit tests (RED on the old order, GREEN with the hold, revert mutants killed) are the proof

## Resolution

root_cause: "system_ops::run() hands a job's answer to the service loop (report) before it lowers working, so the loop can forward the answer and take the Portal's next Restore/Reset/Clear while the finished job still counts (service.rs:3744/3755 answer Busy). theme_ops::run() (working cleared after the job's reports) and store_ops (working cleared after the reports; an install's card leaves installing only after its last report) have the same order for the clear gate (clear_busy). Related gap (scope item 2, same design point): ResetSettings sent its self-addressed Event::System(SystemReport::Reset) with no hold, so system.busy() was false while the reset waited in the loop's channel and a Restore, Reset or Clear the loop took in between was not Busy."
fix: "New apps/sucrose/src/busy.rs: BusyCount (an Arc<AtomicUsize>) and BusyHold (an RAII guard that counts one unanswered job). Each worker takes a job's hold in the locked step that queues it (system) or takes it from its list (theme, store) and sends it with the job's LAST answer; the service loop drops it at the end of the Event::System/Theme/Store arm, after the answer went out and a restore was applied, a clear's wallpapers restarted or an Auto Start ran. busy() = holds alive (theme: or a job waits in the queue; store: or a request waits in a list). Report closures take (event, Option<BusyHold>); intermediate answers carry None. Job functions with several answers return their last one (theme import_files, create_files, publish; store run_install) so run() can attach the hold. Same-order fixes for the per-job flags: theme publishing and running_create, and the store install's InstallMark, are cleared before the last answer (store reporting already was). Reset (scope item 2, maintainer decision 2026-12-16): the ResetSettings arm sends reset_event(&system) = Event::System(SystemReport::Reset, Some(system.hold())) through the new SystemWorker::hold(), so a reset counts as a system job from the request until the System arm has applied it and dropped the hold; a Restore, Reset or Clear handled in between is answered Busy (the accepted SVC-08 meaning)."
verification:
  guardrail_verdict: accepted
  oracle_type: specified (SVC-08 in docs/FEATURES.md: Busy only while another job runs or waits; a job whose answer the Portal has cannot be the one that runs or waits) plus derived (the loop applies results after the answer, so a request ahead of the answer must stay Busy)
  signals:
    - reproduction_before: "temporary RED tests red_busy_system/theme/store on the original code: busy() true at the moment the loop gets the last answer, 3 of 3 failed in 6 of 6 runs"
    - reproduction_after: "new tests a_portal_that_has_the_answer_is_not_told_busy_for_that_job (system, replays the CI sequence), theme_ops_a_portal_that_has_a_jobs_answer_is_not_told_busy_for_it, store_ops_a_portal_that_has_a_jobs_answer_is_not_told_busy_for_it pass 10 of 10 runs"
    - revert_mutation: "old order restored at the fix sites (answer without hold, clear after report): 6 of 6 busy tests fail; worker-side clear before the answer: both system tests fail; publish flag cleared after the end: the publish test fails"
    - regression_suite: "cargo test --workspace -j 4: 4232 passed, 0 failed, 141 ignored; clippy -D warnings and fmt --check clean; portal system_backup_reset_and_restore_round_trip 10 of 10"
    - boundary_neighbors: "intermediate answers (first card of a batch, import rows, create stages, report Checking/Sending) stay Busy; the last answer ends it; an unhandled last answer stays Busy after the worker thread ended (system, theme, store tests); a sizes answer carries no hold; stop() refusals carry the dropped job's hold"
    - reset_gap: "new test service::tests::a_reset_keeps_the_system_worker_busy_until_the_main_loop_has_handled_it: RED with the old None (busy false while the reset waits), GREEN with the hold; leaked-hold mutant fails portal system_backup_reset_and_restore_round_trip; workspace 4233 passed, 0 failed, 141 ignored; fmt and clippy clean"
    - diff_shape: "not deletion-only; the size comes from the report signature change (event, Option<BusyHold>) rippling through the three workers and their tests"
    - ci_run: "run 49704256592 (Rust workflow, push, head 02ec9223): conclusion success, all 8 jobs green (fmt, deny, check macos-latest aarch64, ubuntu-24.04-arm aarch64, ubuntu-latest x86_64, windows-latest i686, windows-11-arm aarch64, windows-latest x86_64); on the three Windows legs system_backup_reset_and_restore_round_trip, busy::tests::a_count_is_busy_while_a_hold_lives and service::tests::a_reset_keeps_the_system_worker_busy_until_the_main_loop_has_handled_it are ok, no FAILED or panicked lines. One green run of an intermittent race is supporting evidence; the deterministic unit tests are the proof"
    - human_verify: "maintainer checkpoint answered with the green CI run (pushed 77d27e18..02ec9223)"
files_changed: [apps/sucrose/src/busy.rs, apps/sucrose/src/main.rs, apps/sucrose/src/system_ops.rs, apps/sucrose/src/theme_ops.rs, apps/sucrose/src/store_ops.rs, apps/sucrose/src/service.rs]
commits: [8475c9d6, 00a2cfea]
pushed: "77d27e18..02ec9223 develop-rust -> origin (8475c9d6, d0986160, 00a2cfea, 02ec9223)"
prevention:
  why_chain:
    - "code (worker order): CI red at portal.rs:6476 <- the loop answered the next Restore Busy <- system.busy() still counted the finished job <- system_ops::run() sent the job's answer to the loop before lowering working <- the busy state lived in the worker and ended on the worker thread's schedule, not where the loop delivers the answer; nothing tied the end of Busy to the answer"
    - "code (loop-originated job): a Restore, Reset or Clear right after a Reset was not Busy <- the self-sent Event::System(SystemReport::Reset) carried nothing that counted <- only worker jobs could count as busy"
    - "environment (trigger only): only CI showed it <- the window is one thread switch between report() and the decrement <- loaded Windows ARM and i686 runners deschedule the worker there; the desktop passed the portal round trip 10 of 10"
  why_not_caught: "test/review: no unit test read busy() at the moment the loop gets a job's last answer; the portal round trip (05-67/05-68, 869a099c, 8bd1b12e) only fails when a runner deschedules the worker inside the window, first on 2026-12-16; review missed the order although store_ops Report already cleared its flag before its last answer"
  recurrence_guard: "apps/sucrose/src/busy.rs busy::tests::a_count_is_busy_while_a_hold_lives; apps/sucrose/src/system_ops.rs a_portal_that_has_the_answer_is_not_told_busy_for_that_job (replays the CI sequence), a_job_is_busy_until_the_main_loop_has_handled_its_answer; apps/sucrose/src/theme_ops.rs theme_ops_a_portal_that_has_a_jobs_answer_is_not_told_busy_for_it, theme_ops_a_job_is_busy_until_the_service_has_handled_its_last_answer, theme_ops_a_publish_is_taken_again_once_its_end_is_sent; apps/sucrose/src/store_ops.rs store_ops_a_portal_that_has_a_jobs_answer_is_not_told_busy_for_it, store_ops_a_job_is_busy_until_the_service_has_handled_its_last_answer, store_ops_install_a_failed_install_can_be_asked_for_again; apps/sucrose/src/service.rs service::tests::a_reset_keeps_the_system_worker_busy_until_the_main_loop_has_handled_it; type: BusyHold (RAII) travels with the last answer, so the end of Busy is where the loop drops it; KB pattern in knowledge-base.md"
