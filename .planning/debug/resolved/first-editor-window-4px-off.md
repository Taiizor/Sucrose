---
status: resolved
trigger: "The first Sucrose Property editor window of a Portal run is placed 4 px off: \"editor placed ... bounds=((1504, 532)...) agree=false\" against origin (1504, 536); later windows agree=true (04-48, 04-56, UAT 2026-12-02; see deferred-items.md)"
created: 2026-12-02T00:59:31.245Z
updated: 2026-12-02T01:36:30.421Z
goal: find_and_fix
symptoms_prefilled: true
---

## Current Focus

known_pattern_candidate: none (knowledge-base.md has no window-placement entry)
bug_class: Bohrbug (deterministic: every first editor window of every run, same 4 px; reproduced by a probe with no app code)
status_note: Resolved. Option B committed (59ee006b); guardrail signals 1-5 passed on the machine side (unit tests, two killed mutants, probe before/after, cargo xtask ci) and the maintainer's desktop check of the release Portal passed on 2026-12-02 (five editor opens, all agree=true at (1504, 536), no visible jump).
hypothesis: "CONFIRMED (H1): gpui-pre-windows 0.3.12 calculate_window_rect (window.rs:1532-1555) adds floor(height_offset/2) above the requested client top, but for a window whose title bar the app draws (appears_transparent, gpui-component title_bar.rs:62-68) handle_calc_client_size (events.rs:775-797, forced at WM_CREATE by events.rs:864-870) leaves a top non-client height of 0 and the whole 8 px frame at the bottom, so the client lands 4 px (at 100 %) above the requested top. The first editor of a run shows it because FRAME_SHIFT (editor.rs:186) is still (0, 0)."
test: "done: probe target/frame-probe measured nc [8, 0, 8, 8], border_offset (16, 8), client (1504, 532) for a request of (1504, 536) on DISPLAY1 and the same on DISPLAY9, with SetWindowPlacement and SetWindowPos"
expecting: "n/a (confirmed)"
decision: "Option B chosen by the maintainer on 2026-12-02 ~01:12Z (asked by the orchestrator with AskUserQuestion): Platform::place_client(window, origin) in sucrose-platform with SetWindowPos under D-011/D-039, a // SAFETY: comment on every unsafe block; other OSes return Unsupported; FRAME_SHIFT removed. No upstream report (no fork, no [patch.crates-io]). Options A, B2, C and D not chosen."
next_action: "none: resolved; maintainer desktop check passed 2026-12-02 (release build, scratch target/fix-4px, five editor opens, every editor placed line agree=true, no visible jump of the first window); fix 59ee006b; session archived to .planning/debug/resolved/"

