---
phase: 06-m5-macos
plan: 57
subsystem: infra
tags: [macos, rust, sysinfo, network, icmp, ifmib, systemconfiguration, web-wallpapers, ci]

requires:
  - phase: 06-m5-macos
    provides: "06-54's probe keys d_counters, d_interfaces, d_ping; 06-55 and 06-56's macOS readers of the other eight groups and the service test step"
provides:
  - "Network adapters of a Mac as \"Wi-Fi (en0)\", their 64-bit throughput and an unprivileged ping, for the Network rule and group"
  - "Device lists of the analytic post on macOS"
  - "One page test over all nine system groups on CEF and the OS web view, with a service measurement line on macOS"
  - "D-088: sources of the system data on macOS and what differs from Windows"
affects: [06-58, 06-75]

actuals:
  tokens: 42400
  tasks: 3
  commits: 4

tech-stack:
  added: [objc2-system-configuration 0.3.2]
  patterns: ["Unprivileged ICMP over std's UdpSocket on a datagram ICMP descriptor"]

key-files:
  created:
    - crates/sucrose-sysinfo/src/network/mac.rs
  modified:
    - crates/sucrose-sysinfo/src/network.rs
    - crates/sucrose-sysinfo/src/wmi_info.rs
    - crates/sucrose-sysinfo/src/lib.rs
    - crates/sucrose-sysinfo/tests/macos_system.rs
    - apps/sucrose/src/telemetry.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose/tests/common/mod.rs
    - .github/workflows/rust.yml
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md

key-decisions:
  - "A stored network adapter is found by its BSD name under macOS's label of today, which is then saved (D-088)"
  - "An ICMP error that comes back is not read: the echo times out and takes the TCP connect"
  - "The data group page test reads key lists, States and four harmless facts only; no value of a group leaves the page"

patterns-established:
  - "A test that needs a macOS reader's raw figures gets a public cfg(macos) function (adapter_counters, IcmpBackend)"

requirements-completed: []

coverage:
  - id: D1
    description: "A Mac's network interfaces are listed under macOS's names with their BSD names, and the upload and download limits act on 64-bit counters"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/network/mac.rs: an_interface_is_named_by_macos_and_its_bsd_name, the_interface_of_the_default_route_comes_first, the_stored_adapter_is_found_by_its_bsd_name_in_any_language, counters_give_rates_and_a_restart_gives_none"
        status: pass
      - kind: integration
        ref: "crates/sucrose-sysinfo/tests/macos_system.rs#the_interfaces_of_this_mac_are_listed_and_counted"
        status: unknown
      - kind: e2e
        ref: "apps/sucrose/tests/portal.rs: an_upload_threshold_pauses_the_wallpaper, a_download_threshold_pauses_the_wallpaper (rust.yml, macOS service tests on system data)"
        status: unknown
    human_judgment: true
    rationale: "The macOS reader is type-checked and linted only; it runs first at push 2 (06-58)"
  - id: D2
    description: "Ping works on a Mac without a permission, and the ping limit pauses the wallpaper"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/network/mac.rs: an_echo_request_carries_its_checksum, only_the_own_reply_is_read"
        status: pass
      - kind: integration
        ref: "crates/sucrose-sysinfo/tests/macos_system.rs#this_mac_answers_its_own_ping"
        status: unknown
      - kind: e2e
        ref: "apps/sucrose/tests/portal.rs#a_ping_threshold_pauses_the_wallpaper"
        status: unknown
    human_judgment: true
    rationale: "The socket runs first at push 2 (06-58)"
  - id: D3
    description: "The analytic post names the Mac's processor, graphics, network adapters and core count after consent"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "apps/sucrose/src/telemetry.rs#the_graphics_names_come_from_the_platform_where_the_list_has_none"
        status: pass
      - kind: integration
        ref: "crates/sucrose-sysinfo/tests/macos_system.rs#the_device_lists_of_this_mac_are_filled; wmi_info.rs#device_lists_name_every_controller_and_the_first_processor_cores on macOS"
        status: unknown
    human_judgment: true
    rationale: "The macOS reads run first at push 2 (06-58)"
  - id: D4
    description: "A web theme that asks for them receives all nine system groups on CEF and on the OS web view, and the service is measured meanwhile"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "apps/sucrose/tests/portal.rs#a_data_group_that_differs_is_told_by_its_keys"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/portal.rs: every_data_group_reaches_a_web_theme_on_cef, every_data_group_reaches_a_web_theme_on_the_os_web_view, system_data_reaches_a_web_theme_on_cef"
        status: unknown
    human_judgment: true
    rationale: "The page tests are ignored tests that play a wallpaper on the desktop; none ran here, on Windows either. They run on the macOS legs at push 2 (06-58)"

duration: 30 min
completed: 2026-12-26
status: complete
plan_head_before: d083e18f98c92a5ccbddaad62c4ae277d05bd2ca
plan_head_after: ba4c6d67d418d2efc21df4becd1a5ec7e4d54555
---

# Phase 06 Plan 57: Network of a Mac and all nine system groups Summary

