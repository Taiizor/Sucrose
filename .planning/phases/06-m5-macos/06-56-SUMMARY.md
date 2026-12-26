---
phase: 06-m5-macos
plan: 56
subsystem: infra
tags: [macos, iokit, getfsstat, nsurl, gpu, storage, battery, smbios, system-data]

requires:
  - phase: 06-m5-macos (06-55)
    provides: sucrose-sysinfo macOS dependencies (objc2-io-kit, objc2-foundation, libc, mach2), mac_sysctl, the Round D service test step
  - phase: 06-m5-macos (06-54)
    provides: the verdict keys d_gpu, d_volumes, d_disks, d_firmware and the probe artifacts of run 51989344290
provides:
  - "macOS Graphic group and Graphic rule load from IOAccelerator PerformanceStatistics"
  - "macOS Storage group: volumes by getfsstat (MNT_NOWAIT), disk rates by IOBlockStorageDriver"
  - "macOS Battery, Bios and Motherboard groups with the legacy keys"
  - "mac_registry: owned IOKit entries, typed property reads"
affects: [06-57, 06-58, 06-75]

actuals:
  tokens: 36865
  tasks: 3
  commits: 6

tech-stack:
  added: []
  patterns:
    - "Every IOKit object is held in mac_registry::Entry and released once by Drop"
    - "The pure part of a macOS reader is gated cfg(any(target_os = \"macos\", test)) and tested on Windows"
    - "A value that holds a serial number derives no Debug"

key-files:
  created:
    - crates/sucrose-sysinfo/src/mac_registry.rs
    - crates/sucrose-sysinfo/tests/macos_system.rs
  modified:
    - crates/sucrose-sysinfo/src/graphic.rs
    - crates/sucrose-sysinfo/src/storage.rs
    - crates/sucrose-sysinfo/src/power.rs
    - crates/sucrose-sysinfo/src/power/mac.rs
    - crates/sucrose-sysinfo/src/wmi_info.rs
    - crates/sucrose-sysinfo/src/lib.rs
    - crates/sucrose-sysinfo/tests/payload.rs
    - apps/sucrose/src/data_hub.rs
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose/tests/portal.rs
    - .github/workflows/rust.yml
    - docs/FEATURES.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md

key-decisions:
  - "The GPU load on macOS is the whole device's utilization a driver reports; without one of the three key names there is no load, never a 0"
  - "A battery whose health IOKit does not tell has an empty Status, not Degraded (D-002)"
  - "Bios ReleaseDate is empty on Apple silicon: the plan names no source for it there"

patterns-established:
  - "A matrix flag from the probe (gpu_load) excuses a missing reading; without the flag only a reading passes"

requirements-completed: []

coverage:
  - id: D1
    description: "The Graphic group and the Graphic rule read the chosen GPU's load on a Mac, or say that there is none"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/graphic.rs#the_registry_id_is_read_from_the_luid_text, #the_utilization_is_taken_from_the_first_key_a_driver_has, #an_apple_gpu_names_its_maker"
        status: pass
      - kind: unit
        ref: "crates/sucrose-sysinfo/tests/macos_system.rs#the_graphics_load_of_this_mac_is_read_or_said_to_be_missing"
        status: unknown
      - kind: e2e
        ref: "apps/sucrose/tests/portal.rs#a_graphics_rule_samples_the_selected_adapter (rust.yml, macOS service tests on system data)"
        status: unknown
    human_judgment: true
    rationale: "Runs first at push 2 (06-58); no hosted image reports a GPU load, so the load itself needs a real Mac (06-REAL-MAC RM-105)"
  - id: D2
    description: "The Storage group lists the Mac's volumes and disk rates without opening a volume"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/storage.rs#a_mounted_volume_becomes_a_drive_row, #disk_counters_give_rates_and_a_total"
        status: pass
      - kind: unit
        ref: "crates/sucrose-sysinfo/tests/macos_system.rs#the_volumes_of_this_mac_are_listed_without_opening_one; apps/sucrose/src/data_hub.rs#the_system_sampler_gives_the_date_and_leaves_out_what_this_os_cannot_read on macOS"
        status: unknown
    human_judgment: true
    rationale: "The macOS reader runs first at push 2 (06-58); a real USB stick and network share need a real Mac"
  - id: D3
    description: "The Battery, Bios and Motherboard groups flow on a Mac with the legacy keys, and no log gets the serial number"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo: the_flags_of_a_mac_battery_follow_the_windows_limits, the_time_left_counts_only_on_battery, the_battery_row_keeps_unknown_what_macos_does_not_tell, apple_silicon_and_intel_firmware_fill_the_same_fields"
        status: pass
      - kind: unit
        ref: "crates/sucrose-sysinfo/tests/macos_system.rs#the_firmware_and_board_of_this_mac_are_read and the three tests of tests/payload.rs on macOS"
        status: unknown
    human_judgment: true
    rationale: "The macOS readers run first at push 2 (06-58); no hosted Mac has a battery"

