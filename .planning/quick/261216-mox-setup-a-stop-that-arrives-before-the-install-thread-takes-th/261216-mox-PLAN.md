---
phase: quick-261216-mox
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - apps/sucrose-setup/src/ui/mod.rs
  - apps/sucrose-setup/src/install.rs
  - apps/sucrose-setup/tests/install.rs
  - docs/FEATURES.md
autonomous: true
requirements: [SVC-04]  # Complete since Phase 5 Round E; this closes the 05-102 open finding of the setup's --update end rule, the status does not change
requirements-completed: []

must_haves:
  truths:
    - "In an --update run of the setup window, a Stop Setup or close mark that comes before the install thread has decided Setup.lock, while another setup holds that lock, starts no Sucrose: after_window waits until the install ends with AlreadyRunning (UpdateEnd::OtherSetup) and returns 1 with host.started 0 (test a_stop_before_the_lock_starts_nothing_beside_another_setup, red at HEAD with started 1, green after the fix)"
    - "Every other early end keeps the 05-102 rule: a stopped install that takes the lock, and every before-the-swap failure that comes before the lock, starts the intact Sucrose once when no process runs from App\\ and leaves a running one alone; a stop before the Closing stage still parks the install thread before anything is closed; a window that never began an install (default tracker) is decided at once"
    - "A launched install that never enters a stage and never ends (its thread never ran) is decided before the swap after QUIET_WAIT with the existing WARN, never after the swap"
    - "SetupWindow::begin_install marks its tracker launched before it stores the tracker in the slot and before it hands the install thread to the runner, so a stop can never see an unlaunched tracker for an install that was begun"
    - "A setup that finds Setup.lock held reports no stage (tests/install.rs a_second_setup_on_the_same_root_ends_at_once), and the next setup that finds it free reports Unpacking first, so a first stage means this setup holds the lock; a comment at the lock_root call in run_install says the window relies on it"
    - "The Installer and uninstaller row of docs/FEATURES.md says that a stop before the install holds the setup lock waits for it (at most 20 s) and starts nothing beside another setup (quick 261216-mox); docs/DECISIONS.md is unchanged (the D-066 amendment already says nothing starts beside another setup)"
    - "cargo fmt --all --check, cargo clippy --workspace --all-targets -- -D warnings and cargo test -p sucrose-setup --no-fail-fast pass with output in target/vlog/; the new tests pass 20 runs in a row; no installer, sucrose.exe or sucrose-setup.exe is started; nothing is pushed"
  artifacts:
    - path: apps/sucrose-setup/src/ui/mod.rs
      provides: "RunTracker::launch and RunTracker::launched, the launched field of TrackerState, the wait_quiet rule for a launched install with no stage, begin_install's launch call, FakeHost::before_lock and the three new tests"
      contains: "fn a_stop_before_the_lock_starts_nothing_beside_another_setup"
    - path: apps/sucrose-setup/src/install.rs
      provides: "the comment at the lock_root call: no stage before the lock is held"
      contains: "quick 261216-mox"
    - path: apps/sucrose-setup/tests/install.rs
      provides: "the held-lock test records the stages and asserts none was reported"
      contains: "reports no stage"
    - path: docs/FEATURES.md
      provides: "the Installer and uninstaller row sentence on a stop before the setup lock"
      contains: "quick 261216-mox"
  key_links:
    - from: apps/sucrose-setup/src/ui/mod.rs
      to: apps/sucrose-setup/src/install.rs
      via: "RunTracker::wait_quiet reads a first stage as this setup holding Setup.lock; run_install calls lock_root before install_locked, whose first progress call is Stage::Unpacking, and returns InstallError::AlreadyRunning without any stage when another setup holds the lock"
    - from: apps/sucrose-setup/src/main.rs
      to: apps/sucrose-setup/src/ui/mod.rs
      via: "main passes run_window's WindowEnd::Closed(tracker) to after_window, which for --update calls finish_update(host, tracker.wait_quiet(QUIET_WAIT)); UpdateEnd::OtherSetup starts nothing"
    - from: apps/sucrose-setup/src/ui/mod.rs
      to: apps/sucrose-setup/src/ui/mod.rs
      via: "SetupWindow::begin_install calls tracker.launch() before (self.actions.spawn)(...) runs run_install_thread, which calls tracker.enter for each stage and tracker.finish(UpdateEnd::of(&result)) at the end"
