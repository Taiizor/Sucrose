---
phase: 05-m4-product-features
plan: 76
subsystem: packaging
tags: [elevation, uac, userinit, pe-imports, knowndlls, xtask, d-054]
requires:
  - phase: 05-m4-product-features
    provides: "05-75 (end of Round D); D-053 Userinit verbs, Platform::run_elevated"
provides:
  - "apps/sucrose-elevate: the elevated helper sucrose-elevate.exe (closed verb set, exit codes of sucrose_platform::userinit, 64 for a bad command line)"
  - "Platform::run_elevated starts the helper beside the running exe; sucrose.exe has no --elevated mode"
  - "cargo xtask check-imports and the CI step that fail on a helper import outside KnownDLLs, ntdll and API sets"
  - "D-054 Accepted with option (a)"
affects: [05-84, 05-87, 05-90, 05-92, 05-98, 05-99]
actuals:
  tokens: 22000
  tasks: 2
  commits: 2
plan_head_before: 94e6149838accafaebbff10df6057d59cc349090
plan_head_after: 40572f367bae579f317d5233fb3e38b5ae5cf447
commits: 2
tech-stack:
  added: []
  patterns:
    - "bin-scoped link arguments for a static VC++ runtime with the UCRT kept as the OS API set (apps/sucrose-elevate/build.rs)"
    - "std-only PE import reader in xtask (PE32 and PE32+, import and delay-load tables)"
key-files:
  created:
    - apps/sucrose-elevate/Cargo.toml
    - apps/sucrose-elevate/build.rs
    - apps/sucrose-elevate/src/main.rs
    - xtask/src/pe_imports.rs
  modified:
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/startup.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows/elevate.rs
    - crates/sucrose-platform/src/os_windows/userinit.rs
    - crates/sucrose-platform/src/userinit.rs
    - xtask/src/main.rs
    - .github/workflows/rust.yml
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md
    - CLAUDE.md
    - Cargo.lock
key-decisions:
  - "D-054 settled in place with option (a) (no new decision number taken; D-063 is still the next free id)"
requirements-completed: []
coverage:
  - id: D1
    description: "The elevated verbs run only in sucrose-elevate.exe; sucrose.exe refuses --elevated with exit 64"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "apps/sucrose-elevate tests::the_helper_takes_only_a_closed_verb; apps/sucrose tests::elevated_is_not_an_argument_of_the_service_any_more"
        status: pass
    human_judgment: false
  - id: D2
    description: "run_elevated starts the helper beside the running exe, a missing helper is an error before any prompt, the token is sucrose.exe beside the helper"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "sucrose-platform os_windows::elevate::tests and os_windows::userinit::tests (3 tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The helper's import table holds only KnownDLLs, ntdll and API sets, proven by cargo xtask check-imports in ci and on the Windows CI legs"
    requirement: SVC-04
    verification:
      - kind: other
        ref: "cargo xtask check-imports target/debug/sucrose-elevate.exe prints ok (run); the CI workflow step was read, not run"
        status: pass
    human_judgment: false
  - id: D4
    description: "A real UAC prompt starting the helper and writing Userinit"
    requirement: SVC-04
    verification: []
    human_judgment: true
    rationale: "Never run by an agent (UAC and HKLM write); proven by the maintainer's Round E steps (05-98, 05-99)"
duration: 12min
completed: 2026-12-15
status: complete
---

# Phase 5 Plan 76: The elevated helper Summary

**The Priority-startup verbs now run in a separate `sucrose-elevate.exe` whose import table is only KnownDLLs, ntdll and API sets (static VC++ runtime), proven by a new `cargo xtask check-imports` in `cargo xtask ci` and the Windows CI legs; D-054 is Accepted with option (a).**

## Performance

- **Duration:** 12 min
- **Started:** 2026-12-15T01:20:40Z
- **Completed:** 2026-12-15T01:32:00Z
- **Tasks:** 2
- **Files modified:** 16 (4 created)

## Accomplishments

- New crate `apps/sucrose-elevate`: `--elevated <verb>` through `ElevatedVerb::parse` and `sucrose_platform::run_verb`, exit 64 for anything else; no log, window, settings or IPC. Its link recipe (static VC++ runtime, dynamic UCRT, asInvoker manifest) linked at the first try (no LNK2038) and the built helper imports KERNEL32, advapi32, ntdll and `api-ms-win-*` only. The same check on `sucrose.exe` names 20 libraries outside the list, which is what the separate helper avoids.
- `Platform::run_elevated` runs `existing_helper(current_exe)` through `runas`; the Userinit token is `service_exe_beside(helper)`, so it is the path the service compares in `userinit_state`.
- `sucrose.exe` lost `Mode::Elevated`, its parse arm, its `main` branch and the `ElevatedVerb` import; `--elevated userinit-add` exits 64.
- `xtask/src/pe_imports.rs` (`imports`, `known_dlls`, `check_against`, `run`) and the task `check-imports`; `cargo xtask ci` builds the helper and checks it after the tests on Windows; `.github/workflows/rust.yml` has a step after Test on the three Windows legs.
- D-054 Accepted (2026-12-15) with a Decision bullet; corrections appended to D-053 and D-058; ARCHITECTURE row and apps mention; the CLAUDE.md workspace line names the helper.

## Task Commits

1. **Task 1: helper crate, platform and service changes** - `0a09a9b9` (feat)
2. **Task 2: import check, CI step, D-054** - `40572f36` (feat)

**Plan metadata:** the docs(05-76) commit that holds this file, STATE.md and ROADMAP.md.

