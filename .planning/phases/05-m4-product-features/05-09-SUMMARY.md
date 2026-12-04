---
phase: 05-m4-product-features
plan: 09
subsystem: platform
tags: [startup, priority, userinit, uac, elevation, winlogon, tray-04]

requires:
  - phase: 05-m4-product-features
    provides: "05-08 mode-aware StartupOs (enable, disable, state, exists), startup::run on the startup-change worker, StartupChange/StartupRefusal with UacRefused, OWNED_MODES, the four SystemStartup arms"
provides:
  - "sucrose_platform::userinit: the pure Userinit transforms (add_token, remove_tokens, has_token, has_userinit, same_path, quote_if_needed), apply_with over UserinitStore (read, backup, write, read back, restore), run_verb_with, ElevatedVerb, UserinitError, the EXIT_* codes, elevate_result, iso_utc, current_value"
  - "os_windows/elevate.rs run_elevated (ShellExecuteExW runas, wait 60 s, ERROR_CANCELLED to UacRefused); os_windows/userinit.rs (HKLM Winlogon in the 64-bit view, backup key, is_elevated, run_verb)"
  - "Platform::{run_elevated, userinit_state}, Capabilities.priority_startup, ElevateError, PlatformError::Elevate, sucrose_platform::{run_verb, run_elevated, userinit_state}"
  - "sucrose.exe --elevated userinit-add|userinit-remove (exit 0, 2, 3, 4, 5; usage 64)"
  - "startup.rs: Priority is a mode with an entry; StartupChange::UacRefused replaces Refused; remove_all_startup_entries"
  - "service.rs: a closing service waits for a startup request for at most 20 s"
  - "docs/DECISIONS.md D-053; docs/FEATURES.md startup row"
affects: [05-10, 05-18]

actuals:
  tokens: 29100
  tasks: 2
  commits: 2

commits: 2
plan_head_before: f3c692144238582aca540e0d332b8c6bc192e7b4
plan_head_after: 7cfde4d216920dd9b89ff82340063cce725218d1

tech-stack:
  added: []
  patterns:
    - "A machine-wide registry change as a sequence over a store trait (read, backup, write, read back, restore), tested with an in-memory store on every OS; the registry implements the trait"
    - "A closed verb set for the elevated process; the elevated process takes no path and derives its own"
    - "An entry that costs a permission prompt is changed last, only when it is there, and never asked for when nothing would change"

key-files:
  created:
    - crates/sucrose-platform/src/userinit.rs
    - crates/sucrose-platform/src/os_windows/elevate.rs
    - crates/sucrose-platform/src/os_windows/userinit.rs
    - crates/sucrose-platform/tests/userinit.rs
  modified:
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/autostart.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_windows/autostart.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/src/os_linux.rs
    - crates/sucrose-platform/src/os_macos.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/startup.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/portal.rs
    - docs/FEATURES.md
    - docs/DECISIONS.md

key-decisions:
  - "D-053 (docs/DECISIONS.md): the startup modes, the Scheduler task name and Priority through Userinit with its hardening and accepted risks"
  - "A token is recognised as userinit.exe by its file name, not by 'ends with userinit.exe' (a token like notuserinit.exe does not count)"
  - "A path that holds a comma, a double quote, a control character or no folder is refused (BadPath): a comma would split the token"
  - "Priority's removal is asked for only when the token is there; choosing Priority again with its token there writes nothing and asks nothing"
  - "A closing service waits for a startup request at most 20 s (STARTUP_EXIT_TIMER 10)"

patterns-established:
  - "Pattern: Priority is the last of OWNED_MODES, so the cheap entries are changed before the one that asks"

requirements-completed: []

