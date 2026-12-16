---
phase: 05-m4-product-features
plan: 105
subsystem: ui
tags: [gpui, tracing, anyhow, logging, windows, setup]
requires:
  - phase: 05-m4-product-features
    provides: "05-104 setup hand-over; 05-102 WindowEnd and the setup window-open site"
provides:
  - "error_chain in sucrose-portal (main.rs) and sucrose-setup (ui/mod.rs)"
  - "Window-open failures log the whole anyhow chain at all six sites"
  - "INFO lines Portal window opened, Update window opened, setup window opened with adapter and software"
affects: [05-106, 05-107, 05-108]
gap_ids: [G-05-11b]
actuals:
  tokens: 2500
  tasks: 2
  commits: 2
plan_head_before: e025d5b37561bb4376d76b4ab2dde4d6bbd08fbc
plan_head_after: 2e133b12995a197d0a64ffa9b745fd705c24ffd5
tech-stack:
  added: []
  patterns: ["log anyhow errors with {error:#}, never %error alone"]
key-files:
  created: []
  modified:
    - apps/sucrose-portal/src/main.rs
    - apps/sucrose-portal/src/dialogs/update.rs
    - apps/sucrose-portal/src/app/editor.rs
    - apps/sucrose-portal/src/crash_window.rs
    - apps/sucrose-setup/src/ui/mod.rs
    - apps/sucrose-setup/src/ui/uninstall.rs
    - docs/GPUI.md
key-decisions:
  - "The two crates keep a one-line error_chain each; no shared helper crate"
requirements-completed: []
coverage:
  - id: D1
    description: "The six window-open failure lines carry the whole anyhow chain (error = {error:#}) with unchanged message texts"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/main.rs#tests::error_chain_names_every_context"
        status: pass
      - kind: unit
        ref: "apps/sucrose-setup/src/ui/mod.rs#ui::tests::error_chain_names_every_context"
        status: pass
    human_judgment: true
    rationale: "The helper is unit tested; that each real site logs the chain was checked by grep and clippy, and a real renderer failure was not provoked (no window opened outside GPUI tests)"
  - id: D2
    description: "Portal, Update and setup windows log their adapter once when open"
    verification: []
    human_judgment: true
    rationale: "Window::gpu_specs needs a real window on the D3D11 platform; the Sandbox re-run of 05-108 shows the lines"
duration: 4min
completed: 2026-12-16
status: complete
---

# Phase 5 Plan 105: Window-open error chain and adapter lines Summary

**The six window-open failure sites now log the whole anyhow chain (step and HRESULT), and the Portal, compact Update and setup windows log the adapter they opened on, for G-05-11b cause 4.**

## Performance

- **Duration:** 4 min
- **Tasks:** 2
- **Files modified:** 7

## Accomplishments
- `error_chain` (`format!("{error:#}")`) in sucrose-portal and sucrose-setup, each with the unit test `error_chain_names_every_context`.
- Sites: Portal window, Update window, properties editor, crash window (Portal) and setup window, uninstaller window (setup) log `error = %error_chain(&error)`; message texts unchanged, so existing greps still match.
- `Portal window opened`, `Update window opened` and `setup window opened` (INFO, fields `adapter`, `software`) from `Window::gpu_specs`; nothing when the platform gives no specs.
- docs/GPUI.md gotcha bullet for the chain and the adapter lines.

## Task Commits

1. **Task 1: Portal and Update window chain and adapter** - `75c6ec2f` (feat)
2. **Task 2: other four sites, setup adapter line, GPUI note** - `2e133b12` (feat)

## Names later plans rely on

New: `crate::error_chain` and `crate::log_adapter(handle, message, cx)` (sucrose-portal main.rs, `pub(crate)`), `ui::error_chain` (sucrose-setup, `pub(crate)`), private `adapter_of` in both crates. Tests `tests::error_chain_names_every_context` (Portal) and `ui::tests::error_chain_names_every_context` (setup). Log lines `Portal window opened`, `Update window opened`, `setup window opened` (05-108 greps them). Nothing renamed.

## Decisions Made

None beyond the plan.

## Deviations from Plan

None - plan executed exactly as written. Addition inside scope: a small `adapter_of`/`log_adapter` helper instead of repeating the `gpu_specs` lookup (the Portal's `log_adapter` takes the message as a parameter, so the three lines share one lookup).

## Verification (what ran, what was only read)

Ran: both exact tests (`... ok`); the Task 1 and Task 2 acceptance greps (0 Display-only sites, 8 `error_chain(&error)` uses, adapter lines present, GPUI note present); `cargo fmt --all --check`; `cargo clippy -p sucrose-portal -p sucrose-setup --all-targets -- -D warnings` clean; `cargo test -p sucrose-portal -p sucrose-setup --no-fail-fast -j 4` (914 Portal tests, 48 setup lib tests and the integration binaries: all passed). The change has no `cfg` and no new FFI, so no 20x loop was needed.

Only read, not run: a real `Window::gpu_specs` on the D3D11 platform and a real renderer failure (no window opened outside GPUI's test contexts, no app started); the Sandbox re-run of 05-108 shows them. Workspace gate and cross-platform CI are the orchestrator's.

## Issues Encountered

None.

## Next Phase Readiness

05-106 and 05-107 (the adapter fallback) can read the adapter and chain lines in the Sandbox re-run.

## Self-Check: PASSED

Commits 75c6ec2f and 2e133b12 are in HEAD; the seven modified files exist.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-16*
