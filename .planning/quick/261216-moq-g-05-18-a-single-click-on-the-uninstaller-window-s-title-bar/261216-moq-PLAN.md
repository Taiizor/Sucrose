---
phase: quick-261216-moq
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - apps/sucrose-setup/src/ui/mod.rs
  - apps/sucrose-setup/src/ui/uninstall.rs
  - docs/GPUI.md
  - .planning/phases/05-m4-product-features/05-UAT.md
autonomous: false
requirements: [SVC-04]  # Complete since 05-98 (installer and uninstaller); this fixes the uninstaller's title-bar close mark (05-UAT G-05-18), the status does not change
requirements-completed: []

estimate:
  tokens: 60000  # estimate-calibration 2026-12-16: factor 1, 0 samples, applied false
  raw_tokens: 60000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "One left press on the uninstaller window's title-bar close mark is stopped by the app: Window::dispatch_event returns propagate false and default_prevented true, so on Windows gpui-pre-windows (handle_nc_mouse_down_msg) answers the non-client press itself and DefWindowProc starts no caption move loop that would swallow the release; the release then closes the window on a page where UninstallDialog::may_close is true. Proven by uninstall_title_close_mark_closes_on_one_click, which failed on its propagate assertion before the fix (target/vlog/261216-moq-red.txt)"
    - "The setup window's title-bar close mark (same code, same defect by the reading) behaves the same and is proven by setup_title_close_mark_closes_on_one_click, which also failed on its propagate assertion before the fix"
    - "While the removal runs (UninstallState::Removing) the press on the mark is still stopped and the window stays open: may_close keeps its rule"
    - "The marks look and are found as before: the same ghost small gpui-component Button with the window-close icon, ids and debug selectors uninstall-title-close and setup-title-close; the whole sucrose-setup test suite passes, including the_title_bar_has_the_close_mark_at_the_end_edge"
    - "docs/GPUI.md's window-buttons bullet no longer calls the setup window's close mark an open finding: it records G-05-18, the shared title_close_mark helper of quick 261216-moq and how a GPUI test proves the stop (DispatchEventResult::propagate)"
    - "The maintainer clicked the X of the uninstaller window ('Sucrose Undo', its not-installed page, started from target/debug with scratch data) exactly once and it closed; the process of that window ended; 05-UAT.md's G-05-18 block reads status resolved with this quick id, and nothing before that block changed"
    - "cargo fmt --all, cargo clippy --workspace --all-targets -- -D warnings and cargo test -p sucrose-setup pass; Cargo.toml, Cargo.lock and apps/sucrose-setup/Cargo.toml are unchanged; nothing is pushed"
  artifacts:
    - path: apps/sucrose-setup/src/ui/mod.rs
      provides: "title_close_mark (the close mark that stops the left press), used by SetupWindow::title_bar; the test setup_title_close_mark_closes_on_one_click"
      contains: "fn title_close_mark"
    - path: apps/sucrose-setup/src/ui/uninstall.rs
      provides: "UninstallDialog::title_bar through title_close_mark; the test uninstall_title_close_mark_closes_on_one_click"
      contains: "fn uninstall_title_close_mark_closes_on_one_click"
    - path: docs/GPUI.md
      provides: "the window-buttons bullet with the G-05-18 cause, the fix and the test technique"
      contains: "261216-moq"
    - path: .planning/phases/05-m4-product-features/05-UAT.md
      provides: "G-05-18 resolved with the quick id, root cause and the maintainer's answer"
      contains: "resolved_by: 261216-moq-PLAN.md"
  key_links:
    - from: apps/sucrose-setup/src/ui/uninstall.rs
      to: apps/sucrose-setup/src/ui/mod.rs
      via: "UninstallDialog::title_bar builds its mark with super::title_close_mark and a cx.listener that calls window.remove_window() only when may_close is true"
    - from: apps/sucrose-setup/src/main.rs
      to: apps/sucrose-setup/src/ui/mod.rs
      via: "a windowed setup start runs ui::run_window, whose SetupWindow::title_bar builds its mark with title_close_mark and a cx.listener gated by SetupWindow::may_close"
    - from: apps/sucrose-setup/src/main.rs
      to: apps/sucrose-setup/src/ui/uninstall.rs
      via: "--uninstall (not silent, not inside the install root) runs run_uninstall_window with RealUninstallHost; on a machine without App\\files.json it opens on the not-installed page, the page the maintainer's check uses"