coverage:
  - id: D1
    description: "The Userinit transforms and the hardened apply sequence (backup before write, restore on a read-back mismatch, no write when unchanged or without a userinit.exe token)"
    requirement: TRAY-04
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/userinit.rs#userinit_apply_backs_up_before_writing"
        status: pass
      - kind: unit
        ref: "crates/sucrose-platform/src/userinit.rs#userinit_apply_restores_the_original_on_a_read_back_mismatch"
        status: pass
      - kind: integration
        ref: "crates/sucrose-platform/tests/userinit.rs (10 vectors)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The elevated mode takes only the two fixed verbs and an un-elevated process writes nothing"
    requirement: TRAY-04
    verification:
      - kind: unit
        ref: "apps/sucrose/src/main.rs#elevated_refuses_an_unknown_verb_a_path_and_an_extra_argument"
        status: pass
      - kind: other
        ref: "target/debug/sucrose.exe --elevated userinit-add (un-elevated): exit 5, Userinit unchanged"
        status: pass
    human_judgment: false
  - id: D3
    description: "Mode changes with elevation: refused prompt, leaving Priority refused, read-back mismatch, Priority to None, remove_all_startup_entries (fake OS)"
    requirement: TRAY-04
    verification:
      - kind: unit
        ref: "apps/sucrose/src/startup.rs#leaving_priority_refused_takes_the_task_back"
        status: pass
    human_judgment: false
  - id: D4
    description: "The real elevation prompt, the real HKLM write with its backup key, the read-back and switching back to the original value, and that Windows starts Sucrose at sign-in from the value"
    requirement: TRAY-04
    verification: []
    human_judgment: true
    rationale: "Only the maintainer's own UAC prompt may write HKLM (05-18 step S3); nothing in this plan raised a prompt or wrote the real value"

duration: 15min
completed: 2026-12-04
status: complete
---

# Phase 5 Plan 09: Priority startup through a typed elevated verb Summary

**Priority startup: sucrose.exe --elevated userinit-add|userinit-remove through Windows' own UAC prompt (ShellExecuteExW runas) appends or removes Sucrose's own path in the Winlogon Userinit value, with a pure token transform, a backup key, a read-back with restore, exact removal, and a bounded exit wait for a prompt left open.**

## Performance

- **Duration:** about 15 min of executor time (tool time only; the workspace gate took about 4 min of it)
- **Started:** 2026-12-04T04:37:15Z
- **Completed:** 2026-12-04T04:56:30Z
- **Tasks:** 2
- **Files modified:** 17 (4 created)

## Accomplishments

- The pure side (`crates/sucrose-platform/src/userinit.rs`, every OS): `add_token` keeps every token, its order and the trailing comma, errors with `NoUserinit` when no token is `userinit.exe` and with `BadPath` for a path that would break the value, quotes a path with a blank, and returns the value as it is when the token is there. `remove_tokens` drops only tokens equal to Sucrose's path (quotes, ASCII case, `.exe`/`.dll` spelling normalised) and leaves the C# Launcher's token. `apply_with` over `UserinitStore` is the one sequence: read, compute, return when unchanged, refuse a result without a `userinit.exe` token, backup, write, read back, write the original again on a mismatch.
- The Windows side: `run_elevated` (`ShellExecuteExW` with `runas`, hidden, 60 s wait, exit code mapped to `ElevateError`, `ERROR_CANCELLED` to `UacRefused`), the HKLM Winlogon read, write and backup (`HKLM\Software\Sucrose\UserinitBackup` values `Userinit` and `Saved`) in the 64-bit view, `is_elevated` from the token, `run_verb`.
- `sucrose.exe --elevated <verb>` is routed before the log and the service: it opens no window, writes no log and reads no settings; a path, an unknown verb or an extra argument is refused (exit 64, also without a log).
- `startup.rs`: Priority is the last of `OWNED_MODES`; a refused prompt ends as `UacRefused` and a read-back mismatch as `EntryNotKept` with nothing else changed; leaving Priority writes the new entry first, removes the cheap entries, asks last, and a refusal takes the new entry back and keeps Priority; a token that is not there is never removed through a prompt, and Priority chosen again with its token there asks nothing. `remove_all_startup_entries` exists for Round E.
- `service.rs`: a closing service waits for a startup request for at most 20 s.
- D-053 in `docs/DECISIONS.md`; the startup row and the legacy-problems row of `docs/FEATURES.md`.

