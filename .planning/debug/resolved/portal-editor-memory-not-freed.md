---
status: resolved
trigger: "Portal'da özellik düzenleyicisi kullanılıp kapatıldıktan sonra bellek geri bırakılmıyor (04-56: +152 MB WS, +352 MB private); kapanışta \"Geçersiz pencere işleci\" hataları var"
created: 2026-11-29T00:00:33.000Z
updated: 2026-11-29T01:52:00.000Z
resolved: 2026-11-29T01:52:00.000Z
goal: find_and_fix
---

## Current Focus
<!-- OVERWRITE on each update - reflects NOW -->

hypothesis: H2 and H3 confirmed; the second fix (hide, then close) passed the maintainer check and is committed (3b47c91a)
bug_class: Bohrbug (leak, "window not found"); timing-dependent (vsync RedrawWindow race of the dependency)
next_action: none - resolved 2026-11-29

reasoning_checkpoint:
  hypothesis: "Window::remove_window on the active window logs 'window not found' because GPUI forgets the window before its HWND is hidden; the lone 0x80070578 is the dependency's vsync thread calling RedrawWindow on a destroyed, still listed HWND."
  confirming_evidence:
    - "maintainer log: one 'handling active status change ... window not found' per focused editor close and one at the main close; source: cx.windows.remove runs before WindowsWindow::drop hides/destroys the HWND, and handle_activate_msg spawns the callback"
    - "file/line logging: the 0x80070578 line is gpui-pre-windows platform.rs:480 (vsync RedrawWindow), 2 of 15 main window closes with no focus"
  falsification_test: "if hiding first does not deliver the deactivation while the window exists, the maintainer check still logs 'window not found'; if the vsync race is not the source, main closes without window removal still log 0x80070578"
  fix_rationale: "hide the window while GPUI still has it (deactivation handled), remove it afterwards; never destroy the Portal's own window (quit with it hidden), so the vsync thread never sees a dead HWND at exit"
  blind_spots: "the focused deactivation order on real Windows is not machine-checked (no activation allowed): unit test simulates it, ShowWindow's synchronous delivery is from the Win32 contract; focused handle count; macOS and Linux not built here"
  candidate_causes:
    - "code (our Portal): remove_window called directly on a shown window (close.rs of round 1, Escape, tray hint) - confirmed by source"
    - "code (dependency): removal from App before the HWND is hidden; vsync list pruned only on a posted message - confirmed"
    - "environment (timing): vsync tick landing between DestroyWindow and list pruning - measured 2/15 main, 2/30 editor closes"
  and_gate: "yes for 'window not found' - the window being active AND removed from GPUI before it is hidden; yes for 0x80070578 - a destroyed listed HWND AND a vsync tick before the pruning message"


## Symptoms
<!-- Written during gathering, then IMMUTABLE -->

expected: After the properties editor (the small "Sucrose Property" window that Customize opens) is closed, the Portal's memory is within 10 MB working set of a Portal that never opened it (D-18, the editor releases its resources; outcome rule of plan 04-56). Closing a window logs no ERROR lines.
actual: Plan 04-56 (release dee5b1ee, Windows, Portal process only, 80 s series at 500 ms, median after 20 s warm-up): never opened 111 MB working set / 103 MB private; editor open (all-controls fixture through the measurement switch) 125 / 122 MB; closed after use 263 / 455 MB (+152 MB working set, +352 MB private above never opened).
errors: Portal log of 04-56 Parts D and P (target/round-c-logs/partDP/Portal.2026-11-28.log): 35 ERROR lines, 26 x "Geçersiz pencere işleci. (0x80070578)" and 9 x "Geçersiz pencere işleci (0x80040102)" (invalid window handle), in 9 bursts at 23:02:35, 23:06:16, 23:10:15, 23:10:17, 23:11:15, 23:17:09, 23:18:55, 23:21:00, 23:23:13 UTC; 9 "editor placed" lines, so one burst per editor window, most likely on closing. No visible effect was reported.
reproduction: Open the properties editor from Customize, use it, close it, then sample the Portal process. 04-56 measured with "cargo xtask measure --portal-steady"; the editor can be opened without input through SUCROSE_MEASURE_EDITOR (value all-controls in 04-56). Scratch data of that run: target/round-c, target/round-c-lib; series in target/measure/round-c-*.json.
started: First measured in plan 04-56 on 2026-11-29 (the editor is new in Round C, plans 04-48..04-53). The same "invalid window handle" ERROR lines (six of them) were already logged when the main Portal window closed, before the editor existed (03-37 and 03-38 SUMMARYs; docs/MEASUREMENTS.md M2 paging paragraph).

