---
status: diagnosed
trigger: "non-primary-monitor-unplug-not-detected: Unplugging (disabling) a monitor closes only that monitor's renderer (UAT gap G-02-2d)"
created: 2026-11-22T20:27:40.337Z
updated: 2026-11-22T20:36:59.396Z
---

## Current Focus

bug_class: Bohrbug (deterministic: a sent display message while nothing posts to the service thread)
hypothesis: CONFIRMED - EventLoop::run only drains PENDING after GetMessageW returns; sent display messages never make it return; the service has no periodic posted message in steady state with FullScreenPerformance=Resume, so the non-primary removal at 19:09:15 never reached the debounce
test: done (scratch probe, see Evidence)
expecting: n/a
next_action: return ROOT CAUSE FOUND to the orchestrator (goal find_root_cause_only)

reasoning_checkpoint:
  hypothesis: "The removal of the non-primary display was never applied because EventLoop::run (event_loop.rs) hands LoopEvents to the handler only after GetMessageW returns, GetMessageW never returns for sent messages (WM_DISPLAYCHANGE/WM_DPICHANGED/WM_SETTINGCHANGE), and in steady state nothing posts to the service thread (clock relayed on reader threads, fullscreen timer off with Resume), so DisplayChanged waited in PENDING until an unrelated posted message ~35 s later, by which time the display was back"
  confirming_evidence:
    - "Probe on the real EventLoop: sent WM_DISPLAYCHANGE/WM_SETTINGCHANGE reach the handler only at the next posted message (2.4-2.7 s late here, unbounded in general); a posted WM_DISPLAYCHANGE is immediate"
    - "Intel-IGS-Logs: VDD inactive 19:09:15.43-19:09:41.47; Service.log has no apply in that window; the 19:08:23.76 change was never applied; the 19:09:41 change was applied 11.3 s later instead of ~2.7 s"
    - "Code: read_connection relays Clock without notifier.send; Playing/Hello are one-shot; FULLSCREEN_TIMER is not armed with FullScreenPerformance=Resume (logged 'fullscreen rule off' in every run)"
  falsification_test: "A real non-primary display removal with the service idle and FullScreenPerformance=Resume produces 'the monitor is gone' within ~3 s without any tray/mouse activity; or InSendMessageEx shows real WM_DISPLAYCHANGE arrives as a posted message"
  fix_rationale: "Making every LoopEvent queued by a sent message reach the handler without waiting for an unrelated post (e.g. loop_proc posts WM_WAKE to its own window after queueing, or run() drains PENDING after MsgWaitForMultipleObjectsEx/QS_SENDMESSAGE wake-ups) removes the dependency on incidental posted messages, which is the cause, rather than shortening the debounce"
  blind_spots: "Which incidental posted message drained PENDING promptly in the five successful changes (all involved the primary monitor, where the hidden service and tray-icon windows live) and at ~19:09:50 is not identified; real WM_DISPLAYCHANGE delivery type is inferred from the Win32 docs and the 26 s miss, not observed with InSendMessageEx; EnumDisplayMonitors behaviour for an IddCx display set to 'Show only on 1' was not observed because the handler never ran"
  candidate_causes:
    - "code: EventLoop drains PENDING only after GetMessageW returns (sent messages stranded)"
    - "config: FullScreenPerformance=Resume (the legacy default) leaves no 1 s timer to drain PENDING incidentally"
    - "code: the master Clock is relayed on reader threads without waking the main thread (no periodic post)"
    - "environment: the changed monitor was not the primary, so no side effect on the primary monitor's DPI/identity happened to post to the service thread"
    - "environment/data: EnumDisplayMonitors still listing a disabled IddCx display (deprioritized, see Eliminated)"
  and_gate: "yes - the symptom needs (a) the stranded-sent-message defect in EventLoop::run AND (b) no posted message reaching the service thread for the duration of the change (Resume, clock relayed off-thread, a non-primary-only change, no tray hover). (a) is the root cause; (b) decides whether it shows and for how long, which is why the primary-monitor cases and a Pause configuration appear to work"

## Symptoms

expected: Unplugging (disabling) a monitor closes only that monitor's renderer; the other monitors keep playing.
actual: The user disabled the non-primary virtual display (DISPLAY18, "Show only on 1"). Service.log 19:09:52Z logged 'applying a monitor change actions=1' with only 'the monitor changed, moving its surface slot=0 monitor=DISPLAY1 rect=[0, 0, 1920, 1080]'; no 'the monitor is gone' for DISPLAY18. Renderer-1 (DISPLAY18) kept playing and logging seeks at 19:09:56Z, 19:10:00Z, 19:10:03Z until Quit at 19:10:05Z. Contrast: at 18:59:04Z removing the virtual display while it was the PRIMARY was handled correctly (actions=2).
errors: none (missing log line 'the monitor is gone' for DISPLAY18)
reproduction: UAT test 2 (.planning/phases/02-m1-video-wallpaper-on-the-desktop-windows/02-UAT.md), gap G-02-2d
started: Discovered during UAT on 2026-11-22 (release build of develop-rust at 46f92060)

