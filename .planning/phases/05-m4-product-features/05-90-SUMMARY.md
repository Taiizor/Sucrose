---
phase: 05-m4-product-features
plan: 90
subsystem: installer
tags: [setup, uninstaller, elevate, userinit, gpui, i18n]
requires:
  - phase: 05-m4-product-features
    provides: "05-84 power override store, 05-85 install::{is_under, delete_after_exit, remove_gpu_preferences_under}, 05-86 Layout and Setup.lock, 05-87 run_elevated_at, 05-88 setup window"
provides:
  - "sucrose_setup::uninstall engine (UninstallOs, run_uninstall, relaunch_from_temp, delete_copy_after_exit) that acts only on a Rust install"
  - "the helper verb uninstall-machine (sucrose_platform::userinit::{MachineKeyStore, uninstall_machine_with}) and install::{MachineEntries, machine_entries}"
  - "the uninstaller dialog (ui::uninstall) with the question, progress and three end pages; --uninstall, --uninstall -s and --relaunched"
affects: [05-92, 05-94, 05-98, 05-99]
requirements-completed: []
actuals:
  tokens: 46400
  tasks: 2
  commits: 4
plan_head_before: 19a59c846969597c100fed34a8c67db51f7e08e1
plan_head_after: f654dfad65b58028181f2e08a109f55a0c56f744
tech-stack:
  added: []
  patterns:
    - "UninstallOs trait with a real layer over sucrose_platform and std, faked in tests on per-process temp roots"
    - "one elevated verb whose work is a pure function over three store traits, so it runs on every CI leg"
    - "uninstall from a temporary copy of the setup that deletes itself after exit"
key-files:
  created:
    - apps/sucrose-setup/src/uninstall.rs
    - apps/sucrose-setup/src/ui/uninstall.rs
    - apps/sucrose-setup/tests/uninstall.rs
  modified:
    - apps/sucrose-setup/src/args.rs
    - apps/sucrose-setup/src/main.rs
    - apps/sucrose-setup/src/lib.rs
    - apps/sucrose-setup/src/i18n.rs
    - apps/sucrose-setup/src/ui/mod.rs
    - apps/sucrose-setup/locales/setup.en.yml
    - crates/sucrose-platform/src/userinit.rs
    - crates/sucrose-platform/src/os_windows/userinit.rs
    - crates/sucrose-platform/src/install.rs
    - crates/sucrose-platform/src/os_windows/install.rs
    - apps/sucrose-elevate/src/main.rs
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "The Rust-install check (App\\files.json) is the first look into the root and gives NotInstalled before the lock, the process list, machine_entries, any prompt or write, so a C# install is never removed"
  - "A step that fails (startup entry, GPU values, shortcuts, Uninstall entry) keeps the install folder, so its file list is still found and Try Again finishes; a refused Windows prompt is the one failure that does not stop the rest"
  - "No new DECISIONS entry: D-010, D-053 and the 05-CONTEXT D-01 notes settled the design; no decision id was taken"
duration: 26 min
completed: 2026-12-15
status: complete
coverage:
  - id: D1
    description: "The uninstall engine removes a Rust install in the order of D-10 and never a C# install"
    requirement: SVC-04
    verification:
      - kind: integration
        ref: "apps/sucrose-setup/tests/uninstall.rs#a_quiet_uninstall_keeps_the_data_and_removes_everything_else"
        status: pass
      - kind: integration
        ref: "apps/sucrose-setup/tests/uninstall.rs#no_rust_install_means_nothing_is_removed"
        status: pass
    human_judgment: true
    rationale: "Proven on temp roots with a fake OS only; the real registry, shortcut, task and process calls were never run on this machine (D-08, notes 16 and 19), so a Sandbox trial (05-99) has to prove them"
  - id: D2
    description: "uninstall-machine removes Sucrose's own Userinit token, recorded overrides and backup key, and leaves the C# token and foreign overrides"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/userinit.rs#userinit::tests::uninstall_machine_removes_the_token_the_records_and_the_backup"
        status: pass
    human_judgment: true
    rationale: "The registry stores behind it are not run without elevation; a Sandbox trial with the maintainer's own UAC consent is needed"
  - id: D3
    description: "The uninstaller dialog: the legacy question, three stacked buttons with focus on Keep Sucrose, the end pages and the mirrored layout"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "apps/sucrose-setup/src/ui/uninstall.rs#ui::uninstall::tests::the_question_has_three_buttons_and_focus_on_keep_sucrose"
        status: pass
    human_judgment: true
    rationale: "The question and end pages were drawn only in GPUI test windows; the one real window run showed the not-installed page"