reasoning_checkpoint:
  hypothesis: "The first editor window is 4 px high because GPUI splits the window-minus-client height (8 px) evenly between top and bottom when it turns the requested client rectangle into a window rectangle, while its own WM_NCCALCSIZE handling for app-drawn title bars puts all 8 px at the bottom; nothing in the app corrects the first window because FRAME_SHIFT is learned from that window."
  confirming_evidence:
    - "gpui-pre-windows-0.3.12 window.rs:1545-1550 top_offset = height_offset / 2; events.rs:789-791 restores rgrc[0].top after DefWindowProc (top non-client 0); window.rs:1405-1408 border offset is only the totals"
    - "Probe on the maintainer's machine: nc [8, 0, 8, 8], border_offset (16, 8), request (1504, 536) gives client (1504, 532): shift (0, 4), identical to Portal.2026-12-02.log line 13 and the 04-48/04-56 lines"
    - "Same (0, 4) via SetWindowPos (screen coordinates) and on DISPLAY9, WM_DPICHANGED never sent: workspace coordinates and DPI changes are not involved"
    - "gpui-pre-windows 0.3.15 has byte-identical calculate_window_rect and handle_calc_client_size"
  falsification_test: "A window created by the probe with GPUI's sequence landing at the requested y, or a non-zero top non-client height, would refute it; neither happened in 8 runs"
  fix_rationale: "Option B: after GPUI has created and placed the window, read where the client really is (ClientToScreen) and move the window by (target - client) with SetWindowPos(SWP_NOSIZE). This bypasses GPUI's floor(H/2) top allowance by measurement instead of by model, so it is exact for any frame split, DPI, border setting or taskbar side, and needs no learned state (FRAME_SHIFT goes away). It runs in the first poll of a foreground task spawned right after open_window: the App is not borrowed there (GPUI's on_moved callback borrows it through try_borrow_mut and would log an error otherwise), and the task's posted WM_GPUI_TASK_DISPATCHED_ON_MAIN_THREAD is retrieved before the WM_PAINT that presents the first frame (WS_EX_NOREDIRECTIONBITMAP: nothing of the client is drawn before that present)."
  blind_spots: "Only 96 DPI is measured (both monitors are 100 %); 120-192 DPI shifts (4/4/5/6/6) are computed from frame metrics. Mixed-DPI setups: GPUI measures border_offset at the CW_USEDEFAULT monitor and then takes WM_DPICHANGED's suggested rect, untested. A top or left appbar would add a SetWindowPlacement workspace-coordinate offset (not exercised: bottom taskbar). The probe replicates GPUI rather than running it; the Portal log numbers agree exactly."
  candidate_causes:
    - "code: GPUI calculate_window_rect even split vs app-drawn title bar NCCALCSIZE (CONFIRMED)"
    - "code: editor_origin/placement arithmetic (eliminated)"
    - "environment: SetWindowPlacement workspace coordinates / taskbar side (eliminated for this symptom, latent for top/left appbars)"
    - "environment: DPI change between creation and target monitor (eliminated: 96/96, no WM_DPICHANGED)"
    - "config: Windows border metrics (SM_CYSIZEFRAME + SM_CXPADDEDBORDER) set the size of the error (8 px -> 4), not its existence"
  and_gate: "yes, within GPUI: the error needs both the even split in calculate_window_rect and the zero top non-client area of appears_transparent; the 'first window only' part needs FRAME_SHIFT == (0, 0). With a system title bar the split would be wrong in the other direction (top 31, bottom 8). One defect site (gpui-pre-windows), triggered by the app-drawn title bar the Portal uses by design"

fix_options (for the maintainer; none applied):
  A: "Seed FRAME_SHIFT from the Portal's own window (safe, no unsafe, no OS code in the app). The main window (main.rs:153-163) asks for Bounds::centered(None, 900x600) with the same app-drawn title bar; the probe's resizable style has the same frame [8, 0, 8, 8], so its read-back gives the same (0, 4) before any editor opens. Keep the learning as a backstop; scale the seed by the editor monitor's DPI (computed error 4/4/5/6/6 at 100-200 %, a scaled seed is within 1 px). Cost: a few lines in main.rs/editor.rs plus unit tests; still a learned correction, not exact by construction."
  B: "Exact placement helper in sucrose-platform (new unsafe under D-011/D-039 with SAFETY comments): Platform::place_client(window: &dyn HasWindowHandle, origin) reads GetWindowRect + GetClientRect/ClientToScreen and moves the window with SetWindowPos(SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE) so the client lands on the physical origin; called right after open_window, before GPUI's first frame; other OSes return Unsupported. Exact at any DPI, border setting and taskbar side (screen coordinates also avoid SetWindowPlacement's workspace offset for top/left appbars); FRAME_SHIFT and the first-window special case go away. Same pattern as set_window_backdrop/hide_window. Needs a maintainer glance that the first window does not jump."
  B2: "Frame-metric query in sucrose-platform (unsafe FFI without pointers: GetSystemMetricsForDpi or AdjustWindowRectExForDpi) to compute floor(bottom_frame(dpi)/2) before the first window. No move after show, but it re-implements GPUI internals (border offset measured at the CW_USEDEFAULT monitor's DPI) and only 96 DPI is measured."
  C: "Patch GPUI ([patch.crates-io] fork of gpui-pre-windows measuring per-side non-client sizes) and/or report upstream. Fixes every GPUI window at the source; a fork of a pinned dependency to carry across upgrades. An upstream report alone is cheap and fits with any option."
  D: "Accept and document: keep FRAME_SHIFT; the first editor of a run stays 4 px high (20 px instead of 16 px from the work-area bottom at 100 %, computed 5-6 px at 150-200 %); close the deferred item as accepted; docs already describe it (editor.rs module doc :16-21, FRAME_SHIFT doc :179-185, 04-48 SUMMARY)."
probe: "target/frame-probe (gitignored, own [workspace]; since the fix it depends on sucrose-platform by path and calls the real Platform::place_client after GPUI's placement; build: cargo build --release --manifest-path target/frame-probe/Cargo.toml --offline; run: ./target/frame-probe/target/release/frame-probe.exe; last output target/frame-probe/run-fix.txt). Hidden windows only"