## Eliminated

- hypothesis: topology::diff or Fleet::apply mishandles the removal of a non-primary monitor
  evidence: diff() has no primary-specific branch and emits Close for every stored id missing from the new snapshot (unit test a_removed_monitor_gives_one_close_for_that_monitor_only removes the non-primary DISPLAY2); in the failing window no snapshot was applied at all, so the diff never ran
  timestamp: 2026-11-22T20:36:59.396Z

- hypothesis: EnumDisplayMonitors still listed the disabled virtual display (DISPLAY18) after "Show only on 1"
  evidence: not needed and not supported: the handler never ran between 19:09:15 and 19:09:50 (no debounce started), and this hypothesis cannot explain the 11.3 s delay of the 19:09:41 apply nor the unapplied 19:08:23 change; at 18:59 the same display's removal was enumerated correctly. Left as a blind spot (not observed directly for "Show only on" with IddCx).
  timestamp: 2026-11-22T20:36:59.396Z

- hypothesis: a burst of display events or two settle looks that kept differing held the debounce open for 26 s
  evidence: no trace of it, and the probe-confirmed delivery gap explains all three anomalies (19:08:23 never applied, 19:09:15 never applied, 19:09:41 applied 11.3 s late) with one mechanism; the debounce state machine itself is pure and unit-tested
  timestamp: 2026-11-22T20:36:59.396Z

## Evidence

- timestamp: 2026-11-22T20:27:40.337Z
  checked: .planning/debug/knowledge-base.md
  found: No knowledge base exists yet (no prior resolved sessions)
  implication: No known-pattern candidate

- timestamp: 2026-11-22T20:35:07.162Z
  checked: apps/sucrose/src/topology.rs diff() and service.rs apply_snapshot()
  found: diff() emits Close(id) for every id in the stored snapshot that is absent from the new one; nothing is primary-specific. apply_snapshot() logs 'applying a monitor change' at INFO only when actions are non-empty (an unchanged snapshot is logged at DEBUG, not visible in the UAT logs).
  implication: if a debounced snapshot without DISPLAY18 had ever been applied, a Close would have been logged. Either no such snapshot was ever taken, or the snapshot still listed DISPLAY18.

- timestamp: 2026-11-22T20:35:07.162Z
  checked: Service.2026-11-22.log 19:07:41Z-19:10:06Z
  found: applies only at 19:08:03.43, 19:08:15.63 and 19:09:52.77, each a single SetRect for slot 0 DISPLAY1 with the unchanged rect [0,0,1920,1080] (so a DPI difference); nothing else until Quit at 19:10:05.9. FullScreenPerformance=Resume in every run, so FULLSCREEN_TIMER is never armed.
  implication: no timer runs in steady state.

