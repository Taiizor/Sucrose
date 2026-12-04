---
phase: 05-m4-product-features
plan: 08
subsystem: platform
tags: [startup, scheduler, task-scheduler, com, tray-04, ui-04]

requires:
  - phase: 05-m4-product-features
    provides: "05-07 PortalEvent::OpenEditor as the last PortalEvent variant, PORTAL_PROTOCOL_VERSION 14, the Phase 3 Normal startup (Run value) and its StartupOs/SystemStartup split"
provides:
  - "Platform: Capabilities.scheduler_startup, Platform::{enable_scheduler_task, disable_scheduler_task, scheduler_task_state}, autostart::{SCHEDULER_TASK, LEGACY_SCHEDULER_TASK, SCHEDULER_TASK_DESCRIPTION, scheduler_task_parts, scheduler_exe_text, scheduler_action_matches}, os_windows/scheduler.rs (the Task Scheduler COM wrapper)"
  - "Service: mode-aware StartupOs, set_startup that writes the chosen mode's entry first, reads it back, removes the other modes' entries and then saves RunStartup; StartupChange::{Scheduled, SchedulerFailed, EntryNotKept}; startup_refusal_of"
  - "IPC: StartupInfo.refusal: Option<StartupRefusal> and StartupRefusal { UacRefused, SchedulerFailed, EntryNotKept } (appended; PORTAL_PROTOCOL_VERSION stays 14)"
  - "Portal: Scheduler selectable, the NoEntry and DisabledByOs notes for a stored Scheduler, startup_refusal_text with the three refusal toasts"
affects: [05-09, 05-18]

actuals:
  tokens: 25000
  tasks: 2
  commits: 2

commits: 2
plan_head_before: c434edd7fbc608d5b8ee006a0993adc3bcf9e3b8
plan_head_after: 232cbe955ecf738e9fc644564f268ec340ba431d

tech-stack:
  added: []
  patterns:
    - "Task Scheduler through windows 0.62.2 COM interfaces (ITaskService, ITaskFolder, ITaskDefinition, ILogonTrigger, IExecAction) behind a Session that holds COM initialisation and drops the service before CoUninitialize"
    - "A startup change is write new, read back, remove old, save setting; every failure takes back what the request did"

key-files:
  created:
    - crates/sucrose-platform/src/os_windows/scheduler.rs
    - crates/sucrose-platform/tests/scheduler.rs
  modified:
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/autostart.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_windows/autostart.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/startup.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose-portal/src/settings/general.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - docs/FEATURES.md
    - docs/DECISIONS.md

key-decisions:
  - "The new entry is written before the old one is removed (deviation from the UI-SPEC row, planned): a failure never leaves the machine without the stored mode's entry; the end state is the legacy one, exactly one Sucrose entry"
  - "The C# task name is refused inside scheduler_task_parts, so no Platform call can write, change or remove it, whatever name a caller passes (T-05-16)"
  - "The read-back after a write counts an entry the OS reports absent, turned off or pointing at another executable as not kept, for Normal as well as for Scheduler"
  - "PORTAL_PROTOCOL_VERSION stays 14: StartupInfo gets its new field last and StartupRefusal is a new enum, in the round that already bumped to 14 in 05-02 (same rule as 05-07's OpenEditor); the Portal and the service ship together"
  - "docs/DECISIONS.md D-034 is append-only, so it gets an update line instead of a rewritten sentence"

patterns-established:
  - "An ignored real-machine test first looks for the entry it would write and skips (with the reason on stderr) when one exists, prints a marker line only after its last assertion, and removes what it wrote in a drop guard"

requirements-completed: []