## Task Commits

1. **Task 1: Priority through a typed elevated verb** - `74c60df5` (feat)
2. **Task 2: Mode changes with elevation, remove_all_startup_entries and the docs** - `7cfde4d2` (feat)

## What ran and what was only compiled

Ran:
- `cargo test -p sucrose-platform --test userinit`: 10 passed, 1 ignored (the real-value test). `cargo test -p sucrose-platform --lib userinit`: 11 passed, among them the four named in the plan, all `... ok`.
- The ignored `the_real_userinit_value_round_trips_through_the_transforms` (read-only): 1 passed. **The real Userinit value it read is `C:\WINDOWS\system32\userinit.exe,`** (the Windows default). It was read through the transforms only in memory; nothing was written.
- `cargo test -p sucrose startup`: 54 unit tests passed in the binary, among them the six named in the plan (`priority_from_normal_adds_the_token_then_removes_the_run_value`, `priority_refused_keeps_the_run_value_and_run_startup`, `leaving_priority_refused_takes_the_task_back`, `priority_to_none_removes_the_token`, `priority_read_back_mismatch_is_entry_not_kept`, `remove_all_startup_entries_asks_for_uac_only_when_the_token_is_present`, each named `ok` in `target/vlog/09-6.log`). `cargo test -p sucrose elevated`: 3 passed.
- The tracer's scratch check, after confirming the session token is not elevated (`IsInRole(Administrator)` was False): `target/debug/sucrose.exe --elevated userinit-add` exited **5** and the Userinit value read before and after was identical; `--elevated C:\x` exited **64**. `HKLM\Software\Sucrose` does not exist before or after.
- A mutation check of the Task 2 tests: with `removal_failure` always answering Failed and `needs_removal` always true, nine startup tests failed (among them `leaving_priority_refused_takes_the_task_back`, `priority_to_none_refused_changes_nothing` and the remove_all test); the source was restored and the tests pass again.
- `cargo fmt --all --check` clean; `cargo clippy --workspace --all-targets -- -D warnings` clean (Windows toolchain); `cargo test --workspace --no-fail-fast`: **2941 passed, 0 failed, 77 suites** (2909 and 76 before). The first `cargo xtask ci` run failed once on the known load-sensitive `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once`; it passed alone (1.55 s) and in the second full run.
- After the run: no Sucrose process is left, the Userinit value is unchanged, there is no `Sucrose.Service` Run value and no `\Sucrose\Sucrose.Service` task.

Only compiled or only read (not run):
- `run_elevated` and the whole `ShellExecuteExW` `runas` path: no prompt was raised, by design. `os_windows/userinit.rs` `RegistryStore::write` and `write_backup` (the HKLM write and the backup key): compiled, never run; the write path is proven only against the in-memory store. `userinit_state` and `SystemStartup`'s Priority arms on the real registry: compiled; the registry read itself ran through the ignored test (`read_userinit`).
- Code under non-Windows `cfg` (`unsupported.rs` `userinit_value` and `run_verb`, the `os_linux` and `os_macos` re-exports, the `Platform` defaults): not compiled here (only the Windows toolchain exists). I kept every item used on all OSes (the new `unsupported` functions are used by `userinit::current_value` and `run_verb`), so I expect Linux and macOS clippy to be clean; CI shows it.

Left for the maintainer (05-18 step S3, with their consent at that step): accept the prompt and read the value with the token and the backup key; refuse the prompt and see nothing change; switch back and see the original value read back identical; leave the prompt open and close the service (the 20 s bound); that Windows starts Sucrose at sign-in from the value (not checked in Round A). TRAY-04 is therefore not marked here (it is marked by 05-18).

## Files Created/Modified