## Symptoms

expected: The first "Sucrose Property" window (properties editor, apps/sucrose-portal/src/app/editor.rs) of a Portal run opens at the computed origin: the corner of the work area next to the taskbar of the monitor that holds the Portal window, inset 16 px (at 100 % on DISPLAY1 with a bottom taskbar: origin (1504, 536), size (400, 480)), so the read-back client bounds agree within 2 px (`agree=true`).
actual: The first editor window of every Portal run opens 4 px higher than computed (y 532 against 536; x exact), i.e. 20 px instead of 16 px from the work-area bottom. Later editor windows of the same run agree (`agree=true`) because the first one stores the difference in `FRAME_SHIFT` (editor.rs:186, :963, :995) and the next window asks for the shifted origin. Maintainer confirmed these symptoms on 2026-12-02.
errors: No error. Portal log line only, e.g. 04-48: `INFO sucrose_portal::app::editor: editor placed origin=(1504, 536) size=(400, 480) bounds=((1504, 532), 400, 480) edge=Bottom scale=1.0 monitor=\\.\DISPLAY1 agree=false`; 04-56 L8: nine `editor placed` lines, the first `agree=false` (532 against 536), all later `agree=true`; UAT test 6 (2026-12-02, target/uat-04-logs/Portal.2026-12-02.log): first `editor placed` at 00:15:13.26Z `agree=false`, the next at 00:15:49.97Z `agree=true`.
timeline: Since the editor placement was written in plan 04-48 (2026-11-28, two runs, deterministic); seen again in 04-56 and in /gsd-verify-work 4 UAT test 6 (2026-12-02). Never worked for the first window.
reproduction: Release Portal (with the Service) on scratch data (SUCROSE_DATA_DIR, WSLENV=SUCROSE_DATA_DIR from WSL), open the properties editor once with a theme card's Customize icon, read the first `editor placed` line of the Portal log. Deterministic on the maintainer's machine (Windows 11, DISPLAY1 1920x1080 at 100 %, bottom taskbar).

## Orchestrator Notes