coverage:
  - id: D1
    description: "Choosing Scheduler registers the task \\Sucrose\\Sucrose.Service with the legacy settings for the current user, sets RunStartup 3 and the service reports the entry present"
    requirement: "TRAY-04"
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#scheduler_startup_writes_and_removes_its_task (ignored, run with --ignored)"
        status: pass
      - kind: integration
        ref: "crates/sucrose-platform/tests/scheduler.rs#real::scheduler_registers_reads_and_deletes_a_test_task (ignored, run with --ignored)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The C# task \\Sucrose\\Autorun for Sucrose and the C# Run value are never written, changed or removed; the \\Sucrose folder is never deleted"
    requirement: "TRAY-04"
    verification:
      - kind: integration
        ref: "both ignored tests compare the C# task XML before and after (byte-identical, sha256 19a4c75e...)"
        status: pass
      - kind: unit
        ref: "crates/sucrose-platform/tests/scheduler.rs#scheduler_task_parts_refuse_the_task_of_the_csharp_app"
        status: pass
    human_judgment: false
  - id: D3
    description: "A mode change leaves exactly one Sucrose entry, the chosen one, written first and read back; a failed write keeps the stored mode with the SchedulerFailed or EntryNotKept refusal"
    requirement: "TRAY-04"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/startup.rs tests: normal_to_scheduler_writes_the_task_before_it_removes_the_run_value, a_failed_task_registration_reports_scheduler_failed_and_changes_nothing, an_entry_the_os_reports_missing_after_a_successful_write_is_not_kept, the_same_mode_twice_writes_its_entry_again_and_keeps_one"
        status: pass
    human_judgment: false
  - id: D4
    description: "A task that Task Manager turned off is reported like a disabled Run value; a stored Scheduler with no task shows the NoEntry note"
    requirement: "UI-04"
    verification:
      - kind: unit
        ref: "scheduler_task_disabled_by_the_os_is_reported, scheduler_without_its_task_reports_no_entry (apps/sucrose), startup_note_scheduler_disabled_by_os, startup_note_scheduler_without_its_task_notes_no_entry (apps/sucrose-portal)"
        status: pass
      - kind: integration
        ref: "the platform ignored test turns the real test task off with schtasks /Change /DISABLE and reads disabled_by_os"
        status: pass
    human_judgment: false
  - id: D5
    description: "The Portal row shows Scheduler without the later tip and the three refusal toasts; how the row and the toast look in the window"
    requirement: "UI-04"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal general tests: settings_startup_options_disable_priority_only_with_the_later_tip, settings_startup_every_refusal_has_its_text_with_the_stored_mode_named"
        status: pass
    human_judgment: true
    rationale: "The Portal was not started and no window was captured in this plan; the texts and the option list are unit-tested, the look of the toast is for 05-18's checks"

duration: 31 min
completed: 2026-12-04
status: complete
---

# Phase 5 Plan 08: Scheduler startup through the task \Sucrose\Sucrose.Service Summary

**Choosing Scheduler in the Portal registers a per-user logon task \Sucrose\Sucrose.Service through the Task Scheduler COM interfaces (limited run level, no password), writes it before the old entry goes and reads it back, and leaves the C# task and the \Sucrose folder untouched.**

## Performance

- **Duration:** 31 min
- **Started:** 2026-12-04T02:11:00Z (approximate: the start time was not recorded when the plan began)
- **Completed:** 2026-12-04T02:42:00Z
- **Tasks:** 2
- **Files modified:** 16 (2 created)

## Accomplishments

