---
phase: 05-m4-product-features
plan: 67
subsystem: service-settings-backup
tags: [backup, restore, reset, settings, zip, classic-folder, svc-08, system-worker]
requires:
  - phase: 05-m4-product-features
    provides: "05-55: PortalEvent::Settings(PortalSettings) and the installation ID; 05-60: the system worker, SystemResultView and the Busy failure; 05-40: sucrose_core::archive safe extraction"
provides:
  - "backup::{write_backup, read_backup_zip, read_classic_folder, RestoreSet, restored_settings, reset_settings, apply_restore, restore_into, reset_into, BackupFailure, RestoreFailure}"
  - "PortalRequest::{BackUpSettings, RestoreSettings, ResetSettings}, RestoreSourceView::{Zip, ClassicFolder}, SystemActionView::{Backup, Restore, Reset}, SystemFailureView::{Newer, Unusable(String)}"
  - "system_ops::{SystemReport, RestoreSource, backup_job, restore_job, busy, done, failed} and SystemWorker::busy"
  - "log lines: settings backed up, settings backup failed, settings restored source=, settings reset, restore refused reason="
affects: [05-70, 05-75]
plan_head_before: 9b26e9227315a06ea968f148a0ca60f1e93cdb57
plan_head_after: 56b8e81f65d1a0445e3eb7ca47cfb634977b2f09
actuals:
  tokens: 26000
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A job that must change shared state is split: the worker reads and checks and hands a RestoreSet to the main loop, the only settings writer, which applies it (SystemReport)"
    - "A folder swap that can be put back: stage as Properties.restore.tmp, keep the old as Properties.restore.old, roll back when the settings write fails"
key-files:
  created:
    - apps/sucrose/src/backup.rs
  modified:
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/system_ops.rs
    - apps/sucrose/tests/portal.rs
    - crates/sucrose-ipc/src/portal.rs
    - docs/FEATURES.md
key-decisions:
  - "SystemFailureView lost Copy so Unusable can carry its sentence; nothing copied it"
  - "The worker's report type became SystemReport (Answer, Restore, Reset) with the answer boxed; Reset has no file to read, so the main loop sends itself the report and a reset and a restore end in one place"
  - "A restore of a zip with a Properties folder saves and closes the open property documents (PropertiesHost::close_all) before the swap"
requirements-completed: []
coverage:
  - id: D1
    description: "Back up the settings and the Properties folder into one zip"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose/src/backup.rs#a_backup_holds_sucrose_json_and_the_properties_folder"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#system_backup_reset_and_restore_round_trip"
        status: pass
    human_judgment: false
  - id: D2
    description: "Restore from the Rust zip or a classic C# folder; refused backups change nothing"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose/src/backup.rs#a_zip_without_sucrose_json_or_with_unsafe_entries_is_refused"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#system_backup_reset_and_restore_round_trip"
        status: pass
    human_judgment: false
  - id: D3
    description: "Reset to the legacy defaults with the ID kept and a .bak, applied live"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose/src/backup.rs#reset_writes_the_defaults_keeps_the_id_and_the_bak_and_never_migrates_again"
        status: pass
    human_judgment: true
    rationale: "The live follow-up of a restore or reset with a wallpaper playing (renderers restart on the new settings, tray icon, language) was not run: no test plays a wallpaper through a restore, and the maintainer's eye check is 05-75"
duration: 20 min
completed: 2026-12-10
status: complete
---

# Phase 5 Plan 67: Settings backup, restore and reset Summary

**One-zip settings backup, restore from that zip or a classic C# folder, and reset to the legacy defaults, read on the system worker and applied live on the service's main loop with the installation ID kept and the previous file left as `.bak`.**

## Performance

- **Duration:** 20 min
- **Started:** 2026-12-09T22:38:34Z
- **Completed:** 2026-12-09T22:58:00Z
- **Tasks:** 2
- **Files modified:** 7 (1 created)

## Accomplishments