- Prior analysis (04-48 SUMMARY, deviation 4 and spike answer; editor.rs module doc lines 16-22 and the FRAME_SHIFT doc at :179-185): gpui-pre-windows' `calculate_window_rect` adds half of the window-minus-client height to the top, but a window with the title bar drawn by the app (TitleBar::window_options) has its invisible resize frame at the bottom only, so the client origin lies half a frame (4 px at 100 %) above the requested top. 04-48 handled it by learning the shift from the first window (FRAME_SHIFT) and noted: "A platform helper that places the visible frame exactly would remove it; it needs an unsafe Win32 call in sucrose-platform and is left for the maintainer to ask for." Verify this against the pinned gpui-pre-windows source in the Cargo registry (do not take it on trust) and check whether the shift can be known before the first window (for example from the same frame metrics GPUI uses, at the target monitor's DPI) or corrected right after creation.
- Maintainer decision (2026-12-02, asked by the orchestrator before the spawn): "Önce kök neden" (translation: "root cause first"). Find and confirm the root cause first, then return a decision checkpoint with the fix options (for example: a safe computed shift before the first window, a Win32 helper in sucrose-platform with `unsafe` under D-011/D-039 and a `// SAFETY:` comment, a reposition after creation, or accept and document). An `unsafe` platform helper is neither approved nor ruled out; do not add one before the maintainer chooses.
- The session manager in this setup has no AskUserQuestion: return decision and human-verify checkpoints to the orchestrator as CHECKPOINT REACHED. The orchestrator asks the maintainer (in Turkish), starts any release app itself on scratch data and reads the logs, and resumes the manager.
- Desktop runs: release build only; SUCROSE_DATA_DIR set to a scratch folder under target/ (never the maintainer's real %APPDATA%\Sucrose); never synthesize mouse or keyboard input; close (taskkill) everything you started; Windows locks running executables, so stop the apps before rebuilding. Opening an editor window needs a maintainer click on Customize unless an existing, non-test-only path opens it; do not add a test-only app flag (memory: no test-only app flags). Prefer static analysis plus unit tests of the pure placement functions where they prove the point.
- Keep CRLF/LF line endings of every edited file as they are. If a fix lands, keep docs true in the same change (editor.rs module doc and FRAME_SHIFT doc, docs/GPUI.md if a new GPUI lesson, deferred-items.md entry status, FEATURES.md only if a user-visible behavior is recorded there). Commit the session file with `git add -f` (.planning/debug matches .gitignore [Dd]ebug/).

## Evidence

- timestamp: 2026-12-02T01:03:19.579Z
  checked: Cargo.lock and the Windows Cargo registry
  found: gpui-pre-windows 0.3.12 (registry, checksum 7201762420222d5b...), gpui-component/gpui-kit 0.10.0; source at C:/Users/Taiizor/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-pre-windows-0.3.12
  implication: All GPUI citations below are from the pinned 0.3.12 source

- timestamp: 2026-12-02T01:03:19.579Z
  checked: knowledge-base.md (Phase 0)
  found: 6 entries (CEF close, CEF themes, WebView2, white border, YouTube UI, keyboard); none about window placement or frames
  implication: No known-pattern candidate

- timestamp: 2026-12-02T01:03:19.579Z
  checked: gpui-pre-windows-0.3.12 src/window.rs:552-592 (WindowsWindow::new)
  found: CreateWindowExW(CW_USEDEFAULT x4) with dwstyle WS_SYSMENU (+WS_THICKFRAME|WS_MAXIMIZEBOX only if is_resizable, +WS_MINIMIZEBOX if minimizable), then :577 border_offset.update(hwnd), then :578 retrieve_window_placement(...) and :585 SetWindowPlacement(placement) when params.show
  implication: The window rect asked of Windows is derived from border_offset measured on the freshly created window

- timestamp: 2026-12-02T01:03:19.579Z
  checked: gpui-pre-windows-0.3.12 src/window.rs:1393-1410 (WindowBorderOffset::update)
  found: width_offset = window width - client width, height_offset = window height - client height (GetWindowRect vs GetClientRect); only totals, not per side
  implication: GPUI does not know how the non-client height is split between top and bottom

- timestamp: 2026-12-02T01:03:19.579Z
  checked: gpui-pre-windows-0.3.12 src/window.rs:1532-1555 (calculate_window_rect)
  found: top_offset = height_offset / 2, bottom_offset = height_offset - top_offset; rect.top = requested_top - top_offset; left_offset = width_offset / 2 likewise
  implication: GPUI assumes the non-client area is split evenly top/bottom (and left/right)

- timestamp: 2026-12-02T01:03:19.579Z
  checked: gpui-pre-windows-0.3.12 src/events.rs:864-870 (handle_create_msg) and :775-797 (handle_calc_client_size)
  found: With hide_title_bar (TitlebarOptions.appears_transparent, set by gpui-component-0.10.0 src/title_bar.rs:62-68 title_bar_options and used by the editor at editor.rs:956-960), WM_CREATE forces SWP_FRAMECHANGED (events.rs:1815-1830 notify_frame_changed) and WM_NCCALCSIZE runs DefWindowProc then restores rgrc[0].top (saved_top), so the top non-client height is 0 while left, right and bottom keep the frame
  implication: All of height_offset is at the bottom; the client top equals the window top

- timestamp: 2026-12-02T01:03:19.579Z
  checked: Arithmetic from the three facts above
  found: client_top = window_top + 0 = requested_top - floor(height_offset / 2); client_left = window_left + width_offset/2 = requested_left (left/right frames are symmetric). With a bottom frame of 8 or 9 px at 100 % this is requested_top - 4, x exact
  implication: Matches every observed first window: origin (1504, 536) read back as (1504, 532)

- timestamp: 2026-12-02T01:03:19.579Z
  checked: gpui-pre-windows-0.3.12 src/events.rs:172-178 (handle_move_msg) and window.rs:208-213 (bounds)
  found: Window::bounds() returns origin from WM_MOVE (screen position of the client area) plus logical size; editor.rs:985-1008 reads window.bounds() 300 ms after open and compares with the planned origin
  implication: The read-back (1504, 532) is the real client origin, not a GPUI bookkeeping artefact

- timestamp: 2026-12-02T01:03:19.579Z
  checked: gpui-pre-windows-0.3.12 src/window.rs:1557-1576 (calculate_client_rect) used by window_bounds() via GetWindowPlacement
  found: Inverse of calculate_window_rect: client top = rcNormalPosition.top + height_offset/2
  implication: GPUI's own window_bounds() would report 536 (the requested top) while bounds() reports 532: GPUI is internally inconsistent for app-drawn title bars; the same error affects saved/restored window bounds

- timestamp: 2026-12-02T01:03:19.579Z
  checked: target/uat-04-logs/Portal.2026-12-02.log lines 13-20
  found: first `editor placed` (00:15:13.26Z) bounds (1504, 532) agree=false; the next six (00:15:49.97Z..00:21:23.53Z) bounds (1504, 536) agree=true; all edge=Bottom scale=1.0 DISPLAY1
  implication: Deterministic 4 px y error on the unshifted request; FRAME_SHIFT (editor.rs:186, :963-964, :993-997) compensates from the second window on

- timestamp: 2026-12-02T01:04:26.596Z
  checked: gpui-pre 0.3.12 PlatformWindow trait (src/platform.rs:1271) and Window (src/window.rs:3123)
  found: The only geometry setter is resize(size); the Windows implementation (gpui-pre-windows window.rs:657-680) calls SetWindowPos with SWP_NOMOVE. No move/set_bounds API exists
  implication: The app cannot reposition a GPUI window after creation without its own Win32 call

- timestamp: 2026-12-02T01:04:26.596Z
  checked: gpui-pre-windows 0.3.15 (newest release, downloaded from crates.io to the session scratchpad, grep only)
  found: calculate_window_rect (window.rs:1530-1553) and handle_calc_client_size (events.rs:777-798) are byte-identical to 0.3.12
  implication: A dependency upgrade does not fix the offset

- timestamp: 2026-12-02T01:07:17.053Z
  checked: Throwaway probe target/frame-probe (gitignored, own [workspace], hidden windows only, run 2026-12-02 on the maintainer's machine): GPUI's creation sequence replicated for the editor style (WS_SYSMENU|WS_MINIMIZEBOX, Windows adds WS_CAPTION: style 0x04ca0000) and a resizable style (0x04cf0000), on DISPLAY1 and DISPLAY9 (both 96 DPI, work area 1920x1032 with the bottom taskbar), placed with SetWindowPlacement and with SetWindowPos
  found: After creation every variant has non-client [left, top, right, bottom] = [8, 0, 8, 8], border_offset = (16, 8). calculate_window_rect asks for window (1496, 532, 1912, 1020) 416x488 for client (1504, 536) 400x480; the client lands at (1504, 532) 400x480 (DISPLAY9: (3424, 532) against (3424, 536)). shift requested-client = (0, 4) in all 8 runs; WM_NCCALCSIZE(TRUE) ran twice, WM_DPICHANGED never; rcNormalPosition read back equals the screen rect
  implication: H1 confirmed by direct measurement: the bottom frame is 8 px and the top 0, so GPUI's floor(8/2) = 4 px top allowance is exactly the observed error. Same numbers as the Portal log

- timestamp: 2026-12-02T01:07:17.053Z
  checked: Probe frame metrics (GetSystemMetricsForDpi, AdjustWindowRectExForDpi for the editor and resizable styles)
  found: bottom frame (AdjustWindowRectExForDpi bottom = SM_CYSIZEFRAME + SM_CXPADDEDBORDER) at 96/120/144/168/192 DPI = 8/9/11/12/13 for both styles, so GPUI's error would be 4/4/5/6/6 px; at 96 DPI this equals the measured 8. Other DPIs are computed, not measured (no monitor at those scales)
  implication: The shift can be computed before the first window from frame metrics, but only through a Win32 metric call (or a hard-coded table that ignores user border settings and the creation-monitor DPI)

- timestamp: 2026-12-02T01:28:12.461Z
  checked: Where the move can run without a re-entrancy error and before the first frame (gpui-pre 0.3.12 app.rs:1605-1638 open_window, window.rs:2132-2140 on_moved, async_context.rs:88-98 update_window; gpui-pre-windows 0.3.12 window.rs:515-517, 577-591, events.rs:172-203, dispatcher.rs:118-131, platform.rs:466-480, 1308-1348)
  found: WindowsWindow::new shows the window with SetWindowPlacement before open_window's build closure runs; open_window draws the scene once but presents nothing; frames are presented from WM_PAINT (vsync thread RedrawWindow RDW_INVALIDATE). GPUI windows have WS_EX_NOREDIRECTIONBITMAP. The on_moved callback (registered in Window::new, before the build closure) calls AsyncApp::update_window, which uses try_borrow_mut and log_err, so a move while the App is borrowed (build closure, open_editor itself) logs an ERROR line. Foreground tasks are dispatched with a posted WM_GPUI_TASK_DISPATCHED_ON_MAIN_THREAD, which GetMessage returns before a WM_PAINT; run_foreground_task gives one paint priority only when its 10 ms budget runs out. The Customize click paths (app.rs:189, display.rs:1287) call open_editor from an input message, outside the task loop
  implication: The earliest safe point is the first poll of a task spawned right after open_window: the App is not borrowed there and the task runs before the paint that presents the first frame, so the 4 px correction is not visible (worst case, the measurement switch inside a task loop past its budget, one frame)

- timestamp: 2026-12-02T01:28:12.461Z
  checked: Option B implemented (working tree, not committed): crates/sucrose-platform/src/lib.rs Platform::place_client (default Unsupported), crates/sucrose-platform/src/os_windows.rs own_window (shared with hide_window), moved_window_origin (pure), place_client (GetWindowRect + ClientToScreen + SetWindowPos SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE, every unsafe block with a SAFETY comment), apps/sucrose-portal/src/app/editor.rs (FRAME_SHIFT and Placement::bounds(shift) removed, place_client called first in the spawned read-back task)
  found: cargo test -p sucrose-platform --lib os_windows::tests: 13 passed, including moved_window_origin_moves_the_window_by_what_the_client_misses, place_client_puts_the_client_area_on_the_origin_and_keeps_the_size (hidden STATIC WS_OVERLAPPEDWINDOW window: client lands on (500, 300) and (-1500, 80), size kept, no-op when in place, Failed from another thread and after destroy) and place_client_refuses_a_window_that_is_not_win32
  implication: The platform helper is exact on a real window with an asymmetric frame (caption on top) and refuses what it should

- timestamp: 2026-12-02T01:28:12.461Z
  checked: Manual mutation check (no Stryker for Rust): M1 moved_window_origin returns target (assumes no frame), M2 place_client returns before SetWindowPos; os_windows.rs restored byte-identical (md5) after
  found: M1 killed (moved_window_origin test and place_client test FAILED), M2 killed (place_client test FAILED); outputs target/fix-4px-mutant-M1_no_frame_model.txt, target/fix-4px-mutant-M2_no_move.txt
  implication: The tests assert the placement, not just that the call returns

- timestamp: 2026-12-02T01:28:12.461Z
  checked: Probe target/frame-probe rebuilt against sucrose-platform (path dependency) and run on the maintainer's machine (hidden windows only): GPUI's creation and placement replicated, then the real Platform::place_client with the requested origin
  found: All 8 variants (editor and resizable style, DISPLAY1 and DISPLAY9, SetWindowPlacement and SetWindowPos): before the call client (1504, 532) / (3424, 532), shift (0, 4) (the bug); place_client -> Ok(()), window (1496, 536, 1912, 1024) 416x488, client (1504, 536) / (3424, 536) 400x480, nc [8, 0, 8, 8] unchanged, WM_DPICHANGED 0, shift (0, 0)
  implication: Revert-and-reconfirm on the reproduction: without the move the client is 4 px high, with it the client is exact; size and frame unchanged

- timestamp: 2026-12-02T01:28:12.461Z
  checked: cargo fmt --all, cargo xtask ci (fmt check, clippy --workspace --all-targets -D warnings, cargo test --workspace) -> target/fix-4px-xtask-ci.txt; cargo build --release -p sucrose -p sucrose-portal -> target/fix-4px-release-build.txt
  found: xtask ci exit 0, no failed test (sucrose-portal lib 449 passed, editor placement tests included); release build exit 0 at 2026-12-02 01:27Z, target/release/sucrose-portal.exe contains the new warning text and no FRAME_SHIFT. cargo fmt rewrote crates/sucrose-platform/src/lib.rs as LF; CRLF restored (635/635 lines), other edited files keep their endings (os_windows.rs, editor.rs, deferred-items.md LF; GPUI.md, ARCHITECTURE.md CRLF)
  implication: Ready for the maintainer's desktop check; scratch data prepared in target/fix-4px (copy of target/uat-04 without Log; library target/uat-04-lib/Library)

- timestamp: 2026-12-02T01:36:30.421Z
  checked: "Maintainer desktop check (run by the orchestrator, 2026-12-02): release build of 04:27 local (all six changed sources older than the executable), target/release/sucrose-portal.exe started about 01:30:50Z with SUCROSE_DATA_DIR=target\\fix-4px (WSLENV), the Portal started the Service; the maintainer opened the properties editor five times (two asked); taskkill /F afterwards, no Sucrose process left. target/fix-4px/Log/Portal.2026-12-02.log grepped for editor placed|cannot be moved|handling move|ERROR|WARN"
  found: "Five lines only, 01:32:21.19Z, 01:32:25.36Z, 01:32:28.29Z, 01:32:32.42Z, 01:32:37.17Z, each 'editor placed origin=(1504, 536) size=(400, 480) bounds=((1504, 536), 400, 480) edge=Bottom scale=1.0 monitor=\\\\.\\DISPLAY1 agree=true'; no WARN or ERROR line, no 'the editor window cannot be moved onto its corner'. Maintainer's answer to what the first window did when it opened: 'Zıplama yok' (no jump: it opened directly at its corner with no visible move or flicker)"
  implication: "Desktop check passed: the first editor of a run now agrees (it was agree=false at (1504, 532) in 04-48, 04-56 and UAT test 6) and the move before the first frame is not visible. Verdict: confirmed fixed"

- timestamp: 2026-12-02T01:36:30.421Z
  checked: Fix commit
  found: "59ee006b fix(portal): place the first property editor window on its corner (the six files of files_changed only; working-copy line endings unchanged: lib.rs, GPUI.md, ARCHITECTURE.md CRLF; os_windows.rs, editor.rs, deferred-items.md LF); deferred-items.md entry set to fixed with the check result"
  implication: Session archived to .planning/debug/resolved/

## Eliminated

- hypothesis: "editor_origin/placement (editor.rs:100-163) computes a wrong y"
  evidence: "536 = 1032 - 16 - 480 is the intended corner; the probe asks GPUI for exactly that origin and reproduces 532 with no app code involved; x is exact"
  timestamp: 2026-12-02T01:07:17.486Z

- hypothesis: "SetWindowPlacement's workspace coordinates (taskbar offset) move the window"
  evidence: "work area origin equals the monitor origin on DISPLAY1 and DISPLAY9 (bottom taskbar); SetWindowPos in screen coordinates gives the identical (0, 4) shift; rcNormalPosition reads back unchanged. Latent only for a top or left appbar, not this symptom"
  timestamp: 2026-12-02T01:07:17.486Z

- hypothesis: "a DPI change between the CW_USEDEFAULT monitor and the target monitor (WM_DPICHANGED suggested rect) moves the window"
  evidence: "both monitors are 96 DPI; WM_DPICHANGED count 0 in all probe runs; the Portal log reports scale=1.0"
  timestamp: 2026-12-02T01:07:17.486Z

- hypothesis: "the 4 px is a read-back artefact (WM_MOVE origin vs real client)"
  evidence: "the probe reads the client with GetClientRect + ClientToScreen: window top 532 with top non-client 0, so the client really starts at 532"
  timestamp: 2026-12-02T01:07:17.486Z

## Resolution

root_cause: "gpui-pre-windows 0.3.12 (pinned; 0.3.15 identical) turns the requested client rectangle into a window rectangle by adding half of the window-minus-client height above it (window.rs:1532-1555, top_offset = height_offset / 2, from totals measured at window.rs:1393-1410), but for a window with an app-drawn title bar (TitlebarOptions.appears_transparent via TitleBar::title_bar_options, used by the editor at editor.rs:956-960) its WM_NCCALCSIZE handler (events.rs:775-797, forced at WM_CREATE by events.rs:864-870) keeps the top non-client height at 0 and leaves the whole frame (8 px at 96 DPI: SM_CYSIZEFRAME 4 + SM_CXPADDEDBORDER 4) at the bottom. The client therefore starts floor(8/2) = 4 px above the requested top (x is exact: left and right frames are symmetric). The editor only compensates from the second window of a run, through FRAME_SHIFT learned from the first (editor.rs:186, :963-964, :993-997). Measured by the probe: nc [8, 0, 8, 8], request (1504, 536) -> client (1504, 532)."
fix: "Option B (maintainer, 2026-12-02 ~01:12Z): Platform::place_client(window: RawWindowHandle, origin: (i32, i32)) in sucrose-platform (trait default Unsupported; Windows: own_window check shared with hide_window, GetWindowRect against ClientToScreen measures where the client is, SetWindowPos(SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE) moves the window by target - client, no call when already in place; origin in physical pixels of the virtual screen, the MonitorInfo space). The properties editor gives GPUI the unshifted placement and calls place_client with the physical origin in the first poll of the task spawned right after open_window (App not borrowed, before the first WM_PAINT present), then reads back after 300 ms and logs editor placed ... agree= as before. FRAME_SHIFT, Placement::bounds(shift) and the first-window special case are removed. Docs: editor.rs module doc, docs/GPUI.md (placement lesson), docs/ARCHITECTURE.md (Platform surface), deferred-items.md (fixed, with the maintainer check of 2026-12-02). No DECISIONS.md entry (unsafe stays inside sucrose-platform under D-011/D-039); no FEATURES.md change (it already says the editor is placed in the corner). No upstream report."
verification:
  target_test: { result: pass, note: "place_client_puts_the_client_area_on_the_origin_and_keeps_the_size, moved_window_origin_moves_the_window_by_what_the_client_misses, place_client_refuses_a_window_that_is_not_win32; editor the_placement_follows_the_monitor_dpi_and_the_taskbar updated (bounds() unshifted)" }
  mutation_check: { result: pass, reason_if_skipped: "Stryker does not cover Rust; two manual mutants at the fix site instead", mutant_killed: "M1 (no-frame model) and M2 (no SetWindowPos) both killed" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: true, note: "FRAME_SHIFT and its learning branch are removed because the exact placement replaces them (maintainer decision option B); the net change adds the measured move" }
  adjacent_tests: { result: pass, suites_run: ["cargo xtask ci (fmt, clippy -D warnings, cargo test --workspace)"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, note: "probe: same window before place_client shift (0, 4), after (0, 0) in 8 of 8 variants; M2 (move removed) fails the unit test. The real Portal before the fix: UAT log first editor placed agree=false" }
  desktop_check: { result: pass, note: "maintainer run 2026-12-02 of the release Portal (scratch target/fix-4px): five editor opens, every editor placed line bounds=((1504, 536), 400, 480) agree=true, no WARN or ERROR line, no visible jump of the first window ('Zıplama yok')" }
  guardrail_verdict: accepted
files_changed:
  - crates/sucrose-platform/src/lib.rs
  - crates/sucrose-platform/src/os_windows.rs
  - apps/sucrose-portal/src/app/editor.rs
  - docs/GPUI.md
  - docs/ARCHITECTURE.md
  - .planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md
fix_commit: 59ee006b
oracle_type: "unit test on a real hidden Win32 window (client lands on the origin) + the Portal's own 'editor placed ... agree=' line on the desktop"

## Prevention

five_whys:
  - branch: "code (dependency)"
    chain: "why 4 px high? gpui-pre-windows calculate_window_rect puts floor(height_offset / 2) of the window-minus-client height above the requested client -> why is that wrong here? its own WM_NCCALCSIZE handler for app-drawn title bars (appears_transparent) leaves a top non-client height of 0 and the whole 8 px frame at the bottom, and WindowBorderOffset records only totals -> why not fixed at the source? it is in the pinned dependency (0.3.12; 0.3.15 identical), GPUI has no setter for a window origin (only resize), and the maintainer chose a platform helper over a fork or an upstream report"
  - branch: "process"
    chain: "why did it reach UAT? the 04-48 spike found the cause and chose a learned correction (FRAME_SHIFT) that by construction cannot help the first window, leaving the exact platform helper 'for the maintainer to ask for' -> why was that not taken up? it was documented as expected behaviour (editor.rs module doc, 04-48 SUMMARY) and its only signal was an INFO line with agree=false -> why did no test catch it? the editor tests cover the pure origin arithmetic (editor_origin), which was right; the error was in the OS frame, which no automated test placed"
why_not_caught: "known since 04-48 and accepted there as the documented residual of a learned correction; no gate placed a real window (the unit tests covered only the correct pure origin arithmetic) and the agree=false line is INFO, so it surfaced only in maintainer runs (04-48, 04-56, UAT test 6)"
recurrence_guard: "crates/sucrose-platform/src/os_windows.rs tests place_client_puts_the_client_area_on_the_origin_and_keeps_the_size (real hidden window with an asymmetric frame: the client lands on (500, 300) and (-1500, 80), size kept, no-op when in place, refused from another thread and after destroy) and moved_window_origin_moves_the_window_by_what_the_client_misses (pure); both kill the no-frame-model and no-move mutants. The editor logs WARN 'the editor window cannot be moved onto its corner' when the move fails and keeps 'editor placed ... agree=' for every window. docs/GPUI.md records the GPUI lesson (an app-drawn title bar window lands half a frame high; place it with Platform::place_client). KB entry first-editor-window-4px-off"
