## Deferred Items

Statuses checked by 06-29 (2026-12-24), against the code and the records up to CI run 51606664000 (push 5 of Round B, commit b003b900, green on all ten jobs of the workflow "Rust"); an entry without a note of that date stands as written.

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
  status: resolved
  **Resolved:** 06-65 (`Platform::desktop_in_front`). `a_press_on_a_window_stays_out_of_the_page_with_the_desktop_option` ends with a press on the free desktop that has to arrive: run 53119116036, the three macOS legs.
  **What:** found by reading for plan 06-12, not run. `DesktopFocus::is_desktop` in `apps/sucrose/src/render.rs` (for `InputDesktop`) asks `foreground_window()` and requires a desktop window class, while macOS answers None for the desktop (the service's `desktop_has_focus` reads None as the desktop). Nothing is forwarded on macOS yet (raw input is unsupported there), so this matters when input forwarding comes (Round D).

- Two desktop tests time out on the slow Windows i686 runner
  status: open
  **What:** CI run 51231648717 (06-13, push 2): `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` and `an_engine_change_restarts_the_running_wallpaper_on_the_engine_chosen` failed on check (windows-latest, i686), each after waiting 30 s for renderers under load. Pre-existing and outside this plan; not investigated here.
  **Again (06-17):** run 51282086036, attempt 1, the second of the two (`portal.rs:1071`, "1 slot(s) had to log 1 start(s) each, seen [(0, 0)]", a CEF start). It is the only failed job of that run; the orchestrator started a rerun of it.
  **06-29:** 06-26 widened the engine start waits from 30 to 60 s. Run 51462151886 (before that change) was green on i686. Not proven gone.
  **Push 5:** run 51606664000 was green on i686 with the wider waits. One run; not proven gone.

- A macOS renderer that closes logs a playback error from mpv
  status: resolved (2026-12-26, plan 06-48); run 51877372415: the error line is in no job log and no artifact log of the three macOS legs
  **What:** seen in the desktop logs of CI run 51236971579 (06-13): 15 times `playback ended with an error error=video output initialization failed`, each just before `the renderer stopped` (after the service asked it to close or closed the connection). The renderers ended as expected; the cause was not investigated.
  **Again (06-29):** still in the job logs of CI run 51462151886.
  **Again (push 5):** still in the job logs of CI run 51606664000.
  **Fixed in code (06-48, `f40731b9`):** the error came with the close. The render context was freed with a file open; a closing player now stops the file first, and an end that comes after the close began is no error. That error text is no longer logged for a closing player, so its absence proves nothing: a file that did not end within the second the close waits is logged as `mpv did not end the file before the close`. Resolved once the renderer logs of push 5 of Round C show neither line.
  **Resolved:** run 51877372415 (06-48, push 5) logged the error on none of the three macOS legs, and the 91 ends after a close began that the renderer logs hold are all a stop, none an error. The second line did appear, twice on macos-latest, so the condition above was met for the error only; the wait that runs out is an entry of its own at the end of this file.

- The macOS fullscreen rule can see a system window above the ordinary level as a fullscreen application
  status: open
  **What:** follows from 06-13's widening (a covering window of the frontmost application counts at level 0 or above, for fullscreen games), read from the code, not run. If `loginwindow` or `ScreenSaverEngine` is the frontmost application with a window covering a display, the FullScreen rule can act on it. Lock ranks above FullScreen, but FullScreen ranks above ScreenSaver, so with Screen saver set to Close and Full screen set to Pause the wallpaper could be paused instead of closed.

- A save panel that macOS cannot make holds the service's main thread for a minute
  status: open
  **What:** run 51282086036 (06-17), check (macos-26-intel, x86_64): `+[NSSavePanel savePanel]` took 60 s and answered nil ("the save panel showed after None, answer Some(None) after 60.117014437s"); in run 51272336570 the same leg ended the process there. Since 06-17 Create Log File then gives no file and logs a warning, and Sucrose goes on. The call has to be made on the main thread, so while it blocks the menu bar icon does not answer and the service handles no rule, display or renderer event; the renderers are processes of their own and play on. The person gets no message. Seen on one hosted image only, never on a real Mac (06-REAL-MAC, the Create Log File row).
  **Again (06-29):** CI run 51462151886, check (macos-26-intel, x86_64): no panel after 60.34 s; the other two macOS legs showed it after about 1 s.
  **Not in push 5:** in run 51606664000 the panel showed on all three images, on macos-26-intel only after 23.0 s. The item stays open.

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
  status: resolved (06-32); CI run 51703266066 (06-37, push 2): none of the 282 Service logs in the macOS artifacts of the three images has either line, and no "engines detected" line has a `webview2` field
  **What:** seen in the app test logs of CI run 51370611473: `Visual C++ Redistributable arch=...` and `WebView2 Runtime floor=...` at INFO on macOS, from engine detection. Harmless words in a person's log.
  **Again (06-29):** still in the logs of CI run 51606664000.

- A scratch service that turns Normal startup off removes the person's own start entry on macOS
  status: open
  **What:** 06-25 refuses to register and to repair while `SUCROSE_DATA_DIR` is set; turning startup off is not refused, so a scratch service whose Portal chooses "off" still unregisters the item inside the app and removes `~/Library/LaunchAgents/dev.sucrose.Sucrose.plist`. Windows and Linux entries have no such guard either. Read, not run.

- launchd does not start the login item inside `Sucrose.app` on the hosted Intel images
  status: open
  **What:** CI run 51390517975 (06-25, commit 7a369230), check (macos-15-intel, x86_64) (macOS 15.8.3) and check (macos-26-intel, x86_64) (macOS 26.7.3), ad hoc and self-signed alike. `SMAppService` answers enabled (status 1), `launchctl print` says `job state = spawn failed`, `last exit code = 78: EX_CONFIG`, `properties = partial import | runatload | abandon process group | resolve program | has LWCR | tle system`, and `backgroundtaskmanagementd` logs `effectiveDisposition: FATAL ERROR - fullPath is nil, container=(null)`. macos-latest (macOS 26.7.3, Apple Silicon) starts it. In run 51370611473 the macos-15-intel image started it with both signatures, so it is not fixed per image; between the two runs the test came to move the bundle into `/Applications` (`mv`) instead of copying it (`cp -R`) and the program changed, the bundle's LaunchAgent plist did not. The probe's `Probe.app` had started on the same images (06-09). Cause not known. To be taken up with /gsd-debug right after 06-25; push 5 (06-29) has to prove the fix.
  **Found (debug session macos-start-at-login-fails, 2026-12-23):** launchd logs `128: The specified path is not a bundle: Contents/MacOS/sucrose`: macOS has no container for the item's background task record, so launchd gets a relative path. Ruled out by the two runs and the records: a second copy of the app, the signature, the bundle's layout, the agent's property list. Not ruled out: `mv` instead of `cp -R`. It is neither needed for the failure (macos-26-intel failed with both) nor enough for it everywhere (macos-latest worked with `mv`), but macos-15-intel started the item after `cp -R` and never after `mv`, on the same image version, one run each: `mv` or a difference between the two runners, not known which. Reported by other vendors with the same lines: OpenLogi (issue 2309 of AprilNEA/OpenLogi, macOS 15.8.1 and 15.8.2 on Intel, Developer ID) and Kraki (pull request 709 of corelli18512/kraki, macOS 26.6.2, notarized). Why macOS has no container is not known. The next run prints the records and the log of the healthy legs too and registers the probe's app on the same runner in four ways: built in place and run by its path, built in place and opened, moved to `/Applications` and opened, copied there and opened (rust.yml, "macOS login item of the probe app (Round B)"). Whether this is recorded as a limit of macOS is the maintainer's decision.
  **Not seen in one run (CI run 51416069991, commit 930feb00, 2026-12-23):** launchd started the item on macos-latest, macos-15-intel and macos-26-intel, ad hoc and self-signed (`login item case=started-by-launchd`, `last exit code = 0`). Before it 6 of 8 attempts on the Intel images were dead (macos-26-intel 4 of 4, macos-15-intel 2 of 4), on the same image versions. The item's own label is the one relevant change of the product; one run does not prove that it was the cause. The probe's app started in all four ways on all three images, so nothing was separated, and it is registered only beside a dead item from now on. A pointer that did not hold: the dead items were `notified` with generation 1, but the self-signed registrations of this run were `notified` too and started. The maintainer's decision: the item stays open; every CI run prints the case, and a real Intel Mac is tried (RM-35).
  **Seen again in run 51434798707, the fallback carried start at login (commit 3591f3b6, 2026-12-24):** open and watched, cause not known. On macos-15-intel the ad hoc app's item was dead with its new label `dev.sucrose.Sucrose.login` and the same lines (`128: The specified path is not a bundle`, `fullPath is nil, container=(null)`, `EX_CONFIG`), so the label is not the cure. Turned on again in the same test it fell back again; the file stayed over its own start and an ordinary start, and the test passed. On the same runner launchd started the item of the self-signed app 2 min 43 s later and ran the item of the forced test's copy after that; macos-26-intel and macos-latest started both items. All of these apps were moved with `mv`, so `mv` does not decide it by itself on macos-15-intel either. Count over the four runs that reached the startup test on the Intel images: 7 of 16 dead (51370611473 2 of 4, 51390517975 4 of 4, 51416069991 0 of 4, 51434798707 1 of 4); macos-latest 0 of 8. The probe's app started in all four ways on that runner, but almost five minutes after the dead registration and after the two other items, so it separates nothing; its step is out of rust.yml (`0fbc8fd2`). Next to look at: the real Intel Mac of RM-35. A cause would have to explain why two registrations of one copy of the app are dead and the next copy starts.
  **Count after CI run 51462151886 (commit 270612e1, read by 06-29):** on both Intel images the ad hoc app's item was dead and the file took its place (`login item case=fell-back-to-file`), and the self-signed app's item started (`started-by-launchd`); on macos-latest both started. Over the five runs that reached the startup test, 9 of 20 first registrations on the Intel images were dead and 0 of 10 on macos-latest. The item stays open (the maintainer's decision).
  **Count after CI run 51606664000 (commit b003b900, push 5):** launchd started the item of both apps on all three images (`login item case=started-by-launchd`), and the forced fallback passed on all three. Over the six runs that reached the startup test, 9 of 24 first registrations on the Intel images were dead and 0 of 12 on macos-latest. One green run is no cure: the item stays open (the maintainer's decision).

- After the fallback to the LaunchAgent file the next service removes the file, and start at login is lost
  status: resolved
  **Resolved:** `2d26f3eb`, `37423c13` and `88604c53`, proven on all three macOS images in CI run 51434798707 (commit 3591f3b6, 2026-12-24): `a_login_item_that_starts_nothing_gives_way_to_the_file` passed (`forced fallback way=UnknownArgument case=fell-back-to-file`, `entry=file marked=true` after the fallback and after startup off and on again, `status=Some(NotRegistered) ... stands_in=true ... repair=Nothing` for the service of the file's start and for an ordinary one, `SMAppServiceErrorDomain lines=0`), and on macos-15-intel the file stayed beside a really dead item too. Cause: the file and the item had one label. That the marked file also stays while macOS calls the item enabled did not occur on a Mac and is covered by unit tests only. A real login is RM-36.
  **What:** CI run 51390517975, both Intel legs, verbatim: `macos app: FAILED normal_startup_leaves_one_entry_and_no_second_sucrose: the next service removed the LaunchAgent file`; on macos-26-intel (ad hoc) also `the answer to startup off: Some(StartupInfo { mode: Normal, entry_present: true, disabled_by_os: false, legacy_entry: false, refusal: None })`. The fallback of D-079 (e) unregisters the item and writes the file (`login item case=fell-back-to-file`, `entry=file`, the file started Sucrose), but `SMAppService` still answers enabled (perhaps for the file of the same label, not proven). `login_mac::plan_repair` removes a file beside a registered item before it looks at the stand-in mark or `--from-login`, so D-079 (f) does not hold; the service log of the start the file made says `start at login: the file beside the login item inside the app was removed` about 1.4 s after it started. Seen after it in the same logs: turning startup off logs `login item failed: SMAppServiceErrorDomain 144` (the setting follows, because the entry is gone), and on macos-26-intel (ad hoc) the test's client got mode Normal and `startup entries removed` came after it had disconnected (not analysed). To be taken up with /gsd-debug together with the item above.
  **Found and fixed in the code, proof pending (debug session macos-start-at-login-fails, 2026-12-23):** the file and the item had one label, and macOS keeps one background task record per label, so the file turned the record of the unregistered item on again. The item has its own label now, a marked file stays whatever macOS says about the item, and an item turned on again in a service that a login start made is checked too (D-079, addendum (h) to (j)). The answer with mode Normal was a race of the test: the read at the service's start reached the test's client before the answer to its request. To be resolved when a runner shows the file outliving the next start.
  **Still not proven on a Mac (CI run 51416069991, 2026-12-23):** green, but no image fell back to the file, so the macOS half of the fix did not run. The maintainer's decision: `a_login_item_that_starts_nothing_gives_way_to_the_file` (rust.yml, "macOS login item that starts nothing (Round B)") forces the fallback on all three images from the next run on. This item is resolved when that test passes there, and not before.

- On Windows a Use in a service started with no theme skipped the OS wallpaper (DESK-09)
  status: resolved
  **Resolved:** `0a96c055` (06-25): the monitors are noted at a start with nothing to play and at a Per display Use; a unit test that starts without a theme failed on Windows before the fix (`device_path: None`).
  **What:** found by the macOS app test in run 51370611473. The code is shared, so Windows had it too: `no monitor of the shell is a monitor that plays`, and the Portal was told of no display until a display change or a restart. Not run on a Windows desktop. DESK-09 is marked Complete and its real-desktop check had wallpapers already playing, so it did not cover this case: for /gsd-verify-work.

- The files Sucrose leaves outside its data folder on macOS
  status: Round E; they go with Uninstall and Delete Data (06-CONTEXT D-69 (4))
  **What:** for the uninstaller of Round E. `~/Library/LaunchAgents/dev.sucrose.Sucrose.plist` (the file entry), and by the review of 06-22 and 06-23 also `~/Library/Preferences/dev.sucrose.Sucrose.plist` (GPUI writes a default in the standard user defaults, with a delay) and perhaps `~/Library/Saved Application State/dev.sucrose.Sucrose.savedState`; the app test also allows the `Caches` and `HTTPStorages` folders of the identifier. The search right after the first opening found none of them on any leg. From 06-39 also the page data of WKWebView: `~/Library/WebKit/dev.sucrose.Sucrose` (`~/Library/WebKit/sucrose` for the program of a build folder, which has no bundle identifier) holds the lasting data store, and the uninstall of Round E removes that folder too (06-CONTEXT D-57 (3)); `<data>/Web/WebKit/Store.id` says which store there belongs to a data folder.

- The Portal logs two font lines at every start on macOS
  status: open
  **What:** seen in the app test logs of CI run 51370611473: `failed to load font ... "gpui-kit-font-that-is-not-installed"` and `skipping duplicate font .SFNS...`. They come from the gpui libraries; their source was not read.
  **Again (06-29):** still in the logs of CI run 51606664000.

- `upload_refuses_what_the_server_refuses` of `sucrose-http` failed once on macos-15-intel
  status: resolved
  **Resolved:** `8f13541e` (debug http-upload-conn-reset-flaky, 2026-12-24). In CI run 51462151886 (commit 270612e1) `upload_refuses_what_the_server_refuses` and `an_upload_that_stalls_for_more_than_five_seconds_still_gets_its_answer` are ok on macos-latest, macos-15-intel and macos-26-intel, with no `fake server: ...` line. Seen again green on the three images in run 51606664000 (push 5 of 06-29).
  **Found and fixed:** the test server (`crates/sucrose-http/tests/support/fake_server.rs`) had a read limit of 5 s and closed the connection without an answer when no byte arrived for that long. It has no limit of its own any more. With every loopback packet lost for 6 s on Linux the unchanged test failed 8 of 8 times with the old test server, 4 of them with the error of the CI run on the same line, and passed 11 of 11 with the new one. That the runner's connection stalled for 5 s is likely (the test took 6.16 s there, 0.28 to 2.84 s in 24 other logs) and not proven; what stalled it is not known. New test: `an_upload_that_stalls_for_more_than_five_seconds_still_gets_its_answer`.
  **When it fails again on macOS:** the test server now writes `fake server: ...` to the output of the failing test when a body does not arrive whole. A failure without that line has another cause.
  **What:** CI run 51434798707 (commit 3591f3b6, 2026-12-23 UTC), check (macos-15-intel, x86_64), step "Test", the only failed test of the run: `crates/sucrose-http/tests/posts.rs:1662:5`, `assertion 'left == right' failed: more than 100 MiB`, left `Err(Unreachable("io: Connection reset by peer (os error 54)"))`, right `Err(Status(422))`. The test file was last changed on 2026-12-15 (`3f7ae1b7`). The test passed on the other two macOS legs of that run, and in all 22 logs of eight earlier runs in `target/macos-ci` that have it. Not investigated. 06-29 needs a green run of every leg (push 5), so look at it before that push.

- An upload that the server refuses before it has read the whole file loses the refusal
  status: accepted (maintainer, 2026-12-23T23:07Z, debug http-upload-conn-reset-flaky): a known limitation, no change
  **What:** `Client::post_file` (ureq 3.5.2) sends the whole file before it looks for an answer. When the server answers early and closes, the client reports `Unreachable` instead of the status, and by the code (`upload_end` in `apps/sucrose/src/theme_ops.rs`) the Portal says "Publishing needs an internet connection." No data is lost. Measured on Windows and Linux over plain http: with 90 MiB 20 of 20 early refusals were lost, with 3000 bytes none. The daily limit and the 90 MiB limit are checked before the upload, so it should be rare; whether the real server or Cloudflare ever refuses early is not known.
  **If it turns out that they do:** `Expect: 100-continue` in `post_file`. In a scratch run the refusal arrived as 413 and no byte of the file was sent; a server that ignores the header costs one second per upload, and a refusal in the middle of the upload would still be lost.

- The test server of `sucrose-http` hangs when it is dropped and its own wake-up connection fails
  status: open
  **What:** `FakeServer::drop` connects to itself to wake its accept thread, ignores a failure of that connection and then waits for the thread for ever. Seen once, when 12 parallel runs of the posts test binary had used up the local ports of Windows (os error 10048), and forced in a container by refusing that one connection. Older than `8f13541e` and not its cause. Tests only; no CI run is known to have hung on it.

- The step "macOS service tests that play (Round B)" stops at the first failing test binary
  status: resolved in code (06-34); CI run 51703266066 (06-37, push 2) ran the step with `--no-fail-fast` green on the three macOS images; no binary failed there, so that a failure hides no other was not exercised
  **What:** read by the re-review of the 06-26 fixes (2026-12-24), left out of the final tree of Round B on purpose. The step runs `cargo test` without `--no-fail-fast`, so one failing test of `engines.rs` hides Stay Awake and the three tests of `portal.rs` of that leg. For the first Round C plan that touches `rust.yml`.

- The crash report collection has no name pattern for the service test binaries
  status: resolved in code (06-34); CI run 51703266066 (06-37, push 2) ran the collection steps with the new names; no crash report appeared, so the patterns were not exercised
  **What:** read by the same re-review. The `find` commands that collect macOS crash reports name no `portal-*`, `foundation-*`, `themes-*` or `engines-*`, and these binaries call macOS platform code in their own process since 06-26, so a crash of one of them uploads no report. For the first Round C plan that touches `rust.yml`.

- The fallback toast's "Don't remind me for a day" lasts a day only for CEF and WebView2
  status: open (maintainer, 2026-12-24: Round C keeps today's behavior, a later /gsd-quick makes the day real for every engine)
  **What:** found while revising 06-43, read from the code, not run. `snooze_field` in `apps/sucrose/src/engines.rs` gives a stored time only to CEF and WebView2; for mpv, libVLC and the built-in players the toast stays quiet only until the Portal restarts, so the button (`Portal.FallbackToast.Snooze`) promises more than it does, on Windows too. The codec toast of 06-43 uses the same button. The fix needs a stored time per engine in the settings.

- The answer to the setup's close request can be lost when Sucrose ends
  status: resolved (2026-12-25, `fix(06-46)`); run 51815984029 (push 4) closed every app and service test on the three macOS images without a lost answer
  **What:** CI run 51698067987 (commit 91dcccd4, started by a push and cancelled by push 2), check (macos-15-intel, x86_64), step "macOS app tests (Round B)": `the_temp_cleaning_leaves_the_service_reachable` failed in the close that ends it, `close request answered Ok(Err("the connection is closed"))` (`apps/sucrose/tests/common/macos.rs:757`). The connection ended before the `Closing` answer reached the sender. The same test passed on all three images in run 51703266066. A race to look at, in the test helper or in the quit path (the Portal ends before its answer is flushed, by the orchestrator's reading of the log; not investigated here): an answer lost on quit would reach the setup's close request too. Not fixed in 06-37.
  **Again:** CI run 51793481297, `the_temp_cleaning_leaves_the_service_reachable` (macos-15-intel) and `the_app_shows_the_engines_of_this_mac` (macos-26-intel).
  **Resolved:** it is the service that answers, not the Portal. With no renderer and no Portal left its main thread was through 3 to 6 ms after it had handed the answer to the connection's thread, and the end of the process took that thread along. The end of the service now waits until the answer is written, for at most 2 s, on every OS (`answers_written` in `service.rs`). `the_setup_close_is_answered_when_nothing_is_left_to_close` fails on Windows without the wait when the writing thread is held back by 50 ms.

- The reason of a disabled Open DevTools is not the button's accessible description when no web wallpaper runs
  status: open
  **What:** found in 06-40, read from the code, not checked with a screen reader. The `Disabled` state of `open_devtools_lines` (`apps/sucrose-portal/src/settings/other.rs`) puts its reason in a tooltip of a `div` without a role, which is not in the accessibility tree, on every OS. 06-40 gave the new macOS state a role and a description and left the older state as it was.

- macOS shows the note that tells to use Open DevTools for a running wallpaper
  status: open
  **What:** found in 06-40. `Portal.OtherSettingPage.Developer.OpenDevTools.Note` is drawn on every OS; with WKWebView wallpapers alone the button is off on macOS. The note under the button says how WKWebView is inspected. A macOS wording needs a new key, which Round C allows only in 06-40's sixteen.

- A usage text for the microphone or the camera in `Sucrose.app` opens WebKit's capture functions to web pages
  status: resolved (2027-01-02, 06-70 and 06-72); CI run 53229126560, the three hosted Macs: `macos_page: capture screen page=refusing frame=refusing mediaDevices=there` and, without the script, `macos_page: capture screen by the switch alone page=gone frame=gone mediaDevices=there`
  **What:** found by the review of 06-38 and 06-39, read from WebKit's sources (main, safari-7617-branch and safari-7624-branch), not run. `Sucrose.app` has no `NSMicrophoneUsageDescription` and no `NSCameraUsageDescription`, so WebKit gives a page no `navigator.mediaDevices` (`WebPreferences::platformInitializeStore`). Either text, or a grant of macOS that is already there, changes that for both devices and for the screen, with two effects. (1) A request that reaches WebKit makes it look for the devices and, while macOS has no answer of the person yet, ask macOS (`requestSystemValidation`) before it calls `webView:requestMediaCapturePermissionForOrigin:`, so macOS's own question can come up although the delegate would deny; on macos-26-intel the probe did not get past such a request (runs 51651732586 and 51661443686, `check-round-c-web-asks.log`). (2) The script that stops the requests in the page (`NO_SCREEN_CAPTURE` in `crates/sucrose-engine-webkit/src/host.rs`) does not run in the empty document a new frame starts with (`LocalFrame::injectUserScripts`), so a page can take `getUserMedia` and `getDisplayMedia` back from there. The delegate still denies the camera and the microphone, but after (1); `getDisplayMedia` has no public delegate, and WebKit then shows its own choice of a screen. No public way to close (2) is known.
  **For Round D:** the round that gives a wallpaper the microphone and the camera (06-CONTEXT D-57 (1)) has to let `getUserMedia` through the script only for a page that may ask, and has to decide what holds `getDisplayMedia` back once `navigator.mediaDevices` exists.
  **Round D (06-70, D-093):** decided and built: every page may ask for the two devices, and the screen is closed by a switch of WebKit, a delegate's method and the script. The run above shows it in a page and in an empty frame. Point (2) above was read wrongly for the WebKit of these images: Sucrose's script does run in the empty document a new frame starts with, so the frame holds its refusing function too. Point (1) is met in the process that shows the page: Sucrose asks macOS itself before WebKit does (D-093), and the refused app test found no question of macOS.

- WKWebView cannot hide YouTube's own controls, title and panels
  status: resolved (2026-12-25, `fix(06-41)`); `macos_page: player frame checks passed` on the three images in run 51815984029; RM-77 decides how it looks
  **What:** found in 06-41 (the pictures of CI run 51744907037 and `YouTubeContent.html`). `hideIframeElement` reaches into the player's frame through `contentDocument`, which needs web security off; CEF and WebView2 run so, WKWebView has no such switch. YouTube's bot check stayed visible on the wallpaper; what stays over a playing video is for RM-77. A `WKUserScript` with `forMainFrameOnly: false`, limited to YouTube's frame on Sucrose's own YouTube page, could do the same hiding.
  **Resolved:** that script exists (`sucrose-engine-web::youtube::player_frame_script`): the text of the page's own two functions, run inside YouTube's frame. `macos_page` proves it in a cross-origin frame of a server on the runner, without YouTube; on the hosted images `wkwebview_plays_a_youtube_theme` now expects that nothing of YouTube's message is seen. That test can no longer tell error 153 from the bot check, because the message is hidden.
- The properties of a YouTube theme, volume and mute aside, do nothing in WKWebView
  status: resolved (2026-12-25, `fix(06-41)`); `macos_page: player property checks passed` on the three images in run 51815984029; RM-77 decides how it looks
  **What:** found while closing the item above, read, not run. `SucrosePropertyListener` of `YouTubeContent.html` applies zoom, the eight filters, mirror and animation to the body and the player of the frame it reached in `hideIframeElement`, and it waits for that frame before it looks at any key but `volume` and `muted`. In WKWebView it never reaches the frame, so `customPlayer` stays null and every call for these and for the speed and the captions (13 controls after each load) waits in a `requestAnimationFrame` loop that never ends. Only the volume and the mute work. CSS on the `iframe` element itself would give the same picture without reaching into the frame, and speed and captions need the player's API only.
  **Resolved:** where the page cannot reach into the player's frame, `SucroseFindPlayerFrame` gives the CSS of the properties to the page's own body (zoom) and to the `iframe` (the rest), and the wait for the player is a promise. CEF and WebView2 change the elements inside the frame as before; there, too, no loop runs while the player is not there. `macos_page` ("player property") checks a closed and an open frame on the runner, without YouTube.
- A wallpaper with sound shows as playing media in macOS's menu bar
  status: open (RM-81 decides whether it is a fault)
  **What:** seen in the pictures of CI run 51744907037: a play-button item in the menu bar while WKWebView played the Video theme with sound, most likely macOS's Now Playing. Whether the media keys then pause the wallpaper is not known. Not looked at for CEF (its test video had no sound).
- CEF's framework did not verify once right after it was signed
  status: open (the cause is not known; `app-bundle` now says which code fails and makes the bundle once more, 06-41)
  **What:** CI run 51733164595, macos-15-intel, "Build Sucrose.app (Round B)": `codesign --verify --deep --strict` answered "invalid signature (code or signature have been modified)" for the framework; the bundle made of the same files by the next step verified, and run 51744907037 did not show it. If a run prints "app-bundle: try 1 of 2 is not good", its `codesign -dvvvv` lines and file hashes are the evidence to read.
  **Seen again 2027-01-01:** CI run 53146296465, macos-26-intel, `the_app_plays_a_web_theme_with_cef`: the helper app inside Sucrose.app did not verify, three minutes after `app-bundle` had verified the whole bundle; the app ran and drew its page. Hosted Intel Macs only, both times. The test now looks a second time and prints both answers with the program's SHA-256: when the second one holds, the files were right and the first answer was `codesign`'s or the machine's.
- libVLC on Windows shows the newest decoded frame of a GIF instead of the due one
  status: resolved in code (2026-12-25, the maintainer chose to change Windows too)
  **Resolved:** `media_options` gives a GIF `:no-avcodec-dr` on every OS; docs/FEATURES.md names the difference from the C# app (its options have the fault; the C# app itself was not looked at).
  **What:** found in 06-46 from CI run 51793481297, where a GIF on libVLC looked still on the Intel images. With libVLC's direct rendering (`avcodec-dr`, on by default) FFmpeg's GIF decoder draws each frame into the picture that is already queued for the frames before. Measured on Windows with libVLC 3.0.24 and its memory output: of a GIF of ten green and ten red frames of 100 ms the green ones showed for at most 0.25 s of their second, with `:no-avcodec-dr` for all of it. macOS gets that option since 06-46; Windows keeps the legacy player's options, which have the same fault. Not looked at in a window on Windows.

- Two ignored tests of `portal.rs` expect the fallback of an engine that a full Windows development build has
  status: open
  **What:** read from the code for plan 06-48; then measured: the 22 tests of the Round C service step ran once on Windows at `c4aa73f4` (15 passed, 3 skipped for want of a second monitor, 1 is not ignored on Windows and ran in the full suite, 2 failed). The two are `a_gif_engine_change_moves_the_running_gif_to_the_built_in_renderer`, whose last step still expects "libVLC, which this build lacks", and `a_snoozed_fallback_is_not_announced_again`, which still expects "WebView2 plays with CEF": the expectations are of the days of plans 04-36 and 04-15. Both engines are in a full development build now, so no fallback comes. Not caused by Round C.
  **What they should expect:** a fallback only from a program folder without that engine, as `ProgramCopy` gives the macOS arms of the two tests; else the engine chosen plays and the setting stays. They run in no CI step on Windows.

- mpv does not always end its file within the second a close waits on macOS
  status: open
  **Again (06-51):** run 51911142716, macos-latest: twice again, in the same two renderer logs; none on macos-15-intel or macos-26-intel.
  **What:** run 51877372415 (06-48), macos-latest (debug build, software renderer): `mpv did not end the file before the close waited_ms=1000` twice, in the renderer log of the app test `the_app_says_why_a_webm_plays_with_mpv` and of the engine test of the built-in player's WebM, which plays with mpv. In the second the end came as a stop a second later; the first logs no end at its log level. No error line followed and the renderers ended as usual. Not seen on macos-15-intel or macos-26-intel. Whether it happens with a GPU is not known.

- CEF may shut down while a window that a page opened itself is still open
  status: open
  **What:** read from the code for plan 06-48, not seen. `CefHost::close` (`crates/sucrose-engine-cef/src/browser.rs`) closes the DevTools windows and the wallpaper browser and waits for them; it neither closes nor waits for a popup the page opened with `window.open`. A DevTools window that was still open at `CefShutdown` crashed the renderer there (fixed in `cd219aab` and `a74731e6`), so a popup may do the same.

- A CEF renderer with DevTools open crashed inside `CefShutdown` on macOS, and the fix has not run on a Mac
  status: resolved (push 6 of Round C)
  **Again, fixed anew (after 06-66):** run 53119116036, macos-26-intel: CEF had said that DevTools were closed and the window was still there. The close now waits for the window too; `.planning/debug/resolved/devtools-window-outlives-its-page.md`. Run 53134326449 shows it on the three macOS legs.
  **Resolved:** run 51911142716 (06-51, commit 0591b7ca): "No crash report of Sucrose (macOS)" is green on the three macOS legs, the artifacts hold no `.ips` file, `open_devtools_reaches_the_web_renderer` is ok, the renderer logs of the three legs show the window opened, DevTools closed and then the browser closed, and no log has a `the end with DevTools open` line.
  **What:** one crash report on each macOS leg of run 51877372415 (06-48), with every test green. `cd219aab` and `a74731e6` close DevTools before the browser; `3277ec70` fails a macOS leg on any crash report of Sucrose.

- `macos-26-intel` showed a black screen in two runs of Round C
  status: open (the cause is likely, not proven)
  **What:** runs 51847276534 and 51877372415 (first attempt). The image never finishes entering a native full screen and seems to keep an empty black Space; since `5ccd8037` the tests show no full-screen window there, and a test looks for the desktop before it starts (`c9636794`, `c9d8d27c`).
  **Not seen in push 6:** neither run (51901469026, 51911142716) has a `macOS desktop` warning on any leg, and macos-26-intel ran 104 minutes in the second with its pictures. Two runs do not prove the cause; the item stays open.

- macOS makes no preview for a Video theme created in the Portal
  status: open (Round F, 06-CONTEXT D-63)
  **What:** read from the code for plan 06-51. `apps/sucrose/src/theme_preview.rs` takes its frames from `sucrose_engine_mf::frames`, which answers Unsupported outside Windows; the theme is created with `Default.jpg` and no generated preview. Round C brought the AVFoundation player and no frame reader.

- The codec note says VP9 "may not work on every Mac", and Sucrose never gives a VP9 file to the built-in player
  status: resolved
  **Resolved:** the words of 06-CONTEXT D-63 are in all 25 languages: the English note with 06-72, the translations with 06-73 and 06-74. Apart from the Turkish sentence of D-63, which the maintainer gave, no speaker has read the translations.
  **What:** `crates/sucrose-engine-avf/src/refusal.rs` refuses `vp08` and `vp09` on every Mac, and `av01` only without a hardware decoder. A change is one key in 25 languages.

- Edge cases of Round C that no test covers on macOS
  status: open
  **What:** listed under the proof table of 06-VALIDATION.md as "flagged: not covered": a wrongly named file for mpv, libVLC, CEF and WKWebView; a renderer killed while it writes its web store; no internet and its return; a pause before the first frame for mpv, libVLC and CEF.

- The window server once handed out a black copy of a wallpaper window, and a Heavy pause stayed at Light
  status: resolved in code (`0591b7ca`); not exercised on a Mac
  **What:** run 51901469026 (06-51, push 6), macos-26-intel, the built-in player, in `every_engine_rests_and_resumes_in_both_pauses`. macOS now looks three times, 300 ms apart (D-044). No log of run 51911142716 shows a second look, so only the unit test holds the path; the cause of the empty copy is not known.

- The Portal's window was not drawn again in two CI runs
  status: resolved in the tests (push 6 shows whether it holds); one question for the real Mac (RM-154)
  **What:** CI runs 53146296465 (the granted test) and 53174266354 (both tests), macos-26-intel, `input_and_focus_..._in_the_portal`: the pictures of General and Performance showed what the one of Wallpaper showed.
  **Cause:** macOS's "Click wallpaper to reveal desktop". The focus tests before them drag on the desktop, macOS takes that for a click, and the windows go aside: in the second run the Portal's window lay at y = -558, as the window server said, and the picture shows its lower edge under the menu bar. In the granted test the window stood in its place but macOS counted it as hidden: the `sample` shows a main thread at rest and no tick of the window's display link, and GPUI does not draw a hidden window. The Portal itself was well, it had turned its page each time. Read from the pictures, the window server's list and the samples; that the drag began it is concluded from the order of the tests.
  **Resolved:** the input step turns the setting off while tests use the desktop, starts WindowManager anew and gives the image its own state back before the app tests. For a person the same can only happen when the Portal opens while the windows are aside; RM-154 looks at that.

- The mpv renderer hung once at its end on macOS
  status: open (the cause is not known)
  **What:** Round D, CI run 53174266354, macos-15-intel, the screen saver test: the renderer was still there 10 s after its service. Since `5153933e` such a renderer ends itself after 8 s and the test prints a sample of it; `.planning/debug/mpv-renderer-hangs-at-its-end.md`.

- The Remote and Virtual rules and three remote tools that run all the time
  status: mended (the maintainer's answer of 2027-01-02, 06-CONTEXT D-68 (1)); open for a real Mac (RM-121)
  **What:** RustDesk with its service, and probably AnyDesk and TeamViewer, held the Remote rule all the time once installed. They count only while they are in use now (D-094). Nobody has watched a session of AnyDesk or TeamViewer on a Mac, so an open window of these two counts as well. VMware's `vmware-vmx` is root's, so a machine without the Fusion window probably does not hold the Virtual rule. RM-121 asks a real Mac for the processes and their users.

- The name of macOS's list for the Mac's sound is English in every language
  status: open (RM-125)
  **What:** 06-73 and 06-74: no page of Apple's guide that was read names "System Audio Recording Only", so the note names it in English in 24 languages.

- Apple's current guide names the desktop setting "Show Desktop"
  status: open (RM-154)
  **What:** 06-73: the English note and the translations use the names of macOS 15, "Click wallpaper to reveal desktop" and "Only in Stage Manager". What a macOS 26 Mac shows was not seen.

- The service may raise macOS's local network question for a wallpaper that never loaded
  status: open (RM-161, RM-162)
  **What:** 06-71: a wallpaper whose engine could not start is looked at too. And the look of a CEF wallpaper waits for the end of a load, which a page that fails to load reaches only if Chromium finishes its own error page; no runner showed it.

- In a build folder macOS may end a renderer that asks for the other of the two devices
  status: open (developer builds only)
  **What:** 06-70: where macOS granted one of the microphone and the camera only, WebKit may ask for the other without a usage text. `Sucrose.app` has both texts. Not tried.

- A password field in a wallpaper page may turn on secure input for the whole Mac
  status: open (RM-149)
  **What:** 06-67: read in the sources of both engines, not seen. While it is on, other programs' hot keys stop and Sucrose hears no key.

- The built-in player gives up while macOS waits for an answer about the microphone
  status: Round E, before the first release (the maintainer's answer of 2027-01-02, 06-CONTEXT D-68 (4); RM-167)
  **What:** 06-72: while macOS's question of 06-CONTEXT D-67 stands, no sound output opens. mpv waits and goes on after the answer; AVFoundation shows no picture, so after 8 seconds Sucrose says that macOS's built-in player can't play the video and, after its further starts, leaves the wallpaper off. Seen in CI run 53189167584 (macos-15-intel), where nobody answered. A later round can hold that clock while `AVCaptureDevice` says "not asked" and the output device has an input.

- The privacy policy does not speak of what Round D reads on macOS
  status: mended on 2027-01-02 ("What the app reads on a Mac", approved by the maintainer, 06-CONTEXT D-68 (3))
  **What:** until then the section of `.github/PRIVACY_POLICY.md` about the new app spoke of what is sent, not of what the app reads on the device. Section 2.3 is the C# app's and says the sound is captured through Windows loopback; no line names the tap of the Mac's sound, its process list and table of connections (06-58), or the keys, the microphone and the camera that a web wallpaper gets on macOS.

- A page that starts its own looping sound over can stop for good on macOS 15, with WKWebView
  status: open (RM-168)
  **What:** 06-75: `pause()`, `currentTime = 0` and `play()` one after the other can lock macOS 15's own player up: WebKit's GPU process waits for a lock inside `AVPlayerItem`'s `currentTime`, and the page waits for that process. Probe runs 53278055992 and 53280600434, macos-15 (Apple silicon): eight of eight runs without any script of Sucrose, three of fourteen with `LOOP_GOES_ON`, which ends the endless seeks that lead to it; none on macos-15-intel. The fault is Apple's. A later round can ask the page for an answer now and then and load it again when none comes; CEF does not play through macOS's player.