- `os_windows/scheduler.rs`: `register`, `remove` and `state` for one task name. The task has a logon trigger for `DOMAIN\user` (as the Task Scheduler names the connected user), one action (the service's own executable, no arguments, its folder as working directory), battery rules off, `PT0S` time limit, `IgnoreNew`, description "Sucrose Wallpaper Engine", an interactive token and `TASK_RUNLEVEL_LUA`; the \Sucrose folder is created only when `GetFolder` says it is missing, and the file contains no call that deletes a folder. `state` reads the task's enabled flag and compares the first action's path with the executable, ignoring case and quotes.
- `startup.rs` is mode-aware: the chosen mode's entry first, a read-back through `StartupOs::state`, then every other owned mode's entry removed, then RunStartup saved; each failure takes back what the request did (the new entry if it was not there before, the removed entries that were). `StartupInfo.refusal` carries `SchedulerFailed` or `EntryNotKept`; the Portal shows the matching toast with the stored mode named and the select returns to the stored mode.
- Choosing the active mode again writes its entry again (create or update), never a second task.
- Portal: Scheduler has no later tip, a stored Scheduler gets the Normal notes, and the three keys `ApplicationStartup.{SchedulerFailed, EntryNotKept, UacRefused}` are in `sucrose.en.yml` and `REQUIRED_KEYS` (the Portal handles `UacRefused` now; the service sends it from 05-09 on).

## Task Commits

1. **Task 1: Scheduler startup end to end (platform, service, IPC)** - `e8fdd45c` (feat)
2. **Task 2: the Portal row, the copy, FEATURES and D-034** - `232cbe95` (feat)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE and ROADMAP (hash in the orchestrator's log).

## What ran and what was only read

Ran (Windows toolchain, this machine):
- `cargo test -p sucrose-platform --test scheduler`: 9 passed, 1 ignored. Then the ignored `scheduler_registers_reads_and_deletes_a_test_task`: passed (registers a test task named `\Sucrose\Sucrose.Service.Test-<pid>`, checks the XML for the legacy shape and the hardening, writes it again, turns it off with `schtasks /Change /DISABLE` and reads `disabled_by_os`, removes it, removes it again, compares the C# task XML).
- `cargo test -p sucrose startup -- --test-threads=1`: 27 unit tests plus the integration tests `refresh_startup_reports_a_missing_scheduler_task` and `set_startup_priority_is_refused_until_its_plan`, all ok; `scheduler_task_disabled_by_the_os_is_reported` and `scheduler_without_its_task_reports_no_entry` named ok in the log.
- `cargo test -p sucrose-ipc`: all ok (the new wire-index and field-order test included). `cargo test -p sucrose-portal general` (38 passed) and `i18n` (19 passed). `cargo test -p xtask`: 179 passed, 1 ignored.
- The ignored `scheduler_startup_writes_and_removes_its_task` (a real service, `SetStartup(Scheduler)` then `SetStartup(None)`): passed with the marker line `round trip checked`; it ran because neither `\Sucrose\Sucrose.Service` nor the Run value `Sucrose.Service` existed before (read-only `schtasks /Query` and `reg query` before the first run: both "not found").
- `cargo xtask ci` (fmt check, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`): exit 0, 2880 tests passed, 0 failed, 76 suites (05-07 left 2853 and 75; the new suite is `tests/scheduler.rs`).
- Machine safety: after the runs `schtasks /Query /TN "\Sucrose\Sucrose.Service"` and `reg query ... /v Sucrose.Service` both say not found, no `sucrose.exe` or `sucrose-portal.exe` process is left, and the XML of the C# task is byte-identical before and after (`target/vlog/csharp-task-before-05-08.xml`, `target/vlog/csharp-task-after-05-08.xml`, also `csharp-task-after-05-08-check.xml` taken after the incident below; all three sha256 `19a4c75e6451d1e6120dbb6f9804b3e6d35c92e73b6b93e1921c95ba22ac9f90`).

Only read, not run:
- Linux and macOS: not compiled here. The new `Platform` methods have unsupported defaults, `Capabilities.scheduler_startup` is false there through `..Capabilities::default()`, `scheduler.rs` sits under `os_windows`, the pure functions in `autostart.rs` are OS-independent, and `tests/scheduler.rs` gates its Windows module with `cfg(windows)` and its unsupported-OS test with `cfg(not(windows))`; CI (05-18) compiles them.
- A standard (non-administrator) user: 05-RESEARCH A6 (a limited token can register a logon task for itself) is not checked here, the maintainer's account is an administrator. An `E_ACCESSDENIED` would reach the user as the SchedulerFailed toast; the code path is the generic one and is covered by the FakeOs test, not by a real refusal.
- The Portal window: not started, no capture. The look of the select, the note and the toasts is not verified.

## Files Created/Modified

- `crates/sucrose-platform/src/os_windows/scheduler.rs` - the Task Scheduler wrapper (COM guard, register, remove, state)
- `crates/sucrose-platform/src/autostart.rs` - names, `scheduler_task_parts` (refuses the C# task), `scheduler_exe_text`, `scheduler_action_matches`, the three free functions
- `crates/sucrose-platform/src/lib.rs`, `os_windows.rs`, `os_windows/autostart.rs` - capability, trait methods, Windows wiring, the shared C# task name constant; `Cargo.toml` adds the `Win32_System_TaskScheduler`, `Win32_System_Variant` and `Win32_System_Ole` features of the existing `windows` crate (no new crate, Cargo.lock unchanged)
- `crates/sucrose-platform/tests/scheduler.rs` - name and path tests everywhere, the ignored real round trip
- `apps/sucrose/src/startup.rs`, `service.rs` - the mode-aware change and the answer with the refusal
- `crates/sucrose-ipc/src/portal.rs` - `StartupInfo.refusal`, `StartupRefusal`, the wire test
- `apps/sucrose/tests/portal.rs` - the old refusal test replaced, the missing-task refresh test, the ignored real round trip
- `apps/sucrose-portal/src/settings/general.rs`, `locales/sucrose.en.yml`, `src/i18n.rs` - the row, the notes, the toasts and their keys
- `docs/FEATURES.md`, `docs/DECISIONS.md` - the startup row (status stays 🟨 until 05-18) and an update line under D-034

## Decisions Made

See key-decisions in the front matter. In the code and this SUMMARY "D-35" is the decision of 05-CONTEXT; `docs/DECISIONS.md` already has an unrelated D-035 (screen copies for backdrop checks), so the FEATURES row and the D-034 update say "05-CONTEXT D-35".

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The old integration test would have written the real task, and did once**
- **Found during:** Task 1, first `cargo test -p sucrose startup`
- **Issue:** `set_startup_priority_and_scheduler_are_refused_and_change_nothing` is not ignored and sent `SetStartup(Scheduler)`. Against the new `set_startup` it registered the real `\Sucrose\Sucrose.Service` task (the test service's executable) on the maintainer's account, and the parallel `refresh_startup_answers_the_stored_mode` then saw that entry and failed. The task did not exist before (read-only query), so nothing of the maintainer's was overwritten.
- **Fix:** I deleted the task with `schtasks /Delete /TN "\Sucrose\Sucrose.Service" /F` within about a minute, confirmed that neither the task nor the Run value existed, and confirmed that the C# task XML is byte-identical. The test is replaced in the Task 1 commit by `set_startup_priority_is_refused_until_its_plan` (Priority only, writes nothing); the refresh test became `refresh_startup_reports_a_missing_scheduler_task` and skips when an entry of Sucrose's own exists. Every non-ignored test now sends at most Priority or reads.
- **Files modified:** apps/sucrose/tests/portal.rs
- **Committed in:** `e8fdd45c`

**2. [Rule 2 - Missing critical] The C# task name is refused in the platform, not only avoided by the caller**
- **Found during:** Task 1 (threat T-05-16)
- **Fix:** `scheduler_task_parts` returns an error for `\Sucrose\Autorun for Sucrose` in any case, so `enable_scheduler_task`, `disable_scheduler_task` and `scheduler_task_state` cannot act on it with any argument; `scheduler_exe_text` refuses a path with a double quote, a control character or no text. Tests: `scheduler_task_parts_refuse_the_task_of_the_csharp_app`, `scheduler_task_of_the_csharp_app_cannot_be_written_or_removed_through_the_platform`.
- **Committed in:** `e8fdd45c`

### Plan-shape differences (not bugs)

- Commit split: all of `apps/sucrose/tests/portal.rs` (including the ignored real round trip, which the plan lists under Task 2) is in the Task 1 commit, because the old test had to go with the behaviour change; the Portal row, keys and unit tests, which the plan splits between Task 1 step 5 and Task 2, are in the Task 2 commit together.
- `StartupChange::Scheduled` was added next to `Enabled` so the service can tell the two successes apart in logs and tests; `startup_refusal_of` is the name of the `StartupChange` to refusal mapping (`refusal_of` is taken in service.rs).
- `None` always asks every owned mode to remove its entry (a missing entry is success), as the Run value removal already did; Normal now also goes through the read-back, so a Run value whose Task Manager flag cannot be reset is `EntryNotKept` instead of a later "turned off" note.
- A stored Scheduler without its task shows the existing NoEntry text, as the plan says ("the same notes as Normal"); that text ends "Choose Normal to turn it on", which is slightly off for Scheduler. Left as planned; for 05-18 or the text review to decide.

---

**Total deviations:** 2 auto-fixed (1 bug, 1 missing critical), plus the plan-shape differences above.
**Impact on plan:** none on scope; the first one touched the real Task Scheduler for about a minute and was undone.

## Issues Encountered

- A recursive grep over the Cargo registry from WSL took several minutes before I stopped it; later lookups used single files.
- `cargo fmt` rewrote the new files once; no semantic change.

## Known Stubs

None. `StartupRefusal::UacRefused` has its toast and key but nothing sends it until 05-09 (a public variant of a library crate, not dead code).

## Threat Flags

None beyond the plan's register. The only new surface is the Task Scheduler COM connection of T-05-15 and T-05-16, with the mitigations in place: limited run level, interactive token, no password, the action is the service's own executable (never text from IPC), only one task name is written or deleted, the name cannot be the C# one, the folder is never deleted (`grep -c DeleteFolder scheduler.rs` is 0).

## Names later plans rely on

No name was renamed or moved in a way later plans must follow, except the signatures below that 05-09 builds on:
- `StartupOs` is now `enable(&self, mode, exe)`, `disable(&self, mode)`, `state(&self, mode, exe)` (was without `mode`). `startup_info(host, exe, os, legacy_entry, refusal)` has a fifth parameter. 05-09 adds Priority to `OWNED_MODES` and to the three `SystemStartup` arms, and constructs `StartupChange::UacRefused` itself (the plan says so).
- Added: `StartupChange::{Scheduled, SchedulerFailed, EntryNotKept}`, `startup_refusal_of`, `OWNED_MODES`; `autostart::{SCHEDULER_TASK, LEGACY_SCHEDULER_TASK, SCHEDULER_TASK_DESCRIPTION, scheduler_task_parts, scheduler_exe_text, scheduler_action_matches, enable_scheduler_task, disable_scheduler_task, scheduler_task_state}`; `Capabilities.scheduler_startup`; `StartupInfo.refusal`, `StartupRefusal`; Portal `startup_refusal_text`, `startup_title_key`; keys `ApplicationStartup.{SchedulerFailed, EntryNotKept, UacRefused}`; test helper `own_startup_entries()` in tests/portal.rs (a skip guard for real-entry tests).
- Renamed tests: `priority_and_scheduler_are_refused_and_change_nothing` (unit) is `priority_is_refused_and_changes_nothing`; `none_removes_the_entry_and_stores_zero` is `none_removes_every_entry_and_stores_zero`; `refresh_startup_answers_the_stored_mode` is `refresh_startup_reports_a_missing_scheduler_task`; the integration test `set_startup_priority_and_scheduler_are_refused_and_change_nothing` is gone, `set_startup_priority_is_refused_until_its_plan` replaces it (05-09 replaces that in turn).
- IPC: PORTAL_PROTOCOL_VERSION stays 14 (see key-decisions).

## Post-execution review

Not yet run; the orchestrator's reviewers append it.

## Next Phase Readiness

- 05-09 (Priority startup) can add its mode to `OWNED_MODES` and `SystemStartup`, send `StartupRefusal::UacRefused` through `startup_refusal_of`, and replace `set_startup_priority_is_refused_until_its_plan`.
- 05-18 owns the real-machine proofs of TRAY-04 (the ignored tests run again there, S1 and S2 with the maintainer's consent) and the visual check of the Portal row. TRAY-04 is not marked here and UI-04 is partial: `requirements-completed: []`.
- Left for the maintainer: nothing of the ignored tests; both were run here. The standard-user case (A6) is unchecked.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-04*

## Self-Check: PASSED
