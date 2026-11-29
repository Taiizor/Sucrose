---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 63
subsystem: performance-rules
tags: [network, ping, icmp, pdh, throughput, governor, signal-worker, network-group, storage-units, adapters, round-d, perf-07, wapi-03]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "NetworkSample and the network predicates of the governor (04-57), SignalWorker, Wants and SlowSignals (04-60, 04-61, 04-62), the pdh layer, DataSettings and the data hub, the Graphic adapter auto-fill pattern (04-61), the adapter settings and their validation (04-58)"
provides:
  - "sucrose_sysinfo::network: HOSTS and host_address (the eight legacy hosts, exact match), Pinger (own thread, one echo at a time, newest completed PingReading, TCP connect fallback after a timed out ICMP echo), ThroughputSampler (PDH Bytes Sent/sec and Bytes Received/sec), adapters() (PdhEnumObjectItemsW looked up by counter index, so a localized Windows works), resolve_network_adapter, network_snapshot and network_unavailable (the 16 keys of GetNetworkInfo)"
  - "sucrose_sysinfo::storage_units: the Skylark StorageStruct, auto (AutoConvert, Palila base 1024), convert and the legacy two-decimal number text"
  - "SignalWorker samples the ping and the throughput once a second only while the Network rule is armed, pings only while PingValue is above 0, and logs network sampled (debug) ping=, up=, down="
  - "The Network rule logs the sub-check that acted as kind (Ping, Upload or Download) in rule active; the sub-check that acted is the one that recovers"
  - "The service resolves the network adapter (stored or first listed, saved once, logged as network adapter chosen) and the data hub reads the Network group with its own pinger and counters while a page wants it"
  - "PortalRequest::GetAdapters and PortalEvent::Adapters (appended), answered by the service with the graphics and network lists and the effective selections; the Portal keeps them in PortalApp.adapters for 04-69"
affects: [04-64, 04-69, 04-71]
requirements-completed: []
commits: 5
plan_head_before: db81b4db94492067582da033c92598ab137887be
plan_head_after: 7f5172f694a7cc71e40478c21737ad29da9300ef
actuals:
  tokens: 38600
  tasks: 3
  commits: 5
