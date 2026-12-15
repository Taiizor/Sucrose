---
phase: 05-m4-product-features
plan: 102
subsystem: setup-update-end
tags: [setup, update, install, recovery, exit-code, gap-closure, g-05-11a]
requires:
  - phase: 05-m4-product-features
    provides: "05-88 setup window, 05-101 (previous gap plan)"
provides:
  - "An --update run of the setup starts the intact App\\sucrose.exe again on every end before the swap when no process runs from App\\"
  - "A setup window that cannot open installs an --update run with the silent engine"
  - "A stop before the Closing stage parks the install thread before it closes anything"
  - "Exit code 1 when nothing was installed, 0 when it installed"
affects: [05-103, 05-104, 05-105, 05-108, gsd-verify-work]
gap_ids: [G-05-11a]
plan_head_before: aebe64255f386645b221e5a4e0a0fe23591b2e83
plan_head_after: 7c8981804562c30dd3a76da9984da73631e9ec44
actuals:
  tokens: 14000
  tasks: 3
  commits: 3
tech-stack:
  added: []
  patterns:
    - "The end of an install is a value (UpdateEnd) decided from the InstallError alone, with no wildcard arm, so a new error variant must be placed"
    - "A tracker shared by the install thread, the window and main tells whether the thread is quiet before the setup decides about Sucrose"
key-files:
  created: []
  modified:
    - apps/sucrose-setup/src/ui/mod.rs
    - apps/sucrose-setup/src/ui/host.rs
    - apps/sucrose-setup/src/main.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md
key-decisions:
  - "Nothing is started while a process runs from App\\ (an unreadable list counts as running), beside another setup, or after the swap"
  - "A timeout of QUIET_WAIT inside the Closing stage counts as before the swap (Sucrose may be closed, so the rule starts it when none runs); inside a swap stage it counts as after the swap"
requirements-completed: []
coverage:
  - id: D1
    description: "A silent --update install that fails before the swap starts Sucrose again once when none runs, leaves a running one alone, and exits 1"
    verification:
      - kind: unit
        ref: "apps/sucrose-setup/src/ui/mod.rs#an_update_that_fails_before_the_swap_starts_sucrose_again"
        status: pass
      - kind: unit
        ref: "apps/sucrose-setup/src/ui/mod.rs#an_update_that_fails_before_the_swap_leaves_a_running_sucrose_alone"
        status: pass
    human_judgment: false
  - id: D2
    description: "Nothing is started beside another setup or after the swap; a finished update exits 0; a non-update silent failure starts nothing"
    verification:
      - kind: unit
        ref: "apps/sucrose-setup/src/ui/mod.rs#an_update_beside_another_setup_or_after_the_swap_starts_nothing"
        status: pass
      - kind: unit
        ref: "apps/sucrose-setup/src/ui/mod.rs#a_finished_update_exits_ok_and_starts_nothing_more"
        status: pass
      - kind: unit
        ref: "apps/sucrose-setup/src/ui/mod.rs#a_failed_silent_install_that_is_no_update_starts_nothing"
        status: pass
    human_judgment: false
  - id: D3
    description: "A window that cannot open installs an --update run silently; exit codes 0 (installed), 1 (fallback failed, Sucrose started again), 1 (no update, nothing installed)"
    verification:
      - kind: unit
        ref: "apps/sucrose-setup/src/ui/mod.rs#a_window_that_cannot_open_installs_an_update_without_it"
        status: pass
    human_judgment: false
  - id: D4
    description: "Stop Setup and the close mark before the Closing stage park the install thread without closing Sucrose; after the Closing stage Sucrose is started again; a closed error page after a failed update starts Sucrose again"
    verification:
      - kind: unit
        ref: "apps/sucrose-setup/src/ui/mod.rs#a_stop_before_closing_parks_without_closing_sucrose"
        status: pass
      - kind: unit
        ref: "apps/sucrose-setup/src/ui/mod.rs#a_stop_after_closing_brings_sucrose_back"
        status: pass
      - kind: unit
        ref: "apps/sucrose-setup/src/ui/mod.rs#a_closed_error_page_after_a_failed_update_brings_sucrose_back"
        status: pass
    human_judgment: false
  - id: D5
    description: "The real host's process listing, the real start of App\\sucrose.exe and a window that truly cannot be created in a real --update run"
    verification: []
    human_judgment: true
    rationale: "Only the Sandbox re-run (05-108 runbook, UAT tests 11/12) can show the real Host, the real installer and a real window failure; tests prove the decision on the FakeHost"
duration: 9min
completed: 2026-12-16
status: complete
---

# Phase 5 Plan 102: The setup's end-of-update rules Summary

**An --update run of the setup now starts the intact Sucrose again on every end before the swap (when none runs), installs silently when its window cannot open, parks a stopped install before it closes anything, and exits 1 unless it installed.**

## Performance

- **Duration:** 9 min
- **Started:** 2026-12-15T23:10:39Z
- **Completed:** 2026-12-15T23:19:30Z
- **Tasks:** 3
- **Files modified:** 5

## Accomplishments

