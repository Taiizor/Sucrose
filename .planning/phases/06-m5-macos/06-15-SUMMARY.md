---
phase: 06-m5-macos
plan: 15
subsystem: infra
tags: [macos, iokit, power-assertion, battery, low-power-mode, metal, gpu, objc2]

requires:
  - phase: 06-10
    provides: "the macOS session, power and screen saver signals in os_macos"
  - phase: 06-14
    provides: "os_macos with monitors, surface and Span, which this plan extends"
provides:
  - "Stay Awake on macOS: one IOKit PreventUserIdleDisplaySleep assertion per keep-awake thread, keep_awake true"
  - "power_status() on macOS: the internal battery through IOPowerSources, Low Power Mode as the battery saver"
  - "gpu_adapters and default_gpu_adapter from Metal; gpu_preference true only with a low power and another built-in GPU"
  - "crates/sucrose-platform/tests/macos_reads.rs, the runner reads (not run yet: push 3)"
affects: [06-16, 06-17, 06-20, 06-21, 06-25, 06-29, Round D, real-Mac session]

actuals:
  tokens: 24855
  tasks: 2
  commits: 2

commits: 2
plan_head_before: bd9585446c4382aa41430ec08254f87ae28e72b5
plan_head_after: 87db17b5a5caf04debbd6fe03ad14a7eea985c71

tech-stack:
  added: ["objc2-io-kit 0.3.2 and objc2-metal 0.3.2 as workspace dependencies (both were already in Cargo.lock; 976 packages)"]
  patterns:
    - "A per-thread OS request is a thread_local guard, so the thread's end releases it"
    - "OS values are mapped to the existing Windows-shaped types by pure functions that run in tests on every host"

key-files:
  created:
    - crates/sucrose-platform/src/os_macos/awake.rs
    - crates/sucrose-platform/src/os_macos/gpu.rs
    - crates/sucrose-platform/src/gpu_mac.rs
    - crates/sucrose-platform/tests/macos_reads.rs
    - crates/sucrose-sysinfo/src/power/mac.rs
  modified:
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-sysinfo/src/power.rs
    - crates/sucrose-sysinfo/Cargo.toml
    - Cargo.toml
    - Cargo.lock
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/signals.rs
    - apps/sucrose/tests/foundation.rs
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md

key-decisions:
  - "The Windows power override of the Stay Awake switch is asked for only where Capabilities::priority_startup is true (the elevated helper exists), so a toggle on macOS asks for nothing"
  - "On a Mac with two GPUs, Default and PowerSaving answer PlatformError::Failed 'macOS decides which GPU an app uses'; HighPerformance answers Unchanged"
  - "The missing GPU preference is logged at info once per process, with Platform::gpu_preference_reason"

requirements-completed: []

coverage:
  - id: D1
    description: "Stay Awake takes one macOS power assertion, keeps one when asked twice, and releases it on false and at the thread's end"
    requirement: "MAC-01"
    verification:
      - kind: integration
        ref: "crates/sucrose-platform/tests/macos_reads.rs#an_assertion_is_listed_while_it_is_held_and_gone_after"
        status: unknown
    human_judgment: true
    rationale: "The code has only been type-checked and linted for the Apple targets; it first runs on a macOS runner at push 3 (06-17)"
  - id: D2
    description: "The battery and Low Power Mode are mapped to the status the performance rules read; a Mac without a battery triggers neither rule"
    requirement: "MAC-01"
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/power/mac.rs#a_mac_on_battery_reads_its_charge_and_no_charger, a_mac_without_a_battery_is_on_ac_power_without_one, low_power_mode_is_the_battery_saver"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/signals.rs#the_rules_take_the_battery_the_charger_the_charge_and_the_saver_from_the_status"
        status: pass
    human_judgment: false
  - id: D3
    description: "A GPU choice exists only with a low power and another built-in GPU; vendors and the adapter form come from the device"
    requirement: "MAC-01"
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/gpu_mac.rs#an_integrated_and_a_discrete_gpu_make_a_choice, an_apple_silicon_gpu_makes_none, an_external_gpu_makes_none, vendors_are_read_from_the_device_name"
        status: pass
    human_judgment: false
  - id: D4
    description: "The IOKit and Metal reads work on a real macOS: the power state, the device list, the default device, no choice on a runner"
    requirement: "MAC-01"
    verification:
      - kind: integration
        ref: "crates/sucrose-sysinfo/src/power/mac.rs#the_power_state_of_this_mac_can_be_read; crates/sucrose-platform/tests/macos_reads.rs#the_metal_devices_are_listed_and_the_default_is_one_of_them, the_runner_has_no_gpu_choice"
        status: unknown
    human_judgment: true
    rationale: "Not run yet: push 3 (06-17). A real battery is row RM-29 of 06-REAL-MAC.md"