Known limits of the reading (from 04-56): the closed-after-use Portal had been driven by the maintainer for about 29 minutes (Display Preferences, theme changes, Settings, nine editor uses), while the never-opened and editor-open series were fresh Portals a few minutes old; one run each. The excess is therefore not yet attributed to the editor.

Pointers: .planning/phases/04-m3-engines-and-the-wallpaper-api/04-56-SUMMARY.md (findings 1 and 2, L1, L8), docs/MEASUREMENTS.md (row "Portal with the properties editor"), apps/sucrose-portal/src/app/editor.rs, apps/sucrose-portal/src/app/editor/controls.rs, apps/sucrose-portal/src/main.rs, docs/GPUI.md.

## Eliminated
<!-- APPEND only - prevents re-investigating -->

- hypothesis: the editor view, its controls or its tasks stay referenced after the window closes (our code)
  evidence: 9 open/close cycles closed by Window::remove_window leave gpu_local at 41 -> 44 MB, private 103 -> 105 MB and Rust heap flat; the same editor, controls and tasks ran in every cycle
  timestamp: 2026-11-29T00:16
- hypothesis: iGPU driver or D3D caching, glyph atlas or heap retention that any second window would cause
  evidence: same app-close run (9 windows created and destroyed) stays within +3 MB private and +5 MB working set of never opened; heap committed minus allocated stays 2-3 MB in every variant
  timestamp: 2026-11-29T00:16

- hypothesis: the 0x80070578 at main window close is a Portal call (or a GPUI call on our behalf) on the destroyed HWND during teardown
  evidence: with file and line logging it is gpui-pre-windows platform.rs:480, the RedrawWindow of the VSyncProvider thread over every listed window
  timestamp: 2026-11-29T01:08

## Evidence
<!-- APPEND only - facts discovered -->

