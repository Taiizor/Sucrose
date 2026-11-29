---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 62
subsystem: performance-rules
tags: [governor, battery, battery-saver, power, get-system-power-status, signal-worker, battery-group, round-d, perf-08, wapi-03]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "Signals.power and PowerSample (04-57), the governor Battery and BatterySaver rules, SignalWorker, Wants and SlowSignals (04-60, 04-61), the data hub and its plain-read groups"
provides:
  - "sucrose_sysinfo::power_status and PowerStatus: GetSystemPowerStatus decoded to present(), on_ac(), charge_percent() and the battery saver flag"
  - "SignalWorker reads the power state once a second only while the Battery or Battery saver rule is armed and logs power sampled when it changes"
  - "sucrose_sysinfo::battery_snapshot, battery_unavailable, read_power_sources, PowerSources, BatteryRow, PowerPlan: the legacy GetBatteryInfo object with its 22 keys"
  - "The data hub reads the Battery group every two seconds for pages that ask and holds nothing between readings"
affects: [04-63, 04-64, 04-71]
requirements-completed: []
commits: 4
plan_head_before: bfa3d832a1e1931042fa1fd041e5811a89cf3bdf
plan_head_after: e62584043c8bcdb50cf257efeac2d76492e20c55
actuals:
  tokens: 18400
  tasks: 2
  commits: 4
coverage:
  - id: D1
    description: "The Battery rule acts when a battery is present, AC power is not online and the charge is at or below BatteryUsage (above 0); the Battery saver rule when a battery is present and the system status flag says battery saver is on; an unknown charge (255) or a PC without a battery never triggers either"
    requirement: PERF-08
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/power.rs#a_battery_is_present_unless_the_flag_says_none_or_unknown and the other power status tests"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/signals.rs#the_rules_take_the_battery_the_charger_the_charge_and_the_saver_from_the_status"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/governor.rs battery and battery saver trigger tests (04-57, unchanged, 45 governor tests pass)"
        status: pass
    human_judgment: true
    rationale: "The trigger path is proven with fixed inputs, but this machine was on AC at 100 percent during the scratch run, so unplugging below the level and turning battery saver on are checked at the final Round D checkpoint 04-71, which marks PERF-08"
  - id: D2
    description: "The signal worker samples the power state only while a battery rule is armed and is gone with the rules"
    requirement: PERF-08
    verification:
      - kind: unit
        ref: "apps/sucrose/src/service.rs#the_signal_worker_reads_the_power_state_only_while_a_battery_rule_is_armed"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/signals.rs#the_power_state_is_published_and_an_unread_one_stays_unknown"
        status: pass
    human_judgment: false
  - id: D3
    description: "The Battery group has the 22 legacy keys in the order of GetBatteryInfo with the legacy value types and text forms (flag names such as High, Charging, unknown times -1, LifePercent capped at 1.0), and the legacy defaults without a Win32_Battery instance or without a readable source"
    requirement: WAPI-03
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/power.rs#the_battery_group_has_the_legacy_keys_in_order and the other battery group tests"
        status: pass
      - kind: integration
        ref: "crates/sucrose-sysinfo/tests/payload.rs#the_unavailable_battery_group_has_the_22_legacy_keys_in_order and the_battery_group_of_this_machine_has_the_legacy_keys_and_value_types"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/data_hub.rs#the_system_sampler_reads_the_battery_group_with_the_22_legacy_keys_in_order"
        status: pass
    human_judgment: false
  - id: D4
    description: "A web wallpaper whose SucroseCompatible.json has SystemBattery shows the values on the page"
    requirement: WAPI-03
    verification: []
    human_judgment: true
    rationale: "The page side is the generic template path of the other groups and needs a web wallpaper on the desktop; checked at the final Round D checkpoint 04-71, which marks WAPI-03"
duration: 13 min
completed: 2026-11-29
status: complete
---

# Phase 4 Plan 62: Battery rules and the Battery group Summary

**The Battery and Battery saver rules read `GetSystemPowerStatus` on the signal worker once a second, only while one of them is armed, and web wallpapers get the legacy Battery group (22 keys from WMI `Win32_Battery`, the power status, the active power scheme and the `EnergySaverState` value).**

## Performance

- **Duration:** 13 min
- **Started:** 2026-11-29T13:45:00Z
- **Completed:** 2026-11-29T13:58:00Z
- **Tasks:** 2
- **Files modified:** 9

## Evidence (Task 1 tracer, scratch run on this machine)

A scratch library with `BatteryPerformance` Pause, `BatteryUsage` 100, every other rule Resume and the GIF wallpaper ran for 15 s on the built-in GIF renderer. The service log has:

```
INFO sucrose::service: performance rules armed conditions=[Battery]
INFO sucrose::signals: module started name="process watch" remote=false virtual_app=false processor=false graphic=false power=true
INFO sucrose::signals: power sampled battery=true ac=true percent=Some(100) saver=false
INFO sucrose::render: engine started engine="BuiltInGif"
```

The machine has a battery and was on AC power at 100 percent, so no rule became active (no `rule active` line), as the plan expects on AC. Only the Battery rule was armed, so only the worker's power source ran. `sucrose.exe` was stopped with taskkill and `tasklist.exe` shows none left.

The Battery group read from this machine (`the_battery_group_of_this_machine_has_the_legacy_keys_and_value_types`) gave: `State` true, `Name` standard, `Chemistry` 2, `BatteryFlag` High, `ChargeStatus` High, `ACPowerStatus` Online, `PowerPlanType` Balanced, `EnergySaverType` Off, `LifePercent` 1.0, `BatteryLifeTime` -1, `EstimatedRunTime` 71582788 (the WMI value while on AC).