**sucrose-sysinfo lists a Mac's interfaces, reads their 64-bit counters and pings without a permission, the analytic post names the Mac's devices, and one test asks for all nine system groups from a page on both web engines; no macOS code of it has run on a Mac yet.**

## Performance

- **Duration:** about 30 min
- **Started:** 2026-12-26T21:10:58Z
- **Completed:** 2026-12-26T21:41Z
- **Tasks:** 3 of 3
- **Files modified:** 15

## Accomplishments

- Adapters as "Wi-Fi (en0)", the default route's first, matched by the BSD name; upload and download from `IFMIB_IFDATA`.
- Ping over a datagram ICMP socket with its own checksum, matched by address, identifier and sequence, with the Windows TCP fallback. The Windows echo now calls the same shared resolver and connect code; no Windows test expectation changed.
- Device lists of the analytic post on macOS; on Windows the post is built as before.
- `every_data_group_reaches_a_web_theme` on CEF and the OS web view, `Need::Network` removed, five service tests added to the macOS step and one to its full-leg set (12 and 3 names), step limit 30 to 40 minutes, D-088 written.

## Task Commits

1. **Task 1: interfaces, counters, the rule tests (tracer)** - `25fb617fa` (feat)
2. **Task 2: ping and device lists** - `523548020` (feat)
3. **Task 3: nine groups in a page, D-088** - `52294f959` (test)
4. Stale comments of telemetry.rs - `ba4c6d67d` (docs)

The tracer gate after Task 1 was automated only (interactive, end-of-phase): its verify command was run again after the commit and passed on the second try (see Issues Encountered).

Each task's new pure tests were seen failing on their assertions before the code was written. The macOS tests were written before the code and could not be run.

## What was run and what was only read

