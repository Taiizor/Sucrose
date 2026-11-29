---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 64
subsystem: system-data
tags: [storage, win32-logicaldisk, pdh, data-hub, ipc-frame, web-data, cef, webview2, round-d, wapi-03]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "the pdh layer and wmi access of sucrose-sysinfo, storage_units (04-63), the data hub and DataSettings, the Graphic, Network and Battery groups (04-61..04-63), the developer port of both web engines"
provides:
  - "sucrose_sysinfo::storage: DriveRow, DiskThroughput, StorageReadings, storage_snapshot, storage_unavailable and StorageSampler (PDH LogicalDisk and PhysicalDisk read and write counters once a second, Win32_LogicalDisk through WMI at most every 10 s)"
  - "The data hub reads the Storage group while a page wants it and releases the counters and the cached drive list with the last such page"
  - "deliver_data sends a batch above one IPC frame as one ToRenderer::Data per group in group order and drops (with one warning) a single group above MAX_FRAME; sucrose_ipc::frame::encoded_len measures a message the way write_frame sends it"
  - "Fixture apps/sucrose/tests/fixtures/web-themes/system-data and the ignored tests system_data_reaches_a_web_theme_on_cef and system_data_reaches_a_web_theme_on_webview2"
affects: [04-71]
requirements-completed: []
commits: 4
plan_head_before: 623a778d90244ad006888cf5573313be16facdb6
plan_head_after: 9c60cdf4f53f73592ac964f2c979668e5aa9bd9c
actuals:
  tokens: 19300
  tasks: 3
  commits: 4
tech-stack:
  added: []
  patterns: ["a page-driven sampler held in Held<T> and released with its group", "per-group splitting of an oversized IPC batch"]
key-files:
  created:
    - crates/sucrose-sysinfo/src/storage.rs
    - apps/sucrose/tests/fixtures/web-themes/system-data/SucroseInfo.json
    - apps/sucrose/tests/fixtures/web-themes/system-data/SucroseCompatible.json
    - apps/sucrose/tests/fixtures/web-themes/system-data/index.html
  modified:
    - crates/sucrose-sysinfo/src/lib.rs
    - crates/sucrose-sysinfo/tests/payload.rs
    - crates/sucrose-ipc/src/frame.rs
    - apps/sucrose/src/data_hub.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/portal.rs
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "Read is the bytes read and Write the bytes written; the C# code stored the write rate under Read and the read rate under Write (tuple order slip between Extension/Storage.cs GetValues and its caller). Recorded in FEATURES as a behavior change; flip the two counters in StorageSampler::read if parity with the slip is wanted"
  - "The system-data run reads window.__data through the developer port with a Bun probe the test writes into its scratch folder, instead of waiting for page call log lines: data pushes are not logged per call, only the one data wanted line is"
requirements: [WAPI-03]
duration: 17 min
completed: 2026-11-29
status: complete
coverage:
  - id: D1
    description: "A web theme with SystemStorage receives State, Drivers (one per Win32_LogicalDisk with the 21 legacy keys and the size units, refreshed every 10 s), LogicalDrivers and PhysicalDrivers (read and write bytes per second every second, _Total included)"
    requirement: WAPI-03
    verification:
      - kind: integration
        ref: "crates/sucrose-sysinfo/tests/payload.rs#a_drive_has_the_21_legacy_keys_in_the_declaration_order_of_the_sensor, #used_space_is_size_minus_free_space_and_the_sizes_come_with_their_unit_objects, #a_disk_instance_has_the_seven_legacy_keys_with_the_rates_in_their_units, #the_storage_group_of_this_machine_has_the_legacy_keys_and_value_types"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/data_hub.rs#the_storage_group_has_the_legacy_keys_and_its_counters_go_with_the_group"
        status: pass
    human_judgment: true
    rationale: "Keys, order and kinds are proven against the C# sources; that a real theme (a Simple System style one) shows the figures it expects, and the Read/Write correction, are looked at at the final Round D checkpoint 04-71, which marks WAPI-03"
  - id: D2
    description: "On CEF and on WebView2 a page of the system-data fixture holds the Graphic, Network, Storage and Battery groups with State true"
    requirement: WAPI-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/portal.rs#system_data_reaches_a_web_theme_on_cef, #system_data_reaches_a_web_theme_on_webview2"
        status: pass
    human_judgment: false
  - id: D3
    description: "A data batch larger than one IPC frame is sent as one message per group, and a single group above the frame limit is dropped with a log line and the connection stays"
    requirement: WAPI-03
    verification:
      - kind: unit
        ref: "apps/sucrose/src/service.rs#deliver_data_splitting_keeps_a_batch_that_fits_one_frame_whole, #deliver_data_splitting_sends_a_batch_above_one_frame_as_one_message_per_group_in_order, #deliver_data_splitting_drops_a_single_group_above_one_frame_and_keeps_the_others, #deliver_data_with_an_oversized_group_leaves_the_connection_working"
        status: pass
    human_judgment: false
