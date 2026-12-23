## Deferred Items

- The Linux build of `sucrose-platform` warns `unused dependency `tracing`` (cargo `unused_dependencies`)
  status: open
  **What:** found while linting for plan 06-03, present in earlier container logs too: only the Windows modules (and now the macOS event loop) use `tracing`, and the dependency is declared for every target. A warning of Cargo, not of rustc, so `-D warnings` does not fail on it.

- The window server may keep listing the window of a dropped macOS desktop surface
  status: resolved
  **What:** run 51117374998 (06-07 code) and run 51128019865 listed the window, off screen, 5 s after the drop on all three macOS legs. 06-08 moved the release of the window and its view inside the autorelease pool of the drop (`ce06b062`), and in run 51140744510 all three legs say "the window server no longer lists the dropped window", so that release was the cause as far as these legs show.
  **Round B note:** the test still requires only that the window leaves the screen; when surfaces are attached and dropped on display changes, count the process's windows over several cycles.

- A rule that recovers does not re-apply another rule that still holds until the next evaluation
  status: open
  **What:** found while pinning the lock and sleep order for plan 06-10, read from `apps/sucrose/src/governor.rs` and `service.rs`, not run. When the Sleep rule holds the wallpaper (the sleep was announced before the lock) and the Mac or PC wakes still locked, the wake event only undoes Sleep; Lock acts at the next evaluation. With a polled rule armed (the default, Screen saver) that is the next 1 s tick; with only event rules armed no timer runs, so the wallpaper plays behind the lock screen until the next session event. Not specific to macOS: the Windows service takes the same path.

- The renderer's "is the desktop in front" answers no on macOS when the desktop is in front
  status: open
  **What:** found by reading for plan 06-12, not run. `DesktopFocus::is_desktop` in `apps/sucrose/src/render.rs` (for `InputDesktop`) asks `foreground_window()` and requires a desktop window class, while macOS answers None for the desktop (the service's `desktop_has_focus` reads None as the desktop). Nothing is forwarded on macOS yet (raw input is unsupported there), so this matters when input forwarding comes (Round D).

- Two desktop tests time out on the slow Windows i686 runner
  status: open
  **What:** CI run 51231648717 (06-13, push 2): `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` and `an_engine_change_restarts_the_running_wallpaper_on_the_engine_chosen` failed on check (windows-latest, i686), each after waiting 30 s for renderers under load. Pre-existing and outside this plan; not investigated here.
