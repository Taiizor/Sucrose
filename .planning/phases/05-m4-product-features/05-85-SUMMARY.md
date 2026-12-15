---
phase: 05-m4-product-features
plan: 85
subsystem: platform
tags: [windows, installer, uninstaller, shortcut, registry, process, sucrose-platform]
requires:
  - phase: 05-m4-product-features
    provides: "05-84 (the Stay Awake override); the autostart, scheduler and gpu modules of sucrose-platform"
provides:
  - "sucrose_platform::install: the installer's and uninstaller's OS calls with pure rules (is_under, UninstallValues)"
  - "the two C# start-entry reads (present, absent or an error) and their two removals, reached only through the install module"
  - "GPU-preference removal by whole folder prefix"
affects: [05-86, 05-87, 05-88, 05-89, 05-90, 05-91, 05-98, 05-99]
actuals:
  tokens: 23900
  tasks: 2
  commits: 4
plan_head_before: cae3c2e55581e9b9ef76f7351531169eaf7a696d
plan_head_after: 5502ccf58e810f97cefea45a757bf8a7252ceef6
tech-stack:
  added: []
  patterns:
    - "pure rule in the all-OS module, OS call in os_windows::install, Unsupported stub in unsupported::install"
    - "a TaskName constructor for the one fixed C# task name, used by one function only"
key-files:
  created:
    - crates/sucrose-platform/src/install.rs
    - crates/sucrose-platform/src/os_windows/install.rs
  modified:
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/src/autostart.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_windows/autostart.rs
    - crates/sucrose-platform/src/os_windows/gpu.rs
    - crates/sucrose-platform/src/os_windows/known_folders.rs
    - crates/sucrose-platform/src/os_windows/scheduler.rs
    - crates/sucrose-platform/src/unsupported.rs
    - docs/ARCHITECTURE.md
key-decisions:
  - "Win32_Storage_FileSystem added to the windows features of sucrose-platform: IShellLinkW::GetPath is gated on it (no package change, Cargo.lock untouched)"
  - "processes_under never lists the calling process and terminate refuses it, so a setup that runs inside the folder cannot end itself"
  - "delete_after_exit waits with ping -n 4 (about 3 s, needs no input) and refuses a path with a quote, percent sign, wildcard or control character, or a folder (del of a folder deletes its files)"
requirements-completed: []
coverage:
  - id: D1
    description: "Processes are found by full image path inside a folder (never by name) and ended by pid"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/os_windows/install.rs#a_process_started_from_a_folder_is_found_and_ended"
        status: pass
    human_judgment: false
  - id: D2
    description: "A shortcut is made, read back and removed; the install folders are named; delete after exit removes a file"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/os_windows/install.rs#a_shortcut_is_made_read_and_removed"
        status: pass
      - kind: unit
        ref: "crates/sucrose-platform/src/os_windows/install.rs#delete_after_exit_removes_the_file"
        status: pass
      - kind: unit
        ref: "crates/sucrose-platform/src/os_windows/install.rs#the_install_folders_are_named"
        status: pass
    human_judgment: false
  - id: D3
    description: "The Apps and features values carry the legacy names and types, and both uninstall strings name the uninstall mode"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/install.rs#the_uninstall_values_are_the_legacy_names_and_types"
        status: pass
    human_judgment: false
  - id: D4
    description: "The registry writes and removals (Uninstall entry, Run value, C# task, real GPU values) are not run against the real machine; only their value model, name rules and answer mapping are proven"
    requirement: SVC-04
    verification: []
    human_judgment: true
    rationale: "D-08 forbids a test from touching the maintainer's real keys and task; the Sandbox trials of 05-98 and 05-99 prove them on a clean machine"
duration: 20 min
completed: 2026-12-15
status: complete
---

# Phase 5 Plan 85: Installer OS calls Summary

**`sucrose_platform::install`: shortcuts through IShellLinkW, the HKCU Apps and features entry with legacy names and types, processes found and ended by full image path, GPU-preference removal by whole folder, the C# start entries as honest reads and fixed-name removals, and a delete after exit.**

## Performance

