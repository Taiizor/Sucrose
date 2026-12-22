## Deferred Items

- The Linux build of `sucrose-platform` warns `unused dependency `tracing`` (cargo `unused_dependencies`)
  status: open
  **What:** found while linting for plan 06-03, present in earlier container logs too: only the Windows modules (and now the macOS event loop) use `tracing`, and the dependency is declared for every target. A warning of Cargo, not of rustc, so `-D warnings` does not fail on it.

- The window server may keep listing the window of a dropped macOS desktop surface
  status: resolved
  **What:** run 51117374998 (06-07 code) and run 51128019865 listed the window, off screen, 5 s after the drop on all three macOS legs. 06-08 moved the release of the window and its view inside the autorelease pool of the drop (`ce06b062`), and in run 51140744510 all three legs say "the window server no longer lists the dropped window", so that release was the cause as far as these legs show.
  **Round B note:** the test still requires only that the window leaves the screen; when surfaces are attached and dropped on display changes, count the process's windows over several cycles.