duration: 31 min
completed: 2026-12-26
status: complete
---

# Phase 06 Plan 56: Graphics load, storage, battery, firmware and board of a Mac Summary

**sucrose-sysinfo reads the GPU load, the volumes and disk rates, the battery, the firmware and the board of a Mac through IOKit, getfsstat and Foundation, and the Graphic rule test is switched on for macOS; no macOS code of it has run on a Mac yet.**

## Performance

- **Duration:** about 31 min
- **Started:** 2026-12-26T20:02Z
- **Completed:** 2026-12-26T20:33Z
- **Tasks:** 3 of 3
- **Files modified:** 15

## Accomplishments

- Graphic group and rule: the load from `PerformanceStatistics` of the adapter's `IOAccelerator`, matched by the Metal registry id.
- Storage group: the volumes the Finder shows from `getfsstat` with `MNT_NOWAIT`, more figures only for local ones, and rates per disk with `_Total`.
- Battery (22 keys), Bios and Motherboard with the legacy keys and order.
- The Graphic rule test runs on the macOS legs with `gpu_load: none`.

## Task Commits

1. **Task 1: graphics load** (tracer, TDD) - `8ba182904` (test), `e53fea9cb` (feat)
2. **Task 2: volumes and disks** (TDD) - `3efb9402e` (test), `4d1223cda` (feat)
3. **Task 3: battery, firmware and board** (TDD) - `5bef6125e` (test), `f854ef9b8` (feat)

Each test commit holds the tests and stand-ins that report nothing; the pure tests failed on their assertions before the code (3, 2 and 5 tests). The macOS-only tests could not be seen failing: they run on no machine here.

The tracer gate (interactive, `end-of-phase`, automated verify only) took the passing verify of Task 1 on the content that was committed and did not run it a second time.

## What was run

