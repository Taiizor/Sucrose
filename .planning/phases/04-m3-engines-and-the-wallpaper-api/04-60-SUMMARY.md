---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 60
subsystem: performance-rules
tags: [governor, remote-desktop, virtual-machine, process-watch, toolhelp, wmi, d-36, round-d, perf-09]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "Signals.remote_session/remote_tool/virtual_app, RuleSet::needs, session events and SessionSnapshot.remote (04-57..04-59)"
provides:
  - "sucrose_core::process_lists::{REMOTE_TOOLS (52), VIRTUAL_APPS (40), matched}: the legacy lists in order and spelling, matched whole and ignoring ASCII case"
  - "sucrose_sysinfo::ProcessWatch: the running process file names from a ToolHelp snapshot (the D-36 outcome)"
  - "apps/sucrose/src/signals.rs: SignalWorker, Wants, SlowSignals, PROCESS_POLL; the worker exists only while Remote or Virtual is armed"
  - "Fleet::sync_signal_worker, run from GovernorInputs::sync and the governor tick; the tick copies remote_tool and virtual_app without waiting"
  - "Log lines remote tool matched / virtual app matched (only the list entry) and the module lines for process watch"
  - "Test process_start_trace_for_this_session (ignored spike) and its recorded outcome in docs/FEATURES.md"
affects: [04-65, 04-66, 04-69, 04-70, 04-71]
requirements-completed: []
commits: 4
plan_head_before: b04ec03ab924a838210ca9aea2d573281a0df63f
plan_head_after: a36166d4a0a2a641c55e6459a5614b716074a4f2
actuals:
  tokens: 11800
  tasks: 3
  commits: 4
coverage:
  - id: D1
    description: "D-36 decided on the real non-elevated session: Win32_ProcessStartTrace is refused (0x80041003), so the watcher snapshots the processes every 2 s"
    requirement: PERF-09
    verification:
      - kind: integration
        ref: "cargo test -p sucrose-sysinfo --test process_trace -- --ignored --nocapture (process_start_trace_for_this_session)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The legacy remote-tool and VM/emulator lists as data (52 and 40 entries) with a whole-name, ASCII-case-insensitive matcher naming the first list entry"
    requirement: PERF-09
    verification:
      - kind: unit
        ref: "crates/sucrose-core/src/process_lists.rs tests (9 tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "ProcessWatch lists a running process and stops listing it after it ends"
    requirement: PERF-09
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/process_watch.rs#process_watch_lists_a_running_process_and_not_after_it_ends"
        status: pass
    human_judgment: false
  - id: D4
    description: "The Virtual rule acts on this machine through the worker (vmms.exe matched, rule active after 5 polls) and the worker exists only while Remote or Virtual is armed"
    requirement: PERF-09
    verification:
      - kind: unit
        ref: "apps/sucrose/src/service.rs#the_signal_worker_exists_only_while_remote_or_virtual_is_armed_and_looks_only_at_the_armed_lists"
        status: pass
      - kind: other
        ref: "scratch run target/virtual-lib, 20 s, VirtualPerformance Pause: virtual app matched / rule active condition=Virtual"
        status: pass
    human_judgment: false
  - id: D5
    description: "A real remote (RDP) session and a real remote-control tool pause the wallpaper per the Remote rule"
    requirement: PERF-09
    verification: []
    human_judgment: true
    rationale: "Needs a real remote session or a remote-control tool on the maintainer's machine; checked at the final Round D checkpoint 04-71, never from an agent"
duration: 12 min
completed: 2026-11-29
status: complete
---

# Phase 4 Plan 60: Remote and virtual machine rules Summary

**The Remote and Virtual rules now read the legacy 52 and 40 entry process lists from a ToolHelp snapshot every 2 s on a worker thread that exists only while one of the rules is armed, after the D-36 spike showed a non-elevated session may not subscribe to Win32_ProcessStartTrace.**

## Performance

- **Duration:** 12 min
- **Started:** 2026-11-29T12:58:15Z
- **Completed:** 2026-11-29T13:11:00Z
- **Tasks:** 3
- **Files modified:** 11

## D-36 outcome (Task 1)

The spike line and the integrity SID, as recorded in `target/d36-spike.txt` and `whoami.exe /groups`:

```
process start trace: denied subscribe: HResultError { hres: -2147217405 } (0x80041003)
Zorunlu Etiket\Orta Zorunlu Düzey   Label   S-1-16-8192
```

The session is medium integrity (S-1-16-8192). 0x80041003 is WBEM_E_ACCESS_DENIED, so the subscription is refused and the watcher takes a ToolHelp snapshot every 2 s. No trace code path exists in the watcher: it could never run on a non-elevated session.

## Scratch run on this machine (Task 3)

