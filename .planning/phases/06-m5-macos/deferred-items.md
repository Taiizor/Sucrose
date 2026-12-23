## Deferred Items

- The Linux build of `sucrose-platform` warns `unused dependency `tracing`` (cargo `unused_dependencies`)
  status: resolved
  **Resolved:** 06-24 declares `tracing` for Windows and macOS only. The container's native Linux clippy of the whole workspace (`target/linux-check/06-24-2.log`, rustc 1.100.1, not committed) has no such warning for `sucrose-platform`.
  **What:** found while linting for plan 06-03, present in earlier container logs too: only the Windows modules (and now the macOS event loop) use `tracing`, and the dependency is declared for every target. A warning of Cargo, not of rustc, so `-D warnings` does not fail on it.

- The window server may keep listing the window of a dropped macOS desktop surface
  status: resolved
  **What:** run 51117374998 (06-07 code) and run 51128019865 listed the window, off screen, 5 s after the drop on all three macOS legs. 06-08 moved the release of the window and its view inside the autorelease pool of the drop (`ce06b062`), and in run 51140744510 all three legs say "the window server no longer lists the dropped window", so that release was the cause as far as these legs show.
  **Round B note:** the test still requires only that the window leaves the screen; when surfaces are attached and dropped on display changes, count the process's windows over several cycles. Run 51236971579 (06-13): one window before five attach and drop cycles and one after them, on all three legs.

- A rule that recovers does not re-apply another rule that still holds until the next evaluation
  status: open
  **What:** found while pinning the lock and sleep order for plan 06-10, read from `apps/sucrose/src/governor.rs` and `service.rs`, not run. When the Sleep rule holds the wallpaper (the sleep was announced before the lock) and the Mac or PC wakes still locked, the wake event only undoes Sleep; Lock acts at the next evaluation. With a polled rule armed (the default, Screen saver) that is the next 1 s tick; with only event rules armed no timer runs, so the wallpaper plays behind the lock screen until the next session event. Not specific to macOS: the Windows service takes the same path.