- **Duration:** 20 min
- **Started:** 2026-12-15T05:22:39Z
- **Completed:** 2026-12-15T05:42:15Z
- **Tasks:** 2
- **Files modified:** 12

## Accomplishments

- Pure rules on every OS: `is_under` (case-insensitive, whole folder names, forward slash taken as backslash, no `..`, an empty or drive-root prefix chooses nothing), `UninstallValues::entries` (the 16 legacy values; `UninstallString` is the quoted setup path plus ` --uninstall`, `QuietUninstallString` plus ` --uninstall -s`).
- Windows calls: `create_shortcut`, `shortcut_target`, `remove_shortcut` (only a `.lnk` file), `install_folders`, `write_uninstall_entry`, `read_uninstall_entry`, `remove_uninstall_entry` (only `UNINSTALL_SUBKEY`), `processes_under`, `terminate`, `wait_gone`, `delete_after_exit`.
- The C# start entries: `legacy_run_value_exists` and `legacy_scheduler_task_exists` answer present, absent or an error (`task_query_answer` maps the exit code of the existing `schtasks /Query`; no exit code is an error); `remove_legacy_run_value` and `remove_legacy_scheduler_task` (`TaskName::legacy()`, used by `delete_legacy_task` alone; every other task call still refuses the C# name). `legacy_entry` keeps its Portal hint (false on an error of either read).
- `remove_gpu_preferences_under(prefix)` deletes the values `is_under` chooses and returns their names.
- macOS and Linux: `unsupported::install` stubs (Unsupported; the two reads answer `Ok(false)`).

## Task Commits

1. **Task 1 RED:** `f5830bc1` (test)
2. **Task 1 GREEN:** `f4ea5cc5` (feat)
3. **Task 2 RED:** `eea3b513` (test)
4. **Task 2 GREEN:** `5502ccf5` (feat)

## Names later plans rely on

- Module `sucrose_platform::install`: `UNINSTALL_SUBKEY`, `SHORTCUT_NAME`, `DISPLAY_NAME`, `PUBLISHER`, `CONTACT`, `PROJECT_URL`, `COMMENTS`, `UNINSTALL_ARGUMENT`, `InstallFolders { local_app_data, desktop, programs }`, `UninstallValue { Text, Dword }`, `UninstallValues { display_version, setup_path, install_location, display_icon, estimated_size_kb }` with `entries()`, `UninstallEntry { display_version, install_location, uninstall_string, display_icon }`, `ProcessInfo { pid, image }`, `is_under(&str, &str)`, and the functions `create_shortcut`, `shortcut_target`, `remove_shortcut`, `install_folders`, `write_uninstall_entry`, `read_uninstall_entry`, `remove_uninstall_entry`, `processes_under(&Path)`, `terminate(u32)`, `wait_gone(&[u32], Duration) -> Result<bool, _>`, `remove_gpu_preferences_under(&Path) -> Result<Vec<String>, _>`, `remove_legacy_run_value`, `remove_legacy_scheduler_task`, `legacy_run_value_exists`, `legacy_scheduler_task_exists`, `delete_after_exit(&Path)`.
- `sucrose_platform::autostart::LEGACY_RUN_VALUE` (new, "Sucrose"); `os_windows::autostart::legacy_run_value_exists`, `legacy_task_exists`, `remove_legacy_run_value`, `task_query_answer`; `os_windows::scheduler::delete_legacy_task`; `os_windows::gpu::remove_preferences_under`; `os_windows::known_folders::install_folders`.
- Tests: `install::tests::is_under_compares_case_insensitively_on_whole_folder_names`, `gpu_values_are_chosen_by_whole_folder_prefix`, `the_uninstall_values_are_the_legacy_names_and_types`, `only_the_sucrose_uninstall_key_can_be_named`, `the_legacy_entries_are_the_csharp_names`; `os_windows::install::tests::*` (seven); `os_windows::autostart::tests::the_legacy_task_query_answer_is_present_absent_or_unknown`; `os_windows::scheduler::tests::the_legacy_task_name_is_the_csharp_task_and_only_the_fixed_one`; `os_windows::gpu::tests::removing_by_prefix_deletes_only_the_values_inside_the_folder`.
- `processes_under` never lists the calling process; the caller passes a folder it chose itself.