---

# Phase 4 Plan 64: The Storage group and the Round D data proof Summary

**Storage data group (Win32_LogicalDisk drives plus PDH disk throughput) in the legacy shape, per-group splitting of oversized IPC data batches, and a system-data fixture proving Graphic, Network, Storage and Battery reach pages on both CEF and WebView2**

## Performance

- **Duration:** 17 min
- **Started:** 2026-11-29T14:45:42Z
- **Completed:** 2026-11-29T15:02:30Z
- **Tasks:** 3
- **Files modified:** 12 (4 created)

## Accomplishments

- `StorageSampler` opens the four PDH wildcard counters (`LogicalDisk(*)` and `PhysicalDisk(*)`, read and write bytes per second) when the first page asks, pairs read and write by instance name and keeps the last good `Win32_LogicalDisk` list for 10 s; `storage_snapshot` writes the legacy `GetStorageInfo` object: `State`, `Drivers` (21 keys in the declaration order of `StorageSensor`, `UsedSpace` as size minus free space, Skylark size objects and two-decimal texts), `LogicalDrivers` and `PhysicalDrivers` (7 keys per instance, `_Total` included). The counters and the cached list go with the last page that wants Storage.
- `deliver_data` measures the batch with `frame::encoded_len`; one frame when it fits, else one `ToRenderer::Data` per group in group order, and a single group above 64 KiB is dropped with one warning per group instead of making the writer stop and ending the connection (T-04-141).
- The `system-data` fixture (a Web theme without properties, `Sucrose('<key>', {0});` for the four groups, each kept in `window.__data`) and two ignored tests play it on CEF and on WebView2 and read `window.__data` through each renderer's developer port.

Quoted from the runs of 2026-11-29 (two monitors, one renderer each; ports are `DeveloperPort` plus the slot):

| Engine | Port | SystemGraphic | SystemNetwork | SystemStorage | SystemBattery |
|---|---|---|---|---|---|
| CEF | 9340 | State true | State true | State true, 6 drives, 8 logical, 4 physical | State true |
| CEF | 9341 | State true | State true | State true, 6 drives, 8 logical, 4 physical | State true |
| WebView2 | 9350 | State true | State true | State true, 6 drives, 8 logical, 4 physical | State true |
| WebView2 | 9351 | State true | State true | State true, 6 drives, 8 logical, 4 physical | State true |

Both runs printed `engine started engine="Cef"` and `engine started engine="WebView2"` on both slots. The Battery State true matches this machine's own power reading (the test compares them).

## Task Commits

1. **Task 1: The Storage group** - `6de9b76d` (test, RED), `de0c06f6` (feat, GREEN)
2. **Task 2: Oversized batches and the system-data fixture** - `883f4016` (feat)
3. **Task 3: The four groups reach the page on CEF and on WebView2; FEATURES** - `9c60cdf4` (feat)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE and ROADMAP.

