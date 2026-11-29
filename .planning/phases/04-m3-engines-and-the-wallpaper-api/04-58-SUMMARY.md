---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 58
subsystem: performance-rules
tags: [governor, performance-rules, settings-host, ipc, round-d, perf-01]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "Governor, RuleSet, RuleCondition, Fleet.governor and GOVERNOR_TIMER (04-57)"
provides:
  - "SettingChange::PerformanceCounter, PerformanceAction and the fourteen other performance variants (appended), validated and stored by the service"
  - "PerformanceView in PortalSettings, RuntimeState.rule_condition, PORTAL_PROTOCOL_VERSION 12"
  - "Governor::reconfigure, release and armed, RuleSet::counter; Fleet::performance_changed (build, reconfigure or remove the governor and its timer live)"
  - "ToRenderer::SetPauseLevel and the log line pause level changed"
affects: [04-59, 04-60, 04-69, 04-70, 04-71]
requirements-completed: []
commits: 7
plan_head_before: af2dc99f4b4ab2f8469110ce9fac57445ad67df6
plan_head_after: bbf4c4e531d83a7c5282c14b424cb6f9ccff0df8
actuals:
  tokens: 19800
  tasks: 3
  commits: 7
tech-stack:
  added: []
  patterns:
    - "A stored performance change goes through one Fleet::performance_changed that says what the governor timer does (Start, Stop, Keep); the tray follows through one sync_tray_rule"
    - "The counter switch off releases at once through Governor::release; a rule set to Resume recovers through its own debounce and the idle governor then removes itself (D-008)"
    - "The Pause Rule is a live message put into the assignments and the jobs like loop, shuffle and stretch"
key-files:
  created: []
  modified:
    - crates/sucrose-ipc/src/portal.rs
    - crates/sucrose-ipc/src/protocol.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/governor.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/portal_link.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose-portal/src/dialogs/display.rs
    - apps/sucrose-portal/src/library/card.rs
    - apps/sucrose-portal/src/settings/other.rs
    - apps/sucrose-portal/src/settings/wallpaper.rs
    - docs/FEATURES.md
key-decisions:
  - "PortalSettings keeps the PerformanceView boxed: unboxed it made PortalEvent::Welcome 360 bytes against 120 for the next variant and tripped clippy large_enum_variant"
  - "Governor::set_rules (04-57, unused) is renamed reconfigure and now used; the lists of ping hosts and storage units live in sucrose-ipc (PING_HOSTS, STORAGE_UNITS) so the service and a later Portal page share them"
  - "A rejected performance value answers with its own sentence (unknown unit, unknown ping host, invalid adapter name), not the generic not-saved text, which stays for a host that cannot write"
duration: "21 min"
completed: 2026-11-29
status: complete
coverage:
  - id: D1
    description: "A rule change saved by a Portal client changes the running wallpaper at once: Resume releases after the recovery debounce, a new action (Close) applies, PerformanceCounter off starts the closed renderer again and removes the governor, the settings file holds the last values"
    requirement: PERF-01
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#a_rule_change_from_the_portal_takes_effect_at_once (ran 3 times, engine started engine=BuiltInGif on both slots)"
        status: pass
      - kind: unit
        ref: "governor reconfigure and release tests; service tests the_counter_going_off_*, a_rule_set_to_resume_*, an_idle_governor_*, a_new_action_reaches_*"
        status: pass
    human_judgment: false
  - id: D2
    description: "Every performance key is settable over IPC with the legacy ranges: usages clamped to 100, ping to 1000, sizes to 99999999, an unknown unit or ping host and an adapter text with a control character refused with nothing written"
    requirement: PERF-01
    verification:
      - kind: unit
        ref: "apps/sucrose/src/settings_host.rs tests validate_clamps_the_performance_numbers_*, validate_refuses_an_unknown_unit_*, a_refused_performance_value_changes_nothing_*, the_performance_keys_are_stored_clamped_*"
        status: pass
      - kind: unit
        ref: "crates/sucrose-ipc/src/portal.rs tests every_performance_change_round_trips_* and the wire index test"
        status: pass
    human_judgment: false
  - id: D3
    description: "RuntimeState.rule_condition names the active condition and is None after the recovery"
    requirement: PERF-01
    verification:
      - kind: unit
        ref: "service::tests::the_runtime_state_names_the_active_condition_and_forgets_it_after_the_recovery"
        status: pass
      - kind: integration
        ref: "portal.rs#a_memory_rule_pauses_the_wallpaper and a_rule_change_from_the_portal_takes_effect_at_once assert Some(Memory) and None"
        status: pass
    human_judgment: false
  - id: D4
    description: "The Pause Rule reaches the running renderers without a restart and applies from their next pause"
    requirement: PERF-01
    verification:
      - kind: unit
        ref: "service::tests::a_pause_kind_change_reaches_every_renderer_the_assignments_and_the_job_*, a_changed_pause_kind_is_a_live_message_*, protocol set_pause_level wire test"
        status: pass
      - kind: integration
        ref: "a_rule_change_from_the_portal_takes_effect_at_once waits for pause level changed in the renderer log"
        status: pass
    human_judgment: false
---

# Phase 4 Plan 58: Live performance settings Summary

**Every performance key is settable over IPC and a saved rule change takes effect at once: the governor is reconfigured, started or released live, the Pause Rule reaches running renderers, and the runtime state names the condition that holds the wallpaper.**

## Performance

- **Duration:** 21 min
- **Started:** 2026-11-29T12:08:00Z
- **Completed:** 2026-11-29T12:29:00Z
- **Tasks:** 3
- **Files modified:** 13 (no new file)