- timestamp: 2026-11-22T20:35:07.162Z
  checked: Windows event logs 18:58Z-19:11Z (read-only Get-WinEvent over all enabled logs); Intel-IGS-Logs/App 'GetMonitorName' events are written on every display configuration change and list the active monitors (8388688 = internal panel, 256 = 'VDD by MTT')
  found: |
    18:59:01.92 panel only (VDD gone)  -> service applied 18:59:04.58 (+2.66 s, Close DISPLAY18)
    19:02:23.39 panel + VDD            -> applied 19:02:26.11 (+2.72 s)
    19:02:32.17 panel + VDD            -> applied 19:02:34.91 (+2.74 s)
    19:08:00.52 panel + VDD            -> applied 19:08:03.43 (+2.91 s)
    19:08:12.65 panel + VDD            -> applied 19:08:15.63 (+2.98 s)
    19:08:23.76 panel + VDD            -> NO apply
    19:09:15.43 panel only (VDD gone)  -> NO apply for 26 s
    19:09:41.47 panel + VDD (VDD back) -> applied 19:09:52.77 (+11.3 s, only SetRect DISPLAY1)
  implication: the non-primary virtual display was really disabled from 19:09:15 to 19:09:41 (26 s, 10x the 2.5 s debounce) and the service never applied a snapshot in that window. The 19:08:23 change was also never applied on its own, and the 19:09:41 change took 11.3 s instead of ~2.7 s. Every successful case involved the primary monitor (the one at (0,0) hosting the service's hidden windows and the tray) changing identity, position or DPI.

- timestamp: 2026-11-22T20:35:07.162Z
  checked: crates/sucrose-platform/src/os_windows/event_loop.rs EventLoop::run and loop_proc
  found: loop_proc only pushes LoopEvent::DisplayChanged into the thread-local PENDING queue; run() drains PENDING only after GetMessageW returns. WM_DISPLAYCHANGE, WM_DPICHANGED and WM_SETTINGCHANGE are sent (nonqueued) messages: GetMessageW calls the window procedure for them internally and keeps waiting until a posted/queued message arrives (documented GetMessage behaviour). Only WM_TIMER and the WM_APP wake/quit posts make GetMessageW return.
  implication: a display event is handed to the service handler only when some unrelated posted message reaches the service thread.

- timestamp: 2026-11-22T20:35:07.162Z
  checked: what posts to the service main thread in steady state (service.rs read_connection, render.rs)
  found: renderers send Hello and Playing once and then only Clock; read_connection relays Clock straight to followers on the reader thread without notifier.send/wake. Exited/ShutdownDone wake only on exits. FULLSCREEN_TIMER is off with FullScreenPerformance=Resume. The tray-icon crate window on the same thread only gets queued messages on tray mouse activity.
  implication: once playback runs, nothing wakes the service loop; DisplayChanged sits in PENDING indefinitely.

- timestamp: 2026-11-22T20:36:59.396Z
  checked: Scratch probe target/scratch-probe/pending-probe (gitignored; its own Cargo workspace, links the real sucrose_platform::EventLoop; only its own hidden window is messaged, found by EnumThreadWindows on its own thread)
  found: |
    0.305s SendNotifyMessageW(WM_DISPLAYCHANGE) [sent]                 -> handler: nothing
    0.606s SendMessageTimeoutW(WM_SETTINGCHANGE, SPI_SETWORKAREA) [sent] returned 1 at once (the window procedure ran) -> handler: nothing
    3.006s LoopProxy::wake() [posted]  -> handler: DisplayChanged, DisplayChanged, Wake (2.7 s and 2.4 s late)
    3.507s PostMessageW(WM_DISPLAYCHANGE) [posted, control] -> handler: DisplayChanged at 3.507 (immediate)
    4.507s SendNotifyMessageW(WM_DISPLAYCHANGE) [sent] -> handler: nothing until quit was posted at 7.008s
  implication: CONFIRMED deterministically. EventLoop hands a sent display message to its handler only when the next posted message reaches the thread; a posted one is handled at once. Real WM_DISPLAYCHANGE / WM_DPICHANGED / WM_SETTINGCHANGE are sent messages (Win32 docs: "sent to all (top-level) windows"), and the 26 s miss in the UAT log is what a sent message predicts (a posted one would have been handled within milliseconds).

- timestamp: 2026-11-22T20:36:59.396Z
  checked: 02-12-SUMMARY.md verification of the display path; docs/legacy/formats.md default of FullScreenPerformance
  found: the only real-OS-path check was "five WM_DISPLAYCHANGE posts to the service window" and "a TaskbarCreated posted to the Sucrose windows" (PostMessage). FullScreenPerformance defaults to Resume, i.e. no 1 s FULLSCREEN_TIMER.
  implication: posted synthetic messages make GetMessageW return, so they cannot show the bug; the default configuration is the one with no periodic wake. UAT test 3 ran with Pause, whose 1 s timer would have drained PENDING every second and masked the bug.

## Resolution

root_cause: "EventLoop::run (crates/sucrose-platform/src/os_windows/event_loop.rs) hands queued LoopEvents to the handler only after GetMessageW returns, but WM_DISPLAYCHANGE, WM_DPICHANGED and WM_SETTINGCHANGE are sent (nonqueued) messages: GetMessageW runs loop_proc for them, loop_proc pushes DisplayChanged into PENDING, and GetMessageW keeps blocking until some posted message arrives. In steady state the service thread receives no posted message (renderer Clock is relayed on reader threads without a wake, Hello/Playing are one-shot, FULLSCREEN_TIMER is off with FullScreenPerformance=Resume), so the debounce never started when the non-primary virtual display was disabled at 19:09:15Z; the event was drained only ~35 s later by an unrelated posted message, after the display had come back at 19:09:41Z, so no Close was ever produced; contributing: the AND-condition that nothing incidental posted to the service thread (Resume config, non-primary-only change)"
fix:
verification:
files_changed: []
