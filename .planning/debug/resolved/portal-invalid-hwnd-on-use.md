---
status: resolved
trigger: "Portal logs \"ERROR : Geçersiz pencere işleci. (0x80070578)\" once when a theme is Used while a Sucrose Property window is open (UAT test 6, 2026-12-02, target/uat-04-logs/Portal.2026-12-02.log 00:15:47Z; see deferred-items.md; upstream zed-industries/zed#66369, longbridge/gpui-kit#3795)"
created: 2026-12-02T00:37:12.177Z
updated: 2026-12-02T00:51:20Z
goal: find_and_fix
symptoms_prefilled: true
bug_class: Mandelbug (timing race in a dependency, about 1 in 15 editor closes; deterministic code path)
---

## Current Focus

known_pattern_candidate: "portal-editor-memory-not-freed - residual race (C): gpui-pre-windows vsync thread RedrawWindow on a destroyed but still listed HWND (one 0x80070578 line, timing dependent)"
hypothesis: "CONFIRMED (static analysis): the line is race (C) of portal-editor-memory-not-freed, triggered by the maintainer closing the first editor window by hand at about 00:15:47.5Z (1.5 s after the Use, to repeat the test); the Use itself does nothing to the editor window."
test: done (static analysis; no desktop run needed)
expecting: n/a
next_action: "none: resolved by maintainer verdict A (accept and document, 2026-12-02); session archived to .planning/debug/resolved/"
decision: "maintainer verdict A, 2026-12-02 (asked by the orchestrator at 00:48Z): accept and document; not chosen: B keep the editor window alive hidden, C log filter, D upstream only, E sucrose-log file:line"
reasoning_checkpoint:
  hypothesis: "One vsync tick of gpui-pre-windows 0.3.12 (platform.rs:466-480) called RedrawWindow on the first editor's HWND after DestroyWindow (window.rs:629, run from WindowsWindow::drop after close.rs removed the window) and before WM_GPUI_CLOSE_ONE_WINDOW pruned raw_window_handles (events.rs:338-345, platform.rs:1292-1305); the window was closed by the maintainer (X, Alt+F4 or Escape -> close.rs close_window) at about 00:15:47.5Z."
  confirming_evidence:
    - "editor.rs:917-1013: 'editor placed' is logged only when a new editor window is created; the reuse path returns before it. The log has 'editor placed' at 00:15:49.97Z (window opened about 00:15:49.67Z, the service's 'properties opened' at 00:15:49.669Z), so the first editor (00:15:12.96Z) was gone before 00:15:49.67Z"
    - "the only removal paths of the editor are close.rs close_window from its should-close handler (editor.rs:332) and Escape (controls.rs:742); app.rs forwards only Properties/PropertiesBlob/PropertiesFailed/PropertyFileResult to the editor and its on_event (editor.rs:483-511) never closes; nothing reacts to Use or runtime changes with a window operation"
    - "04-UAT.md test 6 note: 'First try: the maintainer opened Customize but changed no value ...; repeated' - the close between the two tries is the step the maintainer took; the log shows Use video 00:15:46.06Z, ERROR 00:15:47.56Z, Use web 00:15:49.16Z, new editor 00:15:49.67Z"
    - "empty tracing target: gpui-pre-util 0.3.12 log_error_with_caller (lib.rs:306-335) sets target to '' when the source path has no 'crates/' (registry sources), matching 'ERROR : ...'; the prior session's file/line logging put this exact line at gpui-pre-windows platform.rs:480 (vsync RedrawWindow), measured 2 of 30 editor closes"
    - "rate fits: this UAT run created 7 editor windows (7 'editor placed' lines), so at least 6 closes before the Portal exit, one ERROR line"
  falsification_test: "a Portal log with this line and no editor close in the preceding second (e.g. a run where Use is clicked repeatedly with the editor open and never closed, with file/line logging showing a site other than platform.rs:480)"
  fix_rationale: "not applied: the cause is the dependency race the maintainer accepted on 2026-11-29 (no patch, no fork, no log filter); orchestrator note 3 requires a decision checkpoint"
  blind_spots: "the close time is inferred (the service logs CloseProperties/EditorClosed only when a working copy is written, and none was, since no value was changed); the file:line of this particular line was not logged (sucrose-log does not print file/line)"
  candidate_causes:
    - "code (dependency): vsync list pruned only by a posted message after DestroyWindow - race (C)"
    - "code (app): a Use/runtime path that closes or replaces the editor window - eliminated by reading app.rs/editor.rs/close.rs/display.rs"
    - "environment (other HWND): another window of the Portal created/destroyed on Use, or a renderer window - eliminated (only two GPUI windows; renderer HWNDs belong to other processes and are not in raw_window_handles)"
  and_gate: "yes: a destroyed editor HWND still in raw_window_handles AND a vsync tick before the WM_GPUI_CLOSE_ONE_WINDOW is processed (same as (C)); the Use is not a contributing condition"

