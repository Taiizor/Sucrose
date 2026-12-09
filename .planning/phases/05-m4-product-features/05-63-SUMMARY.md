---
phase: 05-m4-product-features
plan: 63
subsystem: service-cycling
tags: [cycling, svc-01, d-20, d-21, service-module, loop-timer, use-path]
requires:
  - phase: 05-m4-product-features
    provides: "05-62: the service loop with notices; placement::target_monitor; handle_use and the Use path; modules::start_module and TimerCommand"
provides:
  - "apps/sucrose/src/cycling.rs: CycleInput, CycleChange, CyclePlan, next_assignments, can_cycle, random_below, library_order, CyclingModule, CYCLING_TIMER (11), MODULE"
  - "sucrose_core::settings::CycleMonitorType { Own, Same, Target } and the settings key Cycling.MonitorType (Cycling.monitor_type)"
  - "service.rs: handle_use_on (handle_use for a named monitor), cycle_wallpaper, the timer 11 arm and the follow after every event"
  - "log lines: cycling changed monitor= theme=, cycling has nothing to change, cycling could not change"
affects: [05-64, 05-65, 05-75]
plan_head_before: 223851acb9c673328a6280950f179bc63b37206d
plan_head_after: a7ac02e05bae0df057ccdd07ed7cea5ddebd0d11
actuals:
  tokens: 14700
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A pure plan function (next_assignments) over an owned input snapshot, applied by the service through the existing Use path, one change per monitor"
    - "An optional module that follows its setting after every loop event and logs only on a change (module started / module off), with a pure follow that returns the timer command"
key-files:
  created:
    - apps/sucrose/src/cycling.rs
  modified:
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/main.rs
    - crates/sucrose-core/src/settings.rs
    - crates/sucrose-config/src/model.rs
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "Same takes the next theme after the target monitor's current theme (the first running monitor when the target plays nothing); Target with a target that plays nothing changes nothing; the target monitor's change is applied last so Library.Selected ends as its theme"
  - "Candidates are the library's compatible themes of a playable type (PLAYABLE) in the Portal's sort order; the legacy count rule (more than one entry in the list that holds the current theme even when excluded) is applied on that list"
  - "The timer is re-armed with the full interval at every firing; a changed TransitionTime re-arms with the new interval minus the time already passed (at least 1 ms)"
  - "Cycling waits (debug log only) while the wallpaper is closed from the tray, a rule holds it or the library moves; the pause rule proper is 05-64"
requirements-completed: []
coverage:
  - id: D1
    description: "With Cycling.Active on, the service changes the wallpaper every TransitionTime seconds through the Use path and logs cycling changed monitor= theme=; with it off the module and timer do not exist"
    requirement: SVC-01
    verification:
      - kind: unit
        ref: "apps/sucrose cycling::tests::the_cycling_module_exists_only_while_cycling_is_on"
        status: pass
      - kind: other
        ref: "scratch run on target/round-d-63 at a 10 s interval: module started name=cycling, wallpaper placed, two cycling changed lines in 48 s (gif-anim to tone-video to video-clip), no Rust Sucrose process left"
        status: pass
    human_judgment: false
  - id: D2
    description: "The legacy Change() candidate and count rules, Random and Sequential in the library order, exclusions, stable order of equal keys"
    requirement: SVC-01
    verification:
      - kind: unit
        ref: "cycling::tests (13 named in the plan verify: sequential_takes_the_next_theme_in_the_library_order_and_wraps, random_never_picks_the_current_theme, excluded_themes_are_skipped_but_the_current_one_still_counts, an_excluded_current_theme_with_one_other_theme_switches_to_it, one_candidate_without_the_current_theme_in_the_list_does_not_switch, an_empty_or_one_theme_library_does_not_cycle, themes_with_equal_sort_keys_keep_their_folder_order, and the monitor tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The D-20 key Cycling.MonitorType (Own default, Same, Target) decides several monitors; Span and Duplicate change their one theme"
    requirement: SVC-01
    verification:
      - kind: unit
        ref: "cycling::tests::{each_monitor_in_its_own_order_advances_from_its_own_theme, all_monitors_get_the_same_next_theme, only_the_target_monitor_changes, span_and_duplicate_change_their_one_theme, two_monitors_get_different_themes_in_random_unless_one_is_left}; sucrose-config model::tests::cycling_monitor_type_reads_own_by_default_and_keeps_its_value"
        status: pass
    human_judgment: true
    rationale: "No second monitor was connected to this machine's scratch run (only DISPLAY1), so the Own, Same and Target choices were proven by the pure model and the key's read/write only, not on two real monitors; 05-75 covers the multi-monitor check with the maintainer"
duration: 18 min
completed: 2026-12-09
status: complete
---

# Phase 5 Plan 63: The cycling model and module Summary

**The service now cycles the wallpaper on the stored interval by the legacy Change() rules, in the Portal's library order, with the new Cycling.MonitorType key (Own, Same, Target) deciding several monitors, each change going through the service's own Use path.**

## Performance

- **Duration:** 18 min (2026-12-09T20:45Z to 21:03Z)
- **Tasks:** 2
- **Files modified:** 7 (1 new)

## Accomplishments