duration: 23min
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 15: macOS Stay Awake, battery and GPU Summary

**Stay Awake holds an IOKit power assertion, the battery rules read IOPowerSources and Low Power Mode, and the GPUs come from Metal with a choice reported only on a two-GPU Mac. No macOS code of this plan has run yet.**

## Performance

- **Duration:** 23 min
- **Started:** 2026-12-23T05:12Z
- **Completed:** 2026-12-23T05:35Z
- **Tasks:** 2
- **Files modified:** 18

## Accomplishments

- `Platform::set_thread_awake` on macOS takes and releases one `PreventUserIdleDisplaySleep` assertion named "Sucrose: a wallpaper is playing"; `Capabilities::keep_awake` is true. The module that decides when (`keep_awake.rs`) is unchanged.
- `sucrose_sysinfo::power_status()` reads a Mac; Low Power Mode is the battery saver (D-19). `read_power_sources` (the web Battery group) and the GPU load stay unsupported on macOS (Round D).
- `gpu_adapters` and `default_gpu_adapter` list Metal devices; `gpu_preference` is true only with a low power GPU and another built-in one (D-16).

## Task Commits

1. **Task 1: Stay Awake holds an assertion macOS lists** - `2d79a8c8` (feat)
2. **Task 2: Battery, Low Power Mode and the GPUs** - `87db17b5` (feat)

The tracer gate after Task 1: its verify command was run again after the commit and passed.

## Prohibitions

- **No assertion while Stay Awake is off or no wallpaper plays (D-008):** read in the code and covered by the unchanged tests of `keep_awake.rs` (run, 7 passed). The module exists only while the setting is on and the capability is true, asks to hold only when `playing > 0` and no rule pauses or closes (`wanted`), and a pause releases as on Windows. `set_thread_awake(false)` drops the assertion.
- **`gpu_preference` never true with one GPU (D-002):** unit tests of the rule; the runner test `the_runner_has_no_gpu_choice` has not run yet.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A Stay Awake toggle on macOS would have asked for the Windows power override**
- **Found during:** Task 1
- **Issue:** with `keep_awake` true the Portal row is enabled, and the service's change handler asked the elevated helper for `power-override-add` or `-remove` on every OS; macOS would have logged a request and a failure.
- **Fix:** the request is made only where `Capabilities::priority_startup` is true (Windows always). Read in the code; no test drives that call site, because no automated test may toggle Stay Awake through the service (D-065).
- **Committed in:** `2d79a8c8`

**2. [Rule 1 - Bug] `stay_awake_holds_while_a_wallpaper_plays` would have panicked on macOS**
- **Found during:** Task 1
- **Issue:** it skipped only where `keep_awake` is false, then expects `system_execution_state()`, which macOS does not have.
- **Fix:** it also skips where there is no execution state (the test stays `#[ignore]`).
- **Committed in:** `2d79a8c8`

### Other differences from the plan

- Files outside `files_modified`: `apps/sucrose/tests/foundation.rs`, `docs/FEATURES.md` (the sentences that became false in the Stay awake, GPU preference and Battery rows; the macOS cells are left to 06-17), `docs/ARCHITECTURE.md` (platform table), and `06-REAL-MAC.md` (row RM-29, the battery truth of this plan).
- `power/mac.rs` also has `percent_of` (current and maximum capacity to percent, unknown without a usable pair), tested inside `a_mac_on_battery_reads_its_charge_and_no_charger`.
- `gpu_mac::Device.headless` does not enter the rule (a GPU that drives no display still counts); it is in the debug line `Metal device`.
- The runner tests prefix their printed values with `macos_reads: `.

