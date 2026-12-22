## Deferred Items

- The Linux build of `sucrose-platform` warns `unused dependency `tracing`` (cargo `unused_dependencies`)
  status: open
  **What:** found while linting for plan 06-03, present in earlier container logs too: only the Windows modules (and now the macOS event loop) use `tracing`, and the dependency is declared for every target. A warning of Cargo, not of rustc, so `-D warnings` does not fail on it.

- The window server may keep listing the window of a dropped macOS desktop surface
  status: open
  **What:** run 51117374998 (06-07 code), all three macOS legs: 5 s after `drop(surface)` in `macos_main_thread` the window was off screen but still in `CGWindowListCopyWindowInfo(OptionAll)`. No reference of ours outlives the drop. 06-08 moved the release of the window and its view inside the autorelease pool of the drop (not proven to be the cause), and the test now requires only that no window of the process is on screen and prints whether the server still lists the dropped one.
  **Round B:** surfaces are attached and dropped on display changes, so a window left behind per change would matter. If the line still says listed, count the process's windows over several attach and drop cycles there.