coverage:
  - id: D1
    description: "The network rule checks ping, then upload, then download, only the sub-checks whose threshold is above 0 count, a value equal to its threshold triggers, and the sub-check that acted is the one that recovers (the legacy ping-first-at-0 bug is gone)"
    requirement: PERF-07
    verification:
      - kind: unit
        ref: "apps/sucrose/src/governor.rs#a_network_sub_check_counts_only_when_its_threshold_is_above_zero, #a_network_sub_check_at_exactly_its_threshold_triggers_and_one_below_does_not, #the_network_triggering_sub_check_is_remembered_and_only_it_recovers"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#a_ping_threshold_pauses_the_wallpaper, #an_upload_threshold_pauses_the_wallpaper, #a_download_threshold_pauses_the_wallpaper"
        status: pass
    human_judgment: true
    rationale: "Each sub-check paused a real wallpaper on this machine with the other two thresholds at 0; the recovery of each, a lost ping on a PC with a flaky link and the maintainer's own adapter choice are checked at the final Round D checkpoint 04-71, which marks PERF-07"
  - id: D2
    description: "Sizes convert with base 1024 in floating point, so 99999999 Yottabyte neither overflows nor wraps"
    requirement: PERF-07
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/storage_units.rs#the_largest_stored_size_neither_overflows_nor_wraps and apps/sucrose/src/governor.rs storage_bytes tests"
        status: pass
    human_judgment: false
  - id: D3
    description: "The ping runs on its own thread, one at a time; a slow or lost ping never blocks a reader, the service loop, the data hub or another sample, and a poll reads the newest completed sample"
    requirement: PERF-07
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/network.rs#the_pinger_never_runs_two_pings_at_once, #a_slow_ping_never_blocks_a_reader_and_the_reading_is_the_newest_completed_one"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/signals.rs#the_network_sample_is_published_and_stays_unknown_while_the_counters_are_primed"
        status: pass
    human_judgment: false
  - id: D4
    description: "No ping, DNS or other network traffic is sent unless the Network rule is armed or a running page asks for the Network data"
    requirement: PERF-07
    verification:
      - kind: unit
        ref: "apps/sucrose/src/service.rs#the_signal_worker_reads_the_network_only_while_its_rule_is_armed_and_an_adapter_is_resolved, #the_network_adapter_is_resolved_while_the_rule_is_armed_and_an_unknown_one_is_replaced_and_saved and apps/sucrose/src/data_hub.rs#the_network_group_has_the_legacy_keys_and_its_counters_and_pinger_go_with_the_group"
        status: pass
    human_judgment: true
    rationale: "Proven in the service with fixed inputs; that no packet leaves the machine while nothing asks (the prohibition of this plan) is a judgment about the whole run and is looked at in the 04-71 measurement"
  - id: D5
    description: "The Network group has the 16 keys of GetNetworkInfo in order with the legacy value types: Skylark StorageStruct objects, the Skylark ping struct, two-decimal format texts, PingAddress as '<ip> (<host>)', empty objects before data"
    requirement: WAPI-03
    verification:
      - kind: integration
        ref: "crates/sucrose-sysinfo/tests/payload.rs#the_network_default_has_the_legacy_keys_and_values, #a_network_reading_fills_every_key_the_way_the_legacy_task_does, #an_adapter_the_machine_does_not_list_gives_state_false_and_its_stored_name, #before_the_first_ping_and_offline_the_ping_keys_stay_at_their_defaults"
        status: pass
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/storage_units.rs (9 tests worked out from the Skylark sources)"
        status: pass
    human_judgment: false
  - id: D6
    description: "A web theme with SystemNetwork receives the group once a second"
    requirement: WAPI-03
    verification:
      - kind: unit
        ref: "apps/sucrose/src/data_hub.rs#the_network_group_has_the_legacy_keys_and_its_counters_and_pinger_go_with_the_group"
        status: pass
    human_judgment: true
    rationale: "The hub reads the group at the legacy rate and the page side is the generic template path of the other groups; a web wallpaper with SystemNetwork on the desktop is looked at at the final Round D checkpoint 04-71, which marks WAPI-03"
  - id: D7
    description: "The Portal can ask for the graphics and network adapter lists; the selected network adapter is the stored one when present, else the first, which is then saved"
    requirement: WAPI-03
    verification:
      - kind: unit
        ref: "apps/sucrose/src/service.rs#the_adapter_lists_leave_out_the_software_renderer_and_save_an_auto_filled_selection"
        status: pass
      - kind: unit
        ref: "crates/sucrose-ipc/src/portal.rs#the_adapter_lists_survive_the_wire_and_fit_one_frame and the wire index tests"
        status: pass
    human_judgment: false
duration: 30 min
completed: 2026-11-29
status: complete
---

# Phase 4 Plan 63: The network rule and the Network data group Summary

**Native ICMP ping (with the TCP fallback), PDH throughput and the first-listed adapter auto-fill drive the network rule, each of ping, upload and download works on its own, and the Network group, the Skylark storage units and the adapter lists reach web wallpapers and the Portal**

## Performance

- **Duration:** 30 min
- **Started:** 2026-11-29T14:06:20Z
- **Completed:** 2026-11-29T14:37:00Z
- **Tasks:** 3
- **Files modified:** 13 (2 new: `network.rs`, `storage_units.rs`)

## Accomplishments