`vmwp.exe` was running (WSL2 or Docker host). A scratch library (`target/virtual-lib`, `gif-anim`, VirtualPerformance Pause, every other rule Resume, `--no-portal`, 20 s) logged:

```
INFO sucrose::service: performance rules armed conditions=[Virtual]
INFO sucrose::signals: module started name="process watch" remote=false virtual_app=true
INFO sucrose::signals: virtual app matched name="vmms.exe"
INFO sucrose::service: rule active condition=Virtual action=Pause monitors=["\\\\.\\DISPLAY1"]
INFO sucrose::render: engine started engine="BuiltInGif"
```

The rule became active 5 s after the first match (5 polls). The service and renderer were stopped with taskkill and `tasklist.exe` showed no `sucrose.exe` afterwards. The legacy Virtual list stays whole, so this machine counts as a virtual machine whenever VirtualPerformance is not Resume; that is in docs/FEATURES.md (`counts as a virtual machine`).

## Accomplishments

- `process_lists.rs`: REMOTE_TOOLS (52) and VIRTUAL_APPS (40) generated from `Remote.cs` and `Virtual.cs` in legacy order and spelling; `matched` is whole-name, ASCII-case-insensitive, order-independent, and names the first list entry.
- `ProcessWatch` (sucrose-sysinfo): the running file names (UTF-16 converted) from CreateToolhelp32Snapshot; unsupported elsewhere.
- `SignalWorker`: thread with a bounded stop channel, an immediate first sample then one per 2 s, results through atomics; an unreadable list matches nothing and is logged once; only a matched list entry is logged.
- Wiring: `Fleet::sync_signal_worker` (from `GovernorInputs::sync` and the governor tick) starts a worker for the armed lists, replaces it when the armed set changes and drops it with the governor or on quit. The tick copies the latest answers into `Signals` and `event_signals`.
- docs/FEATURES.md (Remote desktop, virtual machine / emulator row, status 🟨) and docs/ARCHITECTURE.md updated.

## Task Commits

1. **Task 1: D-36 spike** - `ee0ce4a4` (test)
2. **Task 2: lists and watcher** - `4adcc076` (test, RED: matcher stub, 4 of 9 tests failing on their assertions), `2230fd4e` (feat, GREEN)
3. **Task 3: signal worker, wiring, FEATURES, ARCHITECTURE** - `a36166d4` (feat)

## Files Created/Modified

- `crates/sucrose-sysinfo/tests/process_trace.rs` - the ignored D-36 spike
- `crates/sucrose-core/src/process_lists.rs`, `crates/sucrose-core/src/lib.rs` - lists and matcher
- `crates/sucrose-sysinfo/src/process_watch.rs`, `src/lib.rs`, `Cargo.toml` - the watcher and the `Win32_System_Diagnostics_ToolHelp` feature
- `apps/sucrose/src/signals.rs`, `main.rs`, `service.rs` - the worker and its wiring
- `docs/FEATURES.md`, `docs/ARCHITECTURE.md`

## Decisions Made

- The watcher implements only the snapshot technique: the spike showed the trace is denied on the session Sucrose runs in, so a trace branch would be dead code.
- A worker serves exactly the armed lists (Remote only, Virtual only or both) and is replaced when that set changes, so a list of an unarmed rule is never read.
- An unreadable process list publishes "no match" (the plan's empty/unreadable edge) rather than keeping the last answer.

## Deviations from Plan

None - plan executed exactly as written. (The spike test carries `#![allow(clippy::print_stderr)]` because clippy's workspace lint denies the `eprintln!` the plan asks for; the other ignored tests of the workspace do the same.)

## Issues Encountered

- `cargo fmt` through the Windows wrapper rewrote CRLF working copies to LF; CRLF was restored on `sucrose-core/src/lib.rs`, `sucrose-sysinfo/Cargo.toml` and `src/lib.rs` before their commits, `git ls-files --eol` checked.

## Verification

- `cargo test -p sucrose-core process_lists` 9 passed; `cargo test -p sucrose-sysinfo process_watch` 1 passed; clippy on both crates clean.
- `cargo xtask ci` exit 0 (sucrose bin: 599 passed, 2 ignored).
- The spike, the scratch run and the FEATURES greps (`ProcessStartTrace` 1, `counts as a virtual machine` 1) as above.

## Threat Flags

None. T-04-131: only a matched list entry reaches a log line, nothing is stored or sent. T-04-132: the worker exists only while Remote or Virtual is armed, every 2 s, on its own thread. T-04-SC: no crate added (one `windows` feature flag).

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- PERF-09 is built but not marked: the real remote session, remote tool and VM program checks belong to 04-71. Requirement IDs stay unmarked here.

## Self-Check: PASSED

- Files: process_trace.rs, process_lists.rs, process_watch.rs, signals.rs all present.
- Commits ee0ce4a4, 4adcc076, 2230fd4e, a36166d4 are ancestors of HEAD.

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-29*
