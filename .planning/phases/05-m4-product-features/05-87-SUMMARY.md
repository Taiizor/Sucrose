---
phase: 05-m4-product-features
plan: 87
subsystem: installer
tags: [installer, migration, csharp, startup, userinit, elevation, consent, sucrose-setup, sucrose-platform]
requires:
  - phase: 05-m4-product-features
    provides: "05-85 (sucrose_platform::install reads and removals of the C# entries, shortcuts, Uninstall entry, GPU values); 05-86 (the silent install engine, Layout, CLASSIC_FOLDERS); 05-76/05-84 (the closed verb set of sucrose-elevate)"
provides:
  - "ElevatedVerb::UserinitReplaceLegacy (userinit-replace-legacy), userinit::replace_legacy_token and sucrose_platform::run_elevated_at"
  - "sucrose_setup::{migrate, startup, shell, consent}: the classic folders in the swap, the D-05 startup conversion, the shortcuts and Uninstall entry, the installer consent answer"
affects: [05-88, 05-89, 05-90, 05-98, 05-99]
requirements-completed: []
actuals:
  tokens: 32300
  tasks: 2
  commits: 6
plan_head_before: 17354937fca4492826b92524ab9fa40b6b7b27ce
plan_head_after: cab82ba00c932c4eb455802378719caf78b123fb
tech-stack:
  added: []
  patterns:
    - "the migration reaches the machine only through InstallOs (12 new calls); every test runs on a temp root with a recording fake and never calls a real removal, write, read or prompt"
    - "irreversible step first with a clean refusal: the one UAC prompt runs before any other startup change, so a refused prompt changes nothing"
key-files:
  created:
    - apps/sucrose-setup/src/migrate.rs
    - apps/sucrose-setup/src/startup.rs
    - apps/sucrose-setup/src/shell.rs
    - apps/sucrose-setup/src/consent.rs
    - apps/sucrose-setup/tests/migrate.rs
  modified:
    - apps/sucrose-setup/src/install.rs
    - apps/sucrose-setup/src/lib.rs
    - apps/sucrose-setup/Cargo.toml
    - apps/sucrose-setup/tests/install.rs
    - crates/sucrose-platform/src/userinit.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_windows/userinit.rs
    - crates/sucrose-platform/src/os_windows/elevate.rs
    - crates/sucrose-platform/tests/userinit.rs
    - apps/sucrose-elevate/src/main.rs
    - docs/ARCHITECTURE.md
    - Cargo.lock
key-decisions:
  - "Shortcut and Uninstall-entry failures after the new service ran and the startup entry moved are warnings in InstallReport.warnings, not a rollback (a rollback then could not bring the removed C# entries back)"
  - "detect_legacy_entry returns a LegacyEntry of three flags (every C# entry found is removed); the Rust entry is written in the mode of the first found, Priority before Scheduler before Normal"
  - "consent::store takes the legacy data folder as an argument (store(data_dir, legacy_data_dir, choice)) so tests never name the real profile"
patterns-established:
  - "Stage order of a classic install: Unpacking, Checking, Closing, ReplacingClassic, Finishing, MovingStartup, Shortcuts (ReplacingClassic and MovingStartup only when a C# folder or entry exists)"
coverage:
  - id: D1
    description: "A classic install is replaced: the C# processes are stopped by path, the 18 folders are swapped with App, deleted after the new service ran 5 s and put back by every rollback and by the cut-off recovery"
    requirement: SVC-04
    verification:
      - kind: integration
        ref: "apps/sucrose-setup/tests/migrate.rs#a_classic_install_with_a_task_becomes_app_with_the_rust_task"
        status: pass
      - kind: integration
        ref: "apps/sucrose-setup/tests/migrate.rs#a_new_service_that_does_not_start_puts_the_classic_folders_back"
        status: pass
      - kind: integration
        ref: "apps/sucrose-setup/tests/migrate.rs#the_classic_leftovers_of_a_setup_that_was_cut_off_are_put_back"
        status: pass
    human_judgment: true
    rationale: "Proven on a fake OS and temp roots only; the real conversion is proven in the 05-99 Sandbox trials, never on this machine (D-08)"
  - id: D2
    description: "The C# startup entry moves in the same mode; Priority goes through one prompt and a refused prompt rolls everything back; an unreadable entry stops the install before any change"
    requirement: SVC-04
    verification:
      - kind: integration
        ref: "apps/sucrose-setup/tests/migrate.rs#a_classic_priority_token_is_replaced_through_one_prompt"
        status: pass
      - kind: integration
        ref: "apps/sucrose-setup/tests/migrate.rs#a_refused_prompt_rolls_the_whole_install_back"
        status: pass
      - kind: integration
        ref: "apps/sucrose-setup/tests/migrate.rs#an_unreadable_csharp_entry_stops_the_install_before_any_change"
        status: pass
    human_judgment: true
    rationale: "The UAC prompt and the Userinit write are not run here (note 19); the Sandbox trial of 05-99 shows them"
  - id: D3
    description: "Shortcuts, the Uninstall entry with the legacy values and the installer consent answer"
    requirement: SVC-04
    verification:
      - kind: integration
        ref: "apps/sucrose-setup/tests/migrate.rs#the_uninstall_entry_has_the_legacy_values_and_the_quiet_flag"
        status: pass
      - kind: unit
        ref: "apps/sucrose-setup/src/consent.rs#a_stored_choice_is_what_the_service_reads_as_answered"
        status: pass
    human_judgment: true
    rationale: "Fake shell and registry layer only; the real entries are written in the Sandbox trials of 05-99"