- The pinger (`Pinger`) resolves the first IPv4 address of the `PingType` host once per change, sends one `IcmpSendEcho` (1000 ms, do-not-fragment, 32-byte payload as Skylark) at a time on its own thread a second apart, retries a timed out echo as a TCP connect to port 80, and keeps the newest completed reading; dropping it never waits for the echo in progress. `Online` is any of the eight hosts resolving.
- The signal worker publishes a `NetworkSample` once a second while the Network rule is armed; a host that does not answer is an unknown ping (None), never 0, and the ping thread exists only when `PingValue` is above 0.
- The service resolves the network adapter like the graphics one (stored when listed, else first, saved once and sent to the Portal as `Changed`), the data hub reads the Network group with its own pinger and counters and releases both with the last page that wants it, and `GetAdapters` answers the lists for the Performance page.
- The three threshold tests each paused a real built-in GIF wallpaper on both monitors with the other two thresholds at 0.

## Rule active lines (one per kind, scratch runs of 2026-11-29, adapter chosen by the test as the busiest one)

```
rule active condition=Network action=Pause kind="Ping" monitors=["\\\\.\\DISPLAY1", "\\\\.\\DISPLAY9"]
network sampled ping=Some(18) up=0.0 down=0.0

rule active condition=Network action=Pause kind="Upload" monitors=[...]
network sampled ping=None up=1096809.625 down=1414100.875

rule active condition=Network action=Pause kind="Download" monitors=[...]
network sampled ping=None up=110033.765625 down=1333761.875
```

Each run printed `engine started engine="BuiltInGif"` on both slots first. The ping run took about 6 s from the engine start to `rule active`, the upload and download runs about 5 s.

## Task Commits

1. **Task 1: thresholds pause the wallpaper (tracer)** - `e9c410ee` (test, RED: 11 of 12 tests failed on assertions), `bb2d399e` (feat)
2. **Task 2: storage units and the Network data group** - `f9274cb0` (test, RED: 9 storage and 2+ payload tests failed on assertions), `7f3c36dc` (feat)
3. **Task 3: adapter lists over IPC and FEATURES** - `7f5172f6` (feat)

**Plan metadata:** the docs commit that follows this summary.

## Files Created/Modified

- `crates/sucrose-sysinfo/src/network.rs` (new) - hosts, PingSend, Pinger, the Windows ICMP/DNS/TCP backend, adapters(), ThroughputSampler, the Network payload
- `crates/sucrose-sysinfo/src/storage_units.rs` (new) - the Skylark storage size conversion and number text
- `crates/sucrose-sysinfo/src/lib.rs`, `Cargo.toml` - exports, feature Win32_NetworkManagement_IpHelper
- `crates/sucrose-sysinfo/tests/payload.rs` - Network payload tests
- `apps/sucrose/src/signals.rs` - NetworkTarget, the network source of the worker, RealNetwork
- `apps/sucrose/src/service.rs` - sync_network_adapter, network_target, adapters_events, GetAdapters, the kind in rule active
- `apps/sucrose/src/governor.rs` - network_kind accessor, the exact-threshold test
- `apps/sucrose/src/data_hub.rs` - the Network group, DataSettings.set_network
- `apps/sucrose/tests/portal.rs` - Traffic helper and the three ignored threshold tests
- `crates/sucrose-ipc/src/portal.rs`, `apps/sucrose-portal/src/app.rs` - GetAdapters, Adapters, MAX_ADAPTERS, AdapterLists
- `docs/FEATURES.md` - the Network threshold row and the system data row

## Decisions Made