## Symptoms

expected: Using another theme while a "Sucrose Property" window (the properties editor) is open in the Portal writes no ERROR line to the Portal log.
actual: The Portal logged one `ERROR : Geçersiz pencere işleci. (0x80070578)` (Turkish Windows message for "invalid window handle", HRESULT 0x80070578 = ERROR_INVALID_WINDOW_HANDLE; the tracing target is empty, so the line comes from a dependency's log call, most likely gpui) 1.5 s after a Use of another theme while a property window was open. No visible effect was reported. Maintainer confirmed these symptoms on 2026-12-02.
errors: target/uat-04-logs/Portal.2026-12-02.log line 14: `2026-12-02T00:15:47.561394Z ERROR : Geçersiz pencere işleci. (0x80070578)`. The only ERROR line of the Portal log in that run.
reproduction: UAT test 6 of /gsd-verify-work 4 (2026-12-02), release build in target/release, scratch data dir target/uat-04, logs copied to target/uat-04-logs (Portal, Service, Renderer-0, CefRenderer-0). Timeline from the logs: 00:15:13.26Z Portal `editor placed ... agree=false` (first property window of the run, for the web theme "Sucrose fixture: all controls", folder all-controls, on CEF); 00:15:46.057Z Service `engine chosen kind=Video ... engine=Mpv` + `theme used kind=Some(Video) transition=Restart` (Use of the video theme "stretch-square"); 00:15:46.21-46.31Z renderer restart, mpv started; 00:15:47.561Z Portal ERROR line; 00:15:47.92Z mpv `playback started`; 00:15:49.16Z Use of the web theme again (CEF), 00:15:49.67Z Service `properties opened folder=all-controls`, 00:15:49.97Z Portal `editor placed ... agree=true` (a property window again). Seen once; not reproduced on purpose yet.
started: First seen in UAT test 6 on 2026-12-02. The editor-close ERROR bursts of 04-56 (26 x 0x80070578 and 9 x 0x80040102, one burst per editor close) were fixed in debug session portal-editor-memory-not-freed (commit 3b47c91a); that session left one known residual race, (C) below, accepted by the maintainer.

## Orchestrator Notes

- Prior art (read first): .planning/debug/knowledge-base.md entry "portal-editor-memory-not-freed" (root causes A, B, C; C = the dependency's vsync thread calls RedrawWindow on a destroyed HWND that is still listed, one 0x80070578 line, timing dependent; "(C) stays for editor closes, accepted by the maintainer and reported upstream (zed-industries/zed issue 66369)"), .planning/debug/resolved/portal-editor-memory-not-freed.md, and the "Closing windows on Windows" paragraph of docs/GPUI.md (line ~69: the race, 2 of 30 editor closes measured, "the maintainer accepts it, so the dependency is not patched").
- Related upstream reports named by the maintainer: zed-industries/zed#66369 (the maintainer takes part in it) and longbridge/gpui-kit#3795 (the VSync RedrawWindow loop of gpui-pre-windows without an IsWindow guard).
- Open question this session must answer first: is this line the same race (C) on a new trigger (the Use closes or replaces the open editor window through close.rs, or the maintainer closed the editor by hand about 1.5 s after the Use), or a different window/path (some other window or HWND created or destroyed on Use)? The 1.5 s gap does not match the 50 ms hide-before-remove delay of close.rs, so check what the Portal does with an open editor on Use and on the service's status/property messages.
- Maintainer chose static analysis first. Any desktop run needs the maintainer (no synthesized mouse or keyboard input): return it as a checkpoint for the orchestrator.

## Eliminated

- hypothesis: "The Use (or the service's status/property broadcasts that follow it) closes, replaces or recreates the open editor window"
  evidence: "app.rs on_link_event: the editor receives only Properties, PropertiesBlob, PropertiesFailed and PropertyFileResult (editor::forward, app.rs:642-645); PropertiesEditor::on_event (editor.rs:483-511) only updates content and never closes; the Use path (library/card.rs:362, library/mod.rs:374-410) touches no window; the editor is removed only by close.rs close_window from the should-close handler (editor.rs:332) or Escape (controls.rs:742); display.rs only opens it (display.rs:1287)"
  timestamp: 2026-12-02T00:42:00Z

- hypothesis: "Another HWND of the Portal (a dialog, popup, menu, tooltip or native dialog) or a renderer window was created or destroyed on Use and produced the line"
  evidence: "the Portal has only two GPUI windows (main and editor); gpui-kit dialogs, toasts, popovers, menus and tooltips are layers inside a window; gpui-pre-windows dialog.rs log_err sites need an open native file dialog (none: no value was changed in the first try); renderer windows belong to other processes and are never in raw_window_handles; the 1.5 s gap is between the Use and the maintainer's close, not inside close.rs"
  timestamp: 2026-12-02T00:42:00Z

## Evidence

- timestamp: 2026-12-02T00:42:00Z
  checked: .planning/debug/knowledge-base.md (Phase 0) and .planning/debug/resolved/portal-editor-memory-not-freed.md
  found: "Knowledge base match on [Geçersiz pencere işleci, 0x80070578, empty log target, vsync RedrawWindow, Portal, editor close] -> Root cause (C): the dependency's vsync thread calls RedrawWindow on a destroyed HWND that is still listed (file/line logging: gpui-pre-windows platform.rs:480; 2 of 30 editor closes). Fix: none for (C); residual_decision 2026-11-29 option C: accept, no patch, no fork, no log filter; reported upstream (zed#66369 comment 7249032233). Why not caught: no gate for this class. Recurrence guard: close.rs tests, the close rule in docs/GPUI.md, KB pattern."
  implication: first hypothesis candidate: the same race on an editor close

- timestamp: 2026-12-02T00:42:00Z
  checked: target/uat-04-logs/Portal.2026-12-02.log and Service.2026-12-02.log, 00:15:00-00:16:00Z
  found: "Portal: 00:15:13.26 editor placed agree=false (first editor), 00:15:47.561 ERROR, 00:15:49.974 editor placed agree=true; then editor placed at 00:16:16.72, 00:16:25.58, 00:16:31.93, 00:20:52.30, 00:21:23.53 (7 editor windows in the run). Service: 00:15:12.958 properties opened all-controls; 00:15:46.057 Use video (stretch-square, mpv); 00:15:49.16 Use web (all-controls, CEF); 00:15:49.670 properties opened all-controls. No properties close line anywhere (CloseProperties and EditorClosed log only when a working copy is written: service.rs:3324-3328, 3376)"
  implication: a second editor window was created at about 00:15:49.67Z; the close of the first is not logged by either process

- timestamp: 2026-12-02T00:42:00Z
  checked: apps/sucrose-portal/src/app/editor.rs open_editor (917-1013), EditorSlot (882-912), PropertiesEditor::new/show/on_event/Drop (326-370, 483-511, 702-712)
  found: "open_editor reuses an open editor (handle.update -> editor.show) and returns before any log; 'editor placed' is logged only 300 ms after a new window is created; a new window is created only when the slot is empty or the old window/entity is gone"
  implication: "'editor placed' at 00:15:49.97Z proves the first editor window had been removed between 00:15:13Z and 00:15:49.67Z"

- timestamp: 2026-12-02T00:42:00Z
  checked: every window removal path in apps/sucrose-portal/src (rg remove_window|close_window|hide_window|on_window_should_close|activate_window), app.rs on_link_event (forward at 642-645), library Use path, dialogs/display.rs
  found: "editor removal only through close.rs close_window (should-close handler editor.rs:332: X, Alt+F4, taskbar; Escape controls.rs:742); no code reacts to Use, runtime or status events with a window operation"
  implication: the Use cannot close the editor; the maintainer closed it

- timestamp: 2026-12-02T00:42:00Z
  checked: .planning/phases/04-m3-engines-and-the-wallpaper-api/04-UAT.md test 6 note
  found: "'First try: the maintainer opened Customize but changed no value, so no working copy was written; repeated.' The rerun started with the Use of all-controls (00:15:49.16Z) and the editor (00:15:49.67Z)"
  implication: the first editor was closed between the tries, i.e. between 00:15:46Z and 00:15:49.6Z; with the ERROR at 00:15:47.561Z the close was at about 00:15:47.5Z (close.rs hides, waits 50 ms, removes)

- timestamp: 2026-12-02T00:42:00Z
  checked: gpui-pre-windows 0.3.12 platform.rs:441-486 (VSyncProvider loop), window.rs:613-634 (Drop: SW_HIDE, then a task runs RevokeDragDrop + DestroyWindow), events.rs:325-348 (WM_DESTROY posts WM_GPUI_CLOSE_ONE_WINDOW), platform.rs:1232-1305 (close_one_window prunes raw_window_handles); gpui-pre-util 0.3.12 lib.rs:306-335 (log_error_with_caller)
  found: "the vsync thread calls RedrawWindow(..).ok().log_err() on every listed HWND with no IsWindow check; a destroyed HWND stays listed until the posted message is processed; log_err builds a log record whose target is '' for registry sources (no 'crates/' in the path) and whose file/line are set but not printed by sucrose-log (fmt layer without with_file/with_line_number)"
  implication: the line's text and empty target match race (C) exactly; the mechanism needs only an editor destroy, nothing from Use

- timestamp: 2026-12-02T00:50:00Z
  checked: "crates.io index for gpui-pre-windows and gpui-kit; gpui-pre-windows 0.3.15 source (downloaded to the session scratchpad, read only); gpui-kit 0.10.0 Cargo.toml"
  found: "gpui-kit 0.10.0 (ours) pins gpui-pre =0.3.12; gpui-kit 0.11.0 -> 0.3.14, 0.12.0 -> 0.3.15 (latest). 0.3.15 keeps the race unchanged: VSyncProvider loop calls RedrawWindow(..).ok().log_err() on every listed HWND without IsWindow (platform.rs:469-494), WindowsWindow::drop still runs DestroyWindow from a task (window.rs:611-632), WM_DESTROY still only posts WM_GPUI_CLOSE_ONE_WINDOW (events.rs:327-349)"
  implication: no dependency update removes it; the only real fix is upstream (prune the list before DestroyWindow, or skip ERROR_INVALID_WINDOW_HANDLE / IsWindow guard)

- timestamp: 2026-12-02T00:51:20Z
  checked: maintainer decision checkpoint (orchestrator, 2026-12-02T00:48Z)
  found: "verdict A: accept and document; no code change and no dependency change; nothing new to post upstream"
  implication: the accepted residual of 2026-11-29 (race (C)) is extended to this trigger; documentation and session bookkeeping only

- timestamp: 2026-12-02T00:51:20Z
  checked: "docs/GPUI.md 'Closing windows on Windows' (CRLF, no final newline, kept), deferred-items.md (LF, kept), knowledge-base.md (LF, kept); git status before the commit"
  found: "GPUI.md paragraph extended (the line comes about 50 ms after an editor close, close::HIDDEN_BEFORE_CLOSE = 50 ms in close.rs:20, can look tied to the step before it; this UAT trigger; gpui-pre-windows 0.3.15 still has the race; longbridge/gpui-kit#3795 named); the deferred item set to accepted; KB entry added; only these three tracked files changed (Cargo.lock still pins gpui-pre-windows 0.3.12)"
  implication: docs and planning agree with the diagnosis; no build, test or lint gate applies (no code)

## Resolution

root_cause: "Race (C) of portal-editor-memory-not-freed on a new trigger only in appearance: the maintainer closed the first properties editor by hand about 1.5 s after the Use (to repeat UAT test 6); close.rs hid it and removed it 50 ms later; gpui-pre-windows 0.3.12's VSyncProvider thread called RedrawWindow on the destroyed HWND before WM_GPUI_CLOSE_ONE_WINDOW removed it from raw_window_handles, and log_err wrote the empty-target ERROR line. The Use is coincidental."
fix: "none in code: accepted and documented (maintainer verdict A, 2026-12-02)"
verification: "static analysis evidence: (1) apps/sucrose-portal/src/app/editor.rs open_editor logs 'editor placed' only for a new window, and the log has one at 00:15:49.97Z, so the first editor (00:15:13Z) was removed before 00:15:49.67Z; (2) the editor is removed only by close.rs close_window (should-close handler editor.rs:332, Escape controls.rs:742); app.rs forwards only Properties/PropertiesBlob/PropertiesFailed/PropertyFileResult to the editor and its on_event never closes; the Use path touches no window; (3) 04-UAT.md test 6: the maintainer repeated the first try, i.e. closed the editor between 00:15:46Z and 00:15:49.6Z; (4) gpui-pre-windows 0.3.12 platform.rs:466-480 calls RedrawWindow(..).ok().log_err() on every listed HWND without IsWindow, the destroyed HWND stays listed until WM_GPUI_CLOSE_ONE_WINDOW is processed, and gpui-pre-util log_error_with_caller gives registry sources an empty target, matching 'ERROR : ...'; the prior session placed this exact line at platform.rs:480 by file/line logging (2 of 30 editor closes); (5) gpui-pre-windows 0.3.15 (newest) keeps the race. Not run on the desktop (maintainer chose static analysis); the falsification test (the line with no editor close in the second before it) stays open for any future report."
files_changed: [docs/GPUI.md, .planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md, .planning/debug/knowledge-base.md]
oracle_type: "n/a (no code change, no regression test)"

## Prevention

five_whys:
  - branch: "code (dependency)"
    chain: "why the line? the vsync thread redrew a destroyed HWND -> why? the HWND list is pruned only by a message posted from WM_DESTROY, after DestroyWindow -> why not fixed? it is in gpui-pre-windows (0.3.12 here, 0.3.15 unchanged) and the maintainer does not patch dependencies for a harmless line (2026-11-29, again 2026-12-02)"
  - branch: "environment / observability"
    chain: "why did it look like a new path tied to the Use? the line came 1.5 s after the Use and the close was not in any log -> why? neither process logs a plain editor close (the service logs CloseProperties/EditorClosed only when a working copy was written) and sucrose-log prints no file or line, so the empty-target line names no window and no source -> why was the close not obvious? the docs recorded the race only as 'on an editor close', with no note that it appears about 50 ms after the close and can look tied to the step before it"
why_not_caught: "not a regression and no gate missed it: an accepted dependency residual; the triage had no logged editor close and no source location to attribute the line"
recurrence_guard: "docs/GPUI.md 'Closing windows on Windows' now names the 50 ms timing, this misleading trigger and the 0.3.15 status (re-check on a gpui-pre-windows update); KB entry portal-invalid-hwnd-on-use (pattern: one empty-target 0x80070578 line after an editor close; check for a following new 'editor placed' or a Portal exit before suspecting the step logged just before it; for certainty add temporary file/line logging in sucrose-log)"