- `Host::sucrose_running` (RealHost: processes under `App\`, an unreadable layout or list counts as running), `UpdateEnd` (decided from the `InstallError` with one arm per variant), `finish_update` and `run_silent` in `ui/mod.rs`; `main.rs` runs the silent path through `run_silent`.
- `RunTracker` (stage, park, end; Mutex plus Condvar) shared by the install thread, the window and `main`; `wait_quiet(QUIET_WAIT = 20 s)` waits only inside the Closing stage or later. The install thread parks at the Closing stage when the gate is already stopped (`StopGate::is_stopped`), before `close_app`.
- `run_window` returns `WindowEnd` (`NotOpened` or `Closed(tracker)`); `after_window` falls back to the silent engine for an --update run whose window cannot open and sets the exit code (1 nothing installed, 0 installed).
- `main.rs` doc comment corrected, D-066 amended (append-only line), FEATURES Updates and Installer rows say what the setup does with `--update`.

## Task Commits

1. **Task 1: silent update that fails before the swap starts Sucrose again** - `f6eaed02` (feat)
2. **Task 2: window fallback, stop gate, tracker, after_window** - `205f9de9` (feat)
3. **Task 3: doc comment, D-066 amendment, FEATURES rows** - `7c898180` (docs)

## Names later plans rely on

New public names in `apps/sucrose-setup/src/ui/mod.rs` (nothing renamed or moved except the two exit constants): `EXIT_OK` and `EXIT_FAILED` (moved here from `main.rs`, now `pub const`; `EXIT_USAGE` stays in main.rs), `Host::sucrose_running`, `UpdateEnd` (`Installed`, `BeforeSwap`, `AfterSwap`, `OtherSetup`; `UpdateEnd::of`), `finish_update`, `run_silent`, `RunTracker` (`enter`, `park`, `finish`, `parked_at`, `wait_quiet`), `QUIET_WAIT`, `WindowEnd`, `after_window`, `StopGate::is_stopped`; `run_window` now returns `WindowEnd` and `run_install_thread` takes a `&RunTracker`. FakeHost (tests) has `running` and `stop_after`. Log lines: `setup started Sucrose again after an update that did not install`, `setup leaves Sucrose running, the update did not install`, `setup window cannot open, the update installs without it` (05-108 greps the built setup for the last). 05-104 (the setup closes Sucrose at its Closing stage) and 05-103 (the service stays up) change the same Closing path: the "process still runs from App\\" rule in `finish_update` is what keeps a second sucrose.exe from starting then.

## Files Created/Modified

- `apps/sucrose-setup/src/ui/mod.rs` - end-of-update rules, tracker, stop gate change, window end, tests
- `apps/sucrose-setup/src/ui/host.rs` - `RealHost::sucrose_running`
- `apps/sucrose-setup/src/main.rs` - silent path through `run_silent`, window path through `after_window`, doc comment
- `docs/DECISIONS.md`, `docs/FEATURES.md` - D-066 amendment, Updates and Installer rows

## Decisions Made

None beyond the plan; the D-066 amendment records the maintainer's 2026-12-15 decisions ('Eski sıra + kurtarma', 'Kurulduysa 0').

## Deviations from Plan

None - plan executed exactly as written. Additions inside the plan's scope: one extra test (`the_tracker_waits_only_inside_the_closing_stage_or_later`) for `wait_quiet`; `park_for_good` helper; a window that never began an install (damaged package) gets an empty tracker, which counts as before the swap.

## Verification (what ran, what was only read)

Ran: `cargo fmt --all --check`; `cargo clippy -p sucrose-setup --all-targets -- -D warnings` (clean); `cargo test -p sucrose-setup --no-fail-fast` (47 unit tests plus the integration binaries: all passed, 0 failed); the five Task 1, four Task 2 tests and the tracker test by exact name, each `... ok`; the three thread-based tests looped 60 times with 0 failures; the Task 3 gate command and the acceptance greps. No installer, sucrose.exe or sucrose-setup.exe was started; no desktop capture; the workspace gate and the cross-platform CI run are the orchestrator's (the change has no `cfg`, so Linux and macOS compile the same code).

Only read, not run: the real `RealHost::sucrose_running` (process listing under `App\`), the real `start_sucrose`, and a real `gpui_kit::open_window` failure. The Sandbox re-run of 05-108 (UAT tests 11 and 12) is what can show them.

## Issues Encountered

None.

## Open findings (out of scope)

- A stop that arrives before the install thread has taken the lock or entered any stage is treated as before the swap. If another setup holds the lock, the install thread would later have reported AlreadyRunning, but the process is already ending; the run then may start Sucrose when none runs from `App\` although the other setup owns the install. Rare (needs a stop within milliseconds of a second setup); the other setup's swap would find a running service and close it as usual.
- The setup window's title-bar close mark (05-101's open finding) is untouched, as the orchestrator asked.

## Threat Flags

None. The setup starts only `Layout::service_exe` of the current user's layout (T-05-282), nothing while a process runs from `App\` (T-05-283), and a stop before Closing closes nothing (T-05-284); no crate or Cargo file changed (T-05-SC).

## Known Stubs

None.

## Next Phase Readiness

05-103 (the service stays up until the setup closes it) and 05-104 (the setup closes Sucrose at its Closing stage) can build on `finish_update`'s "a process still runs from App\\" rule.

## Self-Check: PASSED

Files above exist; commits `f6eaed02`, `205f9de9`, `7c898180` are in HEAD.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-16*
