---
status: diagnosed
trigger: "Investigate issue: update-installer-failure-leaves-sucrose-closed. When the update installer cannot show its window or ends early, Sucrose does not stay closed: the installed Sucrose comes back (or the installer takes its silent path), as in the legacy app, where the installer itself stopped the old Sucrose only once it ran."
created: 2026-12-15T20:26:08.876Z
updated: 2026-12-15T20:31:51.828Z
goal: find_root_cause_only
gap: G-05-11a
---

## Current Focus

bug_class: Bohrbug (deterministic; reproduced 2/2 in fresh Sandbox sessions; any pre-swap end of an update run gives the same result)
hypothesis: CONFIRMED (AND of two code causes, see Resolution)
test: done (logs, code reading with line numbers, gpui open_window semantics, legacy comparison, 2 non-GUI unit tests)
expecting: n/a
next_action: none (goal find_root_cause_only); return ROOT CAUSE FOUND to the orchestrator

reasoning_checkpoint:
  hypothesis: "Sucrose stays closed because the service closes itself as soon as CreateProcess of the installer returns (update.rs:574-582 -> service.rs:4517-4553, 4820) AND the setup brings Sucrose back only after its swap (install.rs:513 run_new_service, 685 roll_back) or by the Done page button, never when an update run ends before the swap; in the windowed --update run the install itself starts only inside the GPUI build closure (ui/mod.rs:787-788 -> 523-525), so a window that cannot be created ends the setup with nothing installed and nothing restarted (ui/mod.rs:801-805, main.rs:124 exit 0)"
  confirming_evidence:
    - "Service log: 'update installer started' then 'Sucrose closes for it' 0.1 ms later (run 2), service stopped 2 s before the setup's window error"
    - "Setup log: no 'setup page=' and no 'setup stage=' line after 'setup window starts page=Progress update=true'; gpui-pre app.rs:1794-1821 calls build_root_view only after Window::new succeeds"
    - "measure.csv: no sucrose process for 7.5 min after the update; App\\ intact (app-files.txt)"
    - "update.rs tests pass: Exit right after a successful spawn; only a spawn failure keeps Sucrose"
    - "install.rs: no start of Sucrose on any of the 15 pre-swap Err returns; ui Error/Stop/close paths only remove the window"
  falsification_test: "a setup --update run that fails before its swap (fake Host returning an Err from install, or a window open error) followed by a running App\\sucrose.exe; or a Service log showing the service alive after 'update installer started' until the setup's Closing stage. Neither exists in the code or the logs."
  fix_rationale: "n/a (diagnose only); direction: restore the legacy order (the installer stops Sucrose when it is about to replace it, which install.rs:468-478 already does) and make every pre-swap end of an --update run start the intact App\\sucrose.exe again, plus a silent fallback when the window cannot open"
  blind_spots: "the real windowed update path with a working GPU was never run end to end in the Sandbox (05-99 ran it once and it succeeded); RealOs::stop on a running service while the service is still alive (the 10 s grace then terminate) is unexercised; a setup that panics or is killed has no handler at all (no log line, no restart)"
  candidate_causes:
    - "code: service hand-over exits at spawn (update.rs:582, service.rs:4517-4553)"
    - "code: setup has no restart of the installed Sucrose on a pre-swap end and no silent fallback when its window cannot open (ui/mod.rs:787-805, install.rs pre-swap returns, main.rs:26-48)"
    - "environment (trigger only, G-05-11b): GPUI cannot create the DirectX renderer in this Sandbox session (0x8007000E on the Intel adapter, renderer failure on the NVIDIA adapter)"
    - "config/docs: D-066 (5) and main.rs:1 still call --update a silent flag; 05-88 routed --update alone to the window, so a visible-mode update now depends on GPUI drawing a window"
  and_gate: "yes: both code causes are needed. If the service stayed until the setup reached its Closing stage (legacy order), a pre-swap failure would leave Sucrose running; if the setup restarted App\\sucrose.exe on every pre-swap end, the early service exit would be harmless. The window failure is only the trigger; any other pre-swap end (verification, runtime prompt refused, AlreadyRunning, Stop Setup, close mark, StartupUnreadable, close_app failure, a panic) gives the same result."