Run here:
- The verify commands of all three tasks as written (the Windows ones partly with `CARGO_BUILD_JOBS=2`): `cargo test -p sucrose-sysinfo` (126 unit tests passed, 1 ignored; payload 22 passed), `cargo test -p sucrose telemetry`, `cargo test -p sucrose --test portal` (63 passed, 47 ignored), their python checks and greps.
- `cargo test -p sucrose --bin sucrose network` (11 passed), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`.
- Linux container: workspace clippy, clippy of sucrose-sysinfo for both Apple targets, and clippy of `apps/sucrose` with its tests for both Apple targets (the stand-in compiler script of note 28).
- `bash -n` over the script of the workflow step; every name in its two arrays stands once as a test.

Not run: every macOS test, every ignored service test (also on Windows), `cargo test --workspace` (the orchestrator's gate) and `cargo xtask ci`.

## What differs on a Mac in the switched-on tests

- **Ping rule:** the round trip is whole milliseconds, so an answer under 1 ms reads 0 and does not trigger a limit of 1, as on Windows. The probe measured 1.7 to 11 ms to a public host. A host that drops ICMP is reached by the TCP connect after 1 s. The wait stays 60 s.
- **Upload and download rules:** `/usr/bin/curl` to `/dev/null`; adapters are labels; the stored one is the busiest of the listed.
- **Data groups:** 90 s for the pages on CEF (60 s on Windows), because an engine's first start draws in software; WKWebView is judged by its picture for 60 s; Graphic `State` is false where `SUCROSE_TEST_GPU_LOAD=none`; Battery `State` is false on a Mac without a battery; the web profile stays in the scratch data folder. The CEF test also reads the page through the tests' own developer-port client, so it needs no Bun.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] Autorelease pool and socket flags**
- **Found during:** Tasks 1 and 2 (second reading of the macOS code)
- **Issue:** the interface names go through Foundation on threads without a pool; a raw descriptor is inherited by renderers started meanwhile; Windows sends its echo with do-not-fragment.
- **Fix:** `autoreleasepool` around `interfaces()`; `FD_CLOEXEC` on the ICMP socket; `IP_DONTFRAG`, whose refusal is only logged at debug.
- **Committed in:** `523548020`

**2. [Rule 3 - Blocking] Two public macOS-only items for the integration tests**
- `adapter_counters(label)` and `IcmpBackend` are exported under `cfg(target_os = "macos")`: `tests/macos_system.rs` cannot reach a private module.

**3. [Note 13] Docs outside files_modified**
- `docs/ARCHITECTURE.md` (the device lists are not WMI on macOS) and two comments of `telemetry.rs`.

**4. CI step limit** raised from 30 to 40 minutes for the added tests.

**Total deviations:** 4, no scope change.

## Issues Encountered

- A Task 2 verify run died with `rustc-LLVM ERROR: out of memory`; with `CARGO_BUILD_JOBS=1` and `2` it went through. Not a code error.
- The first re-run of Task 1's verify after its commit failed in rustc with "only metadata stub found for `rlib` dependency `core`". The same commands passed on the next runs without a change. The cause was not found.

## Post-execution review

Three warnings and five minor findings, all held and applied; the sources (configd's SCNetworkInterface.c) were read again. Nothing of it has run on a Mac.

- `d3fc2b84`: a label holds the BSD name once (macOS writes "Ethernet Adapter (en4)" itself), in one form for good; the Portal compares whole texts.
- `dd557aee`: without a chosen adapter nothing is saved on macOS; `ThroughputSampler` takes the stored name and follows the default route every 10 s (IPv4, IPv6, most traffic, en0), for the rule and the hub. The interface list is waited for 2 s at most, on its own thread, and never on the service loop for the rule. Serial ports are left out. The hub's Network test runs on macOS.
- `34e2c692`: SystemNetwork State and Online in the nine-group test, the farthest host for the ping rule, pictures of the WKWebView test.
- Ask the log of push 2 for `network labels=[...] list_ms=` and `ping host=... round_trip=`.
- Not proven: the VPN, IPv6-only and first-minutes-after-a-start cases (a real Mac only).
- Changed names: `NetworkTarget::adapter` is an `Option`; new `sucrose_sysinfo::SAMPLER_FINDS_ADAPTER`, `ThroughputSampler::adapter`, `RULE_ADAPTERS`, `farthest_host`.

## Known Stubs

None. The graphics list of `device_lists()` is empty on macOS by design; `real_device` fills it.

## Names later plans rely on

Nothing the plan named was renamed.

- Tests: `every_data_group_reaches_a_web_theme`, `..._on_cef` (port 9380), `..._on_the_os_web_view` (port 9390), `group_problem`, `data_group_problems`, `DATA_GROUPS`, `DATA_GROUPS_PROBE`, `a_data_group_that_differs_is_told_by_its_keys`, `measure_the_service`, `turns_green_on_every_display`, `gpu_load_is_excused`.
- The line 06-58 copies: `macos system measurement service rss <MB> MB cpu <percent> % (nine groups, mean of 30 s)`.
- rust.yml: step "macOS service tests on system data (Round D)", `tests` 12 names, `full_only` 3, limit 40 min.
- Public on macOS: `sucrose_sysinfo::adapter_counters`, `sucrose_sysinfo::IcmpBackend`. `Need::Network` is gone. Decision D-088.

## Next

What has not run, and what will prove it at push 2 (06-58):

| Code | Proof on the runner |
|---|---|
| Interfaces and counters | `macos system: network interfaces=...` and `macos system: network counters sent=... netstat ...` (step Test) |
| ICMP socket and reply parsing | `macos system: ping status=0 round_trip=... ttl=64 fragment=... buffer=32` |
| Device lists | `macos system: device lists processors=1 cores=... networks=... graphics=0` |
| Ping, upload and download rules | their `rule active ... kind=` lines in "macOS service tests on system data (Round D)" |
| Nine groups on CEF | `every_data_group_reaches_a_web_theme_on_cef: developer port ...` |
| Nine groups on WKWebView | `...: the page turned green on every display` |
| Service cost | `macos system measurement service rss ...` on each leg |
| The step | `macos service tests (Round D, system data): 12 of 12 passed`, 15 of 15 on the full legs |

A real Mac: Wi-Fi, Ethernet and Thunderbolt adapters, a sleep between two readings, counters above 4 GB (the rows 06-58 writes). MAC-03 stays open; 06-75 decides it.

## Assumptions about macOS that could not be checked here

- The standard library's `UdpSocket` over a datagram ICMP descriptor connects, sends, receives and takes `IP_TTL` and `SO_RCVTIMEO` as a UDP socket does. The probe proved the socket with direct calls, not through std. Looked at: `RoundDSystem.swift` `checkPing`.
- A reply arrives with its IPv4 header and `ip_off` in host byte order. Looked at: the probe review (XNU `ip_input.c`). The probe never saw the DF bit set, so its "true" case is unseen.
- `IP_DONTFRAG` is accepted on this socket. Looked at: round-d-facts/b (`icmp_dgram_ctloutput`) and libc 0.2.191.
- `SCDynamicStoreCopyValue` with no session answers: the probe passed nil and got `en0`.
- `SCNetworkInterfaceCopyAll` never answers NULL (the objc2 binding would panic). Looked at: objc2-system-configuration 0.3.2 `SCNetworkConfiguration.rs`.
- The kernel's `ifmibdata` has the 180 bytes of libc's structure; another size reads as a gone interface. Looked at: libc 0.2.191 and the probe's offsets.
- `netstat -ibn -I <name>` has the byte counts fifth and second from the end of its link row. Looked at: the plan and Apple's column header as remembered, not a run here. The test reads that output, which also holds the interface's addresses; it takes and writes the two counts only.

## Noticed, left alone

- `system_data_reaches_a_web_theme_on_cef` now runs on macOS, and its fixture page shows the runner's volume identifiers on the runner's screen. No picture is taken during it and its failure message holds counts and States only.

## Threat Flags

None beyond the plan's threat model (T-06-117 to T-06-119, T-06-SC). Cargo.lock has 983 packages.

## User Setup Required

None - no external service configuration required.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-26*

## Self-Check: PASSED

`crates/sucrose-sysinfo/src/network/mac.rs` exists, the four commits are ancestors of HEAD and `uat.classify-coverage` reads the coverage block (4 deliverables, all for a human).
