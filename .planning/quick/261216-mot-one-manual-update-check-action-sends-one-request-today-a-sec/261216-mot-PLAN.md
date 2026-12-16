---
phase: quick-261216-mot
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - apps/sucrose/src/update.rs
  - apps/sucrose/src/service.rs
  - apps/sucrose-portal/src/dialogs/update.rs
  - apps/sucrose-portal/src/app.rs
  - apps/sucrose-portal/src/main.rs
  - docs/FEATURES.md
autonomous: true
requirements: [SVC-03, UI-04]  # both Complete since 05-99 (update check, Update window); this removes the second request of one manual action, the status does not change
requirements-completed: []

estimate:
  tokens: 70000  # estimate-calibration 2026-12-16: factor 1, 0 samples, applied false
  raw_tokens: 70000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "The tray's Check for Updates with a Portal open makes exactly one check and no CheckForUpdates from the Portal: the service starts the check, sends its running state and then the Focus on the Update page, and the open Portal opens the Update dialog on that state and asks for nothing (the 'update check already running manual=true' line 4 to 8 ms after the start in the 05-98, 05-99 and out-uat3 03:22:11Z logs has no source left); app.rs test update_focus_for_the_services_own_check_asks_for_none failed on HEAD (target/vlog/261216-mot-red-portal.log) and passes"
    - "The tray's Check for Updates with no Portal open makes exactly one check: right after the Welcome of the compact Update window the service started for its check, the service sends the latest state and then a Focus on the Update page, and the window shows that check, its end included, and never asks for a second one (out-uat3 03:22:29.980Z started a check, the window it raised asked again at 03:22:33.686Z and a second full check ran); update.rs test the_update_window_the_service_started_is_told_it_shows_the_check and dialogs test update_window_started_for_a_check_shows_its_end_and_asks_for_none pass, the dialogs test failed on HEAD (target/vlog/261216-mot-red-window.log)"
    - "A compact window the service started for an automatic check that already failed before the window registered is sent Close instead, as the Withdraw step closes it once it is registered (FEATURES: no automatic check shows its error); it starts no second check"
    - "A launcher still gets a check: the open Portal sends one CheckForUpdates for a Focus on the Update page when it holds no running state of its current service connection (none, a finished one, or one kept from before its last Welcome; app.rs tests update_focus_from_a_launcher_asks_for_one_check, update_focus_after_a_finished_check_asks_for_one and update_focus_after_a_new_welcome_asks_for_one), and a compact window started by hand (no Focus from the service) asks once after RUNNING_STATE_WAIT as before; the existing test update_window_asks_for_a_check_unless_the_service_sent_a_running_state passes unchanged and the premise of the ignored desktop test the_update_window_ends_with_sucrose_when_the_setup_asks_it_to_close (a hand-started window asks) holds"
    - "The service's guard in UpdateModule::start (a request while a check runs starts nothing and logs 'update check already running') is unchanged and stays the safety net; the IPC protocol is unchanged (crates/sucrose-ipc untouched, no new event, field or PORTAL_PROTOCOL_VERSION change)"
    - "docs/FEATURES.md row 'Updates: channels, auto modes, bandwidth limit' states the rule (a window the service raises for its own check shows it and asks for none; launchers and About ask) and that quick 261216-mot removed both second requests; the row's status cell stays ✅"
    - "cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings, cargo test -p sucrose -j 4 and cargo test -p sucrose-portal -j 4 pass (outputs under target/vlog/); no manifest or lock file changed; nothing is pushed; .planning/STATE.md is left to the coordinator"
  artifacts:
    - path: apps/sucrose/src/update.rs
      provides: "LatestState::after_welcome: the update events a Portal gets right after its Welcome, with the Focus (or the Close) for the Update window the service started for its check, and its unit test"
      contains: "fn after_welcome"
    - path: apps/sucrose/src/service.rs
      provides: "the registration of a Portal sends after_welcome(update_window_pid == Some(pid)) before the held events"
      contains: "after_welcome("
    - path: apps/sucrose-portal/src/dialogs/update.rs
      provides: "the compact window takes the service's Focus on the Update page as 'shown for the service's check' (stops waiting, shows the kept state); service_check_runs and forget_state for the open Portal"
      contains: "fn update_window_started_for_a_check_shows_its_end_and_asks_for_none"
    - path: apps/sucrose-portal/src/app.rs
      provides: "the Focus on the Update page asks for a check only when no running state is known; the Welcome forgets the kept state; four tests"
      contains: "fn update_focus_for_the_services_own_check_asks_for_none"
    - path: docs/FEATURES.md
      provides: "the Updates row with the one-action-one-request rule"
      contains: "261216-mot"
  key_links:
    - from: apps/sucrose/src/service.rs
      to: apps/sucrose/src/update.rs
      via: "PortalAdmission::Register arm calls last_update.after_welcome(update_window_pid == Some(pid)) and sends each event before portals.deliver_held"
    - from: apps/sucrose/src/update.rs
      to: apps/sucrose-portal/src/dialogs/update.rs
      via: "PortalEvent::Focus { page: Some(PortalPage::Update) } after the latest UpdateState reaches UpdateDialog::on_link_event of the compact window, which stops awaiting and shows the kept state"
    - from: apps/sucrose/src/service.rs
      to: apps/sucrose-portal/src/app.rs
      via: "show_update_window sends PortalEvent::Focus { page: Some(PortalPage::Update) } right after the running UpdateState; PortalApp's Focus arm reads update::service_check_runs(cx) and sends no CheckForUpdates"