## Symptoms

expected: In a fresh Windows Sandbox after the silent trial install 26.11.22.1, with the Portal closed, Check for Updates in the tray opens a separate small "Sucrose Update" window; the setup then shows its update page and Sucrose comes back as 26.11.22.2. If the installer cannot show its window or fails before it installs, the user is not left without Sucrose.
actual: User reported: "ne yükleme sonrası portal açıldı ne de update penceresi. güncellemeleri denetle dediğimde sucrose kapandı" (= neither the Portal after the install nor the Update window opened; when I chose Check for Updates, Sucrose closed). Twice, in two fresh Sandbox sessions.
errors: Service log: "update installer started args=--update", "the update installer started, Sucrose closes for it", "the renderers ended and the Portal is gone, the service exits", "the service stopped". Setup log: "setup started args=--update window", "setup window starts page=Progress update=true", then "ERROR sucrose_setup::ui: cannot open the setup window error=Creating DirectX renderer" and nothing after it. measure.csv: the update setup ran about 5 s and no sucrose process came back.
reproduction: Test 11 in UAT (05-UAT.md, gap G-05-11a). The window failure itself is the GPU fallback gap G-05-11b, investigated separately; this session is about what happens to Sucrose when the update installer fails or ends early, for any reason.
started: Discovered during UAT on 2026-12-15 (Round E UAT of phase 05).

## Eliminated

- hypothesis: the setup's own Stage::Closing (or a crash) ended the service, not the service's own exit
  evidence: the service logged its own exit path ("Sucrose closes for it", "the service exits", "the service stopped", Service log run 1 lines 90-93, run 2 lines 72-75); the setup never logged a "setup stage=" line in the --update run, so close_app never ran
  timestamp: 2026-12-15T20:31:51.828Z

- hypothesis: the setup installed 26.11.22.2 (or rolled back) but the new or old service failed to start or exited at once
  evidence: no "setup stage="/"setup swapped"/"rolled back" line; measure.csv has no sucrose process at all from 23:07:45.60 to 23:15:17; each Service log has a single "the service is starting" line (line 1); app-files.txt lists App\files.json and App\sucrose.exe with no App.new-*/App.old-* leftovers and tasklist.txt has no sucrose process: the old install was intact and simply not running
  timestamp: 2026-12-15T20:31:51.828Z

- hypothesis: the update took the silent path (args -s) and failed silently
  evidence: the setup logged "setup started args=--update window" (the window path, main.rs:116); a manual check always uses --update alone (update.rs:566-571)
  timestamp: 2026-12-15T20:31:51.828Z

- hypothesis: the service waits for a sign from the installer and the sign was misread
  evidence: hand_over reports Exit right after runner.start returns Ok (update.rs:574-582), and the unit test a_verified_package_goes_to_the_runner_then_the_service_is_asked_to_exit passes with "Installing is reported, then the exit is asked for, and nothing follows" (run 2026-12-15, 2 passed); there is no sign to misread
  timestamp: 2026-12-15T20:31:51.828Z

## Evidence

- timestamp: 2026-12-15T20:26:08.876Z
  checked: .planning/debug/knowledge-base.md (grep update|installer|setup)
  found: no entry about the update installer, the setup or the service exit for an update
  implication: no known-pattern candidate; investigate from scratch

- timestamp: 2026-12-15T20:30:16.990Z
  checked: Service logs target/sandbox/round-e/out-uat/now/Log/Service.2026-12-15.log (lines 86-93) and out-uat2 (lines 68-75)
  found: run 1 "update check result=verified 26.11.22.2" 20:07:37.031Z, "update installer started args=--update" 20:07:45.032Z, "the update installer started, Sucrose closes for it" 20:07:45.740Z, "the renderers ended and the Portal is gone, the service exits" 20:07:45.747Z, "the service stopped" 20:07:45.784Z. Run 2 "update installer started" 20:22:43.304498Z, "Sucrose closes for it" 20:22:43.304604Z (0.1 ms later), "the service stopped" 20:22:43.322Z.
  implication: the service exits within 0.02-0.75 s of the installer process being created, before the setup has logged anything beyond its start line; it waits for no sign from the installer.