## Files Created/Modified

See the front matter. `xtask/src/pe_imports.rs` is std only (no `std::os::windows`), so its five tests run on Linux and macOS CI legs too.

## Decisions Made

- D-054 option (a), as confirmed by the maintainer on 2026-12-15. No new decision number was taken; the next free id is still D-063.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The named helper tests are `tests::...`, not `main::tests::...`**
- **Found during:** Task 1
- **Issue:** the unit tests of a binary crate's root file are named `tests::<name>`; the plan's filter `main::tests::<name>` matches nothing.
- **Fix:** the verify and my runs use the names `tests::the_helper_takes_only_a_closed_verb` and `tests::the_helper_has_no_log_window_or_settings_call` (both pass). The test names themselves are as planned.

**2. [Rule 3 - Blocking] `cargo xtask ci` builds the helper itself**
- **Found during:** Task 2
- **Issue:** `cargo test --workspace` builds the helper's test harness, not `target/debug/sucrose-elevate.exe`, so the import check could read a missing or stale file.
- **Fix:** `ci()` runs `cargo build -p sucrose-elevate` before the check on Windows; the CI step does the same with the matrix target.

**3. [Rule 2 - Missing critical] `check-imports` also reads the delay-load table and the 32-bit KnownDLLs key**
- **Issue:** a delay-loaded library is still loaded from the executable's folder, and a 32-bit helper (the i686 leg) has its own list.
- **Fix:** `imports` returns import and delay-load names; `known_dlls` unions `KnownDLLs` with the optional `KnownDLLs32`.

**4. [Rule 1 - Docs true] D-058 and ARCHITECTURE said the elevated helper is part of the segment-heap `sucrose.exe` image**
- **Fix:** an appended correction to D-058 (append-only rule), the sentence in ARCHITECTURE, and the workspace line of CLAUDE.md.

**Clippy:** `manual_contains` in the new `is_allowed` was fixed before the commit.

**Total deviations:** 4 (2 Rule 3, 1 Rule 2, 1 docs). **Impact:** none on scope.

## Issues Encountered

- A bad `--elevated` command line to `sucrose.exe` now takes the normal usage-error path (it starts the log and exits 64), where it used to end quietly. I ran the exit-64 check with `SUCROSE_DATA_DIR` set to a scratch folder under `target/`. A new Round E plan that wants the service to stay silent on this argument would have to restore a special case; none needs it.

## What I ran and what I only read

- Ran: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` (clean), `cargo xtask ci` (exit 0; 3904 passed, 0 failed across the workspace, then the helper build and `check-imports` printed `ok`), the six Task 1 tests and five `pe_imports` tests by name, the platform helper tests 20 times (20 of 20 pass), `sucrose-elevate.exe --elevated not-a-verb` (64) and `sucrose.exe --elevated userinit-add` (64, after the rebuild, scratch data dir), `cargo xtask check-imports` on the helper (ok) and on `sucrose.exe` (20 refused), a byte search that the helper holds the asInvoker manifest.
- Only read: `.github/workflows/rust.yml` (the new step runs in CI after the maintainer pushes; the `target/<triple>/debug` path for the i686 leg follows the matrix and is unproven), the Linux and macOS compile of the new crate and the xtask module (the code is platform-neutral and the `unsupported` backend answers `run_verb`; no Docker or CI run).
- Not run, by design: any real UAC prompt, `ShellExecuteExW`, or HKLM write; the helper was never run with a real verb. No test touches the registry, the shell or a process of another program, so no 20-run loop beyond the one above was needed.

## Names later plans rely on

- `sucrose_platform::ELEVATE_EXE` (`"sucrose-elevate.exe"`)
- `os_windows::elevate::{helper_beside, existing_helper}` (`pub(crate)`); `os_windows::userinit::service_exe_beside`
- `apps/sucrose-elevate` (`parse_args`, `EXIT_USAGE` = 64); new verbs of 05-84, 05-87 and 05-90 go into `ElevatedVerb` and are run by this helper; their exit codes are those of `sucrose_platform::userinit` (0 done, 2 refused, 3 not kept, 4 registry, 5 not elevated) and 64 for usage
- `cargo xtask check-imports <exe>...` (`xtask/src/pe_imports.rs`: `imports`, `known_dlls`, `check_against`, `run`); a new elevated verb that adds a dependency re-runs it through `cargo xtask ci`
- Dev and test trees build both exes: `cargo build -p sucrose -p sucrose-elevate`
- Helper tests are named `tests::the_helper_takes_only_a_closed_verb` and `tests::the_helper_has_no_log_window_or_settings_call`; platform tests `the_token_is_the_service_beside_the_helper`, `the_elevated_process_is_the_helper_beside_the_running_exe`, `a_missing_helper_is_an_error_before_any_prompt`; service test `elevated_is_not_an_argument_of_the_service_any_more`

## Known Stubs

None.

## Threat Flags

None beyond the plan's register (T-05-155 and T-05-156 mitigated; T-05-157 accepted as planned).

## Requirements

`requirements-completed: []`: the plan builds its part of SVC-04 and marks nothing; 05-98 and 05-99 mark it.

## Next Phase Readiness

Ready for 05-77. No blocker. The package plan (05-92) must ship both executables and the maintainer's first Round E push shows whether the CI step passes on all three Windows legs.

## Self-Check: PASSED

- Files exist: apps/sucrose-elevate/{Cargo.toml,build.rs,src/main.rs}, xtask/src/pe_imports.rs.
- Commits exist: 0a09a9b9, 40572f36.