- `cycling.rs`: the pure model `next_assignments` (candidates = the library's compatible, playable themes in sort order minus the exclusion list, the current theme always counting; more than one entry needed; Sequential with wrap-around, Random never the current theme and avoiding what another monitor already got while a candidate is left), `can_cycle`, `library_order` and `CyclingModule` (create, arm, re-arm on a changed interval, restart on a firing, kill).
- `Cycling.MonitorType` (`CycleMonitorType`, default `Own`), read leniently (an unknown name is the default) and written after `TransitionType`.
- service.rs: `handle_use_on` (the Use path for a named monitor; `handle_use` is its caller with no override), `cycle_wallpaper`, timer 11 and the follow after every event; the Quit and Close Applications timer lists kill timer 11.
- FEATURES (cycling row, 🟨) and ARCHITECTURE record the rules, the new key and the module.

## Task Commits

1. **Task 1: the cycling model, module and service timer** - `3df0d85d` (feat)
2. **Task 2: FEATURES and ARCHITECTURE** - `a7ac02e0` (docs)

## Files Created/Modified

- `apps/sucrose/src/cycling.rs` - the model, the module and 13 tests
- `apps/sucrose/src/service.rs` - `handle_use_on`, `cycle_wallpaper`, the timer arm, the follow, the timer kill lists
- `apps/sucrose/src/main.rs` - `mod cycling`
- `crates/sucrose-core/src/settings.rs` - `CycleMonitorType`
- `crates/sucrose-config/src/model.rs` - `Cycling.monitor_type`, one test
- `docs/FEATURES.md`, `docs/ARCHITECTURE.md`

## Decisions Made

See key-decisions. The plan's D-20 key and value names are as the plan wrote them. No Cargo dependency changed; the random pick uses std's randomly keyed hasher (`random_below`).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The plan's scratch verify command starts a service that has nothing to cycle**
- **Found during:** Task 1 (the scratch run)
- **Issue:** the command line in the plan's verify leaves `Library.Selected` empty, so the service logs "No theme is selected in the library", places no wallpaper and has no "wallpaper placed" or "cycling changed" line.
- **Fix:** the run added `--set 'Library.Selected="gif-anim"'` (a fixture theme); the commit changes no file for this. The run also excluded the five random-named synthetic themes with `--set 'Cycling.Exclusion=[...]'` in its final form, because their video files are placeholder bytes the renderer cannot play (see Issues).
- **Files modified:** none
- **Verification:** the final run logged `module started name="cycling"`, `wallpaper placed`, and two `cycling changed` lines (10 s apart) and left no Rust Sucrose process.

### Orchestrator instruction 15 (AWAITING_TRANSLATION)

This plan adds no Portal or service locale key, so nothing was appended.

**Total deviations:** 1 (Rule 3, a verify command that needed a selected theme). **Impact:** none on the code.

## Issues Encountered

- A theme whose media cannot be played (the synthetic placeholder videos) is still a candidate: cycling only checks the compatibility and the playable type, as the legacy engine did; the Use then fails and the renderer's restart budget ends. This happened in the scratch run when a placeholder was picked. A cheap check of the media is not possible at pick time; a later plan can skip a theme whose Use was refused for its media.
- The scratch run had one connected monitor, so the Own, Same and Target choices were not seen on two monitors.

## Names later plans rely on

- `cycling::{CycleInput, CycleChange, CyclePlan, next_assignments, can_cycle, random_below, library_order, CyclingModule, CYCLING_TIMER, MODULE}`; `CyclingModule::{follow, exists, restart}`
- `sucrose_core::settings::CycleMonitorType`; `Cycling.monitor_type`
- service.rs: `handle_use_on`, `cycle_wallpaper`
- Tests: the 13 `cycling::tests` named in the plan verify and `model::tests::cycling_monitor_type_reads_own_by_default_and_keeps_its_value`
- Log lines: `cycling changed monitor= theme=`, `cycling has nothing to change`, `cycling could not change`; module name `cycling`

## What was run and what was only read

- Run: the 13 cycling tests (also 20 times in a row, 0 failures) and the config test; a scratch service run with synthetic fixtures at a 10 s interval (placement, two changes, exit); `cargo fmt --all`, clippy with `-D warnings` over sucrose, sucrose-core and sucrose-config, and `cargo xtask ci` (exit 0, 3792 passed, 0 failed).
- Only read, not run: cycling on two real monitors (Own, Same, Target), the cycling timer after a `TransitionTime` change in a running service (the re-arm is a pure function with a test; nothing in this plan changes the setting live yet: the Portal dialog is 05-65), cycling while a rule holds or the user closed the wallpaper (the guard is read, the pause rule is 05-64), and the unix targets (the new code has no `cfg`).

## Known Stubs

None.

## Threat Flags

None. T-05-133 (only compatible, non-staging themes of a playable type are candidates) and T-05-134 (the interval is the already clamped 10..99999 s of the settings read) are mitigated as the plan says.

## Next Phase Readiness

05-64 adds the pause state to `CyclingModule`, the tray item and the IPC view on top of `restart` and `follow`; 05-65 adds the Portal dialog and card items that change `Cycling.*` through setting changes.

## Self-Check: PASSED

- Files: cycling.rs, the changed files and this SUMMARY exist.
- Commits: 3df0d85d and a7ac02e0 are ancestors of HEAD.