- timestamp: 2026-12-15T20:30:16.990Z
  checked: Setup logs out-uat/now/Log/Setup.2026-12-15.log and out-uat2 (the --update lines)
  found: "setup started args=--update window" 20:07:45.129Z, "setup window starts page=Progress update=true" 20:07:45.777Z, GPU lines, "ERROR sucrose_setup::ui: cannot open the setup window error=Creating DirectX renderer" 20:07:50.301Z and nothing after. No "setup page=" line (SetupWindow::new logs it, ui/mod.rs:522) and no "setup stage=" line. Run 2 identical (window error 20:22:45.325Z, 2.0 s after the service had stopped).
  implication: the install never began: the setup quit without touching App\ and without starting anything.

- timestamp: 2026-12-15T20:30:16.990Z
  checked: target/sandbox/round-e/out-uat/7/measure.csv (500 ms samples, +03:00)
  found: service pid 348 last sampled 23:07:45.60; the update setup (pid 8, Sucrose_Bundle_.NET_Framework_4.8_x64_26.11.22.2) ran 23:07:45.05..23:07:50.31; no sucrose or sucrose-portal process from 23:07:45.60 until 23:15:17 (pid 2676/6488, after the log copy at 23:11, not started by the setup, which had ended at 23:07:50).
  implication: confirms Sucrose stayed closed for 7.5 min after the failed update until started by hand.

- timestamp: 2026-12-15T20:30:16.990Z
  checked: apps/sucrose/src/update.rs hand_over (552-593), DetachedRunner (178-187)
  found: hand_over reports Installing, calls deps.runner.start (574) = sucrose_platform::spawn_detached(...).map(drop) (185), i.e. Ok as soon as CreateProcess returns; on Ok it logs "update installer started" (581) and at once report(UpdateReport::Exit) (582). Only a spawn error keeps Sucrose running (InstallerNotStarted, 585-590). The unit test a_verified_package_goes_to_the_runner_then_the_service_is_asked_to_exit (1929-1986) asserts "Installing is reported, then the exit is asked for, and nothing follows" (1979-1983).
  implication: by design the service never waits for the installer to show its window, take Setup.lock, reach its swap or end.

- timestamp: 2026-12-15T20:30:16.990Z
  checked: apps/sucrose/src/service.rs Close Applications branch (4517-4560) and exit (4820-4821)
  found: Event::Update(UpdateReport::Exit) shares the tray Exit branch "Close Applications either way, whatever AppExit says, so that the installer finds no Sucrose process running" (4517-4518); logs "the update installer started, Sucrose closes for it" (4530), start_shutdown (4553), then "the renderers ended and the Portal is gone, the service exits" / Flow::Exit (4820-4821). No watchdog, no handle on the installer, nothing left behind that could bring Sucrose back.
  implication: once Exit is reported the only way Sucrose returns is the setup starting it.

- timestamp: 2026-12-15T20:30:16.990Z
  checked: apps/sucrose-setup/src/main.rs (1-4, 26-48, 105-124), args.rs, ui/mod.rs run_window (775-811), SetupWindow::new (507-527), first_page (193-194)
  found: --update without -s is not silent (main.rs:113 checks only parsed.silent) and goes to ui::run_window (117-123); main returns ExitCode::from(EXIT_OK) (124) whatever happened. In run_window the install is started only from inside the gpui_kit::open_window build closure (787-788: SetupWindow::new -> begin_install at 523-525). On open failure the spawned task logs "cannot open the setup window" and cx.quit() (801-805). No silent fallback and no start of the installed Sucrose in that path. The doc comment main.rs:1 and D-066 (5) still say --update is a silent flag "installs without a window".
  implication: a window that cannot be created means no install at all, exit code 0, and Sucrose stays closed.

- timestamp: 2026-12-15T20:30:16.990Z
  checked: gpui-kit-0.13.0 src/lib.rs open_window (190-211); gpui-pre fork rev 6043e558 (Cargo.lock) src/app.rs open_window_sync (1786-1825)
  found: open_window_sync calls Window::new first (1794); only on Ok does it call build_root_view (1801); on Err it removes the slot and returns the error (1821). gpui_kit::open_window wraps it and the build closure runs only inside that Ok arm.
  implication: confirms that SetupWindow::new (and with it begin_install) never runs when the renderer cannot be created.