- `crates/sucrose-platform/src/userinit.rs` - the pure transforms, the apply sequence, the verbs and exit codes
- `crates/sucrose-platform/src/os_windows/elevate.rs` - `run_elevated` through `runas`
- `crates/sucrose-platform/src/os_windows/userinit.rs` - the HKLM read, backup, write, token check, `run_verb`
- `crates/sucrose-platform/tests/userinit.rs` - vectors and the ignored read-only real-value test
- `crates/sucrose-platform/src/lib.rs`, `autostart.rs`, `os_windows.rs`, `os_windows/autostart.rs`, `unsupported.rs`, `os_linux.rs`, `os_macos.rs` - the API, capability and wiring
- `apps/sucrose/src/main.rs`, `startup.rs`, `service.rs`, `tests/portal.rs` - the elevated mode, Priority in the startup flow, the bounded exit wait, the removed integration test
- `docs/FEATURES.md`, `docs/DECISIONS.md` - the startup row, the legacy row, D-053

## Decisions Made

D-053 as written in `docs/DECISIONS.md`. Beyond it: token recognition by file name; a path with a comma, a quote, a control character or no folder is refused; Priority is the last owned mode; a closing service waits for a startup request 20 s at most.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Critical] The service exit waited for a startup request without a limit**
- **Found during:** Task 1 (orchestrator note on the 05-08 review: decide and test what Exit does while a UAC prompt is open)
- **Issue:** `may_exit` held the exit for as long as a startup request ran, and a request behind a UAC prompt waits for the user.
- **Fix:** `STARTUP_EXIT_TIMER` (10) and `STARTUP_EXIT_WAIT_MS` (20 s): when the service is ready to exit and only the startup request holds it, the timer is armed once; when it fires the service exits with a warning. Pure helpers `startup_holds_exit` and `arm_startup_exit_wait` with the test `the_exit_waits_for_a_startup_request_only_for_a_bounded_time`. Not in the plan's file list (`service.rs`).
- **Files modified:** apps/sucrose/src/service.rs
- **Committed in:** 74c60df5

**2. [Rule 2 - Missing Critical] A token that is not there must never cost a prompt, and refusal needs its own mapping**
- **Found during:** Task 1
- **Issue:** `choose` and `remove_all` called `disable` on every other mode, which for Priority raises a UAC prompt, and re-chosen Priority would prompt for nothing; a refused prompt would have been reported as Failed.
- **Fix:** `needs_removal` (Priority only when present), `removal_failure` (UacRefused), the write of Priority skipped when its token is there, UacRefused and NotKept mapped before the state check. Tests in Task 2.
- **Files modified:** apps/sucrose/src/startup.rs
- **Committed in:** 74c60df5

**3. [Rule 3 - Blocking] A bad elevated command line must not write a log**
- **Found during:** Task 1
- **Issue:** the existing error branch of `main` starts the service log before it returns the usage code; the tracer check `--elevated C:\x` would have written to the real data folder.
- **Fix:** an error whose first argument is `--elevated` returns the usage code (64) without a log.
- **Files modified:** apps/sucrose/src/main.rs
- **Committed in:** 74c60df5

**4. [Rule 3 - Blocking] The plan's staged-item convention does not exist in service.rs**
- **Found during:** Task 2
- **Issue:** the plan names `#[allow(dead_code, reason = ...)]` "as in apps/sucrose/src/service.rs"; no such attribute is there.
- **Fix:** `remove_all_startup_entries` carries `#[allow(dead_code, reason = "called by the Round E installer migration (D-05) and uninstaller (D-10)")]` as the plan's text gives it; clippy -D warnings is clean.
- **Files modified:** apps/sucrose/src/startup.rs
- **Committed in:** 7cfde4d2

**5. [Plan shape] The behaviour logic of Task 2 is in the Task 1 commit**
- **Issue:** Task 1's step 6 (the Priority arm, the refusal, leaving Priority) is the logic Task 2's tests describe, so the Task 2 tests could not be written first against missing logic. I wrote them after and proved they detect a break with a mutation (see above) instead of a RED run.