## TDD

Both tasks ran RED then GREEN. The classifier `gsd_run check tdd-red-evidence` reads TAP, JUnit, swift-testing, unittest and go test reports, and `cargo test` prints none of them, so the RED evidence is the semantic assessment of the real cargo output:

- Task 1 RED (`aee8dc2d`): 4 of 5 power status tests fail on their planned assertions (flag 128 still present, charge 255 still Some, charger and battery saver flag not decoded); the fifth (unknown times as -1) already holds from the stub. No build error, zero-test run or unrelated failure.
- Task 2 RED (`1e5a8232`): 8 of 13 tests in the power module and both new payload tests fail because the stubbed snapshot returns an empty object (key order, values, plan and energy saver mappings, charge status text).

## Accomplishments

- `power.rs` (sucrose-sysinfo): `PowerStatus` and `power_status()`, `PowerPlan`, `BatteryRow`, `PowerSources`, `battery_snapshot`, `battery_unavailable`, `read_power_sources`. The flag texts follow the C# enums: `ChargeStatus` (a Flags enum) prints `High, Charging` and a number for an unnamed bit, `BatteryFlag` (no Flags attribute) prints one name or the number of a combination.
- `SignalWorker` gained a power source (`Wants.power`, `SlowSignals.power`, one atomic word): it exists only while the Battery or Battery saver rule is armed, logs `power sampled` (battery, ac, percent, saver) when a value changes and `power gone` when it cannot be read; an unreadable state is neither a trigger nor a recovery.
- The data hub reads the Battery group every 20 ticks only while a page wants it.
- docs/FEATURES.md: the "Battery level, battery saver" row is 🟨 with the two source changes below, and the system data row describes the Battery group.

## Task Commits

1. **Task 1: Battery and battery saver rules from GetSystemPowerStatus** - `aee8dc2d` (test, RED), `d13bccd4` (feat, GREEN)
2. **Task 2: The Battery data group and FEATURES** - `1e5a8232` (test, RED), `e6258404` (feat, GREEN, with FEATURES)

**Plan metadata:** the docs commit that carries this SUMMARY.

## Files Created/Modified

- `crates/sucrose-sysinfo/src/power.rs` (new), `lib.rs`, `Cargo.toml` (windows features Win32_System_Power and Win32_System_Registry), `wmi_info.rs` (the `query` helpers are `pub(crate)`), `tests/payload.rs`
- `apps/sucrose/src/signals.rs`, `service.rs`, `data_hub.rs`
- `docs/FEATURES.md`

## Decisions Made

- Two sources differ from the C# app (recorded in FEATURES as a behavior change): the Battery rule compares the percent of `GetSystemPowerStatus` instead of the WMI `EstimatedChargeRemaining`, and battery saver comes from the documented system status flag instead of the `EnergySaverState` registry value. The registry value now only fills `EnergySaverType` in the data group, as before.
- The worker's power source and the data group read the API on their own; nothing is shared or held between readings (D-24, D-008).
- A power status that could not be read is `None` for the rules (no trigger, no recovery) and the legacy struct default for the data group.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The WMI query helpers were private to wmi_info.rs**
- **Found during:** Task 2
- **Issue:** `power.rs` needs `first_instance`, `text` and `number` for `Win32_Battery`; they were `pub(super)` inside a private module.
- **Fix:** the module and its helpers are `pub(crate)`; no behavior change.
- **Files modified:** `crates/sucrose-sysinfo/src/wmi_info.rs`
- **Committed in:** `e6258404`

**2. [Rule 3 - Blocking] The data hub test that expected no battery provider**
- **Found during:** Task 2
- **Issue:** `the_system_sampler_gives_the_date_and_nothing_for_groups_without_a_provider` asserted that Battery has no provider.
- **Fix:** it now asserts that Network and Storage have none; a new test covers the Battery group.
- **Files modified:** `apps/sucrose/src/data_hub.rs`
- **Committed in:** `e6258404`

---

**Total deviations:** 2 auto-fixed (both blocking, no scope change)
**Impact on plan:** none; the plan's file list gained `wmi_info.rs`, and the `Win32_System_Registry` feature the plan did not name (needed by `PowerGetActiveScheme` and `RegGetValueW`).

## Issues Encountered

None. `cargo xtask ci` passed (fmt, clippy with -D warnings, tests).

## Known Stubs

None.

## Threat Flags

None. The registry read is a fixed read-only path (T-04-136) and the new WMI query text is fixed.

## Next Phase Readiness

- 04-63 (Network) and 04-64 can reuse the worker's source pattern and the data hub's plain-read groups; Network and Storage are the two groups still without a provider.
- PERF-08 and WAPI-03 stay open until 04-71: unplugging below the level, battery saver on, and a web wallpaper showing SystemBattery are checked there.

## Self-Check: PASSED

- `crates/sucrose-sysinfo/src/power.rs` exists; `grep -c 'fn power_status'` is 1 and `grep -c 'battery saver flag' docs/FEATURES.md` is 1.
- Commits `aee8dc2d`, `d13bccd4`, `1e5a8232` and `e6258404` are ancestors of HEAD; `git rev-list --count` over the plan range is 4.
- The 22-key payload test, the governor tests (45), the sysinfo tests (72 + 13) and `cargo xtask ci` pass; no process of this run is left.