- timestamp: 2026-12-15T20:30:16.990Z
  checked: apps/sucrose-setup/src/install.rs run_install/install_locked (362-556), run_new_service (635-644), Undo::roll_back (660-700); ui/mod.rs on_message (566-592), stop (634-639), may_close (669-674), start_sucrose (661-666); ui/pages.rs footers (331, 438, 511, 518, 553); ui/host.rs start_sucrose (88-95)
  found: every failure before the swap returns Err without starting anything: MissingRequired (373), AlreadyRunning (385), lock error (389), recover_leftovers/StartupUnreadable (440, 442), unpack/verification (449-452, 598-617), RuntimeRefused/RuntimeFailed (458-465), close_app/stop_classic (471-478), swap_classic (483-486), the two renames (490-502). The window shows the Error page (586-590) whose Close only removes the window (pages.rs:553) and on_window_closed quits (mod.rs:784); Stop Setup and the close mark before the swap stop setup and close (634-639, 669-674; install thread parks, 466-469). The silent run (main.rs:26-48) returns EXIT_FAILED on the same errors. The only starts of Sucrose in the setup are run_new_service after the swap (513), Undo::roll_back's restart of the previous service when had_app (685-687) and the Done page's Start Sucrose button (pages.rs:518 -> host.rs:88).
  implication: an update run that ends before its swap, for any reason, leaves the user with no Sucrose: nothing restarts the installed (old, still intact) version.

- timestamp: 2026-12-15T20:30:16.990Z
  checked: apps/sucrose-setup/src/install.rs Stage::Closing (468-478), close_app (625-632), RealOs::stop (234-248); 05-86-SUMMARY line 118; D-066 (1)
  found: the setup itself ends every process whose image lies in App\ (10 s to end on its own, then terminate) right before the swap. 05-86-SUMMARY: "nothing in this plan asks the service to exit, so an update started without a prior close request waits the full 10 s when the service runs".
  implication: the service's own early exit is not needed for correctness: the installer already stops Sucrose at the point where it is about to swap (as legacy did); the early exit only saves up to 10 s.

- timestamp: 2026-12-15T20:30:16.990Z
  checked: legacy src/Update/Sucrose.Update/View/MainWindow.xaml.cs StepRunning/StepExtracting (190-280), src/Shared/Sucrose.Shared.Space/Helper/Processor.cs Run (64-81), src/Bundle/Sucrose.Bundle/Main.xaml.cs Window_ContentRendered (564-628), App.xaml.cs OnStartup (48-76)
  found: the legacy Update window only starts the Bundle (MainWindow 210, 262: SSSHP.Run = Process.Start, no wait, Processor.cs 78-80) and closes nothing itself (no Kill/Terminate in MainWindow.xaml.cs). The Bundle stops the old Sucrose itself, and only in Window_ContentRendered (564), i.e. after its window has rendered: TerminateProcess("Sucrose") twice (572, 576; kills every process whose name contains Sucrose, Main.xaml.cs 325-338). It then extracts, checks hashes and starts the Launcher on success (607-619). A silent /s run still shows the (transparent, hidden) Main window through ShowDialog (App.xaml.cs 66-74), so ContentRendered drives it too.
  implication: in legacy a Bundle that cannot render or dies before ContentRendered leaves the old Sucrose running; the Rust hand-over inverted the order (the service leaves first, the installer acts later).

- timestamp: 2026-12-15T20:30:16.990Z
  checked: governing decisions: 05-CONTEXT D-07 (132-135), D-09 (140-143), D-11 (151-157); docs/DECISIONS.md D-066 (463-467), D-019 (101-104); 05-82-PLAN truth (line 27), 05-82-SUMMARY (54, 66-67, 134); 05-86-SUMMARY (66, 91, 118); 05-88-PLAN truth (31-32), 05-88-SUMMARY (67, 86); docs/FEATURES.md Updates row (155)
  found: D-09 "Any failure leaves the previous install (C# or Rust) working" (files only; no decision says who restarts it). 05-82-PLAN truth 27 chose "starts the staged installer detached ... reports Installing (\"Sucrose will close and open again\"), then ends the Portals, the renderers and itself through the existing exit path, so the installer finds no Sucrose process running". 05-82-SUMMARY 134 names only the library-move limit. 05-86 built the silent engine where --update was silent (D-066 (5)); 05-88 made --update alone open the window on the Progress page (05-88-PLAN 32) and the window run was never exercised with a real package or a failed window (05-88-SUMMARY 86). No decision covers an installer that ends before its swap after the service left.
  implication: the gap is a design hole between 05-82 (service leaves at once) and 05-86/05-88 (setup restarts Sucrose only after its swap), not a coding slip in one function.