---

# Phase 05 Plan 90: The uninstaller Summary

**The setup now uninstalls: `--uninstall` runs from a self-deleting temporary copy, removes every Sucrose startup entry, GPU-preference value, shortcut, the Apps and features entry and the install folder (and, on Delete Settings, the data folder), does the machine-wide entries in one elevated `uninstall-machine` step, and only ever acts on a Rust install.**

## Performance

- **Duration:** about 26 min (2026-12-15T08:27Z to 08:53Z)
- **Tasks:** 2
- **Files modified:** 16 (3 new)
- **Commits:** 4 (RED and GREEN per task)

## Accomplishments

- Engine (`apps/sucrose-setup/src/uninstall.rs`): the order of D-10, the shared `Setup.lock` (held lock gives `setup already running` before any other call), Keep Settings and Delete Settings (with a guard that refuses a data folder that is relative, a root, the install root or a parent or child of it), the one prompt only when `machine_entries` finds something (or cannot tell), and `EntryLeft` with one line per entry (the Userinit line carries its value) for the page and Copy Entry Details.
- Platform: `ElevatedVerb::UninstallMachine` (`uninstall-machine`, six verbs now), `uninstall_machine_with` over the Userinit, power override and new `MachineKeyStore` stores (every OS), the Windows key store (`RegDeleteKeyExW`, 64-bit view), and `install::machine_entries` (read-only HKLM reads; Unsupported off Windows).
- Dialog (`ui/uninstall.rs`): 480 px, title bar from `Undo.QuestionTitle`, heading and choice lines from the new `Setup.Uninstall.*` keys, question from `Undo.QuestionMessage`, three stacked full-width buttons (primary, destructive, ghost with the focus), progress page (close mark ignored while removing), end pages removed, failed (Try Again, Close) and one entry left (Copy Entry Details, Close), and a not-installed page that never shows the question.
- `--uninstall`, `--uninstall -s` (no window, keeps the data, exit 0 for removed, not installed or entry left, 1 for failed) and `--relaunched`; a setup that lies inside the root first checks for a Rust install, then starts its `%TEMP%\\Sucrose-Uninstall-<id>.exe` copy and ends; the copy hands itself to `delete_after_exit` at the end (only a file named like a copy and outside the root is ever deleted).
- Docs: FEATURES (installer row, legacy problems) and ARCHITECTURE (helper verb list).

## Task Commits

1. **Task 1 RED:** `2df83c38` test(05-90) engine and verb tests with compile-only stubs
2. **Task 1 GREEN:** `d3a463e0` feat(05-90) the engine, the verb, machine_entries, the arguments
3. **Task 2 RED:** `23010d2b` test(05-90) dialog tests, `Setup.Uninstall.*` keys, skeleton
4. **Task 2 GREEN:** `f654dfad` feat(05-90) the dialog, main wiring, FEATURES and ARCHITECTURE

**Plan metadata:** the docs commit that holds this SUMMARY, STATE.md and ROADMAP.md.

## Files Created/Modified

See the front matter; the three new files are the engine, the dialog and the engine's integration tests (14 tests).

## What was run and what was only read

Ran: `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` (clean); the plan's named tests (all "... ok"); `cargo xtask check-imports` on the helper (`ok`); the OS-cfg grep over `apps/sucrose-setup/src` (clean); `cargo test --workspace --no-fail-fast` (4151 passed, 0 failed, 135 ignored). The first `cargo xtask ci` stopped at the known load-sensitive `os_windows::memory::tests::memory_detail_counts_live_heap_blocks`, which passed alone and in the `--no-fail-fast` run. The setup's engine, install and lib test binaries and the platform lib filter `userinit:: install:: power_override::` were each run 20 times directly: 0 failures in all four. One host run of the plan: `target/debug/sucrose-setup.exe --uninstall --no-focus` with a scratch `SUCROSE_DATA_DIR`, started with `Start-Process -PassThru` (pid 39068), captured with capture.ps1, stopped by that pid and confirmed gone; the check of `%LocalAppData%\\Sucrose\\App` read `False` right before; the setup log has `uninstall not installed` and no `uninstall started choice=`; the capture shows "Sucrose is not installed" with Close.

Only read (never run): the Linux and macOS arms (no cfg arm of this plan is compiled on this machine; the setup crate has no OS cfg and `machine_entries` uses the Unsupported arm, so they are expected clean on CI), the real `RealUninstallOs` and `RealUninstallHost` (the registry, task, shortcut, process, lock and delete-after-exit calls), the Windows key store of `uninstall-machine` and `sucrose-elevate.exe --elevated uninstall-machine` (forbidden by notes 16 and 19). The question, progress and end pages were drawn only in GPUI test windows. Nothing was marked `#[ignore]` by this plan; its one real-OS test (`machine_entries_are_read_without_a_token_for_a_scratch_service`) only reads HKLM.