- Windows: the three test and clippy commands of the plan's tasks as written (`cargo test -p sucrose-sysinfo`: 116 unit tests passed, 1 ignored, `tests/payload.rs` 22 passed; `cargo test -p sucrose data_hub`: 34 passed), their python checks, `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings`.
- Linux container, rustc 1.100.1: the plan's command (workspace clippy and sucrose-sysinfo for both Apple targets) after Tasks 1, 2 and 3, and clippy of apps/sucrose (all targets) for both Apple targets with the stand-in C compiler.
- Read only, not run: the step of rust.yml, every test of apps/sucrose that starts the service, anything on a Mac.
- Not run: the workspace test suite (the orchestrator's gate).

## Decisions Made

No entry in docs/DECISIONS.md. The key names of the load were checked in the sources of Stats (`Modules/GPU/reader.swift`: "Device Utilization %", "GPU Activity(%)"), fastfetch (`detection/gpu/gpu_apple.c`: "Device Utilization %") and sysinfo (`unix/apple/gpu.rs`: "Device Utilization %", "Device Utilization"), opened on 2026-12-26.

## Deviations from Plan

**1. [Rule 2 - Correctness] `health_good` is `Option<bool>`**
- The plan says "OK" with good health and "Degraded" else. A power source without the key would have read "Degraded", a claim macOS did not make. `None` gives an empty `Status`; "Fair" and "Poor" give "Degraded". Commit `f854ef9b8`.

**2. [Orchestrator note] A clause in 06-REAL-MAC.md RM-105**
- It now says that no hosted image reports a GPU load, so that row alone proves it. No row added or removed; 06-58 writes the rows for GPU, battery and volumes as the plan says. Commit `e53fea9cb`.

**3. The macOS volume test asks more than the behaviour list**
- Beside the size of `/` and the hidden VM volume it asserts that `/` has a name, a UUID and a name length, that a disk has counters and that `LogicalDrivers` is `_Total` alone. The probe saw all of these on the images. It writes counts, sizes and booleans only.

Smaller choices: `cim_date` takes `mm/dd/yyyy` (what the Intel images have) and `yyyymmdd`; the drive row's free space is held to the size; a network volume has `MediaType` 12.

**Total:** 1 auto-fix, 2 additions. No scope change.

## Post-execution review

Eight findings, all held; seven are applied and the last (the volume list on the hub's thread) is measured first. Nothing of it has run on a Mac.

- `9a0b653f`: free space of exFAT and the like from the plain capacity; an external disk with a fixed medium is DriveType 3, as Win32_LogicalDisk has it, by `NSURLVolumeIsRemovableKey`. Not proven: that key's answer for a USB SSD, and the 0 on exFAT (reported by others).
- `de804fcb`: "publishes no statistics", "reports no utilization" and "is gone" are three errors; a hosted Mac passes with the second only, and a new test holds every adapter's registry id against the accelerators. A page drops the load of a GPU that is gone; IOKit still answers for its entry, so `IORegistryEntryInPlane` is asked.
- `75cb2545`: `_Total` leaves mounted disk images out (location "File" in the device's Protocol Characteristics, IOStorageProtocolCharacteristics.h; the probe saw no such property, so `images=` in the log is the first proof); no rate over less than 0.1 s; the volume test writes 16 MiB and wants them in the total.
- For the record of push 2: ask for `graphics name=Apple Paravirtual device` and `graphics adapters=1 accelerators=1`, `disk drivers=... images=...` and `read_ms=`. Above about 50 ms the volume list belongs on a thread of its own.
- Changed names: `storage::rates` takes `DiskCount`, `free_bytes` the plain capacity too; new `Counted`, `Entry::{is_attached, dictionary_above}`, `Dictionary::text`.

## Issues Encountered

- The first run of Task 2's verify ran out of commit memory (`rustc-LLVM ERROR: out of memory`); with `-j 2` it passed. Not a code error.
- One commit met a `.git/index.lock` of another process, gone a few seconds later; the retry committed.

## Known Stubs

None.

## Names later plans rely on

Nothing the plan named was renamed.

- `sucrose-sysinfo`: `mac_registry::{Entry, Dictionary, services(&CStr), at_path(&str), firmware()}`, `Entry::{id, dictionary, text, child_text}`; `wmi_info::MacFirmware`; `storage::{MacVolume, rates, free_bytes}`; `graphic::{registry_id, utilization}`; `power::mac::{row_of, read_sources}`.
- `tests/macos_system.rs` with `report` (lines `macos system: ...`), `df_kib` and `filled`; tests `the_graphics_load_of_this_mac_is_read_or_said_to_be_missing`, `the_volumes_of_this_mac_are_listed_without_opening_one`, `the_firmware_and_board_of_this_mac_are_read`.
- rust.yml: matrix `gpu_load` (`none` on the three macOS rows), `SUCROSE_TEST_GPU_LOAD` in the steps "Test" and "macOS service tests on system data (Round D)"; that step's `tests` array has 7 names now (9 with `full_only`).
- `Need::Graphic` is gone.

**For 06-57:** `system_data_reaches_a_web_theme` asserts `SystemGraphic.State` true. A hosted Mac has no load (`gpu_load: none`), so switching it on for macOS must accept false there.

## Next

What has not run, and what will prove it at push 2 (06-58):

| Code | Proof on the runner |
|---|---|
| Graphics load reader | `macos system: graphics name=... load=none` (step Test) |
| Graphic rule on macOS | `a_graphics_rule_samples_the_selected_adapter` in "macOS service tests on system data (Round D)": the warning "the graphics load could not be read" with the saved adapter |
| Volume list and disk rates | `macos system: volumes=... disks=...` and `macos system: root size_kib=... df_kib=... named=true serial=true name_max=...` |
| Firmware and board | `macos system: firmware filled=[...]` (names only) |
| Payload shapes of Battery, Bios, Motherboard | the three ok lines of tests/payload.rs |
| Storage through the data hub | the ok line of `the_system_sampler_gives_the_date_and_leaves_out_what_this_os_cannot_read` |

A real Mac: the load of an Apple, AMD and Intel GPU, a MacBook's battery, a USB stick and a network share.

## Assumptions about macOS that could not be checked here

- A real GPU publishes its load under one of the three names. Looked at: the three sources above; no hosted image has any of them.
- `BatteryHealth` is "Good", "Fair" or "Poor" and `Time to Empty` is in minutes with -1 while unknown. Looked at: the constants in objc2-io-kit 0.3.2 (`generated/ps.rs`) and round-d-facts/b (IOPSKeys.h as cited there); the header itself was not opened.
- `NSURL` gives a local volume its name, UUID and important-usage capacity without a question of macOS. Looked at: objc2-foundation's bindings and the probe (`d_volumes` silent, the values of `/` on the four images).
- `IORegistryEntryCopyFromPath` hands out an entry the caller releases. Looked at: the documentation comment in objc2-io-kit 0.3.2.
- The firmware formats (`mBoot-...`, `mm/dd/yyyy`) are those of the virtual images; a real Mac may differ.
- `IODeviceTree:/` of an Apple silicon image has a `time-stamp` (a build date in words). It is not used as `ReleaseDate`: the plan names no date source there.

## Noticed, left alone

- The `calls` fixture names `SystemBios`, and two service tests of the Round C step load it on macOS: from this plan on its page shows the firmware fields, the runner's serial number among them, on the runner's screen. No test or step takes a picture while it runs, and nothing logs the data. A later step that captures the screen during those tests would put it into an artifact.
- `docs/ARCHITECTURE.md` line 59 does not say which of the sysinfo groups exist on macOS.

## Threat Flags

None beyond the plan's threat model (T-06-114 to T-06-116).

## User Setup Required

None - no external service configuration required.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-26*

## Self-Check: PASSED

The two created files exist, the six task commits are ancestors of HEAD and `uat.classify-coverage` reads the coverage block (3 deliverables, all for a human).