duration: 29 min
completed: 2026-12-15
status: complete
---

# Phase 5 Plan 87: Installing over a classic install Summary

**The setup now replaces a C# install: the 18 C# program folders are swapped with App and kept until the new service ran, the C# startup entry (Priority, task or Run value) moves to the same mode of the Rust app through at most one UAC prompt of a new `userinit-replace-legacy` helper verb, the shortcuts and the Uninstall entry are taken over, and the installer's consent answer is stored through sucrose-config.**

## Performance

- **Duration:** 29 min
- **Started:** 2026-12-15T06:43:49Z
- **Completed:** 2026-12-15T07:12:30Z
- **Tasks:** 2 (6 commits: two RED, three GREEN, one fix)
- **Files modified:** 18

## Accomplishments

- Platform: `ElevatedVerb::UserinitReplaceLegacy`, `userinit::replace_legacy_token` (the C# token removed and ours added in one value, one backup and one write), `legacy_launcher_of` (the legacy path comes from the service path, never the command line) and `sucrose_platform::run_elevated_at(helper, verb)` (only a file named `sucrose-elevate.exe` that exists; non-Windows builds answer `Failed`, no `unsupported.rs` change needed).
- `migrate.rs`: classic folders present, stop by image path, swap, restore, delete after the run window, the GPU values per present folder (never the root or App), recovery of a cut-off swap (renamed back when the folder is missing, deleted when stale).
- `startup.rs`: `detect_legacy_entry` reads Priority, Scheduler, Normal before anything is touched (an unreadable entry gives `InstallError::StartupUnreadable` and the log line `setup startup unreadable entry=`); `convert` runs the prompt first, then writes the Rust entry and removes the C# ones.
- `shell.rs`: Desktop and Programs shortcuts and the Uninstall entry with the legacy values; `EstimatedSize` is the App folder's size in KB, rounded up.
- `consent.rs`: `store` and `store_answer` (silent or unanswered stores nothing); ARCHITECTURE names the installer as the one other settings writer and describes the migration and the third verb.
- `install.rs`: stages ReplacingClassic, MovingStartup, Shortcuts; `Undo::roll_back` puts App and the classic folders back; `InstallError::{PermissionRefused, StartupUnreadable}`; `InstallOs` gained 12 calls.

## Task Commits

1. **Task 1 RED:** `993420c3` (test)
2. **Task 1 GREEN, platform:** `e1bef673` (feat)
3. **Task 1 GREEN, setup:** `7ac36c08` (feat)
4. **Task 2 RED:** `ce77072c` (test)
5. **Task 2 GREEN:** `1b688766` (feat)
6. **Fix:** `cab82ba0` (fix, the elevate tests shared one scratch folder)

**Plan metadata:** the docs commits that follow this file.

## Names later plans rely on

- `sucrose_platform::{ElevatedVerb::UserinitReplaceLegacy, run_elevated_at(&Path, ElevatedVerb) -> Result<(), ElevateError>, userinit::{replace_legacy_token(current, legacy, ours), legacy_launcher_of(&Path) -> Option<String>}}`; verb text `userinit-replace-legacy`.
- `sucrose_setup::migrate::{OLD_SUFFIX, classic_folders_present, stop_classic, swap_classic, restore_classic, remove_classic_old, remove_classic_gpu_values, recover_classic}`; `startup::{LegacyEntry { priority, scheduler, normal }, StartupMode, detect_legacy_entry(os, layout), convert(os, layout, &entry), launcher_exe, helper_exe}`; `shell::{write_shortcuts, write_uninstall_entry, uninstall_values, folder_size_kb, setup_exe}`; `consent::{ConsentChoice { error_reporting, usage_statistics }, ConsentError, store(data_dir, legacy_data_dir, choice), store_answer(data_dir, legacy_data_dir, silent, picked)}` (05-88's window calls `store_answer` after the processes are stopped).
- `install::{Stage::{ReplacingClassic, MovingStartup, Shortcuts}, InstallError::{PermissionRefused, StartupUnreadable(&'static str)}, InstallReport.warnings, InstallOs}` with the new calls `legacy_priority_exists, legacy_task_exists, legacy_run_value_exists, remove_legacy_run_value, remove_legacy_task, enable_run_value, enable_task, replace_legacy_priority, remove_gpu_values_under, shell_folders, create_shortcut, write_uninstall_entry` (any fake of a later plan implements all twelve).
- Log lines: `setup classic folders=`, `setup startup converted mode=`, `setup startup unreadable entry=`, `setup consent stored`, `setup closing classic processes=`.
- Tests: the eight named by the plan plus `a_new_service_that_does_not_start_puts_the_classic_folders_back`, `a_classic_install_reports_the_new_stages_in_run_order`, `the_classic_leftovers_of_a_setup_that_was_cut_off_are_put_back`, `the_legacy_entries_are_touched_only_by_the_setup` (apps/sucrose-setup/tests/migrate.rs); `userinit::tests::replace_legacy_removes_the_csharp_token_and_adds_ours_in_one_write`, `replace_legacy_without_a_csharp_token_only_adds_ours`, `replace_legacy_keeps_every_other_token_and_the_trailing_comma`, `replace_legacy_derives_the_launcher_from_the_service_beside_the_helper`; `consent::tests::a_stored_choice_is_what_the_service_reads_as_answered`, `a_classic_settings_folder_is_migrated_before_the_answer_is_stored`, `a_silent_install_stores_nothing`; `os_windows::elevate::tests::a_helper_that_is_missing_or_not_the_helper_is_refused_before_any_prompt`.
- Decision ids: none taken (no new DECISIONS entry; D-066 stays the install layout).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Elevate tests shared one scratch folder**
- **Found during:** the 20-run loop of the platform tests (17 of 20 runs failed)
- **Issue:** my new helper test and `a_missing_helper_is_an_error_before_any_prompt` both used `sucrose-platform-elevate-<pid>`, so one test's helper file made the other see an existing helper.
- **Fix:** `Scratch::new(tag)`, one folder per test; 20 of 20 runs then passed.
- **Files modified:** crates/sucrose-platform/src/os_windows/elevate.rs
- **Commit:** cab82ba0

### Design choices where the plan was open

**2. Shortcut and Uninstall-entry failures do not roll back.** The plan says Shortcuts is last and "all inside the rollback". After the startup entry moved, a rollback cannot bring the removed C# entries back, so a failure of these two writes is logged and returned in `InstallReport.warnings` and the install stays; the next setup run writes them again. A refused prompt and a service that does not start still roll the whole install back (tested). Flagged for /gsd-verify-work.

**3. The stage order:** MovingStartup runs after the new service ran its 5 s (after the swap and before the old folders are deleted, as the plan says) and Shortcuts after it; ReplacingClassic and MovingStartup are reported only when there is something to do.

**4. A rollback after a failed startup conversion does not delete the Rust entry it wrote** (removing it could delete a Rust entry that existed before). The window is small: the prompt runs first, the Rust entry second, the C# removals last.

**5. The plan's verify line names the helper test `main::tests::the_helper_takes_only_a_closed_verb`;** the real name is `tests::the_helper_takes_only_a_closed_verb` (it passes; extended with the new verb).

**6. TDD RED of the setup tests is a compile failure** (the fake OS names calls the trait did not have yet); the platform RED fails on four assertions. No Rust format for `tdd-red-evidence` exists, so the RED is recorded by the commit messages.

**Total deviations:** 1 auto-fixed bug, 5 design notes. **Impact:** none on the plan's goal.

## What was run and what was only read

- Run: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` through `cargo xtask ci` (exit 0 on the second run; the first stopped on `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once`, a known load-sensitive WebView2 exit-bound test, which passed alone), the plan's named tests (all ok), `cargo xtask check-imports target/debug/sucrose-elevate.exe` (ok), and `cargo test -p sucrose-setup` 20 times and `cargo test -p sucrose-platform` 20 times (0 failures after the fix above).
- Not run (D-08, notes 16 and 19): no real removal, conversion, shortcut, Uninstall entry, Userinit write, GPU value removal, process stop, UAC prompt or installer; no desktop run. Linux and macOS builds were not run (no non-Windows toolchain here): the new platform code is cfg-free except the `run_elevated_at` pair in `lib.rs`.
- Machine state: I read nothing of the real profile and wrote nothing outside `target/` and the repository.

## Issues Encountered

None besides the loop failure fixed above.

## Known Stubs

None.

## Threat Flags

None: the new surface (the helper path of `run_elevated_at`, the third verb) is the plan's own T-05-240.

## Next Phase Readiness

05-88 (the setup window) calls `consent::store_answer` and shows the new stages and `PermissionRefused` copy; 05-90 (the uninstaller) can reuse `shell::uninstall_values`. The real conversion needs the Sandbox trial of 05-99.

## Self-Check: PASSED

All created files exist and the six commits are ancestors of HEAD.