### Additions beyond the plan's names

- `PlatformError::Elevate(ElevateError)` (so `StartupOs` keeps its error type), `UserinitError` with `NotKept` and `BadPath`, `Applied`, `has_userinit`, `current_value`, `elevate_result`, `iso_utc`, `run_verb_with` (the injectable core of `run_verb`, so the not-elevated refusal is proved with a store that records every call).
- Non-Windows `run_verb` answers `EXIT_NOT_ELEVATED` (5): there is no value to change.
- More tests than named: `userinit_a_failed_backup_leaves_the_value_alone`, `userinit_without_a_userinit_token_is_never_written`, `userinit_a_process_that_is_not_elevated_touches_nothing`, the exit-code mapping, `priority_to_none_refused_changes_nothing`, `priority_without_a_token_never_asks_for_a_prompt_on_other_changes`, `priority_chosen_again_with_its_token_there_asks_nothing`, `elevated_is_routed_before_the_log_and_the_service`.

---

**Total deviations:** 4 auto-fixed (2 Rule 2, 2 Rule 3) plus the plan-shape note
**Impact on plan:** All are correctness or safety requirements of Priority; no scope beyond the elevated path.

## Issues Encountered

- A second SetStartup while one runs is answered at once with the stored mode (05-08's rule). With a UAC prompt that window is as long as the prompt; the existing test with a blocking OS covers the rule, and I added nothing for the prompt case.
- When the service exits at the 20 s bound while the prompt is still open and the user accepts it afterwards, the elevated step may still write the token (whether Windows keeps the pending elevation after the requesting process ends was not checked), and the setting is not saved: the token exists without RunStartup 2 until the mode is chosen again. The Portal reads only the stored mode's entry, so it would not show it. Recorded in FEATURES and D-053; the maintainer can look at it at 05-18.
- The Portal still lists Priority as "later" (Portal rows are 05-10); until then no Portal action reaches the new path, and every test sends Priority only to a fake OS.

## User Setup Required

None - no external service configuration required.

## Names later plans rely on

- Kept: `OWNED_MODES` (now three modes, Priority last), `StartupOs` (four methods, unchanged), `startup::run`, `StartupRequests`, `StartupChange` with `UacRefused` in place of `Refused` (removed: no caller), `startup_refusal_of` (UacRefused now returns Some), `PORTAL_PROTOCOL_VERSION` 14 unchanged.
- Added: `sucrose_platform::{ElevatedVerb, ElevateError, run_verb, run_elevated, userinit_state}`, `sucrose_platform::userinit::*`, `Capabilities.priority_startup` (05-10 reads it for the Priority option), `PlatformError::Elevate`, `startup::remove_all_startup_entries(os, exe)` (a worker, never a loop), `STARTUP_EXIT_TIMER` (10) and `STARTUP_EXIT_WAIT_MS`.
- Removed: `StartupChange::Refused` and the integration test `set_startup_priority_is_refused_until_its_plan`.
- Registry: `HKLM\Software\Sucrose\UserinitBackup` (values `Userinit`, `Saved`), written only by the elevated verb; the Round E uninstaller removes it with the token.
- Timers 1 to 10 are taken in the service loop.

## Threat Flags

None beyond the plan's register (T-05-17 to T-05-21): the elevated command line is the closed verb set, the elevated process takes no path, and a bad elevated command line writes nothing and no log.

## Known Stubs

None.

## Next Phase Readiness

05-10 can read `Capabilities.priority_startup` and add the Priority option, its confirmation dialog and notes. 05-18 step S3 is the real-machine proof of this plan.

## Self-Check: PASSED

Created files exist (`userinit.rs`, `elevate.rs`, `os_windows/userinit.rs`, `tests/userinit.rs`); commits `74c60df5` and `7cfde4d2` are ancestors of HEAD; `git rev-list --count` from the recorded base is 2.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-04*