---

<objective>
Make one click on the title-bar close mark (X) of the uninstaller window close it (05-UAT test 18, gap G-05-18: "bir kez basınca bir şey olmadı. arka arkaya spam yapınca kapandı"), prove it with GPUI tests that fail before the fix, fix the setup window's identical mark in the same change, update docs/GPUI.md, and end with one short maintainer click check on the real desktop that cannot remove anything.

Purpose: the uninstaller's X is the only title-bar way out of the window; today a single click is lost on Windows. The maintainer's rule of 2026-12-15: a close mark that does not close goes to /gsd-quick, fixed by code reading and a test, then a short click check.

Output: a shared close-mark helper and two tests (apps/sucrose-setup/src/ui), the docs/GPUI.md bullet, the G-05-18 block of 05-UAT.md set to resolved after the maintainer's answer, three commits, no push.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.claude/rules/rust.md
@.claude/rules/ui.md
@.claude/rules/docs.md
@apps/sucrose-setup/src/ui/uninstall.rs
@apps/sucrose-setup/src/ui/mod.rs

Findings made at planning time (2026-12-16, HEAD 269d1689), so the executor does not repeat the research:

- The two marks are the same code. UninstallDialog::title_bar (apps/sucrose-setup/src/ui/uninstall.rs:277-305) and SetupWindow::title_bar (apps/sucrose-setup/src/ui/mod.rs:919-948) each put, inside gpui-component's TitleBar with window_controls(false), a div with the debug selector uninstall-title-close or setup-title-close and flex_none, holding a gpui-component Button with the same id, ghost(), small(), the window-close icon and an on_click cx.listener that calls window.remove_window() when may_close() is true. Both windows use TitleBar::window_options and title_bar_options, is_resizable false, is_minimizable false, and on_window_should_close gated by may_close.
- Cause (code reading of the pinned sources): on Windows the bar's Drag control area is inserted before its children's areas and GPUI's hit test answers the first area under the pointer, so over the mark the window answers HTCAPTION (docs/GPUI.md line 63, 05-101). The press therefore arrives as WM_NCLBUTTONDOWN; gpui-pre-windows 0.3.16 (fork rev 72cf839c, gpui-pre-windows/src/events.rs handle_nc_mouse_down_msg) dispatches it to GPUI and returns early only when the dispatch result has propagate false; otherwise, for HTCAPTION, it returns None and DefWindowProc runs the caption's move handling, which swallows the release (gpui-component 0.13.0 src/title_bar.rs says the same in its own comment: "the move loop swallows the release"). gpui-component's Button (src/button/button.rs:896-911) only calls window.prevent_default() on a press; it never stops propagation, and TitleBar's own mouse-down listener does not either. So the Button never sees its release and no click happens. A fast second press arrives as WM_NCLBUTTONDBLCLK, which on a window that cannot be maximized starts no move loop, so its release reaches the Button: "it closed after clicking repeatedly". The Portal's own drawn window buttons already avoid this: theme::title_button (apps/sucrose-portal/src/theme.rs:264-345) stops the left press with window.prevent_default() and cx.stop_propagation() and acts on the click, and the Sandbox re-run's test 16 (the Update window's Minimize and Close) passed.
- Test 17 (the setup window's mark) passed in the same Sandbox run with the identical code. The code gives no reason why; a fast double press would get through as described above. The setup mark is fixed in the same helper, and docs/GPUI.md already records it as an open finding.
- How a test can show it: GPUI's test platform has no caption hit test and no DefWindowProc, so simulate_click closes the window with or without the fix. The deciding value is the one gpui-pre-windows reads: Window::dispatch_event(PlatformInput, &mut App) -> DispatchEventResult { propagate, default_prevented } (gpui-pre src/window.rs:2762 and :6545, both pub; gpui_kit re-exports gpui with pub use ::gpui::*). Before the fix a press at the mark returns propagate true; after it, false. The tests also send the release and check that the window is gone, as the Portal's update_window_title_close_stops_a_download_and_closes_the_window does.
- Test harness: uninstall.rs tests (module at line 670) have FakeHost::new(installed, outcomes), drawn(code, &host, inline, cx) -> (entity, &mut VisualTestContext, calls), settle, state_of; Question needs installed true; inline false leaves a started removal in Removing (each_choice_runs_the_uninstall_with_its_mode). mod.rs tests (module at line 1820) have drawn(code, &host, update, inline, cx), answered(Installed::None), and the_title_bar_has_the_close_mark_at_the_end_edge draws through parts with update false and inline true.
- Safe desktop route for the maintainer's check: the machine has only the C# install in %LOCALAPPDATA%\Sucrose (no App\files.json, checked read-only at planning time). sucrose-setup.exe --uninstall started from target/debug is not inside the install root (main.rs runs_from_root false: no temporary copy), is not silent, and opens run_uninstall_window with RealUninstallHost; rust_install_present reads only App\files.json, so the window opens on the not-installed page, whose only button is Close and which removes nothing (T-05-191: a C# install is never removed by this program). The title bar is the same on every page. The window title is "Sucrose Undo" (Undo.QuestionTitle, English and Turkish alike); the heading is "Sucrose yüklü değil" in Turkish, "Sucrose is not installed" in English. No Sandbox run is needed; if the precondition of Task 3 fails, the check moves to the next Windows Sandbox run instead (see Task 3).
- Executor environment: cargo is the Windows toolchain behind a WSL wrapper. Run cargo test with -j 4 (os error 1455, the Windows commit limit) and write its output to a file under target/vlog/, then read the file. Run cargo fmt --all and cargo clippy --workspace --all-targets -- -D warnings before the SUMMARY. No cfg arm is added, so Linux and macOS compile the same code; the new tests run on every OS (the propagate assertion holds everywhere after the fix). Files are LF (git ls-files --eol shows i/lf w/lf for all four). No /mnt path in a committed file.
- Safety on the maintainer's machine (all tasks): no screen capture, no synthesized OS input, no focus or minimize of other windows; no UAC, no real install or uninstall, no HKLM write; the maintainer's real data (%APPDATA%\Sucrose, the library, the C# install, its tasks, registry keys and shortcuts) is read-only; the only app run is the one of Task 3, with SUCROSE_DATA_DIR under target/; no write to sucrose.soferity.com; no git remote command; never push. Do not edit .planning/STATE.md (the batch coordinator records the task).
- No new or changed user-visible text, no translation key, no decision, no FEATURES.md sentence becomes false (the Installer and uninstaller row names "the close mark" only as an end of an --update run, which stays true).
</context>

<planner_contributions_record>
- ai-integration (API coverage): run over this plan after writing; no external service is integrated (a click handler in the setup's own windows).
- assumption-delta: skipped, a quick task has no ROADMAP phase section to scan; nothing becomes plural, optional or chosen.
- schema-gate: no ORM schema file in scope (Rust workspace); no push task.
- security: threat_model below at ASVS level 1, block on high.
</planner_contributions_record>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Tests that one press on either title-bar close mark is stopped and one click closes the window; see them fail; share a close mark that stops the press</name>
  <files>apps/sucrose-setup/src/ui/mod.rs, apps/sucrose-setup/src/ui/uninstall.rs</files>
  <precondition>Cargo.toml pins gpui-kit = "=0.13.0" (the reading of Button and TitleBar above is of gpui-component 0.13.0): grep -c 'gpui-kit = "=0.13.0"' Cargo.toml prints 1.</precondition>
  <behavior>
    - Uninstaller, Question page (FakeHost installed): a left press at the centre of the debug bounds of uninstall-title-close, sent with Window::dispatch_event, returns propagate false and default_prevented true; the release at the same point closes the window (the app's window count drops by one); the host recorded no removal.
    - Uninstaller, Removing page (a removal started with inline false): the press is still stopped (propagate false), and after the release the window is still open and the state is still Removing.
    - Setup window, the page the_title_bar_has_the_close_mark_at_the_end_edge draws (English, answered(Installed::None), update false, inline true), where may_close is true: the press at setup-title-close is stopped and the release closes the window.
    - Before the fix both new tests fail on the propagate assertion (the Button only prevents the default).
  </behavior>
  <action>
First record the commit this task starts from: mkdir -p target/vlog and write git rev-parse HEAD to target/vlog/261216-moq-base.txt (later gates compare against it; another item of this batch may have committed before this one).

RED. In the tests module of apps/sucrose-setup/src/ui/uninstall.rs add #[gpui_kit::test] fn uninstall_title_close_mark_closes_on_one_click, doc-commented in one or two sentences (G-05-18: on Windows a press on a title-bar child arrives as a caption press, and gpui-pre-windows hands it to DefWindowProc, whose move loop swallows the release, unless a listener stopped it; the test platform has no move loop, so the test checks the dispatch result that gpui-pre-windows reads). Steps: draw the dialog with drawn("EN", &host, false, cx) on FakeHost::new(true, vec![UninstallOutcome::Removed]) and assert it is on the Question page; read the window count through window.update(|_, cx| cx.windows().len()); take the centre of window.debug_bounds("uninstall-title-close"); dispatch inside window.update a PlatformInput::MouseDown(MouseDownEvent with button MouseButton::Left, that position, Modifiers::none(), click_count 1, first_mouse false) and keep the DispatchEventResult; assert first that propagate is false with a message that starts with the words "the press on the close mark is stopped" and names G-05-18, then that default_prevented is true; dispatch PlatformInput::MouseUp(MouseUpEvent with the same button, position and modifiers, click_count 1), run_until_parked, and assert through cx.update(|cx| cx.windows().len()) that the count dropped by one and that host.calls() is empty. Then a second dialog: drawn with inline false on a new installed host, entity.update(window, |dialog, cx| dialog.choose(Choice::KeepSettings, cx)), settle, assert the Removing state; the same press (assert propagate false, same message start) and release; the window count is unchanged and the state is still Removing. Import what the module lacks (Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput come from gpui_kit).

In the tests module of apps/sucrose-setup/src/ui/mod.rs add #[gpui_kit::test] fn setup_title_close_mark_closes_on_one_click with the same doc reason: draw with drawn("EN", &Arc::new(answered(Installed::None)), false, true, cx) (the arguments parts passes for the_title_bar_has_the_close_mark_at_the_end_edge), assert entity.read_with(window, |setup, _| setup.may_close()) is true on that page, then the same press at setup-title-close (propagate false with the same message start, default_prevented true) and release, and the window count dropped by one.

Run both and keep the output (target/ is gitignored): cargo test -p sucrose-setup -j 4 --lib title_close_mark_closes_on_one_click with stdout and stderr redirected into target/vlog/261216-moq-red.txt, then read the file. Both tests must FAIL, each on the propagate assertion (the "the press on the close mark is stopped" message). If either passes that assertion, or fails anywhere else, stop and report: the cause reading above does not hold and the fix below would prove nothing.

GREEN. In apps/sucrose-setup/src/ui/mod.rs add pub(crate) fn title_close_mark(selector: &'static str, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> impl IntoElement (place it next to SetupWindow's title_bar or the other free helpers such as row). It returns the same element the two title bars build today: a div with debug_selector of selector and flex_none, holding Button::new(selector).ghost().small() with Icon::new of the window-close icon and on_click(on_click); the div also gets on_mouse_down(MouseButton::Left, ...) that calls window.prevent_default() and cx.stop_propagation(), as theme::title_button in the Portal and gpui-component's own Linux window controls do. GPUI runs a child's bubble-phase listeners before its parent's, so the Button still records the press for its click before the div stops it. Doc comment, three or four sentences: what it is (the title-bar close mark of the setup and uninstaller windows), why the press is stopped (the bar's Drag area answers HTCAPTION over its children on Windows; gpui-pre-windows lets DefWindowProc run the caption move handling, which swallows the release, unless a listener stopped the press; the Button alone only prevents the default, so one click was lost, G-05-18), and that the caller's on_click decides whether to close (may_close). Then make SetupWindow::title_bar build its mark with title_close_mark("setup-title-close", cx.listener(...)) and UninstallDialog::title_bar with super::title_close_mark("uninstall-title-close", cx.listener(...)), each listener keeping today's body (window.remove_window() only when this.may_close()). Remove from uninstall.rs the imports that become unused (clippy names them). Keep both title_bar doc comments true (they still go through may_close); keep the look, the ids and the selectors unchanged.

If the one-click assertion fails with this structure while the propagate assertion passes (the click no longer fires), build the helper like the Portal's TitleButtonView instead: one div with id(selector), the debug selector, on_mouse_down that prevents the default and stops propagation, on_click that stops propagation and calls on_click, the ghost Button's look through the theme's ghost hover colors and the small window-close icon; record the switch as a deviation.

Run the two tests again into target/vlog/261216-moq-green.txt (both pass), then cargo fmt --all and cargo clippy -p sucrose-setup --all-targets -- -D warnings. Commit apps/sucrose-setup/src/ui/mod.rs and apps/sucrose-setup/src/ui/uninstall.rs only (LF) as fix(quick-261216-moq): one click on the setup and uninstaller title-bar close marks closes the window. Do not start the app in this task.
  </action>
  <verify>
    <automated>cargo test -p sucrose-setup -j 4 --lib title_close_mark_closes_on_one_click > target/vlog/261216-moq-green.txt 2>&1; grep -c "test result: ok. 2 passed" target/vlog/261216-moq-green.txt  [HEAD=0 EXPECT==1]</automated>
    <automated>cat target/vlog/261216-moq-red.txt 2>/dev/null | grep -cE "^test .*title_close_mark_closes_on_one_click \.\.\. FAILED"  [HEAD=0 EXPECT==2]</automated>
    <automated>cat target/vlog/261216-moq-red.txt 2>/dev/null | grep -c "the press on the close mark is stopped"  [HEAD=0 EXPECT>=2]</automated>
    <automated>grep -c "fn title_close_mark" apps/sucrose-setup/src/ui/mod.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c "title_close_mark(" apps/sucrose-setup/src/ui/uninstall.rs  [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -c "IconName::WindowClose" apps/sucrose-setup/src/ui/uninstall.rs  [HEAD=1 EXPECT==0]</automated>
    <automated>grep -v '^\s*//' apps/sucrose-setup/src/ui/mod.rs | grep -c "stop_propagation"  [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -c "fn uninstall_title_close_mark_closes_on_one_click" apps/sucrose-setup/src/ui/uninstall.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c "fn setup_title_close_mark_closes_on_one_click" apps/sucrose-setup/src/ui/mod.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>cargo fmt --all -- --check</automated>
    <automated>cargo clippy -p sucrose-setup --all-targets -- -D warnings</automated>
  </verify>
  <done>red.txt shows both new tests failing on the propagate assertion; with title_close_mark both pass (green.txt); the marks keep their look, ids and selectors; fmt and clippy are clean; one fix commit holds the two ui files.</done>
</task>

<task type="auto">
  <name>Task 2: Record the cause and the fix in docs/GPUI.md, run the whole setup suite and the workspace gates, build the binary for the check</name>
  <files>docs/GPUI.md</files>
  <action>
In docs/GPUI.md, the bullet that starts "Window buttons drawn by the app inside" (line 63), replace the parenthetical that starts with "(the setup window's close mark is such a" and ends before " GPUI's test window cannot minimize" by: (the setup and uninstaller windows' close marks were such Buttons: in the 05-UAT Sandbox re-run one click on the uninstaller's mark did nothing and a burst of clicks closed it, G-05-18, since a fast second press arrives as WM_NCLBUTTONDBLCLK, which starts no move loop on a window that cannot be maximized; since quick 261216-moq both go through title_close_mark in apps/sucrose-setup/src/ui/mod.rs, which keeps the ghost Button and stops the left press on the element around it). Then append to the same bullet: A GPUI test cannot see the move loop (the test platform has no caption hit test, so simulate_click closes such a window with or without the stop); setup_title_close_mark_closes_on_one_click and uninstall_title_close_mark_closes_on_one_click send the press with Window::dispatch_event and assert that DispatchEventResult::propagate is false, the value gpui-pre-windows reads before it hands the press to DefWindowProc. Put code names in backticks as the bullet does. Change nothing else in the file.

Run the whole setup suite once with its output kept: cargo test -p sucrose-setup -j 4 --no-fail-fast redirected into target/vlog/261216-moq-setup-tests.txt; read it; every test binary must report 0 failed. Then the workspace gates: cargo fmt --all -- --check and cargo clippy --workspace --all-targets -- -D warnings (both must pass), and check that Cargo.toml, Cargo.lock and apps/sucrose-setup/Cargo.toml are unchanged against target/vlog/261216-moq-base.txt. Build the binary the maintainer's check starts: cargo build -p sucrose-setup (debug; first make sure tasklist.exe /FI "IMAGENAME eq sucrose-setup.exe" /NH lists none, since Windows locks a running executable) and confirm target/debug/sucrose-setup.exe is newer than the Task 1 commit.

Commit docs/GPUI.md only (LF) as docs(quick-261216-moq): record the title-bar close mark cause, fix and test. No push.
  </action>
  <verify>
    <automated>grep -c "not fixed in 05-101" docs/GPUI.md  [HEAD=1 EXPECT==0]</automated>
    <automated>grep -c "261216-moq" docs/GPUI.md  [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -c "uninstall_title_close_mark_closes_on_one_click" docs/GPUI.md  [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -c "DispatchEventResult::propagate" docs/GPUI.md  [HEAD=0 EXPECT>=1]</automated>
    <automated>cat target/vlog/261216-moq-setup-tests.txt 2>/dev/null | grep -c "test result: ok"  [HEAD=0 EXPECT>=1]</automated>
    <automated>test -s target/vlog/261216-moq-setup-tests.txt && ! grep -q "test result: FAILED" target/vlog/261216-moq-setup-tests.txt</automated>
    <automated>cargo clippy --workspace --all-targets -- -D warnings</automated>
    <automated>git diff --quiet "$(cat target/vlog/261216-moq-base.txt)" -- Cargo.toml Cargo.lock apps/sucrose-setup/Cargo.toml</automated>
    <automated>test target/debug/sucrose-setup.exe -nt apps/sucrose-setup/src/ui/mod.rs</automated>
  </verify>
  <done>docs/GPUI.md states the cause, the fix and the test technique and no longer calls the setup mark an open finding; the whole sucrose-setup suite passes (setup-tests.txt), workspace fmt and clippy are clean, no manifest or lockfile changed; target/debug/sucrose-setup.exe is built from the fix; one docs commit.</done>
</task>

<task type="checkpoint:human-verify" gate="blocking">
  <name>Task 3: One click on the uninstaller window's X on the real desktop (not-installed page, removes nothing), then G-05-18 resolved</name>
  <files>.planning/phases/05-m4-product-features/05-UAT.md (continuation only, after a pass; run files under target/quick-261216-moq/ and target/vlog/)</files>
  <precondition>Read-only, by the executor before returning the checkpoint: pwsh.exe -NoProfile -Command 'Test-Path (Join-Path $env:LOCALAPPDATA "Sucrose\App\files.json")' prints False (no Rust install for the uninstaller to find); tasklist.exe /FI "IMAGENAME eq sucrose-setup.exe" /NH lists no sucrose-setup.exe; file target/debug/sucrose-setup.exe names a PE32+ x86-64 executable (Windows' installer-detection elevation applies only to 32-bit programs, so no UAC prompt); git status --porcelain -- apps docs prints nothing. If the first check prints True, do not start anything: return the checkpoint with the Sandbox fallback below instead of O1..O3.</precondition>
  <action>Executor: check the precondition read-only, start nothing, write nothing, then return ## CHECKPOINT REACHED with the how-to-verify block below verbatim. The batch COORDINATOR runs O1 and O3, asks M1 in Turkish (the window by its visible title "Sucrose Undo"), and resumes the continuation with the run record: the maintainer's verbatim answer, the PID, whether that PID had ended at O3, and the scratch Setup log lines. Continuation, on the answer "Geçti" with the PID ended: in .planning/phases/05-m4-product-features/05-UAT.md change only the G-05-18 block at the end of the file so that its keys read, in this order: truth (unchanged), status: resolved, resolved_by: 261216-moq-PLAN.md, resolved_at: the date of the answer, reason (unchanged), severity (unchanged), test: 18, root_cause: one quoted paragraph from this plan's cause finding (the plain Button inside TitleBar's Drag area; HTCAPTION; gpui-pre-windows hands an unstopped press to DefWindowProc, whose move loop swallows the release; a fast second press arrives as WM_NCLBUTTONDBLCLK and got through; the setup window's mark was the same code) ending with the evidence: the two tests by name, which failed on the propagate assertion before the fix, and the maintainer's one-click check on the desktop (the not-installed page of target/debug/sucrose-setup.exe --uninstall with scratch data) with the verbatim answer and the PID that ended; artifacts: two entries, apps/sucrose-setup/src/ui/uninstall.rs (issue: title_bar's close mark was a Button that only prevented the default) and apps/sucrose-setup/src/ui/mod.rs (issue: the setup window's identical mark; title_close_mark now stops the press); missing: [] (unchanged); debug_session: "" (as the other blocks). Leave test 18's result, the Notes and the Summary counts as they are. Commit only that file (LF) as docs(quick-261216-moq): resolve G-05-18 after the maintainer's one-click check. On any other answer, or when the PID had not ended: do not edit 05-UAT.md; record the answer verbatim in the SUMMARY as FAIL with what O3 found, and stop (no further fix in this task). Either way the SUMMARY carries the run record and states that the Question page itself was not clicked on the desktop (the Sandbox showed the bug there; the title bar is the same on every page).</action>
  <what-built>Tasks 1 and 2: the setup and uninstaller windows' title-bar close marks stop the left press, so on Windows the release reaches the mark and one click closes the window (proven in GPUI tests by DispatchEventResult::propagate); target/debug/sucrose-setup.exe built from it.</what-built>
  <how-to-verify>
O1 (coordinator, before asking): from the repository root in WSL, mkdir -p target/quick-261216-moq/data; start target/debug/sucrose-setup.exe --uninstall (no other argument: not -s, not --relaunched, not --no-focus) in the background through the shell tool's own background mode (no nohup, setsid or &), with SUCROSE_DATA_DIR set to the Windows form of target/quick-261216-moq/data (wslpath -w) and WSLENV=SUCROSE_DATA_DIR. Note the PID from tasklist.exe /FI "IMAGENAME eq sucrose-setup.exe" /FO CSV /NH into target/vlog/261216-moq-pid.txt. Wait up to 30 s (a fresh build's first start can stall several seconds while the antivirus scans it) until the Setup log under target/quick-261216-moq/data has the lines "uninstall not installed" and "uninstall window starts" with page=NotInstalled. If the page is anything else (Question means a Rust install was found), end that PID at once with taskkill.exe /PID <pid> /F (only that PID, never by image name) and do not ask the maintainer: resume with outcome NOT RUN.

M1 (maintainer; present in Turkish, short):
"Kısa tıklama kontrolü (G-05-18). Ekranda 'Sucrose Undo' başlıklı küçük bir pencere açık: başlığında 'Sucrose yüklü değil' yazıyor ve altta yalnızca bir 'Kapat' düğmesi var. Bu, kaldırıcının 'yüklü değil' sayfası: bu makinede Rust kurulumu olmadığı için hiçbir şey kaldıramaz; C# kurulumunuza ve verilerinize dokunmuyor. Pencere önde değilse görev çubuğundaki düğmesiyle öne getirin (pencerenin içine tıklamayın). Sonra başlık çubuğunun sağ ucundaki X işaretine yalnızca BİR kez tıklayın ve iki saniye bekleyin (alttaki Kapat düğmesine değil). Pencere o tek tıklamayla kapandıysa 'Geçti' yazın; kapanmadıysa ne olduğunu yazın (gerekirse birkaç kez daha tıklayabilirsiniz, kapanmazsa ben kapatırım)."
(If the OS language is English the heading reads "Sucrose is not installed" and the button "Close".)

O3 (coordinator, after the answer): tasklist.exe /FI "PID eq <pid>" /NH must show no sucrose-setup.exe (the window's process ends when its window closes). If it still runs, end it with taskkill.exe /PID <pid> /F and note that. Copy the Setup log lines from "uninstall mode" to the end into the run record. Nothing else is cleaned up outside target/.

Sandbox fallback (only when the precondition found App\files.json): do not run anything on the desktop. Return the checkpoint asking the coordinator to add one step to the next Windows Sandbox run of the uat-11c.wsb pattern (05-108-SUMMARY runbook, target/sandbox/round-e) with packages built from this fix: after C:\Trial\steps\8-uninstall-window.cmd opens the uninstaller window on its question page, click its title-bar X exactly once before anything is removed; it must close. G-05-18 then stays open until that run.
  </how-to-verify>
  <resume-signal>The coordinator resumes with the run record: the maintainer's verbatim answer ("Geçti" or a description), the PID, whether it had ended at O3, and the Setup log lines; or outcome NOT RUN with the reason.</resume-signal>
  <verify>
    <automated>grep -A2 "gap_id: G-05-18" .planning/phases/05-m4-product-features/05-UAT.md | grep -c "status: resolved"  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c "resolved_by: 261216-moq-PLAN.md" .planning/phases/05-m4-product-features/05-UAT.md  [HEAD=0 EXPECT==1]</automated>
    <automated>git show "$(cat target/vlog/261216-moq-base.txt)":.planning/phases/05-m4-product-features/05-UAT.md > target/vlog/261216-moq-uat-base.md && diff -q <(sed -n '1,/gap_id: G-05-18/p' target/vlog/261216-moq-uat-base.md) <(sed -n '1,/gap_id: G-05-18/p' .planning/phases/05-m4-product-features/05-UAT.md)</automated>
  </verify>
  <done>The three gates above run in the continuation after the answer "Geçti" (the last one: nothing before the G-05-18 block differs from the base commit). On "Geçti": the maintainer closed the uninstaller window with one click on its X, its process ended, the G-05-18 block reads resolved with this quick id, root cause and evidence, everything before the block is byte-identical to the base, one docs commit. On any other outcome: 05-UAT.md untouched, the SUMMARY records the answer verbatim as FAIL or NOT RUN.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| user pointer -> setup and uninstaller windows | a press on the title bar is turned into a click or a window move; no data crosses |
| test run on the maintainer's machine -> the real install and data | Task 3 starts the real uninstaller program on the maintainer's desktop, where the C# install and the maintainer's data live |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-moq-01 | Tampering | Task 3 run of sucrose-setup.exe --uninstall on the maintainer's desktop | high | mitigate | The precondition reads that %LOCALAPPDATA%\Sucrose\App\files.json does not exist, so rust_install_present is false and the window opens on the not-installed page, which offers only Close (T-05-191: a C# install is never removed); the program runs from target/debug, so runs_from_root is false and no temporary copy or self-delete happens; no -s, no --relaunched; O1 checks page=NotInstalled in the scratch log and ends the PID without asking when it is anything else; SUCROSE_DATA_DIR points the log at target/ |
| T-moq-02 | Elevation of privilege | Task 3 start of a program named setup | medium | mitigate | The binary is PE32+ x86-64 (checked by the precondition), so Windows' installer-detection elevation does not apply; the manifest asks for no administrator rights; no UAC is accepted in this task |
| T-moq-03 | Tampering | UninstallDialog::may_close during a removal | medium | mitigate | The close mark keeps calling may_close; uninstall_title_close_mark_closes_on_one_click asserts that a stopped press and release on the Removing page leave the window open, so a half-removed install cannot come from this change |
| T-moq-04 | Denial of service | the close mark stops the press | low | accept | The press on the X no longer starts a window move; the rest of the title bar still moves the window, as on every OS's own close button |
| T-moq-SC | Tampering | npm/pip/cargo installs | high | mitigate | No package install and no new crate, feature or dependency; Task 2 checks that Cargo.toml, Cargo.lock and apps/sucrose-setup/Cargo.toml are unchanged against the base commit |
</threat_model>

<verification>
- cargo test -p sucrose-setup -j 4 --lib title_close_mark_closes_on_one_click: both tests failed on the propagate assertion before the fix (target/vlog/261216-moq-red.txt) and pass after it (green.txt).
- cargo test -p sucrose-setup -j 4 --no-fail-fast passes (setup-tests.txt); cargo fmt --all -- --check and cargo clippy --workspace --all-targets -- -D warnings pass; no manifest or lockfile changed.
- docs/GPUI.md records the cause, the fix and the test technique.
- The maintainer's one click on the uninstaller window's X closed it on the real desktop; its process ended; G-05-18 is resolved in 05-UAT.md and nothing before that block changed.
- Commits on develop-rust (fix, docs, UAT), no push; .planning/STATE.md untouched by the executor.
</verification>

<success_criteria>
- One click on the title-bar X closes the uninstaller window (and the setup window), on Windows as in the tests, because the press no longer reaches DefWindowProc's caption handling.
- Two GPUI tests guard it through the dispatch result gpui-pre-windows reads, and their RED run proved they catch this defect.
- The maintainer confirmed the one-click close on the real desktop without anything being removed or elevated; G-05-18 is resolved with the evidence.
</success_criteria>

<output>
Create .planning/quick/261216-moq-g-05-18-a-single-click-on-the-uninstaller-window-s-title-bar/261216-moq-SUMMARY.md when done: the RED and GREEN outputs, the commit hashes, every gate with its result, the run record of Task 3 (answer verbatim, PID, log lines), what was only read (the Windows non-client path in gpui-pre-windows, not run), and that test 17's earlier pass is not explained by the code.
</output>