- timestamp: 2026-11-29T00:01
  checked: target/round-c-logs/partDP/Portal.2026-11-28.log around every "editor placed" line
  found: one burst per editor window, in the order 0x80070578, [0x80070578,] 0x80040102 (DRAGDROP_E_INVALIDHWND), 0x80070578; empty log target (gpui's log_err through the log bridge)
  implication: the 0x80040102 line is a RevokeDragDrop on a destroyed HWND, followed by DestroyWindow on the same dead HWND

- timestamp: 2026-11-29T00:03
  checked: gpui-pre-windows 0.3.12 window.rs (WindowsWindow::drop, register_drag_drop, WindowsDragDropHandler), events.rs (handle_close_msg, handle_destroy_msg); gpui-pre 0.3.12 window.rs on_close; gpui-component 0.10.0 title_bar.rs
  found: the title-bar X on Windows is a window_control_area(Close) - the OS posts WM_CLOSE; with no should_close callback (the editor has none) DefWindowProc destroys the HWND, and GPUI drops the platform window only afterwards (on_close spawns remove_window). WindowsWindow::drop then calls ShowWindowAsync, RevokeDragDrop and DestroyWindow on the dead HWND. register_drag_drop hands OLE a COM object holding Rc<WindowsWindowInner> that only RevokeDragDrop releases ("it won't release until we call RevokeDragDrop"). WindowsWindowInner owns the per-window DirectXRenderer and its DirectXAtlas. Window::remove_window (the editor's Escape path) drops the platform window while the HWND is alive, so it revokes correctly.
  implication: two close paths with different outcomes; the OS path predicts both the ERROR lines and a per-close leak of the window state

- timestamp: 2026-11-29T00:04
  checked: web search (Microsoft RegisterDragDrop/RevokeDragDrop docs, Wine ole32 dragdrop tests)
  found: RegisterDragDrop AddRefs the target and only RevokeDragDrop releases it; revoking after the window is destroyed returns DRAGDROP_E_INVALIDHWND
  implication: supports H1; still to be measured on this machine

- timestamp: 2026-11-29T00:05
  checked: .planning/debug/knowledge-base.md (MemPalace not available)
  found: no entry about memory, windows close or GPUI
  implication: no known-pattern candidate

- timestamp: 2026-11-29T00:08
  checked: target/debug-portal-mem/run.ps1 smoke: release build of HEAD plus a temporary uncommitted cycle hook in app.rs, synth scratch data (target/debug-portal-mem/data) with the all-controls fixture, --no-focus, editor opened once and closed by PostMessage(WM_CLOSE) (what the X button posts)
  found: exactly the three ERROR lines 0x80070578, 0x80040102, 0x80070578 at the close; private 103 -> 119 MB, gpu_local 41 -> 54 MB and stays for 20 s
  implication: the 04-56 ERROR burst comes from the OS-initiated close

- timestamp: 2026-11-29T00:16
  checked: three fresh Portals, same build and data, 9 cycles each (open 5 s, close, 4 s settle, 20 s idle); DXGI video memory and heap read in process, process counters every 1 s
  found: never opened 109 MB WS / 103 MB private / 435 handles, gpu_local 41 MB flat. Closed by WM_CLOSE: 200 / 237 MB, 511 handles, gpu_local 41 -> 145 MB, a constant +11.6 MB step per close, 3 ERROR lines per close. Closed by remove_window: 113 / 105 MB, 438 handles, gpu_local 41 -> 44 MB, no ERROR line before the main window closes. Rust heap_allocated 45 -> 47 MB at most
  implication: H1 confirmed - only the OS close path leaks; the leak is GPU-side per window (swap chain, path textures, atlas textures), matching a never-dropped DirectXRenderer

- timestamp: 2026-11-29T00:45
  checked: fix (close.rs) in a release build, same runs again plus main-window close with the editor open; official cargo xtask measure series (never / open / closed after one close) without any experiment code; CI checks
  found: see Resolution.verification; experiment hook removed from app.rs (target/release built after its removal); scratch scripts and series stay under target/debug-portal-mem and target/measure/editor-fix-*.json
  implication: fix verified by machine; awaiting the maintainer's real-use check

- timestamp: 2026-11-29T00:58
  checked: maintainer human-verify of the uncommitted fix (focused start, three editor use/close cycles, main window closed with X; logs in target/debug-portal-mem/runs/maintainer-1)
  found: NOT confirmed. Memory passed (baseline 111 / 103 MB, after 3 closes 118 / 106 MB, handles 441 -> 477). ERROR lines: one "handling active status change for window WindowId(2vN): window not found" per editor close, then at main window close one more for WindowId(1v1) and one 0x80070578. No 0x80040102. The 04-56 log has no "active status change" line
  implication: the memory criterion holds; the "no ERROR lines" criterion fails with two different lines

- timestamp: 2026-11-29T01:05
  checked: gpui-pre 0.3.12 window.rs (on_active_status_change, remove_window), app.rs (update_window_erased trail); gpui-pre-windows 0.3.12 events.rs (handle_activate_msg), window.rs (Drop for WindowsWindow), platform.rs (run_foreground_task, close_one_window, vsync thread); gpui-pre queue.rs
  found: remove_window drops the Window from App.windows first; WindowsWindow::drop then posts ShowWindowAsync(SW_HIDE) and spawns RevokeDragDrop + DestroyWindow, so the window is still visible (and active, when it had the focus) after GPUI forgot it. Destroying it delivers WM_ACTIVATE(inactive) while WindowsWindowInner and its callbacks are alive; handle_activate_msg spawns the callback, whose handle.update fails with "window not found" and is logged by log_err (window.rs, on_active_status_change). Foreground tasks are FIFO (one priority)
  implication: H2 explains the line for every remove_window of an active window: the close fix's X / Alt+F4 path, and the Escape path and tray-hint closes that already existed. The earlier automated runs never activate a window, so they could not show it

- timestamp: 2026-11-29T01:06
  checked: handle counts in the earlier samples.csv files (target/debug-portal-mem/runs, no input, --no-focus)
  found: never opened 435-439; after closes 449 -> 438-442 and flat over 9 cycles (fix-os-close-1 ends at 438, app-close-1 at 438); only the leaking WM_CLOSE run grew per cycle (511 after 9)
  implication: without input there is no per-cycle handle growth; the maintainer's +36 (441 -> 477, focused, with use) is not answered by this data and needs two samples at different cycle counts in a focused run

- timestamp: 2026-11-29T01:07
  checked: temporary file/line logging in sucrose-log (restored afterwards), target/debug-portal-mem/main-close.ps1: 15 fresh --no-focus Portals of the round-1 fix, main window closed by posted WM_CLOSE (run main-close-diag)
  found: 2 of 15 closes logged one "(0x80070578)" line, both from gpui-pre-windows-0.3.12 platform.rs:480 (vsync RedrawWindow); exit code 0 in all. A destroyed window stays in raw_window_handles until WM_GPUI_CLOSE_ONE_WINDOW is processed, and the renderer teardown runs in between
  implication: H3 confirmed; it is a timing race of the dependency for every window destroy, not a call of ours

- timestamp: 2026-11-29T01:12
  checked: by source, the other close paths (Escape in controls.rs, the tray-hint closes in app.rs) - they called Window::remove_window directly
  found: same order as the round-1 close: a focused window is removed from App before its HWND is hidden, so they log the same "window not found" line (not observed at runtime; the 04-56 log has no such line, so Escape was not used there while focused)
  implication: every close path must go through the same order; HEAD already had the problem for Escape

- timestamp: 2026-11-29T01:16
  checked: final fix plus a temporary cycle hook in app.rs (removed afterwards), target/debug-portal-mem/cycles.ps1: 30 editor open/close cycles by posted WM_CLOSE, --no-focus (run hide-close-cycles)
  found: video memory 43-44 MB after every cycle, heap 45 MB flat, after 30 closes and 20 s idle 114 MB working set / 106 MB private; handles between 437 and 455 the whole run (439-447 at the end), no growth per cycle; 2 of 30 closes logged the platform.rs:480 line; the main close at the end logged nothing, exit code 0
  implication: the leak stays fixed with the new order; handle count has no per-cycle growth without input; the vsync race also occurs on editor closes (about 1 in 15) and cannot be removed from our side

- timestamp: 2026-11-29T01:22
  checked: main-close.ps1 with the final close code: 30 main window closes (run main-close-quit), 15 with the editor open (main-close-editor-open), 6 more on the final full-workspace release build (final-main-close-editor-open)
  found: 0 ERROR lines in 51 closes, exit code 0 in all (before: 2 of 15 logged)
  implication: quitting with the Portal window hidden removes the main-close line

- timestamp: 2026-11-29T01:28
  checked: final release build, official series (cargo xtask measure, measure.ps1 -Mode closed, target/measure/editor-fix2-closed.json)
  found: closed after one close 114 MB working set median (peak 116), 105 MB private (peak 107); never opened 109 / 102; no ERROR line, exit code 0
  implication: inside the 10 MB working set bound

- timestamp: 2026-11-29T01:40
  checked: second maintainer check, run by the orchestrator (target/debug-portal-mem/verify.ps1, release build of the final fix, focused start, 2 s memory sampler; logs and series in target/debug-portal-mem/runs/maintainer-2). Steps given - open the "Sucrose Property" window three times and close it with X, Alt+F4 and Escape (clicking an empty spot first), then close the main window with X
  found: baseline (editor never opened) 114 MB working set, 104 MB private, 465 handles; after the three editor closes, main window open, 118 MB (+4), 107 MB (+3), 473 handles (488 while an editor was open, back down after the close, no growth per close); private peaked about 150 MB while an editor was opening; main window closed with X, the Portal exited (last sample 120.0 MB, 108.4 MB, 469 handles). Portal log of the whole run - 0 ERROR lines (not even the residual 0x80070578), 3 "editor placed" lines. Maintainer replies (Turkish) - "C" (choice on the residual race: accept and also report it) and "başla" before the run, "bitti" during it, "kapattım" at the end; they did not literally say "onaylandı"; asked to mention any flicker or odd focus, they mentioned none
  implication: both outcome criteria hold in focused real use (working set +4 MB, no ERROR line); the focused deactivation order, not machine-checked before, logs nothing; the handle question is answered (no per-close growth)

- timestamp: 2026-11-29T01:45
  checked: (time approximate) orchestrator gate on the working tree after the maintainer check
  found: cargo xtask ci exit 0, 2057 tests passed, 0 failed, 41 ignored; only docs changed afterwards
  implication: the committed code is the tested code

- timestamp: 2026-11-29T01:49
  checked: upstream report (the orchestrator posted it after the maintainer approved the exact text; comment read back with a read-only gh api call)
  found: comment https://github.com/zed-industries/zed/issues/66369#issuecomment-7249032233 on the existing open issue zed-industries/zed 66369 (Windows - closing an active window logs "window not found" and "Invalid window handle"); no new issue, it already covered both log lines. The comment adds the leak evidence (failed RevokeDragDrop leaks the window), the measurements, a possible fix and the app-side workaround
  implication: residual (C) is reported; nothing else is pending outside the repository

## Resolution
<!-- OVERWRITE as understanding evolves -->

root_cause: (A, memory and the six-line burst) AND of: the Portal let the OS close its windows, so DefWindowProc destroyed the HWND first; gpui-pre-windows 0.3.12 revokes the drag-and-drop target only in WindowsWindow::drop, after that - the revoke fails, OLE keeps the window state, renderer and atlas are never released. (B, "window not found") AND of: Window::remove_window drops the window from App while its HWND is still shown; the window is active, so its destroy delivers WM_ACTIVATE inactive to a window GPUI no longer has (every remove_window of a focused window: round-1 close, Escape, tray hint). (C, the remaining 0x80070578) race in gpui-pre-windows: its vsync thread calls RedrawWindow on a destroyed HWND that is still listed until a posted message is processed.
fix: apps/sucrose-portal/src/close.rs - close_window (editor) and close_portal (Portal window): hide the window from a task (new Platform::hide_window, ShowWindow on the owning thread, never while App is borrowed), 50 ms later remove it through GPUI (editor) or quit the app with it alive (Portal window). Should-close handlers call them and answer false; Escape and the tray-hint closes use them too. No dependency patched, no log filter. (C) is removed for the Portal window; for editor closes it remains (about 1 in 15) and needs a change in the dependency.
oracle_type: derived (a close request is answered false; the window is hidden first and stays in GPUI until the settle time has passed); runtime oracle specified (04-56 outcome rule: within 10 MB working set of never opened, no ERROR lines)
verification:
  target_test: { result: pass, tests: ["close::tests (3: hidden then closed, deactivation reaches a window GPUI still has, double close)", "app::editor::tests::a_close_request_removes_the_editor_window_through_gpui", "app::editor::tests::escape_closes_the_editor_window_the_same_way", "app::tests::a_close_request_without_the_tray_hint_keeps_the_portal_window_from_being_destroyed", "sucrose-platform os_windows::tests::hide_window_hides_a_window_of_this_thread_and_no_other_threads_window"], red_before_fix: true }
  mutation_check: { result: pass, note: "no cargo-mutants; 3 hand mutants", mutant_killed: "no settle time (3 tests fail); Escape removes directly (1 fails); Portal window removed instead of quit (1 fails) - all killed" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: true }
  adjacent_tests: { result: pass, suites_run: ["cargo fmt --all --check", "cargo clippy --workspace --all-targets -- -D warnings", "cargo test --workspace --no-fail-fast (all pass)"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, note: "mutants restoring the old order fail the tests; main window close logged 2/15 before and 0/51 after" }
  runtime: "30 editor closes: 114 / 106 MB, video 44 MB, 2 dependency-race lines; 51 main window closes: 0 lines, exit 0; official closed series 114 / 105 MB (never 109 / 102). The focused deactivation was checked by the maintainer run (no window-not-found line)"
  guardrail_verdict: accepted (with the documented residual race C on editor closes)
  human_verify: "round 1 failed (memory passed; ERROR lines remained, Evidence 2026-11-29T00:58); round 2 passed (Evidence 2026-11-29T01:40: working set 114 -> 118 MB, 0 ERROR lines, no flicker or focus problem mentioned). The maintainer did not literally write a confirmation word; the result rests on the run's criteria and their replies"
files_changed: [apps/sucrose-portal/src/close.rs, apps/sucrose-portal/src/app.rs, apps/sucrose-portal/src/app/editor.rs, apps/sucrose-portal/src/app/editor/controls.rs, apps/sucrose-portal/src/main.rs, apps/sucrose-portal/Cargo.toml, Cargo.lock, crates/sucrose-platform/src/lib.rs, crates/sucrose-platform/src/os_windows.rs, docs/ARCHITECTURE.md, docs/GPUI.md, docs/MEASUREMENTS.md]
fix_commit: 3b47c91a
commit_note: "one fix commit (3b47c91a, the files_changed), then the session, knowledge base and STATE.md in the docs commit; this file is matched by .gitignore ([Dd]ebug/) and was added with git add -f like the other resolved sessions. Not pushed"
residual_decision: "maintainer 2026-11-29, option C: accept the dependency's vsync race on editor closes (no patch, no fork, no log filter) and report it upstream"
upstream_report: "done 2026-11-29: comment https://github.com/zed-industries/zed/issues/66369#issuecomment-7249032233 on the existing issue https://github.com/zed-industries/zed/issues/66369 (open), posted by the orchestrator after the maintainer approved the text; no new issue"
related_findings:
  - "Linux (out of scope, not run): gpui-component's title-bar X calls window.remove_window() without asking should-close, so the tray hint (UI-05) would be skipped there"
  - "Not reproduced: how much of the 04-56 +352 MB private came from other activity or from editor interaction; the controlled runs used no interaction, and the maintainer run did not cover the earlier 29 minutes of other use"
  - "Residual (C): the vsync thread's 'invalid window handle' line can still appear on an editor close (2 of 30 measured); accepted and reported upstream (upstream_report). Re-check the issue when gpui-pre-windows is updated"
prevention:
  five_whys_code: "why was memory kept? the OS destroyed the HWND before GPUI dropped the window, so the drop target could not be revoked -> why did the OS destroy it? the editor had no should-close handler and the main window handler answered true whenever no tray hint was due; the Portal relied on the default close -> why was that possible? nothing said that a GPUI window on Windows must not be destroyed by the OS (no rule in docs/GPUI.md, the framework allows the default)"
  five_whys_environment: "why was it found only in 04-56? the same ERROR lines at the main window close were seen in 03-37 -> why not followed up? the process ends there, so the leak had no effect and the lines were kept as an untriaged concern -> why did automated runs not show the focus line? they start without focus and the GPUI test platform has no native window"
  why_not_caught: "no gate existed for this class: the test platform runs no Win32 close path, no check reads the Portal log for ERROR lines after closing a window, and memory after closing a second window was first measured in 04-56 (which is what found it); the 03-37 'invalid window handle' blocker was recorded but not triaged"
  recurrence_guard: "tests apps/sucrose-portal/src/close.rs (a_window_is_hidden_first_and_closed_a_moment_later, the_deactivation_the_hide_causes_reaches_a_window_gpui_still_has, a_second_close_before_the_window_is_gone_is_harmless), app/editor.rs (a_close_request_removes_the_editor_window_through_gpui, escape_closes_the_editor_window_the_same_way), app.rs (a_close_request_without_the_tray_hint_keeps_the_portal_window_from_being_destroyed), sucrose-platform os_windows.rs (hide_window_hides_a_window_of_this_thread_and_no_other_threads_window); the close rule in docs/GPUI.md; KB pattern. Limit: nothing fails the build if a future new window skips on_window_should_close"
