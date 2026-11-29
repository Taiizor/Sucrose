---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 61
subsystem: performance-rules
tags: [governor, processor, graphics, pdh, gpu-engine, signal-worker, graphic-group, round-d, perf-06, wapi-03]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "SignalWorker, Wants, SlowSignals (04-60), Signals.cpu_load/gpu_load and the 5/3 debounce (04-57..04-59), the data hub and its Held samplers"
provides:
  - "sucrose_sysinfo::GraphicSampler, GraphicTarget, graphic_unavailable, resolve_adapter, vendor_name: the PDH GPU Engine 3D load of one adapter and the legacy Graphic payload"
  - "ProcessorSampler::now and the crate-private PDH counter-array read (Query::array)"
  - "sucrose_platform::GpuAdapter.vendor_id from the DXGI description"
  - "SignalWorker reads the processor load and the 3D load of the selected graphics adapter once a second, only for armed rules; the tick copies them into Signals"
  - "Fleet.graphic_target and sync_graphic_adapter: the stored GraphicAdapter, else the first non-software adapter, saved and announced to the Portal"
  - "data_hub::DataSettings (the stored adapter name shared with the hub) and the Graphic group for web pages that ask for SystemGraphic"
  - "TestService::start_logging (a SUCROSE_LOG filter for an integration test), tests a_processor_rule_pauses_the_wallpaper and a_graphics_rule_samples_the_selected_adapter"
affects: [04-62, 04-63, 04-64, 04-71]
requirements-completed: []
commits: 4
plan_head_before: 551f7b857e887440dd417e63e8f51a4ccf5c81e6
plan_head_after: 9ade45b86fa617b5e1aa7c0b668c0ef211d8656f
actuals:
  tokens: 23000
  tasks: 3
  commits: 4
coverage:
  - id: D1
    description: "The 3D load of one adapter is the sum of the GPU Engine instances that end in engtype_3D and contain the adapter LUID (case-insensitive), clamped 0..100; an adapter without instances reads 0"
    requirement: PERF-06
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/graphic.rs#graphic_load_sums_the_3d_instances_of_the_adapter and the other graphic_load_* tests"
        status: pass
    human_judgment: false
  - id: D2
    description: "The adapter is the stored GraphicAdapter when the machine has it, else the first non-software adapter, which is saved once (legacy auto-fill) and announced to the Portal"
    requirement: PERF-06
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/graphic.rs#graphic_an_empty_or_unknown_stored_adapter_is_replaced_by_the_first_hardware_adapter"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/service.rs#the_graphics_adapter_is_resolved_while_the_rule_is_armed_and_an_unknown_one_is_replaced_and_saved"
        status: pass
      - kind: integration
        ref: "cargo test -p sucrose --test portal -- --ignored a_graphics_rule_samples_the_selected_adapter"
        status: pass
    human_judgment: false
  - id: D3
    description: "A processor load at ProcessorUsage pauses the wallpaper through the worker, the governor and the renderer"
    requirement: PERF-06
    verification:
      - kind: integration
        ref: "cargo test -p sucrose --test portal -- --ignored a_processor_rule_pauses_the_wallpaper"
        status: pass
    human_judgment: false
  - id: D4
    description: "A graphics load at GraphicUsage pauses the wallpaper on a real GPU workload"
    requirement: PERF-06
    verification: []
    human_judgment: true
    rationale: "The run measured 0.4 percent on the selected adapter against a limit of 1, so the rule did not fire; the trigger path is the same as the processor rule's and is proven by the governor unit tests, but a real graphics workload is checked at the final Round D checkpoint 04-71"
  - id: D5
    description: "The Graphic data group has Max, Min, Now, Name, State and Manufacturer in that order with the legacy value types, and is sampled only while a page wants it"
    requirement: WAPI-03
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/tests/payload.rs#the_graphic_group_has_the_legacy_keys_and_value_types"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/data_hub.rs#the_graphic_group_opens_the_counters_on_the_first_reading_and_lets_them_go_on_release"
        status: pass
    human_judgment: false
  - id: D6
    description: "A web wallpaper whose SucroseCompatible.json has SystemGraphic shows the values on the page"
    requirement: WAPI-03
    verification: []
    human_judgment: true
    rationale: "The page side is the generic template path of the other groups and needs a web wallpaper on the desktop; checked at the final Round D checkpoint 04-71, which marks WAPI-03"
