---
phase: 05-m4-product-features
plan: 58
subsystem: service-telemetry
tags: [telemetry, analytic-post, smbios, wmi, svc-06, d-32, d-42]
requires:
  - phase: 05-m4-product-features
    provides: "05-57: TelemetryModule, TelemetrySink, Pause, Schedule, TelemetryHost; 05-55: privacy::may_send_statistics, the installation ID"
provides:
  - "sucrose_http::analytic::{AnalyticTelemetry, post_analytic, PLACEHOLDER, AnalyticPostError}: the 99-field legacy payload, the controller's rules in validate, the post"
  - "fake_server::analytic_rules: the AnalyticTelemetryController rules, written from the controller"
  - "sucrose_platform::{device_names, DeviceNames}: SMBIOS model and maker from the registry, none elsewhere"
  - "sucrose_sysinfo::{device_lists, DeviceLists}: WMI names of video controllers, network adapters and processors and the cores of the first processor"
  - "apps/sucrose/src/analytic.rs: Device, read_device, UNREADABLE, analytic_payload"
  - "telemetry module: the Analytic post (start, every 10 minutes until the first success, three 4xx rejections stop it)"
affects: [05-59, 05-62, 05-75]
plan_head_before: 412807ef69eec0c9926f573ffed5e454a3e00871
plan_head_after: 3775656ddc50e25b60dace9ef750d324037c8b49
actuals:
  tokens: 36000
  tasks: 2
  commits: 3
tech-stack:
  added: []
  patterns:
    - "A payload whose Debug shows no value (it describes the person's computer); the fake server is the oracle of validate: a sweep over every field compares them"
    - "Two timers in one thread without a timer: the wait is the minimum of the next due times, so a fake clock stays deterministic"
key-files:
  created:
    - crates/sucrose-http/src/analytic.rs
    - apps/sucrose/src/analytic.rs
    - crates/sucrose-platform/src/os_windows/device.rs
  modified:
    - crates/sucrose-http/src/lib.rs
    - crates/sucrose-http/src/soferity.rs
    - crates/sucrose-http/tests/posts.rs
    - crates/sucrose-http/tests/support/fake_server.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_windows/prereq.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/src/os_linux.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-sysinfo/src/lib.rs
    - crates/sucrose-sysinfo/src/wmi_info.rs
    - apps/sucrose/src/telemetry.rs
    - apps/sucrose/src/main.rs
    - docs/ARCHITECTURE.md
key-decisions:
  - "The wait of the module thread is the smaller of the Online and the Analytic due time, so one thread and one stop channel serve both schedules and the existing Online cadence is unchanged"
  - "A payload the server would refuse (NotSent) keeps the 10-minute cadence and is not counted as a rejection: nothing was sent and the settings may change"
  - "The device is read once per run at the first Analytic try on the module's own thread; the settings the payload is built from follow the service's settings through set_settings"