---

<objective>
Close the open finding of 05-102 (05-102-SUMMARY "Open findings", first item; STATE.md "Gap-round leftovers"): in an --update run of the setup window, a Stop Setup or close mark that arrives before the install thread has decided the single-instance lock (Setup.lock) is treated as "before the swap" at once, so the setup starts App\sucrose.exe when none runs from App\ even when another setup (or the uninstaller, which takes the same lock) holds the lock and owns the install. After this plan the setup waits for the install to decide the lock: it enters its first stage (the lock is this setup's, the 05-102 before-the-swap rule applies as today) or ends (AlreadyRunning: OtherSetup, nothing is started; any other early error: the 05-102 rule). Every other early end keeps its rule.

Purpose: the D-066 amendment of 05-102 (maintainer decision 2026-12-15, 'Eski sıra + kurtarma') says nothing is started beside another setup. The gap is wider than the 05-102 note's "milliseconds": before it takes the lock the real host opens and verifies its whole package (open_payload hashes the payload with SHA-256, about a second for the 350 MB package), so a stop in the first second of an --update window can start the old Sucrose while another setup is closing or swapping App\.

Output: the tracker change and its tests in apps/sucrose-setup/src/ui/mod.rs, a guard assertion in apps/sucrose-setup/tests/install.rs, one comment in apps/sucrose-setup/src/install.rs, one sentence in docs/FEATURES.md; logs under target/vlog/ (gitignored); commits on the current branch, no push. STATE.md is left to the quick workflow's own docs commit.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.claude/rules/rust.md
@.claude/rules/docs.md
@.planning/phases/05-m4-product-features/05-102-SUMMARY.md
@apps/sucrose-setup/src/ui/mod.rs
@apps/sucrose-setup/src/install.rs
@apps/sucrose-setup/src/main.rs

Executor environment (from the batch coordinator):
- cargo is the Windows toolchain behind a WSL wrapper and builds Windows binaries; run every cargo command from the repository root. Run cargo test with -j 4 (os error 1455 is the Windows commit limit) and write test output to a file under target/vlog/, then read the file; do not re-run a long command to see its output.
- Before the SUMMARY: cargo fmt --all and cargo clippy --workspace --all-targets -- -D warnings. The change adds no cfg arm (the crate holds no OS cfg, lib.rs says so), so Linux and macOS compile the same code; CI runs clippy there after the maintainer pushes.
- Text files are LF (D-051); no /mnt paths in committed files. Commit by pathspec only (never add -A or commit -a: the batch shares the working tree); never push.
- Safety on the maintainer's machine: tests use FakeHost and temp roots only. No installer, sucrose.exe or sucrose-setup.exe is started; no screen capture, no synthesized input, no focus changes; no UAC, no registry, task or shortcut writes; %APPDATA%\Sucrose, the library and the C# install are not touched. Remote git only as GIT_TERMINAL_PROMPT=0 git -c credential.helper= (not needed here).

Planning-time facts (HEAD 269d1689; the line numbers guide, the names decide):
- ui/mod.rs: TrackerState (fields stage, parked, end) and RunTracker (enter, park, finish, parked_at, wait_quiet) around lines 440-516. wait_quiet's quiet rule is end set, or parked set, or stage None or before Closing; after a timeout it returns BeforeSwap for Closing and AfterSwap for anything else, which for a stage of None would be AfterSwap (unreachable today because None is quiet).
- QUIET_WAIT (20 s) and its doc comment ("It only matters when the install is inside its Closing stage") near line 435.
- run_install_thread (line ~669) calls tracker.enter for every stage it reports, parks at Closing when the gate is stopped and at the first swap stage when the gate refuses the commit, and calls tracker.finish(UpdateEnd::of(&result)) when host.install returns. UpdateEnd::of maps InstallError::AlreadyRunning to OtherSetup; finish_update starts nothing for OtherSetup and AfterSwap.
- SetupWindow::begin_install (line 789): creates Arc::new(RunTracker::default()), stores a clone in tracker_slot, spawns the listener task, then calls (self.actions.spawn)(job running run_install_thread). run_window reads the slot after the GPUI run and uses unwrap_or_default() when no install began (a damaged package's error page): that default tracker must stay decided at once.
- Actions::system's spawn logs "setup cannot start its install thread" and drops the job when std::thread::Builder::spawn fails.
- install.rs run_install: MissingRequired check, root read and create_dir_all, then lock_root (line 399, try_lock, WouldBlock gives AlreadyRunning with a WARN "setup already running" and no stage), then install_locked, whose first progress call is enter(progress, Stage::Unpacking) (line 466) after recover_leftovers and detect_legacy_entry; Checking and InstallingRuntime come later. RealHost::install opens and verifies the package (payload::open_own, a SHA-256 over the whole payload) before run_install.
- Tests in ui/mod.rs (module tests, line 1089 on): FakeHost (fields stages, outcome, events, started, installs, running, stop_after; install() reports each stage, then returns the outcome), failing(error, running), every_error(), spawn_install(host, gate, tracker) (runs run_install_thread on a std thread), wait_parked, events, recording(inline) Actions (a job runs inline or never), drawn(...) for GPUI windows, and the 05-102 tests a_stop_before_closing_parks_without_closing_sucrose, a_stop_after_closing_brings_sucrose_back, a_closed_error_page_after_a_failed_update_brings_sucrose_back, the_tracker_waits_only_inside_the_closing_stage_or_later. use std::time::{Duration, Instant} sits at line ~1360 inside the module (a use applies to the whole module). ui/uninstall.rs has its own unrelated FakeHost.
- tests/install.rs a_second_setup_on_the_same_root_ends_at_once (line ~756) holds Setup.lock with try_lock and calls the install helper (run_install with a no-op progress); it asserts AlreadyRunning, nothing written, the lock file kept, no process started or stopped, then installs once the lock is dropped.
- docs/FEATURES.md row "Installer and uninstaller" (line 156) contains the sentence end "a stop before the Closing stage closes nothing." exactly once. docs/DECISIONS.md line 468 (the D-066 amendment) already says "nothing is started beside another setup (it owns the install)"; this plan makes the code match it and does not touch DECISIONS.md.
- Name choice (Claude's discretion): launch / launched, because "began" already appears 11 times in ui/mod.rs with other meanings ("the swap began", "never began an install").

Planner contributions: api-coverage, the detector (api-coverage.cjs --json over this plan body, run with bun) returned detected false, so no COVERAGE.md is needed (no external API is integrated; the task changes the setup's own end rule); assumption-delta, not applicable (a quick task has no ROADMAP phase section, and no identity model changes); schema-gate, no ORM schema files, skipped; security, threat_model below at ASVS level 1, block on high. No maintainer checkpoint: the fakes prove the decision, and a real proof would need two real setups on the maintainer's install, which the batch forbids.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Tracer, a stop before the lock beside another setup starts nothing (window, install thread, tracker, end rule), red then green</name>
  <files>apps/sucrose-setup/src/ui/mod.rs</files>
  <read_first>apps/sucrose-setup/src/ui/mod.rs (TrackerState, RunTracker, QUIET_WAIT, after_window, run_install_thread, SetupWindow::with_tracker_slot, begin_install, may_close, run_window; in the tests: FakeHost, failing, spawn_install, recording, drawn, the 05-102 tests), apps/sucrose-setup/src/install.rs lines 380-470 (run_install, lock_root, the first enter call)</read_first>
  <behavior>
    - a_stop_before_the_lock_starts_nothing_beside_another_setup (a GPUI test, the install on a real thread): an --update window (first_page(true, ...) opens on the progress page, so the constructor begins the install) whose fake install works 500 ms before it finds the lock held and then returns InstallError::AlreadyRunning without entering any stage, no process running from App\; the close mark is pressed at once (may_close() is true: it stops setup before the swap); after_window(host, WindowEnd::Closed(the tracker in the slot), true) returns EXIT_FAILED, host.started stays 0 and host.installs is 1. At HEAD the same test fails with started 1 (wait_quiet treats a tracker with no stage as quiet and decides before the swap at once).
  </behavior>
  <action>
RED (test only, commit before the fix):
1. FakeHost gets a public field before_lock of type Duration, doc comment: how long the install works before it holds the setup lock or finds another setup holding it (the real one verifies its package and creates the root first). FakeHost::new sets Duration::ZERO. FakeHost::install sleeps before_lock right after the installs counter is increased and before the stages loop. No existing test changes behaviour (the default is zero).
2. Add the GPUI test a_stop_before_the_lock_starts_nothing_beside_another_setup (attribute gpui_kit::test, argument cx: &mut TestAppContext), modelled on drawn: cx.update(gpui_kit::init); the English language from Language::from_code("EN") and crate::i18n::apply_direction. Host: FakeHost::ok(rust("26.12.1.1")) with stages empty, before_lock 500 ms, running false and outcome Some(Err(InstallError::AlreadyRunning)), wrapped in an Arc. Startup: first_page(true, host). A TrackerSlot::default() kept by the test (add TrackerSlot to the use super list of the test module). Actions: copy does nothing, spawn runs each job on a new std thread (std::thread::spawn of the job, the handle dropped), the way Actions::system does, so the install runs beside the test thread; do not use recording(), whose jobs run inline or never. Open the window with cx.add_window_view and SetupWindow::with_tracker_slot(shared host, startup, Texts::new(language), actions, a clone of the slot, cx); no settle or draw is needed. Assert entity.read_with(window, |setup, _| setup.may_close()) is true (the close mark before the swap stops setup). Take the tracker from the slot (lock with unwrap_or_else(PoisonError::into_inner) or expect with a message: the window began an install). Call after_window(host.as_ref(), WindowEnd::Closed(tracker), true) and assert EXIT_FAILED; assert host.started is 0 with the message: another setup owns the install, nothing is started; assert host.installs is 1.
3. Run it at HEAD code (mkdir -p target/vlog first): cargo test -p sucrose-setup -j 4 --lib -- ui::tests::a_stop_before_the_lock_starts_nothing_beside_another_setup with stdout and stderr to target/vlog/261216-mox-red.log and an appended line test-exit=N. Expected: the test fails at the started assertion (left 1, right 0). If it fails for another reason (a compile error, a panic in the GPUI test context, another assertion), fix the test, not the product code, and run again. If it passes at HEAD, the timing assumption is wrong: stop and report to the coordinator with the log. If the GPUI test context cannot host a real install thread (a panic that names the dispatcher or the executor), fall back: keep the GPUI part to the launch wiring only (Task 2 step 3 covers it with a job that never runs) and write this test on spawn_install with a tracker that the test launches itself in the same order as begin_install; record the deviation in the SUMMARY.
4. Commit only apps/sucrose-setup/src/ui/mod.rs: test(quick-261216-mox): a stop before the setup lock must start nothing beside another setup.

GREEN (the fix):
5. TrackerState gets launched: bool with a doc comment: the window launched an install thread for this tracker; until it enters a stage or ends it has not decided the setup lock.
6. RunTracker gets pub fn launch(&self) (doc: the window is about to hand an install thread to its runner; sets launched and notifies like enter, park and finish) and a #[must_use] pub fn launched(&self) -> bool getter (doc: whether an install thread was launched for this tracker).
7. RunTracker::wait_quiet: a stage of None is quiet only when the tracker was not launched (end set, parked set, a stage before Closing, or no install launched stay quiet as today). After a timeout keep the WARN (add the launched field to it) and return BeforeSwap for a stage of None or Closing, AfterSwap for a swap stage, so a launched install whose thread never ran is decided before the swap (the 05-102 rule for an end before the swap) and never after it. Rewrite the doc comment of wait_quiet to say: finished gives its end; parked, a stage before Closing, or no install launched gives before the swap at once; a launched install that has not entered a stage is waited for, because only its first stage (this setup holds Setup.lock: run_install takes the lock before it reports any stage) or its end (AlreadyRunning: another setup owns the install) tells whether this setup owns the install; a timeout gives the WARN and before the swap for no stage or Closing, after the swap for a swap stage.
8. QUIET_WAIT's doc comment: it matters inside the Closing stage and while a launched install has not decided the lock yet (the real host verifies its package first); before that the gate keeps the thread from touching Sucrose. RunTracker's doc comment: add that the window marks it launched before the install thread runs.
9. SetupWindow::begin_install: right after creating the tracker call tracker.launch(), before the tracker is stored in tracker_slot and before (self.actions.spawn) is called, so the slot never holds an unlaunched tracker of a begun install. If the spawn fails (Actions::system logs the ERROR and drops the job) the launched tracker never changes: wait_quiet then waits QUIET_WAIT once and decides before the swap (accepted, T-261216-mox-02); say so in one sentence of wait_quiet's doc comment.
10. Do not change UpdateEnd::of, finish_update, after_window, run_silent (a silent run has no stop and decides from the install result), StopGate or run_install_thread's parking: every other early end keeps the 05-102 rule. No new log text beyond the WARN field, no user-visible text key.
11. Run the verify command below (green log). Then commit only apps/sucrose-setup/src/ui/mod.rs: fix(quick-261216-mox): a stop before the setup lock waits for it, so nothing starts beside another setup.
  </action>
  <verify>
    <automated>mkdir -p target/vlog && cargo test -p sucrose-setup -j 4 --lib -- ui::tests::a_stop_before_the_lock_starts_nothing_beside_another_setup > target/vlog/261216-mox-green.log 2>&1; echo "test-exit=$?" >> target/vlog/261216-mox-green.log; grep -q '^test-exit=0$' target/vlog/261216-mox-green.log && grep -q 'ui::tests::a_stop_before_the_lock_starts_nothing_beside_another_setup \.\.\. ok' target/vlog/261216-mox-green.log && grep -q 'a_stop_before_the_lock_starts_nothing_beside_another_setup \.\.\. FAILED' target/vlog/261216-mox-red.log && test "$(grep -c 'pub fn launch(&self)' apps/sucrose-setup/src/ui/mod.rs)" -ge 1 && test "$(grep -c 'pub fn launched(&self) -> bool' apps/sucrose-setup/src/ui/mod.rs)" -ge 1 && test "$(grep -c 'pub before_lock: Duration' apps/sucrose-setup/src/ui/mod.rs)" -ge 1 && awk '/fn begin_install\(/ {f=1} f && /tracker\.launch\(\)/ && !l {l=NR} f && /tracker_slot\.lock\(\)/ && !t {t=NR} f && /self\.actions\.spawn/ {s=NR; exit} END {exit !(l && t && s && l < t && l < s)}' apps/sucrose-setup/src/ui/mod.rs</automated>
    Gate baselines measured at planning time (HEAD 269d1689):
    - the new test line "... ok" in the green log [HEAD=absent EXPECT==1 UNPINNED] (the log does not exist at HEAD)
    - the new test line "... FAILED" in the red log [HEAD=absent EXPECT==1 UNPINNED] (written in step 3 against the HEAD product code)
    - grep -c 'pub fn launch(&self)' apps/sucrose-setup/src/ui/mod.rs [HEAD=0 EXPECT>=1 @269d1689]
    - grep -c 'pub fn launched(&self) -> bool' apps/sucrose-setup/src/ui/mod.rs [HEAD=0 EXPECT>=1 @269d1689]
    - grep -c 'pub before_lock: Duration' apps/sucrose-setup/src/ui/mod.rs [HEAD=0 EXPECT>=1 @269d1689]
    - exit status of the awk order check inside begin_install (the launch call before the slot store and before the spawn) [HEAD=1 EXPECT==0 @269d1689 GUARD MUTATION: launch called inside the job, after the spawn, which leaves a window where a stop sees an unlaunched tracker]
  </verify>
  <done>The red log shows the new test failing at HEAD with started 1; after the fix it passes: a stop before the lock beside another setup ends with exit code 1 and starts nothing. RunTracker has launch and launched, wait_quiet waits for a launched install with no stage and decides a timeout with no stage before the swap, begin_install launches the tracker before it stores and spawns it; two commits (test, fix) with only ui/mod.rs.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Expansion, every other early end keeps the 05-102 rule, the lock-first stage order is guarded, the Installer row says it, full gates</name>
  <files>apps/sucrose-setup/src/ui/mod.rs, apps/sucrose-setup/src/install.rs, apps/sucrose-setup/tests/install.rs, docs/FEATURES.md</files>
  <read_first>apps/sucrose-setup/src/ui/mod.rs (the Task 1 result), apps/sucrose-setup/tests/install.rs (a_second_setup_on_the_same_root_ends_at_once and the install helper near line 349), docs/FEATURES.md line 156 (find the sentence end "a stop before the Closing stage closes nothing.")</read_first>
  <behavior>
    - a_stop_before_the_lock_keeps_the_rule_for_every_other_end (thread test, no GPUI): for running in [false, true], with a tracker the test launches (RunTracker::default() then launch(), as begin_install does) and a gate stopped before spawn_install, and before_lock 50 ms: (a) the lock is this setup's: stages Unpacking, Closing, Finishing and no scripted outcome; after_window(..., true) returns EXIT_FAILED and host.started equals usize::from(!running); then wait_parked gives Closing, and the events hold enter:closing but not work:closing (nothing was closed); (b) for every error of every_error() whose end is BeforeSwap, with stages empty: EXIT_FAILED and host.started equals usize::from(!running).
    - a_launched_install_is_waited_for_until_it_decides_the_lock (tracker only): RunTracker::default() is not launched and wait_quiet(5 s) returns BeforeSwap in under 1 s; a launched tracker reports launched() true, and with no stage wait_quiet(50 ms) returns BeforeSwap only after at least 50 ms (it waited, then the timeout rule: nothing was closed); a launched tracker that enters Unpacking returns BeforeSwap from wait_quiet(5 s) in under 1 s; a launched tracker that finishes with OtherSetup returns OtherSetup from wait_quiet(5 s) in under 1 s.
    - the_window_launches_its_install_before_the_thread_runs (GPUI): an --update window built with SetupWindow::with_tracker_slot and recording(false) Actions (the job never runs) leaves a tracker in the slot whose launched() is true; a window whose package is damaged (FakeHost::new(Err(...), ...), error page) leaves the slot empty.
    - tests/install.rs a_second_setup_on_the_same_root_ends_at_once records the stages of both runs: with the lock held the result is AlreadyRunning and no stage was reported; with the lock free the first reported stage is Stage::Unpacking.
  </behavior>
  <action>
1. In ui/mod.rs tests add a_stop_before_the_lock_keeps_the_rule_for_every_other_end as described in behavior, reusing failing(error, running), every_error(), spawn_install, wait_parked and events; set stages and before_lock on the host before wrapping it in an Arc; launch the tracker and stop the gate before spawn_install, so the stop comes before the lock. Name the case in each assertion message. These cases pass at HEAD too: they guard that the fix keeps the 05-102 rule (per the item notes: keep the existing rule for every other early end).
2. Add a_launched_install_is_waited_for_until_it_decides_the_lock as described, measuring with Instant (the under-1-s bounds are generous on purpose; wait_timeout_while returns only after the timeout has passed, so the at-least-50-ms bound is exact).
3. Add the GPUI test the_window_launches_its_install_before_the_thread_runs as described (modelled on drawn, but through SetupWindow::with_tracker_slot with a slot the test keeps; FakeHost::ok(rust("26.12.1.1")) with first_page(true, ...) for the launched case, and a host whose payload is Err for the damaged case, where no install begins).
4. tests/install.rs, in a_second_setup_on_the_same_root_ends_at_once: replace the two install helper calls with run_install and a closure that pushes each stage into a Vec (as other tests of the file do near line 389). With the lock held assert the Vec is empty with the message: a setup that finds the lock held reports no stage (the setup window reads a first stage as holding the lock); after the lock is dropped assert the first recorded stage is Stage::Unpacking. Keep every existing assertion. Import Stage if the file does not yet.
5. install.rs, run_install: one comment line above the lock_root call: no stage is reported before this lock is held, the setup window reads a first stage as this setup holding the lock (RunTracker::wait_quiet, quick 261216-mox). No code change in install.rs.
6. docs/FEATURES.md, row "Installer and uninstaller": after the sentence end "a stop before the Closing stage closes nothing." insert one sentence: A Stop Setup or close mark that comes before the install holds the setup lock (Setup.lock, taken after the package is verified) waits until the install holds it or finds another setup or the uninstaller holding it, at most 20 s, so a stop beside another setup starts nothing either (quick 261216-mox). Change nothing else in the row; do not touch docs/DECISIONS.md (its D-066 amendment already states the rule this plan makes true).
7. Gates, from the repository root, each with output in target/vlog/ and an exit line: cargo fmt --all, then cargo fmt --all --check; cargo clippy --workspace --all-targets -- -D warnings (261216-mox-clippy.log, clippy-exit=N); cargo test -p sucrose-setup -j 4 --no-fail-fast (261216-mox-test.log, test-exit=N; it includes the integration binaries tests/install.rs, tests/migrate.rs, tests/uninstall.rs on temp roots). Then run the three thread or window tests of this plan 20 times: a loop of cargo test -p sucrose-setup -j 4 --lib -- a_stop_before_the_lock a_launched_install the_window_launches_its_install appended to target/vlog/261216-mox-loop.log (each round adds one result line of the lib test binary). A flaky failure is a defect of the test or the fix: find the cause, do not raise the margins blindly.
8. Commit by pathspec: test(quick-261216-mox): every other early end keeps the before-the-swap rule and a held lock reports no stage (ui/mod.rs, install.rs, tests/install.rs), then docs(quick-261216-mox): the Installer row says a stop before the setup lock waits for it (docs/FEATURES.md). Never push.
9. SUMMARY notes: what ran (the logs above, the totals of the test.log result lines, the 20-round loop), what was only read (the real RealHost lock timing with the real package; two real setups were not run: the batch forbids a real install), the not-run list (Linux and macOS clippy and tests, i686 and ARM64: CI after the maintainer pushes; the change has no cfg), and that STATE.md's "Gap-round leftovers" item for 05-102 is closed by this task.
  </action>
  <verify>
    <automated>cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings > target/vlog/261216-mox-clippy.log 2>&1; echo "clippy-exit=$?" >> target/vlog/261216-mox-clippy.log; cargo test -p sucrose-setup -j 4 --no-fail-fast > target/vlog/261216-mox-test.log 2>&1; echo "test-exit=$?" >> target/vlog/261216-mox-test.log; missing=0; for t in a_stop_before_the_lock_starts_nothing_beside_another_setup a_stop_before_the_lock_keeps_the_rule_for_every_other_end a_launched_install_is_waited_for_until_it_decides_the_lock the_window_launches_its_install_before_the_thread_runs a_second_setup_on_the_same_root_ends_at_once a_stop_before_closing_parks_without_closing_sucrose a_stop_after_closing_brings_sucrose_back a_closed_error_page_after_a_failed_update_brings_sucrose_back the_tracker_waits_only_inside_the_closing_stage_or_later; do grep -q "$t \.\.\. ok" target/vlog/261216-mox-test.log || missing=$((missing+1)); done; test "$missing" -eq 0 && grep -q '^clippy-exit=0$' target/vlog/261216-mox-clippy.log && grep -q '^test-exit=0$' target/vlog/261216-mox-test.log && test "$(grep -c 'test result: FAILED' target/vlog/261216-mox-test.log)" -eq 0 && test "$(grep -c 'test result: ok' target/vlog/261216-mox-loop.log)" -ge 20 && test "$(grep -c 'test result: FAILED' target/vlog/261216-mox-loop.log)" -eq 0 && test "$(grep -c 'quick 261216-mox' docs/FEATURES.md)" -ge 1 && test "$(grep -c 'quick 261216-mox' apps/sucrose-setup/src/install.rs)" -ge 1 && test "$(grep -c 'reports no stage' apps/sucrose-setup/tests/install.rs)" -ge 1 && git diff --quiet HEAD -- docs/DECISIONS.md</automated>
    Gate baselines measured at planning time (HEAD 269d1689):
    - test names of the nine-name list missing an "... ok" line in test.log [HEAD=4 EXPECT==0 UNPINNED] (a run at HEAD misses the four new names; the five 05-102 and install tests pass at HEAD and must still pass)
    - test result: FAILED lines in test.log [HEAD=absent EXPECT==0 GUARD MUTATION: the fix breaks a 05-102 end rule test UNPINNED]
    - test result: ok lines in loop.log [HEAD=absent EXPECT>=20 UNPINNED] (one line per round: the three filters run in the lib test binary only)
    - test result: FAILED lines in loop.log [HEAD=absent EXPECT==0 GUARD MUTATION: a timing test that fails in some rounds UNPINNED]
    - grep -c 'quick 261216-mox' docs/FEATURES.md [HEAD=0 EXPECT>=1 @269d1689]
    - grep -c 'quick 261216-mox' apps/sucrose-setup/src/install.rs [HEAD=0 EXPECT>=1 @269d1689]
    - grep -c 'reports no stage' apps/sucrose-setup/tests/install.rs [HEAD=0 EXPECT>=1 @269d1689]
    - lines of git diff HEAD -- docs/DECISIONS.md [HEAD=0 EXPECT==0 @269d1689 GUARD MUTATION: a DECISIONS rewrite for a fix that changes no decision]
  </verify>
  <done>The keep-the-rule test, the tracker test and the window launch test pass; the held-lock test proves no stage is reported without the lock and Unpacking comes first with it; install.rs carries the comment; the FEATURES row has the one new sentence and DECISIONS.md is unchanged; fmt, workspace clippy and the sucrose-setup tests pass with logs in target/vlog/, and the new tests pass 20 rounds in a row; two commits, nothing pushed.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| this setup process to another setup or the uninstaller | Setup.lock (try_lock on the file in the install root) decides which process owns the install; the loser gets InstallError::AlreadyRunning |
| setup to the installed program | finish_update starts App\sucrose.exe of the current user's layout when an --update run ends before the swap and no process runs from App\ |
| person to the setup window | Stop Setup and the close mark stop the run before the swap through the StopGate |
| tests to the maintainer machine | the tests run on FakeHost, a scratch temp root and the GPUI test platform |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261216-mox-01 | Tampering | RunTracker::wait_quiet and finish_update after an early stop (apps/sucrose-setup/src/ui/mod.rs) | medium | mitigate | A launched install with no stage is not quiet: the setup waits until it holds Setup.lock (a first stage) or ends (AlreadyRunning gives UpdateEnd::OtherSetup, which starts nothing), so a stopped setup never starts App\sucrose.exe while another setup or the uninstaller closes, swaps or removes App\; test a_stop_before_the_lock_starts_nothing_beside_another_setup, red at HEAD |
| T-261216-mox-02 | Denial of service | the stopped setup process after its window closed | low | accept | It lives on without a window until its install decides the lock (about the package verification time) and at most QUIET_WAIT (20 s), then ends with the existing WARN; a thread that never ran costs QUIET_WAIT once and is decided before the swap; nothing was closed before the Closing stage, so the updater's service keeps running and watching the installer as before (05-103) |
| T-261216-mox-03 | Repudiation | the end decision of a stopped --update run | low | mitigate | finish_update's existing lines (another setup owns the install, setup started Sucrose again, setup leaves Sucrose running) and the timeout WARN with the launched field name what the run did; no new user-visible text key |
| T-261216-mox-04 | Elevation of privilege | the before-the-swap rule for every other early end | low | mitigate | Only wait_quiet's quiet rule and timeout arm change; UpdateEnd::of, finish_update, run_silent and the gate are untouched; a_stop_before_the_lock_keeps_the_rule_for_every_other_end and the five 05-102 tests gate it; the program started stays Layout::service_exe of the current user (T-05-282) |
| T-261216-mox-05 | Tampering | the maintainer machine during the tests | low | mitigate | FakeHost and temp roots only; no installer, sucrose.exe or sucrose-setup.exe started, no registry, task, shortcut or %APPDATA%\Sucrose access, no screen capture or input; the GPUI tests use the test platform (no real window) |
| T-261216-mox-SC | Tampering | npm/pip/cargo installs | high | mitigate | No crate, feature or Cargo file changes and nothing is installed, so no package enters the graph and no legitimacy checkpoint is needed |
</threat_model>

<verification>
- target/vlog/261216-mox-red.log: the new tracer test fails at HEAD's product code with started 1; target/vlog/261216-mox-green.log: it passes after the fix.
- target/vlog/261216-mox-test.log: cargo test -p sucrose-setup --no-fail-fast green, the four new tests and the five 05-102/install guards ok; target/vlog/261216-mox-loop.log: 20 green rounds of the three timing tests.
- target/vlog/261216-mox-clippy.log: workspace clippy -D warnings green; cargo fmt --all --check clean.
- git log: four commits (test, fix, test, docs) with only the four planned files; docs/DECISIONS.md unchanged; nothing pushed.
- Not run locally: Linux and macOS clippy and tests, i686 and ARM64 (CI after the maintainer pushes); a real two-setup race on the real package (the batch forbids a real install).
</verification>

<success_criteria>
A Stop Setup or close mark in an --update setup window that comes before the install has decided Setup.lock no longer starts Sucrose while another setup or the uninstaller owns the install, proven by a test that fails at HEAD and passes after the fix; every other early end keeps the 05-102 before-the-swap rule, proven by the 05-102 tests and the new keep-the-rule test; the lock-first stage order the fix relies on is guarded in tests/install.rs; docs/FEATURES.md says what the setup does; fmt, clippy and the crate's tests are green.
</success_criteria>

<output>
Create .planning/quick/261216-mox-setup-a-stop-that-arrives-before-the-install-thread-takes-th/261216-mox-SUMMARY.md when done: the red and green lines of the tracer test, the commit hashes, the test totals of test.log, the 20-round loop result, the clippy result, the not-run list, and that the 05-102 open finding (STATE.md "Gap-round leftovers", the lock item) is closed.
</output>