## Files Created/Modified

- `crates/sucrose-sysinfo/src/storage.rs` - the Storage payload, the WMI drive read and the PDH sampler
- `crates/sucrose-sysinfo/src/lib.rs`, `tests/payload.rs` - exports and the payload tests (shape, units, the machine's own reading)
- `crates/sucrose-ipc/src/frame.rs` - `encoded_len`
- `apps/sucrose/src/data_hub.rs` - the Storage group of the sampler and its release
- `apps/sucrose/src/service.rs` - `split_data` and `deliver_data`
- `apps/sucrose/tests/fixtures/web-themes/system-data/*` - the fixture
- `apps/sucrose/tests/portal.rs` - the two ignored engine tests and their Bun probe
- `docs/FEATURES.md`, `docs/ARCHITECTURE.md` - the Storage row text, the sysinfo providers

## Decisions Made

- **Read and Write are the right way round.** In the C# code `GetValues` returns `(Instance, Write.NextValue(), Read.NextValue())` and its caller deconstructs `(Instance, Read, Write)`, so the legacy payload carries the write rate under `Read` and the read rate under `Write`. The plan says read and write bytes per second, so Sucrose sends them correctly and FEATURES records it as a behavior change. A theme written around the slip would show them swapped; flagged for the maintainer at 04-71.
- **The page is read through CDP, not through log lines.** The plan expected `page call` log lines for the four keys, but the engines log only the property and non-data calls and one `data wanted groups=[...]` line, so the tests assert that line and read `window.__data` through the developer port, as the plan also describes. The Bun probe is written into the scratch folder by the test; nothing is added to the repository.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The data hub's "no provider yet" assertion and wildcard arm**
- **Found during:** Task 1
- **Issue:** `the_system_sampler_gives_the_date_and_nothing_for_groups_without_a_provider` asserted that Storage has no provider, and the sampler's `_ => None` arm became unreachable once every group had one.
- **Fix:** The arm was removed and the test now asserts the non-Windows case only (`None` for Storage), renamed accordingly.
- **Files modified:** apps/sucrose/src/data_hub.rs
- **Committed in:** de0c06f6

**2. [Rule 3 - Blocking] A frame size measure in sucrose-ipc**
- **Found during:** Task 2
- **Issue:** the service could not tell whether a batch fits a frame without the postcard encoder, which the app does not depend on.
- **Fix:** `sucrose_ipc::frame::encoded_len` (with a test that it equals what `write_frame` sends).
- **Files modified:** crates/sucrose-ipc/src/frame.rs (not in the plan's file list)
- **Committed in:** 883f4016

---

**Total deviations:** 2 auto-fixed (1 bug, 1 blocking). In addition, Task 2's split was written before its tests (the tests passed at first run), so Task 2 has no RED commit; Task 1 has one.
**Impact on plan:** none on scope; the file list gained `crates/sucrose-ipc/src/frame.rs`.

## Issues Encountered

None. The first run of the CEF test asserted `page call` lines that the engines do not log for data pushes; the assertion was changed to the `data wanted` line (see Decisions).

## Threat Flags

None. The only new surface is the Storage payload (drive names, labels and serial numbers to a page that names `SystemStorage`), which T-04-140 already accepts, and the per-group split that T-04-141 asked for.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

All four Round D data groups reach a page on both web engines; WAPI-03 is marked by the final checkpoint 04-71 (the requirement list of this plan stays out of `requirements-completed`). No stub or placeholder was left in the shipped code.

## Self-Check: PASSED

Files (storage.rs and the three fixture files) exist; commits 6de9b76d, de0c06f6, 883f4016 and 9c60cdf4 are on the branch. `cargo xtask ci` (fmt, clippy -D warnings, tests) passed; both ignored engine tests passed together with `--test-threads=1`; no sucrose.exe process was left running.

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-29*