requirements-completed: []
status: complete
duration: 25min
completed: 2026-12-09
coverage:
  - id: D1
    description: "The payload has the 99 legacy fields in the legacy order, validate refuses what the controller refuses, and the fake server applies the same rules"
    requirement: "SVC-06"
    verification:
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#analytic_payload_keys_follow_the_legacy_model_order"
        status: pass
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#analytic_validation_refuses_what_the_controller_refuses"
        status: pass
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#the_fake_server_refuses_an_empty_required_analytic_field_like_the_controller"
        status: pass
    human_judgment: false
  - id: D2
    description: "The four personal fields are sent as -, BackgroundImage empty, every enum under its legacy name, the device fields as given or Default"
    requirement: "SVC-06"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/analytic.rs#personal_fields_are_sent_as_the_placeholder"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/analytic.rs#the_analytic_payload_maps_every_setting_to_its_legacy_name"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/analytic.rs#the_device_fields_come_from_the_device_and_unreadable_values_send_default"
        status: pass
    human_judgment: false
  - id: D3
    description: "The module sends Analytic at its start and every 10 minutes until the first success, stops after three 4xx rejections with one log line, keeps the cadence on network errors and 5xx, and sends again after a restart"
    requirement: "SVC-06"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/telemetry.rs#analytic_is_sent_at_start_and_every_10_minutes_until_the_first_success"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/telemetry.rs#analytic_stops_after_three_rejections_and_logs_once"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/telemetry.rs#analytic_retries_network_errors_and_5xx_with_the_legacy_cadence"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/telemetry.rs#a_restarted_module_sends_the_analytic_post_again"
        status: pass
    human_judgment: false
  - id: D4
    description: "device_names reads the SMBIOS strings on Windows and none elsewhere; device_lists reads the WMI lists; Linux compiles with the new functions"
    requirement: "SVC-06"
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/os_windows/device.rs#device_names_reads_the_bios_values_or_none"
        status: pass
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/wmi_info.rs#device_lists_name_every_controller_and_the_first_processor_cores"
        status: pass
    human_judgment: false
  - id: D5
    description: "The real-server acceptance of the Analytic payload (SVC-06, case 2 in 05-75)"
    requirement: "SVC-06"
    verification: []
    human_judgment: true
    rationale: "No write reaches the real Soferity server in Round D (maintainer, 2026-12-09); the payload was proven only against the fake server that applies the controller's rules"
---

# Phase 5 Plan 58: The Analytic post Summary

**The telemetry module now sends the 99-field legacy Analytic post (D-32 placeholders, SMBIOS names, WMI lists) at its start and every 10 minutes until the first success, with a validate that mirrors the server controller and a stop after three 4xx rejections.**

## Performance

- **Duration:** 25 min
- **Started:** 2026-12-09T17:57:09Z
- **Completed:** 2026-12-09T18:22:00Z
- **Tasks:** 2
- **Files modified:** 18 (3 new)

## Accomplishments

