## Deferred Items

- The Linux build of `sucrose-platform` warns `unused dependency `tracing`` (cargo `unused_dependencies`)
  status: open
  **What:** found while linting for plan 06-03, present in earlier container logs too: only the Windows modules (and now the macOS event loop) use `tracing`, and the dependency is declared for every target. A warning of Cargo, not of rustc, so `-D warnings` does not fail on it.
