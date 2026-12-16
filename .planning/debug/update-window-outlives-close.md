---
status: awaiting_human_verify
trigger: "update-window-outlives-close: When the setup asks Sucrose to close for an update, the compact Update window's process ends together with the service, so the setup does not wait its full STOP_WAIT (10 s) and does not have to terminate it (05-UAT 2026-12-16 machine finding, maintainer's choice /gsd-debug)."
created: 2026-12-16T03:38:27.853Z
updated: 2026-12-16T04:05:11.374Z
---

## Current Focus

known_pattern_candidate: none
bug_class: Bohrbug for C1 (deterministic: the service's closing logic); C2 (the compact window process not ending) was seen once, in the Sandbox only
hypothesis: AND-gate of two conditions. C1 (code, service): Close Applications (tray Exit and the setup's CloseForUpdate share it) counts the registered Portal as gone when its CONNECTION ends (Event::PortalGone -> Closing::portal_gone), but every Portal ends its connection the moment its ipc thread reads the Close (ipc.rs serve(): Served::Final drops both pipe handles), before its UI has quit; so the service exits at once, its CLOSE_TIMER/end_portal fallback (CLOSE_GRACE_MS 2 s) never runs, and a Portal process that does not end is left to the setup's STOP_WAIT and terminate. C2 (runtime, Portal): the compact Update window's process did not end for >=10 s after reading Close in the Sandbox (cause not identified offline; the window logs nothing on Close or at the end of its GPUI run).
test: TDD: an integration test in apps/sucrose/tests/portal.rs: a scratch service, a fake Portal whose PortalHello pid is a stand-in process that keeps running, the setup's CloseForUpdate on its own connection, the fake Portal reads Close and drops its connection; the service must still run 800 ms later, and must exit after the stand-in ends, with "the Portal process ended" in its log
expecting: RED on the current code (the service exits right at the disconnect), GREEN after the fix
next_action: "the orchestrator runs the ignored desktop test the_update_window_ends_with_sucrose_when_the_setup_asks_it_to_close on an update-trial release build (commands in the checkpoint) and reports the timings line and pass/fail"

reasoning_checkpoint:
  hypothesis: "The setup waits STOP_WAIT because the service exits as soon as the Update window's CONNECTION ends (C1) while the Update window's PROCESS keeps running (C2): Closing::portal_gone is called from Event::PortalGone, and the Portal ends its connection when it reads Close, before it quits"
  confirming_evidence:
    - "Service log: 'the portal disconnected' 0.8 ms after 'Close Applications chosen' and 'the service exits' 20 us after that; the Portal's ipc thread only ends its connection after a final event (no 'service lost' WARN in the Portal log), so the disconnect is the Portal reading Close, not the process ending"
    - "measure.csv: pid 6016 alive 10 s after the disconnect (90.5 MB, idle), gone only after the setup's STOP_WAIT; service.rs PortalGone handler calls closing.portal_gone() unconditionally and CLOSE_TIMER's end_portal runs only while portal_done is false"
  falsification_test: "With the service waiting for the Portal process: if a fake Portal that drops its connection on Close while its claimed process keeps running still lets the service exit at once, C1 is not the mechanism. If the maintainer's local run shows the compact window process ending within ~0.5 s of Close, C2 is Sandbox-specific and the service fix alone bounds it to CLOSE_GRACE_MS"
  fix_rationale: "The service's contract to the setup and to Close Applications is 'the renderers ended and the Portal is gone' (lifecycle::Closing); following the Portal's process instead of its connection restores that contract and re-enables the existing 2 s end_portal fallback, so whatever C2 is, the service never exits while its Portal process runs, and the setup finds App\\ empty within at most CLOSE_GRACE_MS (2 s) instead of STOP_WAIT (10 s) plus a terminate"
  blind_spots: "C2's mechanism (why GPUI's cx.quit() did not end the compact window in the Sandbox while it ends the main Portal in <0.5 s) is not identified; the local run may not reproduce it (no GPU starvation, no adapter retry); if C2 holds on real machines, the window is ended by the service after 2 s instead of closing by itself"
  candidate_causes:
    - "code (service): connection end taken for process end in Close Applications (C1)"
    - "environment/runtime (Portal process in the Sandbox: GPU memory starvation, adapter retry, setup window in front): the compact window process does not get through quit/teardown (C2)"
    - "code (Portal): compact window's Close handler (cx.quit() with its window shown) differs from the paths that ended fine (main Portal Close in out/7, hide-then-quit 6360, remove_window-then-quit 3208) - not proven"
  and_gate: "yes: the 10 s gap needs C1 (the service stops waiting at the disconnect) AND C2 (the process does not end by itself); either alone gives no gap. Fixing C1 bounds the gap whatever C2 is; C2 gets diagnostic log lines (Close received, GPUI run returned) so the local run and any later Sandbox run show where it stops"

## Symptoms

expected: During an update started from the compact Update window (the Portal is closed, tray "Check for updates"), the setup's close-for-update request ends every Sucrose process in App\, the Update window included, within a moment; the setup moves from "setup asked Sucrose to close" to "setup stage=finishing" without waiting STOP_WAIT (10 s, apps/sucrose-setup/src/install.rs:41) and without terminating anything. This is what the 05-103 design meant to achieve.
actual: In the 2026-12-16 Windows Sandbox re-run (target/sandbox/round-e/uat-11c.wsb, logs in target/sandbox/round-e/out-uat3) the service logged "the setup asked Sucrose to close for its install", "Close Applications chosen, closing the renderers and the Portal", "the portal disconnected" and "the renderers ended and the Portal is gone, the service exits" at 03:21:23.247Z..03:21:23.248Z and stopped at 03:21:23.257Z, but the Update window's process (sucrose-portal pid 6016) was still sampled at 03:21:33.287Z. The setup logged "setup closing processes=2" and "setup asked Sucrose to close" at 03:21:23.247Z and "setup stage=finishing" only at 03:21:33.385Z (the end of STOP_WAIT, after which it terminates what is left). The Update window wrote no log line after "update dialog state=Installing" at 03:21:09.581Z (no close, no disconnect line). Effect: an update with the Update window open takes about 10 s longer and the window disappears abruptly.
errors: none; only the 10 s gap between the setup's "asked Sucrose to close" (03:21:23.247Z) and "stage=finishing" (03:21:33.385Z).
reproduction: Windows Sandbox step 7 of the 05-108 runbook (packages 26.11.22.1 -> 26.11.22.2 built from b6aac288): with the Portal closed, tray "Check for updates" -> the service starts the compact Update window (log "update window started pid=6016", "portal registered pid=6016"), downloads and verifies the update, starts the installer with --update (03:21:15Z); the setup window installs and at Stage::Closing sends the close-for-update request -> the service closes and exits, the Update window stays. Not yet reproduced outside the Sandbox.
started: First observable on 2026-12-16; in the earlier Sandbox runs (05-99, UAT 11/11b) no GPUI window could open, so this path never ran to the close before the 05-100..05-108 gap round.

## Eliminated

- hypothesis: "(a) the service queued PortalEvent::Close and exited before its link writer wrote it, so the Update window never heard the Close"
  evidence: "the service saw the Portal's connection end 0.8 ms after the Close; the Portal ends its connection only after a final event (no 'service lost' WARN in its log), and the RED test shows the same 1-2 ms disconnect from a Portal that ends its connection when it reads the Close"
  timestamp: 2026-12-16T03:54:19.941Z

## Evidence

- timestamp: 2026-12-16T03:38:27.853Z
  checked: target/sandbox/round-e/out-uat3/now/Log/Service.2026-12-16.log lines 49-65 and Setup.2026-12-16.log lines 29-36, Portal.2026-12-16.log (out-uat3/7/Log) lines 34-56 (read by the orchestrator)
  found: Service: 03:21:05.276Z "update window started pid=6016", 03:21:05.304Z "portal registered pid=6016", 03:21:15.239Z "update installer started args=--update", 03:21:23.247266Z "the setup asked Sucrose to close for its install", 03:21:23.247324Z "Close Applications chosen, closing the renderers and the Portal", 03:21:23.248109Z "the portal disconnected", 03:21:23.248129Z "the renderers ended and the Portal is gone, the service exits", 03:21:23.257526Z "the service stopped". Setup: 03:21:23.246416Z "setup closing processes=2", 03:21:23.247498Z "setup asked Sucrose to close", 03:21:33.385882Z "setup stage=finishing", 03:21:33.387309Z "setup swapped". Portal (pid 6016): last line 03:21:09.581659Z "update dialog state=Installing"; the next Portal line is the new Portal after the restart (03:21:34Z).
  implication: the service considered the Portal gone 0.8 ms after it chose Close Applications; the Update window never logged that it received Close or lost the service, and lived until the setup's STOP_WAIT ended

- timestamp: 2026-12-16T03:38:27.853Z
  checked: code locations (rg, not yet read in depth)
  found: the Update window answers PortalEvent::Close (and AlreadyOpen, Refused) with cx.quit() at apps/sucrose-portal/src/dialogs/update.rs:464-465; the service sends PortalEvent::Close at apps/sucrose/src/service.rs:4336 and :4592; PortalRegistry send/offer in apps/sucrose/src/portal_link.rs; STOP_WAIT and wait_gone in apps/sucrose-setup/src/install.rs:41 and :253
  implication: the close path exists; whether Close reaches pid 6016 before the service exits, and what the Update window does on EOF/disconnect, is unknown