---

<objective>
One manual update check action sends one request. Today one tray Check for Updates makes the service start a check and then raise the Update window for it, and the raised window asks the service for a check again: with a Portal open the Portal's Focus handler sends CheckForUpdates 4 to 8 ms after the start, which the service refuses with "update check already running manual=true" (05-98 finding e, 05-99 finding 5, the 2026-12-16 Sandbox re-run at 03:22:11Z); with no Portal open the compact Update window the service started asks again whenever the check ended before the window was ready, so a second full check runs (03:22:29.980Z and 03:22:33.686Z in the same logs: a second read of the release list and, when statistics are allowed, a second Update post to Soferity).

Purpose: the item the maintainer routed to /gsd-quick before Round F (STATE.md "Next step", 05-UAT.md machine finding (a)). The second request is not by design: the service's tray arm already starts the check and its comment says its first state brings the window up, while the Portal's Focus arm and the compact window were written for launchers that start no check. The service's own "already running" guard stays as the safety net.

Output: the service tells the window it raised that it shows the service's check (a Focus on the Update page after the latest state, or Close for an automatic check that already failed); the open Portal asks only when it knows no running check; the compact window stops waiting for its own check on that Focus; tests at both places that sent twice; the FEATURES row; three commits, no push.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@apps/sucrose/src/update.rs
@apps/sucrose-portal/src/dialogs/update.rs

Findings made at planning time (2026-12-16, HEAD 269d1689), so the executor does not repeat the research:

- The guard: apps/sucrose/src/update.rs UpdateModule::start (line ~496) swaps the running flag; a second start while a check runs turns the running check manual when the new one is manual, logs "update check already running" with the manual field and returns false. It stays exactly as it is.
- Who sends CheckForUpdates. Service side: the tray arm TrayCommand::CheckForUpdates (service.rs ~4851) calls start_update(Manual) itself; the PortalRequest::CheckForUpdates arm (~3942) calls update_window.asked() and start_update(Manual), and when a check runs it sends last_update.shown(). Portal side: About's button (dialogs/about.rs:159, sends and opens the dialog; the service's asked() keeps the service from raising a second window, one request, unchanged), Try Again (dialogs/update.rs press, one request per click, unchanged), the compact window's check_unless_running (dialogs/update.rs ~392, 300 ms after the Welcome unless a running state arrived), and PortalApp's Focus arm (app.rs ~997-1003) which, for page Some(PortalPage::Update), sends CheckForUpdates and calls update::open_modal.
- Path 1, the observed 8 ms one (Portal open): the tray arm starts the check; its first state (Checking) reaches the Event::Update arm (service.rs ~4367-4394), which sends the state to the Portal, and WindowGate::on_state returns Raise (raised is false for a check the Portal did not ask for), so show_update_window (service.rs ~2585) sends PortalEvent::Focus { page: Some(PortalPage::Update) } to the registered Portal right after the state on the same ordered link; PortalApp's Focus arm then sends CheckForUpdates: second request, refused. Log of out-uat3 (target/sandbox/round-e/out-uat3/now/Log, Service and Portal logs of 2026-12-16): 03:22:11.263994Z update check started kind="manual", Portal 03:22:11.266359Z update dialog state=Checking (the modal opened), 03:22:11.268047Z update check already running manual=true.
- Path 2, the second full check (no Portal open): the Raise starts the compact window (open_update_window, update_window_pid = its pid). The window says hello before it opens its window and registers within tens of ms (portal registered pid=3208 at 03:22:30.006Z), the service sends the Welcome, then the held events (portals.deliver_held), then the latest state (the follow-up). run_window applies these only once the window is open (03:22:33.388Z after the D-067 adapter fallback); the Welcome arm starts the 300 ms RUNNING_STATE_WAIT timer; set_view drops the finished follow-up state (up-to-date) while awaiting, so check_unless_running sends CheckForUpdates at 03:22:33.686Z and a second check runs (its own Update post when statistics are allowed). The 05-81 design of awaiting assumed a window started by a launcher with no check; in the product only the service starts UpdateWindow (portal_link.rs portal_args maps PortalPage::Update to UpdateWindow, used by open_update_window; no tray item or launcher names that page), so a finished follow-up is the end of the very check the window was raised for. A window started by hand (the ignored desktop test the_update_window_ends_with_sucrose_when_the_setup_asks_it_to_close, apps/sucrose/tests/portal.rs ~444-520, which waits for "update dialog state=Failed" of the window's own check) must keep asking.
- Path 3 (the same race for an automatic check): an automatic Visible check raises the compact window at Checking; when it fails before the window registers (an offline start), the Withdraw step (service.rs ~4381-4388) finds no registered window and the state goes nowhere; the window then asks and a second, manual check shows its error, against the FEATURES rule that no automatic check shows its error (the compact window the service started closes instead). After this plan the service sends that window Close right after its Welcome.
- Path 4 (narrow): hold_focus(Some(PortalPage::Update)) keeps the Focus for an editor-only Portal that is still starting; deliver_held sends it after the Welcome but before the follow-up, so the Portal sees the Focus before any state. Moving the update events before deliver_held closes it.
- Launchers that still need a check: a second sucrose-portal UpdateWindow that finds a Portal open passes the foreground with Launch::ForegroundGranted { page } (apps/sucrose-portal/src/ipc.rs pass_on_foreground), the service turns it into Event::PortalFocus and sends PortalEvent::Focus { page } (service.rs ~4588); no check of the service runs then, so the open Portal must ask, as it does today.
- Effect on automatic checks raised into an open Portal: today the Portal's echo turns them manual. Nothing visible depends on it: installer_args gives --update for Visible, SemiSilent and UpdateSilent alike (update.rs ~219), the Update post is sent before the echo, the tray's TrayUpdate::of and the Portal ignore the manual flag, and a failure in a Portal's dialog is shown either way (the Withdraw only closes the compact window the service started). So the automatic check simply stays automatic, as FEATURES describes.
- The Portal keeps the latest state in the Latest global of dialogs/update.rs (on_state, ~line 698) for the whole process, also across a new service; open_modal starts on it when it is running (initial_view). The Welcome arm of PortalApp::on_link_event is at app.rs ~794.
- Test harnesses: dialogs/update.rs tests use drawn("EN", initial_view(None), cx) returning (dialog, window, requests) and sent(&requests); the existing test update_window_asks_for_a_check_unless_the_service_sent_a_running_state (~1135) is the model. app.rs tests use portal_started_with(early, cx) returning (app, window, events sender, requests), welcome("", Vec::new()) (consent answered, so no consent dialog covers the page) and window.has_active_dialog(cx). GPUI's test platform activate is a no-op (gpui-pre 0.3.16 src/platform/test/platform.rs), so a Focus through on_link_event is safe in a test. The service's LatestState test a_portal_that_connects_during_a_check_gets_the_running_state (update.rs ~1719) simulates "what the service does once a Portal registered" with the follow-up; it switches to after_welcome(false).
- Not part of this item (for the SUMMARY's open findings, do not fix): show_update_window's spawn_pending branch logs "the Update window is wanted while the Portal starts, ignored", and a main Portal that then registers gets the running state but no Focus, so a tray Check for Updates within 10 s of a Portal start shows no dialog, although the function's doc comment says a starting Portal shows it.
</context>

<planner_contributions_record>
- ai-integration (API coverage): the detector ran over this plan's text and returned detected false; the plan changes when an existing check is started, not what it calls, so no COVERAGE.md is written.
- assumption-delta: skipped, a quick task has no ROADMAP phase section to scan (phase_unresolved); nothing becomes plural, optional or chosen.
- schema-gate: no ORM schema file in scope (Rust workspace); no push task.
- security: threat_model below at ASVS level 1, block on high.
- maintainer checks: none. Both double requests are proven gone by tests at the two places that sent them; nothing needs an eye on screen, and no user-visible text or translation key changes. The next Sandbox update run's logs will show one "update check started" per click as a side observation, not as a gate of this plan.
</planner_contributions_record>

<executor_environment>
- cargo is the Windows toolchain behind a WSL wrapper (it builds Windows binaries); run it from the repository root under /mnt/e. Run every cargo test with -j 4 (os error 1455 is the Windows commit limit) and write its output to a file under target/vlog/ with tee, then read the file; never use a watch mode.
- Before the SUMMARY: cargo fmt --all and cargo clippy --workspace --all-targets -- -D warnings; keep every cfg arm warning-free on Linux and macOS (CI runs clippy there): the changes use no cfg and no Windows-only item.
- Text files are LF (D-051); all six files are i/lf in the index. No /mnt path in a committed file.
- Safety on the maintainer's machine: this plan starts no app (no sucrose.exe, no Portal, no Update window, no tray) and runs no ignored test; it takes no screen capture, synthesizes no input and touches no window; it writes nothing under %APPDATA%\Sucrose, the library, the C# install, the registry or sucrose.soferity.com; no UAC, no install or uninstall. No remote git is needed; executors never push.
</executor_environment>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: The Update window the service starts for its check is told so after its Welcome, shows that check and asks for no second one</name>
  <files>apps/sucrose/src/update.rs, apps/sucrose/src/service.rs, apps/sucrose-portal/src/dialogs/update.rs</files>
  <behavior>
    - Service, LatestState::after_welcome(started_for_check): no state known gives no event either way; a Portal that is not the started window gets the latest state alone; the started window gets the latest state then PortalEvent::Focus { page: Some(PortalPage::Update) } for Checking, a running stage, UpToDate and a manual failure; for an automatic failure (Failed with manual false) it gets PortalEvent::Close alone, while another Portal gets the failed state.
    - Compact window: a finished state (UpToDate) that arrives while it waits is not shown; the service's Focus on the Update page then shows it, and check_unless_running sends nothing (fails on HEAD: the view stays Checking and one CheckForUpdates is sent).
    - Compact window: after that Focus every later state shows (a Failed state after the Focus shows Failed) and check_unless_running sends nothing.
    - Compact window: a Focus without a page (the tray's Open reaching a compact window that is the registered Portal) changes nothing: the finished state stays unshown and check_unless_running sends exactly one CheckForUpdates, as for a window started by hand.
  </behavior>
  <action>
First record the commit this plan starts from: mkdir -p target/vlog and write the output of git rev-parse HEAD to target/vlog/261216-mot-base.txt (sibling items of the batch run before or after this one on the same tree, so the gates compare against this file, not a fixed sha).

RED. In the #[cfg(test)] mod tests of apps/sucrose-portal/src/dialogs/update.rs add the #[gpui_kit::test] update_window_started_for_a_check_shows_its_end_and_asks_for_none, with a doc comment of one or two sentences (the compact window the service starts for its check shows that check, its end included, and asks for none; one tray click made two full checks in the 2026-12-16 Sandbox re-run). Three cases on three windows made with drawn("EN", initial_view(None), cx), each driven through dialog.on_link_event so the wiring is what is tested, written like update_window_asks_for_a_check_unless_the_service_sent_a_running_state: (1) UpdateState of UpToDate with version 26.12.2.1, assert the stage is still Checking, then Focus with page Some(PortalPage::Update), assert the stage is UpToDate, then check_unless_running and assert sent(&requests) is empty; (2) the Focus with the Update page first, then an UpdateState of Failed with UpdateFailure::NoConnection, assert the stage is Failed, check_unless_running, nothing sent; (3) UpdateState of UpToDate, then Focus with page None, assert the stage is still Checking, check_unless_running, and sent(&requests) equals exactly one PortalRequest::CheckForUpdates. Import PortalPage from sucrose_ipc::portal in the tests module. Run cargo test -p sucrose-portal -j 4 --bin sucrose-portal -- dialogs::update::tests::update_window_started_for_a_check_shows_its_end_and_asks_for_none with stdout and stderr through tee into target/vlog/261216-mot-red-window.log; it must FAIL in case 1 (stage Checking or one request). If it passes or fails for another reason, stop and report.

GREEN, Portal side (dialogs/update.rs). Give UpdateDialog a field that keeps the latest finished state that arrived while the window waits (Option of UpdateView, doc: shown only if the service says it started this window for its own check). In set_view, while awaiting, a state that is not running is kept in that field instead of dropped (still not shown); a running state behaves as today and clears the kept one. In on_link_event replace the Focus arm by two arms: a Focus whose page is Some(PortalPage::Update) calls a new private method (name it shown_for_service_check) and then cx.activate(true); any other Focus only activates, as today. shown_for_service_check does nothing when the window no longer waits; otherwise it stops waiting and, when a state was kept, notes it, shows it and notifies. Clear the kept state where waiting already ends today (check_unless_running when it asks, Try Again, LinkEvent::Failed); otherwise check_unless_running keeps its logic. Rewrite the doc comments this makes untrue, in the file's style: the awaiting field (until the window asks, or the service says with a Focus on the Update page that it started the window for its own check, only a running state shows; a finished one is kept for that Focus, so a window started by hand never shows a state of an earlier check), check_unless_running (ask for a check unless the service already showed a running state or said it started this window for its own check), and the RUNNING_STATE_WAIT constant if its sentence no longer fits.

GREEN, service side (update.rs). Add to impl LatestState a public method after_welcome(&self, started_for_check: bool) returning Vec of PortalEvent, with a doc comment: the update events a Portal gets right after its Welcome; the latest state when one is known; for the Update window this service started for its check, a Focus on the Update page after it, which tells the window that the service shows its check there so it asks for none (one action, one request: 261216-mot); that window started for an automatic check that already failed is sent Close instead, as the Withdraw step closes it once it is registered (no automatic check shows its error); nothing when no state is known, so a window then asks as one started by hand. Rules: no state, empty; not started_for_check, the state alone; started_for_check and the state is Failed with manual false, PortalEvent::Close alone; otherwise the state then PortalEvent::Focus { page: Some(PortalPage::Update) }. Build it on follow_up (keep follow_up). Import PortalPage. Rewrite the doc comment of WindowGate::asked, whose list of the Portal's asks still names the service's own Focus, so it lists what asks after this change: About's Check for Updates, Try Again, a launcher's Focus on the Update page while no check runs, and a compact window started by hand. Add the plain #[test] the_update_window_the_service_started_is_told_it_shows_the_check covering the four behaviour bullets of the service (empty LatestState with true and false; Checking; UpToDate; a manual Failed; an automatic Failed with true and with false), with exact assert_eq on the vectors. In the existing test a_portal_that_connects_during_a_check_gets_the_running_state switch the simulated registration from the follow-up to after_welcome(false) (its expected count becomes 1 plus the length of that vector), so it keeps mirroring the service.

GREEN, service side (service.rs, the PortalAdmission::Register arm of Event::PortalConnected, ~line 3233-3248). Replace the block that sends the latest state's follow-up after the Welcome by a loop that sends every event of last_update.after_welcome(update_window_pid == Some(pid)) (pid is the u32 bound at the top of the arm from link.pid()), and move that loop above portals.deliver_held(Instant::now()), so a Portal learns the update state and the Focus of its own check before any held event or held Focus (path 4 of the context). Update the two comments there: the update events first (a window opened during a check shows where it is; the Update window this service started for its check is told so and asks for none), then what a tray click asked of the Portal that was started for it. Change nothing else in show_update_window, the tray arm, the request arm or UpdateModule::start.

Run the new Portal test (passes) into target/vlog/261216-mot-green-window.log and cargo test -p sucrose -j 4 --bin sucrose -- update::tests into target/vlog/261216-mot-green-update.log (all pass, the new test and the switched one included), then cargo fmt --all. Commit the three files (LF) as fix(quick-261216-mot): the Update window the service starts for its check shows it and asks for no second check. No app run.
  </action>
  <verify>
    <automated>cargo test -p sucrose-portal -j 4 --bin sucrose-portal -- dialogs::update::tests</automated>
    <automated>cargo test -p sucrose -j 4 --bin sucrose -- update::tests</automated>
    <automated>grep -c 'update_window_started_for_a_check_shows_its_end_and_asks_for_none ... FAILED' target/vlog/261216-mot-red-window.log  [HEAD=error:2 EXPECT==1 @269d1689]</automated>
    <automated>grep -c 'fn after_welcome' apps/sucrose/src/update.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'fn the_update_window_the_service_started_is_told_it_shows_the_check' apps/sucrose/src/update.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'fn update_window_started_for_a_check_shows_its_end_and_asks_for_none' apps/sucrose-portal/src/dialogs/update.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'after_welcome(' apps/sucrose/src/service.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -cF 'last_update.follow_up()' apps/sucrose/src/service.rs  [HEAD=1 EXPECT==0]</automated>
    <automated>awk '/after_welcome\(/ && !a {a=NR} /portals\.deliver_held\(Instant::now\(\)\);/ && !d {d=NR} END {print (a>0 && d>0 && a<d) ? 1 : 0}' apps/sucrose/src/service.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -cF 'LinkEvent::Event(PortalEvent::Focus { .. }) => cx.activate(true),' apps/sucrose-portal/src/dialogs/update.rs  [HEAD=1 EXPECT==0]</automated>
    <automated>grep -cF 'or the Focus the service sent it' apps/sucrose/src/update.rs  [HEAD=1 EXPECT==0]</automated>
    <automated>grep -cF 'tracing::info!(manual = kind.manual(), "update check already running");' apps/sucrose/src/update.rs  [HEAD=1 EXPECT==1 @269d1689 GUARD MUTATION: removing or rewording the service's guard turns it to 0]</automated>
    <automated>git diff --quiet "$(cat target/vlog/261216-mot-base.txt)" -- Cargo.toml Cargo.lock apps/sucrose/Cargo.toml apps/sucrose-portal/Cargo.toml crates/sucrose-ipc</automated>
  </verify>
  <done>261216-mot-red-window.log shows the new compact-window test failing on HEAD; after the change it passes, the service helper's test and the switched registration test pass, the registration sends the update events (with the Focus or Close for the window the service started) before the held events, the guard in UpdateModule::start and the IPC crate are unchanged, and one fix commit holds the three files.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The open Portal shows the service's own check on its Focus without asking again; a launcher's Focus still asks once</name>
  <files>apps/sucrose-portal/src/app.rs, apps/sucrose-portal/src/dialogs/update.rs, apps/sucrose-portal/src/main.rs</files>
  <behavior>
    - A Focus on the Update page that follows a running UpdateState (what show_update_window sends) opens the Update dialog and sends no CheckForUpdates (fails on HEAD: one is sent).
    - A Focus on the Update page with no state known (a launcher: an UpdateWindow started by hand while the Portal is open) opens the dialog and sends exactly one CheckForUpdates.
    - A Focus on the Update page after a finished state (UpToDate) sends exactly one CheckForUpdates.
    - A running state kept from before a new Welcome (a new service connection) does not count: Downloading, then a Welcome, then the Focus sends exactly one CheckForUpdates.
  </behavior>
  <action>
RED. In the #[cfg(test)] mod tests of apps/sucrose-portal/src/app.rs add four #[gpui_kit::test] functions, each starting its own Portal with portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx) and counting only the CheckForUpdates requests (requests.try_iter().filter on matches! of PortalRequest::CheckForUpdates; other start-up requests do not matter), driving events through the returned sender and window.run_until_parked(), and asserting window.has_active_dialog(cx) after the Focus where the dialog must be open. Build UpdateView values with manual true (import UpdateStage and UpdateView from sucrose_ipc::portal in the tests module if they are not in scope).
- update_focus_for_the_services_own_check_asks_for_none (doc: the tray's Check for Updates with the Portal open: the service started the check and sends its state before the Focus, so the dialog shows it and nothing is asked again; the "update check already running" line of 05-98, 05-99 and the 2026-12-16 re-run): UpdateState of Checking, then Focus with page Some(PortalPage::Update); assert the dialog is open and zero CheckForUpdates; then an UpdateState of UpToDate and still zero.
- update_focus_from_a_launcher_asks_for_one_check (doc: an UpdateWindow started while this Portal is open hands its Focus over and no check of the service runs): only the Focus; assert the dialog is open and exactly one CheckForUpdates.
- update_focus_after_a_finished_check_asks_for_one (doc: a finished check is over; a Focus after it is a new ask): an UpdateState of UpToDate, then the Focus, exactly one CheckForUpdates.
- update_focus_after_a_new_welcome_asks_for_one (doc: a running state kept from an earlier service connection is not the current one): an UpdateState of Downloading, then welcome("", Vec::new()) again through the sender (a new service connection), then the Focus, exactly one CheckForUpdates.
Run cargo test -p sucrose-portal -j 4 --bin sucrose-portal -- app::tests::update_focus with stdout and stderr through tee into target/vlog/261216-mot-red-portal.log. update_focus_for_the_services_own_check_asks_for_none must FAIL (one request instead of none); the other three pass on HEAD (they guard the launcher path and the stale-state rule once the change is in). If the first passes, stop and report.

GREEN. In apps/sucrose-portal/src/dialogs/update.rs add two public functions next to on_state, each with a short doc comment: service_check_runs(cx: &App) -> bool, whether the latest state the service sent since the Welcome is a running one (is_running of the Latest global); forget_state(cx: &mut App), which empties the Latest global (a state of an earlier service connection is not the current one; the service sends the current one right after its Welcome). Rewrite the sentence of open_modal's doc comment that says the dialog's click asks for a check at the same time, so it covers both callers: About's click asks for a check at the same time; for the service's Focus the state of the service's check follows, or a launcher's Focus asks.

In apps/sucrose-portal/src/app.rs, in the Focus arm of PortalApp::on_link_event (~997-1003), for page Some(PortalPage::Update) send CheckForUpdates only when update::service_check_runs(cx) is false, and open the modal in both cases; rewrite its comment: the service sends the state of a check it started (the tray's Check for Updates, an automatic check that shows the window) right before this Focus, so the dialog shows that check and asks for nothing; a launcher's Focus with no running check known (an UpdateWindow started while this Portal is open) asks, as About's Check for Updates does; one action, one request (261216-mot). In the Welcome arm (~794) call update::forget_state(cx) first, with a one-line comment (the follow-up after this Welcome brings the current update state).

In apps/sucrose-portal/src/main.rs, in the module doc paragraph about UpdateWindow (line 9), make the clause about asking say that it asks for a check unless one runs or the service started it for its own check.

Run cargo test -p sucrose-portal -j 4 --bin sucrose-portal -- app::tests::update_focus into target/vlog/261216-mot-green-portal.log (all four pass), then cargo fmt --all. Commit the three files (LF) as fix(quick-261216-mot): the open Portal shows the service's own update check without asking for a second one.
  </action>
  <verify>
    <automated>cargo test -p sucrose-portal -j 4 --bin sucrose-portal -- app::tests::update_focus</automated>
    <automated>grep -c 'update_focus_for_the_services_own_check_asks_for_none ... FAILED' target/vlog/261216-mot-red-portal.log  [HEAD=error:2 EXPECT==1 @269d1689]</automated>
    <automated>grep -c 'fn update_focus_for_the_services_own_check_asks_for_none' apps/sucrose-portal/src/app.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'fn update_focus_from_a_launcher_asks_for_one_check' apps/sucrose-portal/src/app.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'fn update_focus_after_a_finished_check_asks_for_one' apps/sucrose-portal/src/app.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'fn update_focus_after_a_new_welcome_asks_for_one' apps/sucrose-portal/src/app.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'update::service_check_runs(cx)' apps/sucrose-portal/src/app.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'update::forget_state(cx)' apps/sucrose-portal/src/app.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'pub fn service_check_runs' apps/sucrose-portal/src/dialogs/update.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'pub fn forget_state' apps/sucrose-portal/src/dialogs/update.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -cF 'and a check starts, as About' apps/sucrose-portal/src/app.rs  [HEAD=1 EXPECT==0]</automated>
    <automated>grep -cF 'asks for a check unless one runs,' apps/sucrose-portal/src/main.rs  [HEAD=1 EXPECT==0]</automated>
    <automated>grep -cF "(the person's click asks for a check at the same time)" apps/sucrose-portal/src/dialogs/update.rs  [HEAD=1 EXPECT==0]</automated>
  </verify>
  <done>261216-mot-red-portal.log shows update_focus_for_the_services_own_check_asks_for_none failing on HEAD with one request; after the change all four tests pass; a Focus on the Update page asks only when no running state of the current connection is known, the Welcome forgets the kept state, and one fix commit holds the three files.</done>
</task>

<task type="auto">
  <name>Task 3: The FEATURES Updates row states the rule, then the gates of both crates</name>
  <files>docs/FEATURES.md</files>
  <action>
In docs/FEATURES.md, row "Updates: channels, auto modes, bandwidth limit" (line 155, one long line), make three edits and nothing else; the row stays one line and its status cell stays ✅:
1. In the Update window sentence, the parenthesis after "a modal dialog of the open Portal" that lists About's Check for Updates and what a launcher's Focus does becomes: (About's Check for Updates; a Focus on the Update page opens it, and asks for a check only when the Portal knows no running check: the tray's Check for Updates and an automatic check that shows the window are started by the service, which sends their state before its Focus, so one action sends one request, quick 261216-mot)
2. In the same sentence, the compact mode's clause about asking a moment after the Welcome becomes: asks for a check a moment after the Welcome unless the service already sent a running state or started the window for its own check (the service then sends the latest state and a Focus on the Update page right after the Welcome, and the window shows that check, its end included; a window it started for an automatic check that already failed gets Close instead; before quick 261216-mot a window that opened after the check had ended asked again and a second check ran, with a second Update post when statistics were allowed), — keep the text that follows it.
3. In the Sandbox trial part, the sentence that starts with "Also seen:" gets, right after "8 ms after the first manual request", the parenthesis (the open Portal asked again on the service's Focus; one request per action since quick 261216-mot) — keep the rest of the sentence.
Do not edit .planning/STATE.md (the coordinator records the task), docs/DECISIONS.md (no decision changes), docs/ARCHITECTURE.md (its update-module sentence stays true) or docs/MEASUREMENTS.md (nothing measured).

Then run the gates once, each with its output in a file under target/vlog/ that you read: cargo fmt --all -- --check; cargo clippy --workspace --all-targets -- -D warnings into target/vlog/261216-mot-clippy.log; cargo test -p sucrose -j 4 into target/vlog/261216-mot-test-sucrose.log; cargo test -p sucrose-portal -j 4 into target/vlog/261216-mot-test-portal.log (the two crates this plan changes; ignored desktop tests stay ignored). All must pass; a failure of a test known as load-sensitive is re-run once alone and reported. Commit docs/FEATURES.md alone (LF) as docs(quick-261216-mot): one manual update check action sends one request. No push. In the SUMMARY list the out-of-scope observation of the context (a tray Check for Updates within 10 s of a Portal start shows no dialog) as an open finding.
  </action>
  <verify>
    <automated>grep -o '261216-mot' docs/FEATURES.md | wc -l  [HEAD=0 EXPECT==3]</automated>
    <automated>grep -cF "a launcher's Focus on the Update page opens it and starts a check)" docs/FEATURES.md  [HEAD=1 EXPECT==0]</automated>
    <automated>grep -cF 'asks for a check a moment after the Welcome unless the service already sent a running state,' docs/FEATURES.md  [HEAD=1 EXPECT==0]</automated>
    <automated>grep -cF '8 ms after the first manual request, and' docs/FEATURES.md  [HEAD=1 EXPECT==0]</automated>
    <automated>grep -F '| Updates: channels, auto modes, bandwidth limit |' docs/FEATURES.md | grep -c '| ✅ |$'  [HEAD=1 EXPECT==1 @269d1689 GUARD MUTATION: splitting the row or changing its status turns it to 0]</automated>
    <automated>git diff --numstat "$(cat target/vlog/261216-mot-base.txt)" -- docs/FEATURES.md  [EXPECT: 1 added, 1 deleted]</automated>
    <automated>cargo fmt --all -- --check</automated>
    <automated>cargo clippy --workspace --all-targets -- -D warnings</automated>
    <automated>cargo test -p sucrose -j 4</automated>
    <automated>cargo test -p sucrose-portal -j 4</automated>
  </verify>
  <done>The Updates row states the one-action-one-request rule in three places and keeps its ✅; only that line of FEATURES changed; fmt, workspace clippy and the tests of both crates pass (outputs in target/vlog/261216-mot-*.log); a docs commit holds FEATURES alone; nothing is pushed.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Portal -> service (IPC, user session) | CheckForUpdates and the Focus events travel over the service's own endpoint between processes of the same user; no new message, field or protocol version |
| service -> Soferity (network) | Each started check reads the release list and, when statistics are allowed, sends one Update post; this plan lowers that to one per action |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-mot-01 | Information disclosure | Update post of a second check (apps/sucrose/src/update.rs) | low | mitigate | The compact window the service started never asks again (after_welcome Focus, Task 1) and the open Portal asks only without a running check (Task 2), so one tray click sends at most one Update post; tests the_update_window_the_service_started_is_told_it_shows_the_check, update_window_started_for_a_check_shows_its_end_and_asks_for_none and update_focus_for_the_services_own_check_asks_for_none pin it |
| T-mot-02 | Denial of service | Update window waiting for a state that never comes | low | mitigate | The service sends the Focus only together with a known state (after_welcome returns nothing without one, so the window asks as a hand-started one), an automatic failure gets Close, and the open Portal still asks when it knows no running check of its current connection (forget_state on each Welcome) |
| T-mot-03 | Spoofing | PortalEvent::Focus on the Update page | low | accept | Events reach a Portal only from the service connection it opened on the user's own endpoint; a forged Focus could at most suppress one request, and the service's guard and the window's buttons (Try Again) stay |
| T-mot-SC | Tampering | npm/pip/cargo installs | high | mitigate | No package install and no new crate, feature or dev-dependency; Task 1 checks Cargo.toml, Cargo.lock, both app manifests and crates/sucrose-ipc unchanged against the base commit |
</threat_model>

<verification>
- The two RED logs show the compact-window test and the open-Portal test failing on HEAD; after the changes every new test passes.
- cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings, cargo test -p sucrose -j 4 and cargo test -p sucrose-portal -j 4 pass.
- The grep and order gates of the three tasks hold; the guard line of UpdateModule::start is unchanged; Cargo manifests, Cargo.lock and crates/sucrose-ipc are unchanged.
- Three commits on develop-rust (two fixes, one docs), no push; .planning/STATE.md untouched by the executor.
</verification>

<success_criteria>
- One tray Check for Updates makes one request and one check, with or without a Portal open; About and Try Again stay one request per click.
- A launcher that starts no check (an UpdateWindow started by hand) still gets one.
- The service's "already running" guard is unchanged, and FEATURES describes the rule.
</success_criteria>

<output>
Create .planning/quick/261216-mot-one-manual-update-check-action-sends-one-request-today-a-sec/261216-mot-SUMMARY.md when done (the RED and GREEN outputs, commit hashes, the gates with their results, the open finding on a tray Check for Updates during a Portal start, and that no app was run).
</output>