- The renderer's "is the desktop in front" answers no on macOS when the desktop is in front
  status: open
  **What:** found by reading for plan 06-12, not run. `DesktopFocus::is_desktop` in `apps/sucrose/src/render.rs` (for `InputDesktop`) asks `foreground_window()` and requires a desktop window class, while macOS answers None for the desktop (the service's `desktop_has_focus` reads None as the desktop). Nothing is forwarded on macOS yet (raw input is unsupported there), so this matters when input forwarding comes (Round D).

- Two desktop tests time out on the slow Windows i686 runner
  status: open
  **What:** CI run 51231648717 (06-13, push 2): `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` and `an_engine_change_restarts_the_running_wallpaper_on_the_engine_chosen` failed on check (windows-latest, i686), each after waiting 30 s for renderers under load. Pre-existing and outside this plan; not investigated here.
  **Again (06-17):** run 51282086036, attempt 1, the second of the two (`portal.rs:1071`, "1 slot(s) had to log 1 start(s) each, seen [(0, 0)]", a CEF start). It is the only failed job of that run; the orchestrator started a rerun of it.

- A macOS renderer that closes logs a playback error from mpv
  status: open
  **What:** seen in the desktop logs of CI run 51236971579 (06-13): 15 times `playback ended with an error error=video output initialization failed`, each just before `the renderer stopped` (after the service asked it to close or closed the connection). The renderers ended as expected; the cause was not investigated.

- The macOS fullscreen rule can see a system window above the ordinary level as a fullscreen application
  status: open
  **What:** follows from 06-13's widening (a covering window of the frontmost application counts at level 0 or above, for fullscreen games), read from the code, not run. If `loginwindow` or `ScreenSaverEngine` is the frontmost application with a window covering a display, the FullScreen rule can act on it. Lock ranks above FullScreen, but FullScreen ranks above ScreenSaver, so with Screen saver set to Close and Full screen set to Pause the wallpaper could be paused instead of closed.

- A save panel that macOS cannot make holds the service's main thread for a minute
  status: open
  **What:** run 51282086036 (06-17), check (macos-26-intel, x86_64): `+[NSSavePanel savePanel]` took 60 s and answered nil ("the save panel showed after None, answer Some(None) after 60.117014437s"); in run 51272336570 the same leg ended the process there. Since 06-17 Create Log File then gives no file and logs a warning, and Sucrose goes on. The call has to be made on the main thread, so while it blocks the menu bar icon does not answer and the service handles no rule, display or renderer event; the renderers are processes of their own and play on. The person gets no message. Seen on one hosted image only, never on a real Mac (06-REAL-MAC, the Create Log File row).

- On macOS a switch to a Space with the same old picture right after a set reads as "kept" and turns Background Image off
  status: open
  **What:** finding D of the review of 06-19, fixed only in part by 06-24 (`e0dd5aac`): when the person switches Spaces between the set and the read-back and the other Space shows the same picture as the one that was written (every Space with one wallpaper, the usual case), the answer is the old picture, the apply fails and Background Image goes off with the toast. A possible follow-up: try the set once more on that answer before failing. An empty answer of macOS also stays a failure. Not run on a Mac.

- A Portal that started a service does not wait for it on Unix
  status: open
  **What:** seen while fixing the service's side in 06-25 (`fix(06-23): wait for the Portals the service started`): `apps/sucrose-portal/src/ipc.rs` `start_service` drops the child of `spawn_detached`, so a service that a still open Portal started and that then ends stays a zombie of that Portal until it ends. Read, not run.

- A macOS login item that stops starting after it once worked is not noticed
  status: open
  **What:** the check of D-079 (06-25) runs only when an item is newly registered. An update that replaces `Sucrose.app` registers nothing, so an item that launchd then refuses (as `EX_CONFIG` on the hosted macOS 26 Intel image) stays "on" and starts nothing. Round E's installer or updater should unregister and register the item after it replaced the app. Read, not run.

- macOS writes Windows-only engine lines into its service log
  status: open
  **What:** seen in the app test logs of CI run 51370611473: `Visual C++ Redistributable arch=...` and `WebView2 Runtime floor=...` at INFO on macOS, from engine detection. Harmless words in a person's log.

- A scratch service that turns Normal startup off removes the person's own start entry on macOS
  status: open
  **What:** 06-25 refuses to register and to repair while `SUCROSE_DATA_DIR` is set; turning startup off is not refused, so a scratch service whose Portal chooses "off" still unregisters the item inside the app and removes `~/Library/LaunchAgents/dev.sucrose.Sucrose.plist`. Windows and Linux entries have no such guard either. Read, not run.

- launchd does not start the login item inside `Sucrose.app` on the hosted Intel images
  status: open
  **What:** CI run 51390517975 (06-25, commit 7a369230), check (macos-15-intel, x86_64) (macOS 15.8.3) and check (macos-26-intel, x86_64) (macOS 26.7.3), ad hoc and self-signed alike. `SMAppService` answers enabled (status 1), `launchctl print` says `job state = spawn failed`, `last exit code = 78: EX_CONFIG`, `properties = partial import | runatload | abandon process group | resolve program | has LWCR | tle system`, and `backgroundtaskmanagementd` logs `effectiveDisposition: FATAL ERROR - fullPath is nil, container=(null)`. macos-latest (macOS 26.7.3, Apple Silicon) starts it. In run 51370611473 the macos-15-intel image started it with both signatures, so it is not fixed per image; between the two runs the test came to move the bundle into `/Applications` (`mv`) instead of copying it (`cp -R`) and the program changed, the bundle's LaunchAgent plist did not. The probe's `Probe.app` had started on the same images (06-09). Cause not known. To be taken up with /gsd-debug right after 06-25; push 5 (06-29) has to prove the fix.
  **Found (debug session macos-start-at-login-fails, 2026-12-23):** launchd logs `128: The specified path is not a bundle: Contents/MacOS/sucrose`: macOS has no container for the item's background task record, so launchd gets a relative path. Ruled out by the two runs and the records: a second copy of the app, the signature, the bundle's layout, the agent's property list. Not ruled out: `mv` instead of `cp -R`. It is neither needed for the failure (macos-26-intel failed with both) nor enough for it everywhere (macos-latest worked with `mv`), but macos-15-intel started the item after `cp -R` and never after `mv`, on the same image version, one run each: `mv` or a difference between the two runners, not known which. Reported by other vendors with the same lines: OpenLogi (issue 2309 of AprilNEA/OpenLogi, macOS 15.8.1 and 15.8.2 on Intel, Developer ID) and Kraki (pull request 709 of corelli18512/kraki, macOS 26.6.2, notarized). Why macOS has no container is not known. The next run prints the records and the log of the healthy legs too and registers the probe's app on the same runner in four ways: built in place and run by its path, built in place and opened, moved to `/Applications` and opened, copied there and opened (rust.yml, "macOS login item of the probe app (Round B)"). Whether this is recorded as a limit of macOS is the maintainer's decision.
  **Open and watched, no longer seen, cause not proven (CI run 51416069991, commit 930feb00, 2026-12-23):** launchd started the item on macos-latest, macos-15-intel and macos-26-intel, ad hoc and self-signed (`login item case=started-by-launchd`, `last exit code = 0`). Before it 6 of 8 attempts on the Intel images were dead (macos-26-intel 4 of 4, macos-15-intel 2 of 4), on the same image versions. The item's own label is the one relevant change of the product; one run does not prove that it was the cause. The probe's app started in all four ways on all three images, so nothing was separated, and it is registered only beside a dead item from now on. A pointer that did not hold: the dead items were `notified` with generation 1, but the self-signed registrations of this run were `notified` too and started. The maintainer's decision: the item stays open; every CI run prints the case, and a real Intel Mac is tried (RM-35).

- After the fallback to the LaunchAgent file the next service removes the file, and start at login is lost
  status: open
  **What:** CI run 51390517975, both Intel legs, verbatim: `macos app: FAILED normal_startup_leaves_one_entry_and_no_second_sucrose: the next service removed the LaunchAgent file`; on macos-26-intel (ad hoc) also `the answer to startup off: Some(StartupInfo { mode: Normal, entry_present: true, disabled_by_os: false, legacy_entry: false, refusal: None })`. The fallback of D-079 (e) unregisters the item and writes the file (`login item case=fell-back-to-file`, `entry=file`, the file started Sucrose), but `SMAppService` still answers enabled (perhaps for the file of the same label, not proven). `login_mac::plan_repair` removes a file beside a registered item before it looks at the stand-in mark or `--from-login`, so D-079 (f) does not hold; the service log of the start the file made says `start at login: the file beside the login item inside the app was removed` about 1.4 s after it started. Seen after it in the same logs: turning startup off logs `login item failed: SMAppServiceErrorDomain 144` (the setting follows, because the entry is gone), and on macos-26-intel (ad hoc) the test's client got mode Normal and `startup entries removed` came after it had disconnected (not analysed). To be taken up with /gsd-debug together with the item above.
  **Found and fixed in the code, proof pending (debug session macos-start-at-login-fails, 2026-12-23):** the file and the item had one label, and macOS keeps one background task record per label, so the file turned the record of the unregistered item on again. The item has its own label now, a marked file stays whatever macOS says about the item, and an item turned on again in a service that a login start made is checked too (D-079, addendum (h) to (j)). The answer with mode Normal was a race of the test: the read at the service's start reached the test's client before the answer to its request. To be resolved when a runner shows the file outliving the next start.
  **Still not proven on a Mac (CI run 51416069991, 2026-12-23):** green, but no image fell back to the file, so the macOS half of the fix did not run. The maintainer's decision: `a_login_item_that_starts_nothing_gives_way_to_the_file` (rust.yml, "macOS login item that starts nothing (Round B)") forces the fallback on all three images from the next run on. This item is resolved when that test passes there, and not before.

- On Windows a Use in a service started with no theme skipped the OS wallpaper (DESK-09)
  status: resolved
  **Resolved:** `0a96c055` (06-25): the monitors are noted at a start with nothing to play and at a Per display Use; a unit test that starts without a theme failed on Windows before the fix (`device_path: None`).
  **What:** found by the macOS app test in run 51370611473. The code is shared, so Windows had it too: `no monitor of the shell is a monitor that plays`, and the Portal was told of no display until a display change or a restart. Not run on a Windows desktop. DESK-09 is marked Complete and its real-desktop check had wallpapers already playing, so it did not cover this case: for /gsd-verify-work.

- The files Sucrose leaves outside its data folder on macOS
  status: open
  **What:** for the uninstaller of Round E. `~/Library/LaunchAgents/dev.sucrose.Sucrose.plist` (the file entry), and by the review of 06-22 and 06-23 also `~/Library/Preferences/dev.sucrose.Sucrose.plist` (GPUI writes a default in the standard user defaults, with a delay) and perhaps `~/Library/Saved Application State/dev.sucrose.Sucrose.savedState`; the app test also allows the `Caches` and `HTTPStorages` folders of the identifier. The search right after the first opening found none of them on any leg.

- The Portal logs two font lines at every start on macOS
  status: open
  **What:** seen in the app test logs of CI run 51370611473: `failed to load font ... "gpui-kit-font-that-is-not-installed"` and `skipping duplicate font .SFNS...`. They come from the gpui libraries; their source was not read.