- `sucrose_http::analytic`: `AnalyticTelemetry` with the 99 fields in the legacy model order, `validate` with every rule of `AnalyticTelemetryController` (55 required texts, 60 length limits, 13 number ranges), `post_analytic` with the identity check. The fake server's `analytic_rules` is written from the controller, not from the Rust type, and a test sweeps every field over values around every limit and requires `validate` and the fake server to agree.
- `apps/sucrose/src/analytic.rs`: `analytic_payload(&Settings, &Device)` (D-32 placeholders, empty `BackgroundImage`, `AppFramework` `Rust`, every enum under its legacy name, the legacy defaults of the settings the rewrite dropped, each cited with its legacy file) and `read_device` (lists joined with a comma, `Default` for what cannot be read, long values cut at the server's limit).
- `sucrose_platform::device_names` (HKLM BIOS values, read only, SAFETY comments; `None` on Linux and macOS) and `sucrose_sysinfo::device_lists` (WMI, `Unsupported` elsewhere).
- Telemetry module: the Analytic post right after the first Online post, then every 10 minutes until the first success; a 4xx is a rejection and the third stops the post with one log line; network errors and 5xx keep the cadence; the device is read once per run on the module thread.

## Task Commits

1. **Task 2 lower layers: device names and device lists** - `4ed54739` (feat)
2. **Task 1 (tracer): the payload, the rules, the module's Analytic schedule** - `51f7e0fd` (feat; includes a cfg fix in `wmi_info.rs` found by the Linux check)
3. **Docs: ARCHITECTURE** - `3775656d` (docs)

**Plan metadata:** the closing docs commit that holds this SUMMARY, STATE and ROADMAP.

## Files Created/Modified

See the front matter. `os_windows/prereq.rs` only widened four private helpers (`wide`, `Key`, `read_value`, `text`) to `pub(super)` so `device.rs` reuses them.

## Names later plans rely on

New public names: `sucrose_http::analytic::{AnalyticTelemetry, AnalyticPostError, PLACEHOLDER, post_analytic}`; `sucrose_platform::{DeviceNames, device_names}`; `sucrose_sysinfo::{DeviceLists, device_lists}`; in `apps/sucrose`: `analytic::{Device, read_device, UNREADABLE, analytic_payload}`, `telemetry::{DeviceReader, real_device}`, `TelemetrySink::post_analytic`, `TelemetryModule::set_settings`, `Parts.device`.

Changed signatures (05-59 and later plans call them): `TelemetryModule::start(settings, sink, pause, device, schedule)` replaces `start(identity, sink, pause, schedule)` (the ID now comes from the settings; `set_identity` is kept); `Parts` gained `device: DeviceReader`; the private `run` takes the device reader and a `Shared` (identity and settings). `sucrose_http::soferity::send` became `pub(crate)`. `fake_server::analytic_rules` is the Analytic route's rule function for `FakeServer::start_handler`.

Test names: `analytic_payload_keys_follow_the_legacy_model_order`, `analytic_post_reaches_the_fake_server_with_the_placeholders`, `analytic_validation_refuses_what_the_controller_refuses`, `the_fake_server_refuses_an_empty_required_analytic_field_like_the_controller` (posts.rs); `analytic::tests::{the_analytic_payload_maps_every_setting_to_its_legacy_name, personal_fields_are_sent_as_the_placeholder, the_device_fields_come_from_the_device_and_unreadable_values_send_default}`; `telemetry::tests::{analytic_is_sent_at_start_and_every_10_minutes_until_the_first_success, analytic_stops_after_three_rejections_and_logs_once, analytic_retries_network_errors_and_5xx_with_the_legacy_cadence, a_restarted_module_sends_the_analytic_post_again}`; `device_names_reads_the_bios_values_or_none`, `a_name_is_trimmed_cut_at_250_units_and_never_empty`, `device_lists_name_every_controller_and_the_first_processor_cores`. The telemetry tests now take a `serial()` turn (see Issues).

Log lines: `analytic post` (field `status`), `analytic sent`, `analytic post refused` (`status`, `rejections`), `analytic stopped after 3 rejections` (`status`), `analytic post failed, the next try comes in 10 minutes` (`kind`), `analytic post not sent, …` (`what`).

## Decisions Made

See `key-decisions`. The plan's proposals P6, P10 and P11 were implemented as written.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Tasks committed bottom-up**
- **Found during:** Task 1 (its `read_device` needs the `DeviceNames` and `DeviceLists` types, which Task 2 adds)
- **Issue:** the plan's "names as None until Task 2" stub would have meant a throwaway signature that Task 2 then changes.
- **Fix:** the platform and sysinfo functions (Task 2's lower layers) were committed first (`4ed54739`), then Task 1 with the final `read_device(&DeviceNames, Result<DeviceLists, SysInfoError>)`. No task content was dropped.

**2. [Rule 2 - Missing critical] Debug shows no value on `AnalyticTelemetry` and `Device`**
- **Found during:** Task 1. Both describe the person's hardware and settings; a derived `Debug` would put them in any log that formats the struct. Tests assert the redacted form.
- **Files:** crates/sucrose-http/src/analytic.rs, apps/sucrose/src/analytic.rs

**3. [Rule 3 - Blocking] Small additions the plan's file list does not name**
- `Device` has one more field than the interface listed, `ui_language` (the OS UI language, for `CultureName`; `read_device` asks `sucrose_platform::current().os_ui_language()`). `AnalyticTelemetry` derives `Deserialize` (the tests reach each field by its JSON name). `os_windows/prereq.rs` helpers widened to `pub(super)`. `soferity::send` is `pub(crate)`.

**4. [Rule 1 - Bug] UpdateServerType is the migrated setting, not a fixed default**
- The plan lists `UpdateServerType` among the settings without a Rust counterpart, but `Update.ServerType` exists in the model; the payload sends its legacy name (default `Soferity`). The other five dropped settings send the legacy defaults, read from `src/Library/Sucrose.Manager/Manage/Donate.cs` (AdvertisingActive true, AdvertisingDelay 30, MenuVisible true) and `src/Shared/Sucrose.Shared.Dependency/Manage/Manager/{Backgroundog,Portal}.cs` (CommunicationType `Transmission`, StoreServerType `Soferity`).

**5. [Rule 1 - Bug] Test flake found and fixed**
- The first version of the telemetry tests failed about one run in three when the module tests ran side by side (lines of a scoped log collector went missing, 13 of 40 runs). The telemetry tests now take turns through a `serial()` guard and `lines_during` rebuilds the callsite interest cache; the same loop then ran 0 failures in 40 runs.

**6. [Rule 3 - Blocking] A `wmi_info.rs` const moved into the function**
- The Linux clippy run showed it would be an unused constant off Windows; it is a `const` inside the Windows-only `device_lists`.

**Total deviations:** 6 (1 ordering, 1 missing critical, 2 blocking, 2 bug). **Impact:** none on scope; the payload, rules and schedule are those of the plan.

## What was run and what was only read

Run: `cargo xtask ci` (fmt, clippy -D warnings, `cargo test --workspace`) exit 0, 3687 passed, 0 failed, 137 ignored in 87 binaries by my own sum of the log lines; the four plan verify commands' named tests each show their `... ok` line; `cargo clippy -p sucrose-platform -p sucrose-sysinfo -p sucrose-http -p sucrose --all-targets -- -D warnings` on Linux in the Docker rust image exit 0 (one `unused_dependencies` warning for `tracing` in the sucrose-platform manifest was already there); the sucrose-platform and sucrose-sysinfo lib test binaries 20 times each (0 failures, the COM/WMI loop of note 4); the telemetry and analytic tests of `sucrose` 40 times after the fix (0 failures). Only read: the macOS build (not compiled; its cfg arm is the same re-export as Linux's), the server controller and the legacy C# sources. Not run: any app, any desktop capture, any network write: the Analytic post was sent only to the local fake server, never to sucrose.soferity.com. The SMBIOS and WMI tests check shapes only; no value of this computer was printed, logged or written.

## Issues Encountered

- Approximations the verifier should know (not stubs, each commented in the code): `IsServer` false and `IsWorkstation` true (no product-type read); `OperatingSystem` is `Windows10`/`Windows11` by build number and `OperatingSystemBuild` is `10.0.<build>` without the update revision; the architecture fields are the build's own architecture in the three legacy spellings (an x86 build on a 64-bit OS says x86); `ThemeType` is `Dark` while the theme follows the system; `CultureDisplay` is the language's own name from the 25-language table, not the .NET native name with the region. The server accepts all of them (every payload in the tests passes the controller's rules); how the statistics read them is for the 05-75 real-server acceptance.
- The settings without a Rust counterpart send fixed values, so the server's statistics for those six fields no longer track the person.

## Known Stubs

None.

## Threat Flags

None: the only new surface is the planned post to the existing Soferity Analytic route, behind the consent answer and the statistics switch, and the read-only registry read of two firmware strings.

## Requirements

SVC-06 is not marked: this plan builds its Analytic part and marks nothing; 05-75 marks it from these tests and its run, with the real-server part of it as case 2 (maintainer, 2026-12-09).

## Next Phase Readiness

05-59 (the crash report) can call `sucrose_platform::device_names` and reuses `TelemetrySink`/`Parts`; its FEATURES row for the Analytic post is the one 05-59 Task 2 writes, so `docs/FEATURES.md` was not touched here. No blocker.

## Self-Check: PASSED

All created files exist, commits `4ed54739`, `51f7e0fd` and `3775656d` are in HEAD, the named tests pass, and no file of the plan is left uncommitted.