## Accomplishments

- `SettingChange` gained sixteen variants appended in order (`PerformanceCounter`, `PerformanceAction { condition, action }`, `PausePerformanceType`, `FullScreenScope`, the four usages, ping value and type, upload and download value and type, the two adapters). `settings_host` validates them (usages 0..100, ping 0..1000, sizes 0..99999999 clamped; unit, ping host and adapter text refused when not legacy or not plain) and stores them under their legacy `Backgroundog` keys, leaving unknown keys alone.
- `Fleet::performance_changed` decides what the timer does: the counter off releases at once through `Governor::release` (paused renderers resume, closed ones are wanted back), logs `module off` and kills `GOVERNOR_TIMER`; an armed rule set goes to the running governor with `reconfigure` or builds one; with every action Resume a rule that still holds recovers through its 3-poll debounce and the idle governor then removes itself. The tray follows through one `sync_tray_rule`.
- `PortalSettings.performance` (boxed `PerformanceView`, actions in `RuleCondition::ORDER`), `RuntimeState.rule_condition`, `PORTAL_PROTOCOL_VERSION` 11 to 12.
- `ToRenderer::SetPauseLevel` after `ApplyProperty`: the service updates the assignments and the jobs and tells every renderer, which logs `pause level changed`; the pre-assignment skip list includes it. Engines still treat Heavy as Light until 04-65 and 04-66.
- The ignored integration test `a_rule_change_from_the_portal_takes_effect_at_once` plays a real GIF wallpaper (`engine started engine="BuiltInGif"` on both slots), pauses it with a memory rule, changes the Pause Rule, releases with Resume, closes with Close and brings the renderer back with the counter off.

## Task Commits

1. **Task 1 (tracer, TDD):** RED `abb7a2ac`, GREEN `f80a5364`. The end-to-end verify (ipc, governor, settings_host, build, ignored integration test) ran green before Task 2.
2. **Task 2 (TDD):** RED `0026601d`, GREEN `da0b6832`.
3. **Task 3 (TDD):** RED `11af021d`, GREEN `235d9467`, integration test extension `bbf4c4e5`.

**Plan metadata:** the docs commit that carries this SUMMARY.

## Files Created/Modified

- `crates/sucrose-ipc/src/portal.rs` - the variants, `PerformanceView`, `PING_HOSTS`, `STORAGE_UNITS`, `MAX_ADAPTER_TEXT`, `rule_condition`, protocol 12
- `crates/sucrose-ipc/src/protocol.rs` - `ToRenderer::SetPauseLevel`
- `apps/sucrose/src/settings_host.rs` - validation, storage and the view of the performance keys
- `apps/sucrose/src/governor.rs` - `reconfigure`, `release`, `armed`, `RuleSet::counter`
- `apps/sucrose/src/service.rs` - `performance_changed`, `perform_rule_actions`, `sync_tray_rule`, the live pause level, the condition in the runtime state
- `apps/sucrose/src/render.rs` - the renderer takes the level and logs it
- `apps/sucrose/src/portal_link.rs`, four Portal files - the new fields in constructors and test helpers
- `apps/sucrose/tests/portal.rs` - the integration test
- `docs/FEATURES.md` - the Performance rules section records the live settings

## Decisions Made

See key-decisions.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The performance view is boxed inside PortalSettings**
- **Found during:** Task 2 (clippy -D warnings)
- **Issue:** the view made `PortalEvent::Welcome` 360 bytes against 120 for the next variant: `clippy::large_enum_variant` failed the build gate
- **Fix:** `performance: Box<PerformanceView>`; serde, `Eq` and field access are unchanged
- **Files modified:** crates/sucrose-ipc/src/portal.rs, apps/sucrose/src/settings_host.rs, two Portal test helpers
- **Committed in:** da0b6832

**2. [Rule 2 - Missing critical] An idle governor removes itself**
- **Found during:** Task 1
- **Issue:** Resume as the only armed rule must still let the held wallpaper recover through its debounce, so the governor cannot be dropped at the change; without a later drop it would keep its 1 s timer for ever (D-008)
- **Fix:** `governor_tick` drops the governor once nothing is armed and nothing holds, and the timer arm kills the timer when the governor is gone
- **Files modified:** apps/sucrose/src/service.rs
- **Committed in:** f80a5364

---

**Total deviations:** 2 auto-fixed (1 blocking, 1 missing critical)
**Impact on plan:** no scope change. A rejected value carries a specific sentence instead of the generic not-saved text (the plan said "the not-saved reason"; the generic text stays for a host that cannot write); recorded in key-decisions.

## Authentication Gates

None.

## Issues Encountered

None. The ignored integration tests ran green on the maintainer's desktop (two monitors) and no Rust Sucrose process was left (`tasklist.exe`).

## Known Stubs

None.

## Threat Flags

None. T-04-127 is mitigated: numbers are clamped, units and ping hosts come from fixed lists, adapter texts are checked for length and control characters, and a refused value writes nothing (tests).

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 04-59 can add the remaining signals; the Performance page (04-69) can drive every rule over the existing variants and read `PortalSettings.performance` and `RuntimeState.rule_condition`.
- The Portal shows nothing new yet by design. This plan marks no requirement (PERF-01 is marked by 04-71).

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-29*

## Self-Check: PASSED

Files present, all seven commits are ancestors of HEAD, `cargo xtask ci` exit 0 with no FAILED or error line, ignored tests `a_rule_change_from_the_portal_takes_effect_at_once` and `a_memory_rule_pauses_the_wallpaper` pass.