## Deviations from Plan

**1. [Rule 3 - Blocking] Win32_Storage_FileSystem feature on the windows dependency of sucrose-platform**
- **Found during:** Task 1
- **Issue:** `IShellLinkW::GetPath` (needed by `shortcut_target`) is compiled only with that feature; the build failed without it.
- **Fix:** one feature line in `crates/sucrose-platform/Cargo.toml` (not in the plan's file list). No package or pin changed; `Cargo.lock` is unchanged.
- **Commit:** f4ea5cc5

**2. [Plan variation] Task 2's placeholder functions were committed in Task 1**
- The install module had to compile in Task 1, so `remove_legacy_run_value`, the `legacy_*_exists` reads, `delete_legacy_task` and `remove_preferences_under` were placeholders in `f4ea5cc5` and became real in `5502ccf5`.

**3. [Plan variation] Extra tests and scratch names**
- Added `terminate_refuses_the_calling_process`, `the_delete_command_names_one_quoted_path`, `the_legacy_task_name_is_the_csharp_task_and_only_the_fixed_one` and `removing_by_prefix_deletes_only_the_values_inside_the_folder` (a scratch HKCU key under `Software\SucroseTest` named with the process id, the pattern of the existing GPU tests, removed on drop; the real DirectX key is never opened).
- Tests use `target/<tag>-<pid>/` folders removed on drop instead of the fixed `target/85-*` names (common note 14).

**Total deviations:** 1 auto-fixed (Rule 3), 2 plan variations. **Impact:** none on scope.

## TDD notes

- The RED evidence is the libtest output (`target/vlog/85-1-red.log`, `85-2-red.log`): the named tests failed on their assertions (an `is_under` stub returning false, `entries` returning an empty list, placeholders returning Unsupported). The format-based classifier does not read libtest output, so no `RED_EVIDENCE_OK` was produced; the semantic check was reading the panics.
- `gpu_values_are_chosen_by_whole_folder_prefix` (needs `is_under`, shipped with Task 1) was already green at its Task 2 RED commit, and `only_the_sucrose_uninstall_key_can_be_named` tests constants, so it passed at the first RED.

## What was run and what was only read

- Run: the ten named tests of the two tasks (each `... ok`); `cargo test -p sucrose-platform --lib` 20 times in a row (302 passed, 0 failed each time); `cargo clippy -p sucrose-platform --all-targets -- -D warnings` on Windows; the same clippy and the crate's tests on Linux in the Docker harness (clean, all passed); `cargo fmt --all`; `cargo xtask ci` (exit 0, 4051 passed, 0 failed across its test binaries). After the loop no `sucrose-test-process` process was left and no `target/85-*` folder remained.
- Only read, never run: the real `write_uninstall_entry`, `read_uninstall_entry`, `remove_uninstall_entry`, `remove_gpu_preferences_under` on the real key, `remove_legacy_run_value`, `remove_legacy_scheduler_task`, `legacy_run_value_exists`, `legacy_scheduler_task_exists`, `create_shortcut` outside `target/`, `processes_under` outside `target/`. The macOS build was not compiled here (no target installed); the Linux one was.
- The maintainer's install, startup task, Run and Uninstall keys, shortcuts and UserGpuPreferences were not touched; `install_folders()` was read in one test that checks the folders are absolute directories (values not recorded).

## Issues Encountered

None. Linux clippy prints a manifest warning (unused dependency `tracing` of sucrose-platform) that is not from this plan and not an error.

## Known Stubs

None.

## Threat Flags

None beyond the plan's threat model (T-05-177, 178, 179, 236, 237 are mitigated as planned: image-path matching, whole-folder prefix tests, one quoted path for cmd.exe, both uninstall strings carry `--uninstall`, the reads never answer "absent" for "cannot tell").

## Next Phase Readiness

05-86 onward can call the install module from `apps/sucrose-setup`. SVC-04 is marked by 05-98 or 05-99, not here.

## Self-Check: PASSED

- Files exist: install.rs and os_windows/install.rs under crates/sucrose-platform/src.
- Commits f5830bc1, f4ea5cc5, eea3b513, 5502ccf5 are ancestors of HEAD.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-15*