- The pinger is dropped without joining its thread (the echo in progress ends by itself within about two seconds), so a rule change or the service stopping never waits for the network.
- The interface list is looked up by counter index 510 (`PdhLookupPerfNameByIndexW`) because `PdhEnumObjectItemsW` wants the localized object name; this machine's Windows is Turkish and the English name failed with PDH_CSTATUS_NO_OBJECT.
- A Network rule whose machine lists no adapter keeps a worker with an empty adapter, so the ping check still works and upload and download read 0.
- Number texts use the invariant culture (point and comma); the C# text followed the Windows culture.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The plan's example "TypeText KB" contradicts the Skylark source**
- **Found during:** Task 2 (read_first of StorageExtension.AutoDetect)
- **Issue:** the behavior line said `auto(1536.0)` has TypeText "KB", but the source sets `TypeText = $"{Active}"` (Kilobyte) and `ShortText` (KB) separately, and the format text is `Numeral(...) + " " + TypeText`.
- **Fix:** followed the source: TypeText "Kilobyte", ShortText "KB", format text "1.50 Kilobyte". The numbers (Value 1.5, Type 2, Short 2, Long 2, More false) match the plan.
- **Files modified:** crates/sucrose-sysinfo/src/storage_units.rs and its tests
- **Commit:** f9274cb0, 7f3c36dc

**2. [Rule 3 - Blocking] PdhEnumObjectItemsW fails on a localized Windows**
- **Found during:** Task 1 (unit test on this machine)
- **Issue:** the English object name "Network Interface" gave PDH status 0xC0000BB8.
- **Fix:** look the object name up by index first (see Decisions).
- **Files modified:** crates/sucrose-sysinfo/src/network.rs
- **Commit:** bb2d399e

**3. [Rule 2 - Missing critical] Counter path from an adapter name**
- **Found during:** Task 1
- **Issue:** the adapter name goes into a PDH counter path; text with a path separator, parenthesis or wildcard could address another counter (T-04-139).
- **Fix:** `ThroughputSampler::new` refuses a name with those characters or control characters (an enumerated instance never has them); the service only passes names that were enumerated.
- **Files modified:** crates/sucrose-sysinfo/src/network.rs
- **Commit:** bb2d399e

**4. [Rule 3 - Blocking] Small additions outside the plan's file list**
- `apps/sucrose/src/governor.rs` got the `network_kind` accessor (the plan asks the log to carry the remembered sub-check, which is private) and one boundary test; `crates/sucrose-sysinfo/Cargo.toml` got only the IpHelper feature (no WinSock feature: DNS and the TCP connect use `std::net`).
- **Commit:** bb2d399e

---

**Total deviations:** 4 (1 bug in the plan text, 2 blocking, 1 missing critical)
**Impact on plan:** none on scope; all needed for correctness on this machine.

## Issues Encountered

- The tests' adapter: this PC lists "Realtek Gaming 2.5GbE Family Controller" first and "Intel[R] Wi-Fi 6 AX201 160MHz" second, and the traffic goes through the Wi-Fi one. The legacy auto-fill (first listed) would therefore measure the Realtek adapter, which carries nothing here. The upload and download tests choose the busiest adapter first (a helper measures each adapter while the test makes traffic), the ping test needs no adapter. Maintainers who leave `NetworkAdapter` empty get the first listed one, as in the C# app; for the final checkpoint the adapter has to be set to the Wi-Fi one. Flagged for 04-69 (the adapter list on the Performance page) and 04-71.
- The end-to-end page check (a web theme with SystemNetwork on the desktop) was not run here: it needs the Compatible template path and is part of 04-71.

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- The Performance page (04-69) can use `PortalApp.adapters` after sending `PortalRequest::GetAdapters`.
- PERF-07 and WAPI-03 stay unmarked; the final Round D checkpoint 04-71 marks them (the Storage group is still missing for WAPI-03).

## Self-Check: PASSED

- Files: network.rs, storage_units.rs, 04-63 commits (e9c410ee, bb2d399e, f9274cb0, 7f3c36dc, 7f5172f6) exist on the branch.
- `cargo xtask ci` (fmt, clippy -D warnings, tests of the workspace) passed; the three ignored threshold tests passed with `--test-threads=1`.
- Acceptance: `grep -c Network crates/sucrose-sysinfo/src/lib.rs` is 2, `grep -c 'struct StorageStruct' storage_units.rs` is 1, `grep -c GetAdapters crates/sucrose-ipc/src/portal.rs` is at least 1, FEATURES is w/crlf.
