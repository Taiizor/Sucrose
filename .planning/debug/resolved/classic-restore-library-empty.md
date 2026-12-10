---
status: resolved
trigger: "classic-restore-library-empty: After Restore Settings from a classic C# backup folder, Library.Location in Setting/Sucrose.json is empty, and under SUCROSE_DATA_DIR an empty location resolves to the real default library instead of the scratch data folder's Library. Found by 05-75 R7 (SVC-08, case 2), 2026-12-10."
created: 2026-12-10T16:00:37.453Z
updated: 2026-12-10T16:20:13.930Z
goal: find_and_fix
---

## Current Focus

bug_class: Bohrbug
next_action: "none: resolved by 613739b0 (machine proof; no desktop run needed). The R7 re-check and SVC-08 status are for /gsd-verify-work."

reasoning_checkpoint:
  hypothesis: "Under SUCROSE_DATA_DIR the service uses the real %APPDATA%\\Sucrose\\Library after a restore or reset because the restore/reset store an empty Library.Location (= default library of the data folder) and every reader resolves an empty location against legacy_data_dir(), which ignores SUCROSE_DATA_DIR."
  confirming_evidence:
    - "RED integration test a_restore_or_a_reset_keeps_the_library_of_the_data_folder: before the restore the exclusion of a scratch-only folder is taken; after a classic restore whose Library.json names <scratch>/Library the view shows library_location \"\" and the same exclusion is Rejected 'This theme is not in the library.' (the service checked the real library)"
    - "service.rs:2652 legacy_root = legacy_data_dir() feeds every settings.library_location(root) call; paths.rs:67 legacy_data_dir ignores the override"
  falsification_test: "If the fix (resolve against data_dir()) still leaves the exclusion Rejected after restore/reset, or the test was already green, the hypothesis is wrong."
  fix_rationale: "Resolving an empty location against the data folder the service runs on is the C# meaning (Location default = <app data folder>/Library) and is identical to today on a normal install (data_dir() == legacy_data_dir() without the override). The first-start migration from the C# folder into another data folder stores the C# default library by its path (keep_legacy_library), so a scratch first start keeps the C# library exactly as now."
  blind_spots: "At checkpoint time: the Portal's location_of and the first-start wiring had no test that could vary SUCROSE_DATA_DIR (env is process-global; set_var is unsafe in edition 2024). Closed during verification with child runs of the test binary (see Evidence). Remaining: Linux/macOS run the same code path but the service integration test is skipped where service_runs() is false; the R7 desktop re-check is left to /gsd-verify-work."
  candidate_causes:
    - "code: readers resolve an empty location against legacy_data_dir() (confirmed)"
    - "data: the R7 classic Library.json names <scratch>/Library, so migrate stores \"\" (correct per C# semantics, not a cause on its own)"
    - "config/environment: SUCROSE_DATA_DIR is the only condition under which the two roots differ"
  and_gate: "yes: needs (a) an empty stored location (restore of a folder naming the data folder's Library, a classic folder without Location, a reset or a zip of such settings) AND (b) a data folder that differs from legacy_data_dir() (SUCROSE_DATA_DIR). Without (b) both roots are equal; without (a) the explicit path is used."

## Symptoms

- expected: after a classic-folder restore the service uses the library of the data folder it runs on (the scratch `<SUCROSE_DATA_DIR>/Library` in a test run, `%APPDATA%\Sucrose\Library` in a normal install); the 05-75 R7 check expected Library.Location to be the scratch library
- actual: Library.Location was EMPTY after the classic restore; the scratch service then pointed at the real default library (read-only use; 0 real files changed). 05-67 SUMMARY notes the same cause after Reset Settings (a reset leaves the location empty, so a test service may list the real legacy library read-only)
- errors: none; the 05-75 log check R7 measured a FAIL (target/round-d-probe/checks.py, run-record.md; logs in target/round-d-logs)
- started: plan 05-67 (restore/reset, D-28/D-29); seen in the 05-75 maintainer run R7 at 2026-12-10T15:25:44Z
- reproduction: SUCROSE_DATA_DIR=<scratch>; Restore Settings → From a Classic Backup Folder (target/round-d-classic was the folder used); read Setting/Sucrose.json Library.Location and what the service lists. A unit/integration test against backup.rs restore with a data dir that differs from legacy_data_dir() should reproduce it without the desktop

## Eliminated

- hypothesis: "the classic restore derives the library location from the backup folder"
  evidence: "read_classic_folder passes data_dir as legacy root; the unit test a_classic_folder_without_a_library_location_keeps_the_current_default_library and the R7 file show Location stored as \"\", never a path under the backup folder"
  timestamp: 2026-12-10T16:08:37.910Z

## Evidence

- timestamp: 2026-12-10T16:06:48.303Z
  checked: knowledge base (.planning/debug/knowledge-base.md) for library location / legacy_data_dir / SUCROSE_DATA_DIR
  found: no matching entry
  implication: no known-pattern candidate; investigate from code