- `backup.rs`: `write_backup` (Setting/Sucrose.json as the file is plus Properties/**, no links, no `.tmp` files, through `<dest>.tmp` and a rename), `read_backup_zip` (Round C's `extract_theme` with `ExtractCaps::DEFAULT` into `Cache/restore-<pid>-<nanos>`, readable settings file, `Version` above `SETTINGS_VERSION` is `Newer`), `read_classic_folder` (at least one `*.json`, `migrate(folder, data_dir)`), `apply_restore` with a rollback of the Properties swap, `reset_into`.
- The IPC requests, views and failures were appended (protocol version stays 17); `PortalEvent::Settings` is reused for the whole new view.
- The service handles the three requests: Busy during a library move or while the worker has a job; the worker only reads; the main loop applies, then follows the new settings (tray icon, language, display placement fields, the restored theme or a reload of the playing wallpapers, volume, sound and performance rules), sends the whole view and the System answer.
- Restore and reset write only `Sucrose.json` (with `.bak`) and the `Properties` folder; a source scan test pins that backup.rs never reaches the startup module.

## Task Commits

1. **Task 1: backup, restore and reset round trip (tracer)** - `869a099c` (feat)
2. **Task 2: FEATURES rows** - `56b8e81f` (docs)

**Plan metadata:** the commit that carries this SUMMARY (docs: complete plan).

## Files Created/Modified

- `apps/sucrose/src/backup.rs` - backup, restore, reset and their 12 unit tests
- `apps/sucrose/src/system_ops.rs` - Backup and Restore jobs, `SystemReport`, Busy/done/failed answers, `SystemWorker::busy`
- `apps/sucrose/src/service.rs` - the three requests and the apply on the main loop (`WholeSettings`)
- `crates/sucrose-ipc/src/portal.rs` - the appended messages and `round_d_backup_messages_round_trip`
- `apps/sucrose/tests/portal.rs` - `system_backup_reset_and_restore_round_trip`
- `docs/FEATURES.md` - the System row and the legacy-problems bullet

## Decisions Made

See key-decisions. Restore keeps the current installation ID and takes the backup's consent answer (P3); a classic folder has none, so `restored_settings` runs `settle_at_start` with `Loaded`.

## Deviations from Plan

**1. [Rule 3 - Blocking] The worker's report type changed.** The restore result (a `RestoreSet`) is not a `PortalEvent`, so `Report` and `Runner` of the system worker now carry `SystemReport`; the three existing worker tests were adapted (a `collecting` helper). Clippy's large-variant lint made the answer `Box<PortalEvent>`. **Files:** system_ops.rs, service.rs. **Commit:** 869a099c.

**2. [Rule 1 - Bug avoided] `SystemFailureView` is no longer `Copy`** (the plan's `Unusable(String)`); nothing copied it. **Commit:** 869a099c.

**3. Plan text vs code:** the plan says `PortalEvent::Settings(Box<PortalSettings>)`; the code and the orchestrator note keep the existing `Settings(PortalSettings)`, so no second variant and no signature change.

**4. Extra test:** `a_failed_settings_write_puts_the_old_properties_folder_back` (the plan names eleven backup tests; this twelfth proves the rollback its must-have states).

**5. Task 2's round-trip test** (`round_d_backup_messages_round_trip`) was written in Task 1's commit, because the type changes it exercises landed there; Task 2's commit holds only the FEATURES rows. Its verify command ran and passed.

**6. AWAITING_TRANSLATION:** no Portal or service key was added, so xtask/src/localize.rs is untouched.

**Total deviations:** 2 auto-fixed (Rule 3, Rule 1) plus 4 notes. **Impact:** none on scope.

## Issues Encountered

- My first test fixtures wrote classic files without the `{"Properties": {...}}` wrapper the legacy shape has; the migration read defaults. Fixtures corrected.

## Verification

Ran: `cargo fmt --all`; `cargo clippy -p sucrose --all-targets -- -D warnings`; `cargo xtask ci` (fmt, clippy workspace, `cargo test --workspace`): exit 0, 87 binaries, 3844 passed, 0 failed, 138 ignored (3830 before this plan; +14). The plan's three verify commands passed with every named test showing its `... ok` line. The integration test `system_backup_reset_and_restore_round_trip` ran 10 times in a row, all green (0.24-0.49 s each); no Sucrose process was left (checked with tasklist).

Only read, not run: the live follow-up with a wallpaper playing (renderer restart on a restore, the restored theme started through `handle_use`, the performance governor reconfigured); the integration service plays no wallpaper. The tray icon was created and removed by the test's reset and classic restore (an icon only, no window or balloon). A reset's empty library location means the default library under the real legacy data folder (the service's `legacy_root`), which the service may list read-only; nothing was written there.

## Names later plans rely on

- `backup::{write_backup(data_dir, dest) -> Result<u64, BackupFailure>, read_backup_zip(archive, data_dir), read_classic_folder(folder, data_dir), restored_settings(restored, current), reset_settings(current), apply_restore(set, data_dir, write), restore_into(host, set, data_dir), reset_into(host)}`, `RestoreSet::{has_properties, source}`, `RestoreFailure::{Newer, Unusable(&'static str), Access}` with `view()` and `reason()`.
- `system_ops::{SystemReport::{Answer(Box<PortalEvent>), Restore(..), Reset}, backup_job, restore_job, busy, done, failed}`; `SystemWorker::busy()` (05-68 and 05-69 can use it for their own Busy answers).
- IPC: `PortalRequest::{BackUpSettings { path }, RestoreSettings(RestoreSourceView), ResetSettings}`; `SystemActionView::{Backup, Restore, Reset}`; `SystemFailureView::{Newer, Unusable(String)}`; `SystemFailureView` is not `Copy` any more.
- Tests: `backup::tests::*` (12), `round_d_backup_messages_round_trip`, `system_backup_reset_and_restore_round_trip`, and the helper `whole_settings_answer` in apps/sucrose/tests/portal.rs (sends a request, reads the Settings view and the System answer, with `quiet` turning the tray icon and Discord off at once: a reset or a classic restore brings the defaults, which have both on).
- Discord: a reset or a classic restore can turn Discord on; any later test that runs one against a real service must keep `quiet` (or Discord off over IPC first).

## Known Stubs

None.

## Threat Flags

None: the new surface (a user-chosen zip or folder) is T-05-140/141/142 of the plan's register, mitigated as written (extraction caps and staging, `Newer` refusal, Busy and the main-loop apply).

## Next Phase Readiness

05-70 adds the System page buttons and the save and open dialogs on these requests. This plan marks nothing; SVC-08 is marked by 05-75.

## Self-Check: PASSED

- Created file found: apps/sucrose/src/backup.rs
- Commits found in HEAD: 869a099c, 56b8e81f