## Decisions Made

No DECISIONS entry (none taken; D-066 stays for 05-86's layout record). Dialog choices: the title bar shows the legacy `Undo.QuestionTitle` (translated in all 25 languages) and the heading is the new `Setup.Uninstall.Title` ("Uninstall Sucrose"); Close on the end pages is primary where nothing else is (UI-SPEC).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] The Userinit backup key stays when the token could not be removed**
- **Found during:** Task 1 (`uninstall_machine_with`)
- **Issue:** the plan says every step is tried; deleting `UserinitBackup` after a failed token removal would delete the only saved value that is the way back while Sucrose's token may still be in `Userinit`.
- **Fix:** the backup key is deleted only when the token step succeeded; the overrides and the empty-root step are still tried and the first failure's code is returned. Test `uninstall_machine_keeps_the_backup_when_the_token_could_not_be_removed`.
- **Files modified:** crates/sucrose-platform/src/userinit.rs
- **Committed in:** d3a463e0

**2. [Rule 2 - Missing critical] A data-folder guard for Delete Settings**
- **Found during:** Task 1
- **Issue:** the engine deletes a folder the OS layer names; a wrong answer (relative path, a root, the install root or a folder holding or inside it) must never be removed.
- **Fix:** checked right after the lock, before any change; refusal is `Failed`. Test `delete_settings_never_removes_a_folder_that_is_no_data_folder`.
- **Committed in:** d3a463e0

**3. [Rule 1 - Plan text] The helper test name in the verify line is stale**
- **Issue:** the verify greps `main::tests::the_helper_takes_only_a_closed_verb ... ok`; the existing test prints as `tests::the_helper_takes_only_a_closed_verb` (a binary crate).
- **Fix:** none needed in code; the test (extended with `uninstall-machine`) passes under its real name.

### Other notes

- The RED commits carry compile-only stubs so the tests fail on their assertions instead of failing to build.
- A `machine_entries` read that fails is taken as "cannot tell" and the prompt is asked (the helper's work is idempotent), never as "none".
- Extra tests beyond the plan's list: `a_failed_step_keeps_the_install_so_a_second_try_can_finish`, `delete_settings_never_removes_a_folder_that_is_no_data_folder`, three more `uninstall_machine_*` tests, `machine_entries_any_is_true_for_each_one_alone` and the Windows read test.
- Exit codes of the quiet form (not set by the plan): 0 removed, not installed or entry left (logged), 1 failed.

**Total deviations:** 3 (2 missing critical, 1 stale plan text). **Impact:** none on scope.

## Names later plans rely on

- `sucrose_platform::ElevatedVerb::UninstallMachine` (`uninstall-machine`); `sucrose_platform::userinit::{MachineKeyStore, uninstall_machine_with}`; `sucrose_platform::install::{MachineEntries, machine_entries}`.
- `sucrose_setup::uninstall::{Choice, UninstallOutcome, UninstallOs, RealUninstallOs, LockError, Held, run_uninstall, rust_install_present, runs_from_root, relaunch_from_temp, delete_copy_after_exit, TEMP_COPY_PREFIX, RELAUNCHED_ARGUMENT}`.
- `sucrose_setup::ui::uninstall::{UninstallHost, RealUninstallHost, UninstallDialog, UninstallState, UninstallPage, initial_state, entry_names, run_uninstall_window}`; `args::Args` gained `uninstall` and `relaunched`.
- Keys `Setup.Uninstall.*` (17, in `REQUIRED_KEYS`); log lines `uninstall not installed`, `uninstall started choice=`, `uninstall entry left=`, `uninstall done`, `uninstall page=`, `setup already running`.
- Round F adds the lock-screen provider to the same `uninstall-machine` verb (extend `MachineEntries`, `describe` in the engine and the verb's function together).
- Tests: `apps/sucrose-setup/tests/uninstall.rs` (`FakeOs`, `Scratch` named `90-<tag>-<pid>`).

## Issues Encountered

None beyond the known flaky memory test above.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

The Sandbox uninstall trial (05-99) has to prove the real calls; 05-94..05-97 translate the new `Setup.Uninstall.*` keys (the `Setup.` entry of `AWAITING_TRANSLATION` already covers them; `cargo xtask localize --check` was not changed by this plan).

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-15*

## Self-Check: PASSED

All created files exist and the four commits are ancestors of HEAD.