- timestamp: 2026-12-10T16:06:48.303Z
  checked: crates/sucrose-core/src/paths.rs
  found: data_dir() honors SUCROSE_DATA_DIR; legacy_data_dir() is always dirs::config_dir()/Sucrose (documented: the override only redirects what the Rust app writes)
  implication: without SUCROSE_DATA_DIR both are the same folder on every OS; with it they differ

- timestamp: 2026-12-10T16:06:48.303Z
  checked: crates/sucrose-config/src/model.rs Settings::library_location(legacy_root) and every caller (rg library_location)
  found: empty location -> <root>/Library. The service passes legacy_data_dir() everywhere (service.rs:2652 legacy_root = legacy_data_dir(); plan_wallpapers/plan_from 8907-8924; MaintainInput::from_settings in library_ops.rs:46 via the same root). The Portal's location_of (apps/sucrose-portal/src/library/mod.rs:121-128) also uses paths::legacy_data_dir(). tests/portal.rs:2544 (ignored use-switch test) copies the same rule.
  implication: under SUCROSE_DATA_DIR an empty location always means the REAL %APPDATA%\\Sucrose\\Library, for scans, Use, cycling, imports, store installs, the library maintenance (create_dir_all + showcase copy + corrupt-theme bin) and the Portal grid

- timestamp: 2026-12-10T16:06:48.303Z
  checked: apps/sucrose/src/backup.rs read_classic_folder (line 287-305), crates/sucrose-config/src/migrate.rs:139-145, target/round-d-classic/Library.json
  found: the restore migrates with data_dir as the legacy root; migrate stores Location only when it differs from <legacy_root>/Library. The R7 classic folder's Library.json names E:\\...\\target\\round-d\\Library = <data_dir>/Library, so the stored Location is "" (the observed R7 value). Reset stores Settings::default() whose Location is "" too.
  implication: the restore/reset side already means "the default library of the data folder"; only the readers use another folder. The unit test a_classic_folder_without_a_library_location_keeps_the_current_default_library passes because it calls library_location(&data) with the data folder, which the service never does

- timestamp: 2026-12-10T16:06:48.303Z
  checked: legacy C# src/Library/Sucrose.Manager/Manage/Library.cs and every SetSetting(SMMCL.Location)
  found: Location => GetSetting("Location", Path.Combine(ApplicationData, "Sucrose", "Library")); it is written only by the Portal's Change Location (GeneralSettingViewModel.cs:734/744/754). A fresh install's Library.json has no Location.
  implication: in the C# app "no location" means the Library folder of the app's own data folder. Keeping "" = default in Sucrose.json is legacy-compatible (D-007); the fix belongs on the reader side (resolve against the data folder the service runs on), not in what the restore stores