- timestamp: 2026-12-15T20:31:51.828Z
  checked: cargo test -p sucrose --bin sucrose -- update::tests::a_verified_package_goes_to_the_runner_then_the_service_is_asked_to_exit update::tests::an_installer_that_does_not_start_reports_installer_not_started (log /tmp/claude-1000/s/169852647929/scratchpad/upd-tests.log)
  found: 2 passed, 0 failed. The first asserts that after a successful runner.start the last report is Exit right after Installing; the second that only a failed spawn keeps Sucrose running ("Sucrose does not close when no installer runs").
  implication: the hand-over contract the code and its tests enshrine is "exit as soon as the process exists"; the contract has no case for an installer that exists but ends early.

- timestamp: 2026-12-15T20:31:51.828Z
  checked: target/sandbox/round-e/out-uat/now/app-files.txt and tasklist.txt (copied 23:11 local)
  found: App\files.json and App\sucrose.exe present, no App.new-*, App.old-* or classic leftovers; no sucrose process in tasklist
  implication: the previous install was intact (D-09 held for the files); only the restart was missing, so restarting App\sucrose.exe is always possible on a pre-swap end.

## Resolution

root_cause: "(1) Service: update::hand_over (apps/sucrose/src/update.rs:552-593) reports UpdateReport::Exit as soon as DetachedRunner::start (spawn_detached, :185) returns Ok, i.e. when CreateProcess succeeded, and the service turns that into Close Applications and exits (apps/sucrose/src/service.rs:4517-4553, 4820-4821) with no wait for any sign that the installer shows its window, takes Setup.lock or reaches its swap, and nothing left behind to bring Sucrose back; (2) Setup: in --update mode nothing restarts the installed (intact) App\\sucrose.exe when the run ends before its swap: the windowed run starts the install only from the GPUI build closure (apps/sucrose-setup/src/ui/mod.rs:787-788 -> 523-525), so a window that cannot be created ends the process with nothing done and exit code 0 (ui/mod.rs:801-805, main.rs:117-124), with no fallback to the silent engine; the Error page, Stop Setup and the close mark only close the window (ui/mod.rs:586-590, 634-639, 669-674, pages.rs:553); the silent run returns EXIT_FAILED (main.rs:26-48); the only starts are after the swap (install.rs:513, 685-687) or the Done button (pages.rs:518). The legacy order was the reverse: the C# Update window only started the Bundle (MainWindow.xaml.cs:210, 262) and the Bundle killed the old Sucrose itself in Window_ContentRendered (Main.xaml.cs:564-576), so a Bundle that could not render left Sucrose running."
fix:
verification:
files_changed: []
specialist_hint: rust
suggested_fix_direction: "Setup side (covers 'any reason'): in --update mode start App\\sucrose.exe again on every end before the swap (window open failure, Error page Close, Stop Setup, close mark, silent-run errors, early main.rs returns), and when the window cannot open fall back to the silent engine (run_install with the same Host) instead of quitting; return a non-zero exit code when nothing was installed. Service side (legacy order): do not exit at spawn; let the setup close Sucrose when it reaches Stage::Closing (it already stops every App\\ process, install.rs:468-478; a close request over the existing launcher pipe would avoid the 10 s grace of RealOs::stop), or at least wait for the setup to take Setup.lock / reach Closing and stay when the installer process ends first. Update tests: update.rs a_verified_package_goes_to_the_runner_then_the_service_is_asked_to_exit enshrines the exit at spawn; add a setup test with a fake Host that an --update run ending before the swap calls start_sucrose. Docs: D-066 (5) and main.rs:1 still call --update silent; FEATURES Updates row (155) says the service closes Sucrose right after the start."