duration: 19 min
completed: 2026-11-29
status: complete
---

# Phase 4 Plan 61: Processor and graphics rules and the Graphic group Summary

**The Processor and Graphic rules read PDH counters (`Processor(_Total)` and the `GPU Engine` 3D instances of the selected graphics adapter) on the signal worker once a second, only while armed, the adapter is the stored one or the first non-software adapter and is saved, and web wallpapers get the legacy Graphic group.**

## Performance

- **Duration:** 19 min
- **Started:** 2026-11-29T13:16:00Z
- **Completed:** 2026-11-29T13:35:00Z
- **Tasks:** 3
- **Files modified:** 14

## Evidence (Task 1 tracer, run on this machine)

`cargo test -p sucrose --test portal -- --ignored --test-threads=1 a_processor_rule_pauses_the_wallpaper a_graphics_rule_samples_the_selected_adapter --nocapture` passed (2 passed). Both ran on the built-in GIF renderer:

```
engine started engine="BuiltInGif"
INFO sucrose::service: rule active condition=Processor action=Pause monitors=["\\.\DISPLAY1", "\\.\DISPLAY9"]
INFO sucrose::service: graphics adapter chosen adapter=NVIDIA GeForce RTX 3050 Laptop GPU previous=
DEBUG sucrose::signals: graphics load sampled adapter=NVIDIA GeForce RTX 3050 Laptop GPU load=0.4173542857170105 instances=11
the graphics rule fired: false
```