- timestamp: 2026-12-10T16:06:48.303Z
  checked: apps/sucrose/tests/common/mod.rs TestService::start_in and start_migrated; tests/portal.rs system_backup_reset_and_restore_round_trip
  found: every harness service writes Library.Location = <scratch>/Library explicitly, so no integration test ever ran with an empty location; the round-trip test's classic restore comment says the library "names the scratch library, never the real one" but nothing checks which library the service uses afterwards. start_migrated (ignored a_loop_change_reaches_the_running_renderer) relies on a first-start migration under SUCROSE_DATA_DIR resolving the empty location to the real C# library
  implication: why it was not caught; and a reader-only fix would change the first-start migration under SUCROSE_DATA_DIR (the scratch would lose the C# library) unless the migration keeps the C# library by path when the data folder differs

- timestamp: 2026-12-10T16:08:37.910Z
  checked: RED run of the new integration test apps/sucrose/tests/portal.rs a_restore_or_a_reset_keeps_the_library_of_the_data_folder (log target/debug-classic-restore/red.log)
  found: baseline exclusion Ok; after the classic restore (R7 shape) view.library_location == "" and the exclusion of the scratch-only folder is Rejected "This theme is not in the library." (portal.rs:6576)
  implication: reproduced without a desktop; the service resolves the empty location outside the scratch data folder

- timestamp: 2026-12-10T16:11:09.417Z
  checked: GREEN run of the regression test after the fix (target/debug-classic-restore/green.log) and a revert check (service data_root back to legacy_data_dir(), target/debug-classic-restore/revert.log)
  found: green: 1 passed. revert: the same test fails at the classic-restore step with Rejected "This theme is not in the library."; fix put back
  implication: the test bites on the root cause; the data_dir() root is what fixes it

- timestamp: 2026-12-10T16:20:13.930Z
  checked: Portal side and first-start migration side, each with a child run of its test binary that has SUCROSE_DATA_DIR set (the repo's crash-test pattern; env is process-wide)
  found: library::tests::an_empty_location_is_the_library_of_the_data_folder (sucrose-portal) and service::tests::a_first_start_into_another_data_folder_keeps_the_csharp_library (sucrose) pass; hand mutants killed: Portal location_of back to legacy_data_dir (fails, real Roaming\\Sucrose\\Library vs the child's data folder), settle_library call removed (fails, data\\Library vs legacy\\Library), keep_legacy_library always pins (a_migration_into_the_csharp_data_folder_keeps_the_empty_default fails), never pins (a_migration_into_another_data_folder_keeps_the_csharp_library_by_its_path fails)
  implication: every changed resolution site is pinned by a test

- timestamp: 2026-12-10T16:20:13.930Z
  checked: cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings, cargo test --workspace --no-fail-fast (target/debug-classic-restore/workspace2.log)
  found: fmt clean, clippy clean, 3881 passed / 0 failed / 139 ignored across 86 test binaries; no flaky rerun needed
  implication: no neighbor broke

## Resolution

root_cause: "A restore (classic folder or zip) or a reset stores an empty Library.Location, which means the default library of the data folder (C# Library.cs default = <its data folder>/Library). Every reader resolved an empty location against legacy_data_dir(), which ignores SUCROSE_DATA_DIR: the service's main-loop root (service.rs 'legacy_root = legacy_data_dir()') and plan_wallpapers, MaintainInput, and the Portal's location_of. AND-gate: only with SUCROSE_DATA_DIR set do the two roots differ, so a normal install never showed it."
fix: "Readers resolve an empty location against the data folder the service runs on: service.rs data_root = paths::data_dir() for every Settings::library_location call (variable renamed legacy_root -> data_root), plan_wallpapers keeps the legacy root only for the migration; Portal location_of uses paths::data_dir(). To keep the first-start migration under SUCROSE_DATA_DIR unchanged (scratch keeps the C# library), sucrose_config::migrate::keep_legacy_library stores the C# default library by its path when the data folder is another folder; the service applies it after a Migrated load (settle_library). Docs: Settings::library_location, FEATURES.md SVC-08 row."
verification:
  target_test: { result: pass, test: "apps/sucrose/tests/portal.rs a_restore_or_a_reset_keeps_the_library_of_the_data_folder (RED before the fix at the classic-restore step, GREEN after)" }
  mutation_check: { result: pass, reason_if_skipped: "no Stryker for Rust; hand mutants at each fix site instead", mutant_killed: "service data_root=legacy_data_dir(); Portal location_of=legacy_data_dir(); settle_library call removed; keep_legacy_library always/never pins (4 of 4 sites, 5 mutants killed)" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: "n/a: the diff changes the resolution root and adds a migration step; nothing is deleted or short-circuited" }
  adjacent_tests: { result: pass, suites_run: ["cargo test --workspace --no-fail-fast: 3881 passed, 0 failed", "cargo clippy --workspace --all-targets -D warnings", "cargo fmt --check"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true }
  oracle_type: specified (C# Library.cs default = <its own data folder>/Library; session goal: the library of the data folder the service runs on)
  boundary_neighbors: "classic Location = <data>/Library (R7), classic without Location, reset, zip of reset settings; explicit location (baseline) stays; legacy root == data root (normal install) keeps the empty default"
  guardrail_verdict: accepted
  proves: "the cause of the 05-75 R7 FAIL and the 05-67 reset note is fixed; SVC-08 stays open until /gsd-verify-work re-checks R7"
commit: 613739b0
prevention:
  five_whys:
    code: "why did the scratch service list the real library? an empty location resolved against legacy_data_dir() -> why? the service's main-loop root was named and built for the C# folder (legacy_root) when the library was first ported (M1), before restore/reset could store an empty location into a scratch data folder -> why not revisited? the restore unit test passed the data folder to library_location itself, so it proved the restore with a root the service never used"
    environment: "why only under SUCROSE_DATA_DIR? data_dir() and legacy_data_dir() are the same folder without the override, on every OS, so every normal run and every CI run without the variable hid the split"
    data: "why did no integration test see it? the TestService harness always writes an explicit Library.Location, so no service-level test ever ran with an empty location"
  why_not_caught: "integration tests (apps/sucrose/tests) always set an explicit Library.Location; the backup.rs unit test resolved the empty location with its own root argument; no test ran a component with SUCROSE_DATA_DIR and an empty location"
  recurrence_guard: "apps/sucrose/tests/portal.rs a_restore_or_a_reset_keeps_the_library_of_the_data_folder (service, classic/reset/zip), apps/sucrose-portal/src/library/mod.rs library::tests::an_empty_location_is_the_library_of_the_data_folder (Portal, child run with SUCROSE_DATA_DIR), apps/sucrose/src/service.rs service::tests::a_first_start_into_another_data_folder_keeps_the_csharp_library (first-start migration), crates/sucrose-config/src/migrate.rs migrate::tests::a_migration_into_* (keep_legacy_library); KB pattern: an empty path setting that means 'default' must resolve against the same root the writer used (here data_dir()), and a test that passes the root as an argument proves nothing about the caller's root"
files_changed:
  - crates/sucrose-config/src/migrate.rs
  - crates/sucrose-config/src/model.rs
  - apps/sucrose/src/service.rs
  - apps/sucrose/src/library_ops.rs
  - apps/sucrose-portal/src/library/mod.rs
  - apps/sucrose/tests/portal.rs
  - docs/FEATURES.md