**Total deviations:** 2 auto-fixed (Rule 1). **Impact:** Windows behaviour unchanged.

## Issues Encountered

- The first Linux-container clippy of Task 1 failed on `print_stdout` in the new test file; allowed at the file level.
- `portal.rs` `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` failed once in the three-crate run (the browser process took 1570 ms against the 1.5 s bound, a known load-sensitive test) and passed alone.
- The Linux container still warns `unused dependency tracing` for the `sucrose-platform` manifest (not this plan's).

## Out-of-scope findings

- **For Round D (GPU load):** on macOS `GraphicSampler` is still unsupported while the adapter list is no longer empty. So an armed Graphic rule now chooses and saves the Mac's GPU and then warns at each retry that the load cannot be read; and the data hub, while a web page wants the Graphic group, lists the Metal devices at every reading (no web engine runs on macOS before Round C).
- **Not measured:** the service reads the Metal devices once, at its first look at the capabilities. What that costs in resident memory on macOS has no number yet.

## What was run

Here, on Windows: both task verify commands; `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test -p sucrose-platform -p sucrose-sysinfo -p sucrose --no-fail-fast` on the tree of `87db17b5` (1921 passed, 1 failed as above and passed alone, 96 ignored). In the Linux container: clippy of `sucrose-platform` and `sucrose-sysinfo` for both Apple targets and natively.

Not run here: any macOS code, `cargo test --workspace` (the orchestrator's gate), `cargo deny check`. No Sucrose app was started outside `cargo test`. `Cargo.lock` has 976 packages. No decision entry was added (D-075 is still the last).

## Names later plans rely on

No plan name was renamed.

- Platform: `Platform::gpu_preference_reason` (macOS: `one GPU`); `gpu_mac::{Device, has_two_built_in_gpus, vendor_of, adapter_of}`; `os_macos/awake.rs` (`Assertion`); `os_macos/gpu.rs` (`has_gpu_choice`, `NO_CHOICE_REASON`)
- Sysinfo: `power::mac::{BatterySource, status_of}`
- Tests: `macos_reads.rs` with `an_assertion_is_listed_while_it_is_held_and_gone_after`, `the_metal_devices_are_listed_and_the_default_is_one_of_them`, `the_runner_has_no_gpu_choice`; `the_power_state_of_this_mac_can_be_read`
- Texts: assertion name `Sucrose: a wallpaper is playing`; log line `the GPU preference is not applicable on this Mac or OS` with `reason`
- Workspace dependencies: `objc2-io-kit`, `objc2-metal`

## Requirements

MAC-01 is not marked: only 06-29 decides it, from its table. `requirements-completed` is empty and REQUIREMENTS.md is unchanged.

## User Setup Required

None.

## Known Stubs

None.

## Threat Flags

None. The IOKit and Metal reads are read only; the one request (the assertion) is T-06-39, mitigated as planned. No new package (T-06-SC).

## Next: what is not proven yet

| Not proven | Where it will be |
|---|---|
| The assertion is taken, listed, kept single, released, and gone after its thread ends | push 3 (06-17): `an_assertion_is_listed_while_it_is_held_and_gone_after` (lines `macos_reads: held`, `released`, `after that thread ended`) |
| Metal, IOKit and CoreGraphics link into the binaries (the cross lint only checks), and Metal lists the runner's device | push 3: the build of the macOS legs, `the_metal_devices_are_listed_and_the_default_is_one_of_them`, `the_runner_has_no_gpu_choice` |
| The power source and Low Power Mode reads | push 3: `the_power_state_of_this_mac_can_be_read` |
| Stay Awake through the running service on macOS (setting, module, assertion): the runner test calls the platform, not the service | no runner line; the module is unchanged and unit tested |
| A real battery, the charger pulled, Low Power Mode switched | RM-29 |
| A Mac with two GPUs | no machine within reach (D-01): unit tests and review only |

## Next Phase Readiness

06-16 can go on; it adds its tests to `macos_reads.rs`.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-23*

## Self-Check: PASSED

The two task commits are ancestors of HEAD and the five new files exist. This covers files and commits only; what has not run is listed under "Next".