The graphics rule did not fire because the GPU was at 0.4 percent against a limit of 1; the test prints that, as the plan asks. A 16 s scratch run afterwards read 0.0 to 12.3 percent every second (11 instances of the adapter's 3D engine).

PDH re-expansion of the wildcard was checked on this machine: with a probe that counted every `GPU Engine` instance, starting Notepad raised the count from 579 to 592 between two collections. The probe was removed; the Notepad it started was stopped by its PID.

## Accomplishments

- `graphic.rs` (sucrose-sysinfo): `summed_load` (3D instances of one LUID, case-insensitive, clamped), `resolve_adapter`, `vendor_name`, the legacy payload tracker and `GraphicSampler` on a wildcard PDH counter array read.
- `SignalWorker` (04-60) now also reads the processor and graphics loads: one thread, a 1 s tick, the process list every second tick; the samplers are opened on the worker thread, created only for armed rules, and the tick that opens one reports nothing (the first reading only primes the counters). A failed open is retried after 30 s.
- `sync_graphic_adapter` resolves the adapter while the Graphic rule is armed, saves a replaced choice through `SettingsHost` (log `graphics adapter chosen`) and tells the Portal with `PortalEvent::Changed`; `DataSettings` hands the stored name to the data hub.
- The data hub reads the Graphic group every 10 ticks only while a page wants it, makes a new sampler when the stored adapter changes and lets the counters go on release.
- `GpuAdapter.vendor_id` from `DXGI_ADAPTER_DESC.VendorId`; `ProcessorSampler::now`.
- docs/FEATURES.md (CPU, memory, GPU thresholds row now 🟨, system data row) and docs/ARCHITECTURE.md updated.

## Task Commits

1. **Task 1: tracer, the loads reach the governor** - `b84da16b` (test, RED: the instance filter and adapter choice stubs, 5 of 10 graphic tests failing on their assertions), `c25b9366` (feat, GREEN)
2. **Task 2: Graphic data group** - the sampler, payload and hub code landed in `c25b9366` because the service needs the hub's new `DataSettings` argument to compile; `d92df3be` (test) adds the payload tests
3. **Task 3: FEATURES** - `9ade45b8` (docs, with ARCHITECTURE)

## Files Created/Modified

- `crates/sucrose-sysinfo/src/graphic.rs`, `lib.rs`, `processor.rs` (pub(crate) pdh layer, `array`, `now`), `tests/payload.rs`
- `crates/sucrose-platform/src/lib.rs`, `os_windows/gpu.rs` (vendor_id), `xtask/src/measure.rs` (test literals)
- `apps/sucrose/src/signals.rs`, `service.rs`, `data_hub.rs`
- `apps/sucrose/tests/portal.rs`, `tests/common/mod.rs` (`start_logging`)
- `docs/FEATURES.md`, `docs/ARCHITECTURE.md`

## Decisions Made

- The worker publishes loads as `Option<f32>` through atomics (all ones means unread); an unread load is "unknown" to the governor, neither a trigger nor a recovery.
- The tick that opens a PDH sampler reports no load, so a primed counter's initial 0 is never taken for a reading.
- The service resolves the adapter in one function that runs after every loop event but reads the adapter list only when the stored name or the armed state changes.
- The data hub resolves its adapter itself from the stored name (without saving): the auto-save belongs to the Graphic rule, the hub only measures.

## Deviations from Plan

**1. [Rule 3 - Blocking] Hub wiring committed with Task 1**
- **Found during:** Task 1
- **Issue:** `service.rs` must pass `DataSettings` to `system_sampling_with_thumbnails`, and the stored-adapter plumbing is shared by the worker and the hub, so Task 2's hub code could not be committed separately from Task 1.
- **Fix:** the hub code and its unit test are in the Task 1 GREEN commit; Task 2's own commit holds the payload tests.
- **Files modified:** `apps/sucrose/src/data_hub.rs`
- **Commit:** `c25b9366`

**2. [Rule 3 - Blocking] A log filter for one integration test**
- **Found during:** Task 1
- **Issue:** `graphics load sampled` is a debug line (as the plan says) and the test service logs at info; the test helper had no way to set `SUCROSE_LOG`.
- **Fix:** `TestService::start_logging` sets the filter for the service it starts (kept for `restart`).
- **Files modified:** `apps/sucrose/tests/common/mod.rs`
- **Commit:** `c25b9366`

**Total deviations:** 2 auto-fixed (both blocking). **Impact:** none on behavior; the Task 2 RED step was not a separate commit (its pure logic is covered by the Task 1 RED commit).

## Issues Encountered

- `cargo fmt` through the Windows wrapper rewrites CRLF working copies to LF; CRLF was restored before each commit (`git ls-files --eol` checked). `docs/ARCHITECTURE.md` was written as LF once by mistake and restored to CRLF (the index form is unchanged).

## Verification

- `cargo test -p sucrose-sysinfo graphic` 10 passed; `cargo test -p xtask measure` 59 passed; `cargo test -p sucrose-sysinfo --test payload` 11 passed; `cargo test -p sucrose --bin sucrose` 605 passed, 2 ignored; `cargo clippy ... -D warnings` clean.
- `cargo xtask ci` exit 0 (fmt, clippy, test).
- Acceptance: `grep -c 'Graphic' crates/sucrose-sysinfo/src/lib.rs` is 1; `grep -c 'graphics adapter' docs/FEATURES.md` is 2; the payload test asserts key order and value types.
- No `sucrose.exe` or `sucrose-portal.exe` is left running (`tasklist.exe`).

## Known Stubs

None.

## Threat Flags

None. The counter paths are fixed strings and the instances are filtered by the LUID the OS reports (T-04-134); the stored adapter text is only compared with enumerated names.

## Next Phase Readiness

- Network, Storage and Battery groups and the remaining rules continue in 04-62 onward; 04-71 proves PERF-06 and WAPI-03 on a real graphics workload and a real web page with `SystemGraphic`.

## Self-Check: PASSED

- `crates/sucrose-sysinfo/src/graphic.rs` exists; commits `b84da16b`, `c25b9366`, `d92df3be`, `9ade45b8` are in the history.
