---
phase: 05-m4-product-features
plan: 115
subsystem: lock-screen
tags: [lock-screen, portal-protocol, ipc, service-worker, elevation, desk-10]
requires:
  - phase: 05-m4-product-features
    provides: "05-109 core lock_screen (LockConfig, LockStatus, live_support, MediumHeader), 05-112 platform serve_medium, provider_registered, ElevatedVerb::{LockApply, LockRemove}, 05-113 helper header rules"
provides:
  - "Portal protocol 19: GetLockScreen, ApplyLockScreen, LockScreen, LockScreenProgress, LockScreenApplied and their view types"
  - "sucrose_platform::lock_screen::{InstalledState, read_installed, read_installed_at, windows_build_and_ubr} and Capabilities::lock_screen_live"
  - "apps/sucrose/src/lock_screen.rs: LockScreenWorker with the Sync, unchanged-Apply, empty/over-cap and Enable-off rules over injected elevation, pipe server and installed-state reader"
affects: [05-116, 05-117, 05-118, 05-119, 05-120, 05-121, 05-122]
actuals:
  tokens: 35000
  tasks: 2
  commits: 4
tech-stack:
  added: []
  patterns: ["the 05-84 pattern: injected elevation call, real one passed only in service.rs run", "one Apply thread plus one pipe thread, outcome sent after the worker is free again"]
key-files:
  created:
    - apps/sucrose/src/lock_screen.rs
  modified:
    - crates/sucrose-ipc/src/portal.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/lock_screen.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_windows/lock_screen.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/src/os_linux.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/Cargo.toml
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/os_wallpaper.rs
    - apps/sucrose-portal/src/app.rs
    - docs/ARCHITECTURE.md
    - docs/FEATURES.md
key-decisions:
  - "Enable off is keyed on the theme after the Sync rule (the desktop's selected theme with Sync on), so Off from any card removes the lock screen that follows the desktop"
  - "An unusable Library.Selected (not Video or Gif, missing file, empty, over the cap) is passed over and the dialog's theme is used"
  - "A theme whose file has an extension the lock screen does not play, and a header that cannot be framed, are Failed (not MediumMissing); empty Source, missing file, 0-byte file and a key that is not one folder name are MediumMissing"
  - "The two log lines are formatted messages ('lock screen apply theme=<key> plan=<..>' and 'lock screen apply outcome=<..> ms=<n>') so the text 05-122 cuts by is exact; the key is escape_debug'd"
requirements-completed: []
plan_head_before: 0c862f98f37bb4f7e65817498f197e3623a66d48
plan_head_after: 8cd2ded03a5df49b5fafd8cf5449952b9b9f2556
commits: 4
duration: 30min
completed: 2026-12-17
status: complete
---

# Phase 5 Plan 115: Apply to Lock Screen in the service Summary

**The service applies a lock-screen choice with one OS prompt: Portal protocol 19, the read-only installed state with the live-support capability, and a worker that resolves the theme (Sync from `Library.Selected`), skips an unchanged Apply, serves the medium over the pipe while the injected elevation call runs, and reports Waiting, Applying, the outcome and a fresh view.**

## Performance

- **Duration:** about 30 min
- **Tasks:** 2 (Task 1 tracer, Task 2 TDD)
- **Files modified:** 16 (one new)

## Accomplishments

- Protocol 19 (`PORTAL_PROTOCOL_VERSION`): `PortalRequest::{GetLockScreen, ApplyLockScreen(LockScreenChoice)}` after `StopUpdate`; `PortalEvent::{LockScreen, LockScreenProgress, LockScreenApplied}` at the end; views carry theme keys and enums only, never a path. The pin test is now `protocol_version_is_19_for_round_f`; no other place named 18 as the current value (the service and the Portal use the constant).
- Platform: `Capabilities::lock_screen_live` (Windows when not WOW64, false elsewhere), `InstalledState` and `read_installed` (provider keys, `Config.json`, `Status.json`, SHA-256 of the installed DLL; read only), `read_installed_at` (the testable core over any folder), `windows_build_and_ubr` (RtlGetVersion and the HKLM `UBR` value, read only). `sha2` moved from the Windows-only to the general dependencies of sucrose-platform (already locked; `Cargo.lock` has no diff).
- Service: `LockScreenWorker` (one Apply at a time on its own thread, a second request is answered `Busy`), `resolve_medium`, `header_of`, `apply_plan`, `view_of`, `sync_theme`; `service.rs` answers `GetLockScreen`, queues `ApplyLockScreen` and routes the worker's events through `Event::LockScreen` to the Portal. `run` is the only place that builds `Deps::product` (real `run_elevated_at`, real `serve_medium`, real `read_installed`).
- The Portal (`apps/sucrose-portal/src/app.rs`) matches the three new events and only logs them (05-117 adds state and reader).
- Docs: ARCHITECTURE (worker paragraph) and the FEATURES lock screen row (one sentence, status unchanged).

## Task Commits

1. **Task 1 (tracer): Apply reaches the helper once, Portal hears Waiting, Applying, Applied** - `eafc5424` (feat). The tracer's verify (named tests, protocol 19 grep, build of sucrose and sucrose-portal, clippy) was re-run and passed before Task 2.
2. **Task 2 (tdd): the rules**
   - RED - `d439678c` (test): 11 tests; 6 failed for the planned reason, 6 already held (see TDD below).
   - GREEN - `30837ce8` (feat)
3. Extra test `8cd2ded0` (test): the real installed state is read without writing.

**Plan metadata:** the SUMMARY commit follows this file.

## TDD Gate Compliance (Task 2)

RED (`d439678c`) ran `cargo test -p sucrose --bin sucrose -- lock_screen::tests` on the Task 1 code plus two stubs (`check_size` returning Ok, `sync_theme` returning `Library.Selected`): 6 tests FAILED on the planned assertion, 6 passed. Failing, each for its intended reason: `sync_on_takes_the_video_or_gif_theme_selected_on_the_desktop` (served "Card", expected the desktop's theme), `sync_in_per_display_mode_reads_library_selected_and_not_the_assignments` (same cause: Task 1 ignored Sync), `an_unchanged_apply_makes_no_elevated_call` ("nothing to change, no prompt"), `a_missing_empty_or_unnamed_medium_is_medium_missing` (a 0-byte file gave Applied), `a_medium_one_byte_over_the_cap_fails_before_any_prompt` (`check_size(MAX+1)` was Ok), `enable_off_on_the_current_medium_runs_lock_remove_and_on_another_theme_does_nothing` ("another theme: nothing changes"). Already green at RED, honestly: `a_second_apply_while_one_runs_is_busy` (Busy is part of the worker built in Task 1), `a_refused_prompt_is_refused_and_a_failed_helper_is_failed` (the mapping is part of the tracer), `a_theme_key_that_is_not_one_folder_name_is_refused` (`check_selected` already refuses such keys; GREEN added the explicit `single_name` check before the library is touched and the Sync-selection key check), `sync_on_with_another_type_selected_takes_the_dialog_theme` (Task 1 never read the selection), `the_view_names_the_theme_and_the_live_support_from_the_installed_state` (the view was built in Task 1), and the tracer test. The format of cargo's test output is not one of the formats of `gsd_run check tdd-red-evidence`, so the classifier was not run; the semantic assessment above is from the panic messages in `target/vlog/115-2-red.log`. GREEN: all 12 tests pass.

## Decisions Made

See `key-decisions`. No new `docs/DECISIONS.md` entry (D-069 already records the design; the next free number is unchanged, D-070 not taken).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `sha2` moved to the general dependencies of sucrose-platform**
- **Found during:** Task 1 (the installed-state reader hashes the DLL in OS-neutral code)
- **Fix:** `sha2 = { workspace = true }` under `[dependencies]` instead of `[target.'cfg(windows)'.dependencies]`; already locked, no `Cargo.lock` change.

**2. [Rule 3 - Blocking] `os_wallpaper::single_name` made `pub(crate)`** (file not in the plan's list) so the worker reuses the one folder-name rule instead of copying it.

**3. [Plan reading] Apply on a theme with a medium of an extension the lock screen does not play** is `Failed` (nothing changed), the plan names only empty/missing as `MediumMissing`.

**Total deviations:** 3 minor; no scope creep.

## Issues Encountered

- `cargo xtask ci` stopped at the known load-sensitive `memory_detail_counts_live_heap_blocks` (passed alone); the workspace was then run with `cargo test --workspace --no-fail-fast -j 4`: 4402 passed, 0 failed. Clippy `--workspace --all-targets -D warnings` and `cargo fmt --all` were clean.

## What was run and what was only read

Run: the 12 `lock_screen::tests` (25 loops, all green), `portal::tests` of sucrose-ipc, the 3 platform reader tests (the platform test binary filtered on `lock_screen` looped 20 times, 29 tests each, all ok), clippy and the full workspace tests above. Not run (by rule, note 19): no real service process received a lock-screen request, no test starts `sucrose-elevate.exe`, opens a pipe to a helper or reaches `run_elevated_at`; no `portal.rs` integration test was written for the new requests (the serialization is tested in sucrose-ipc and the worker in-process). The macOS and Linux arms were not compiled here (CI and the Docker check cover them); the new items are used on every target (`program_files_dir` and `windows_ubr` have unsupported stubs re-exported by os_linux and os_macos). The real reader on this PC: the provider key and `%ProgramFiles%\Sucrose` are absent (checked with read-only `reg.exe query` and a directory listing).

## Names later plans rely on

- ipc: `PortalRequest::{GetLockScreen, ApplyLockScreen}`, `PortalEvent::{LockScreen, LockScreenProgress, LockScreenApplied}`, `LockScreenChoice {theme, enable, fit, mute, sync}`, `LockScreenView {enabled, theme, fit, mute, sync, applying, live, build, ubr}`, `LockFitView`, `LiveSupportView`, `LockProgressView::{Waiting, Applying}`, `LockApplyOutcome::{Applied, Refused, Failed, MediumMissing, Busy}`, `PORTAL_PROTOCOL_VERSION = 19`.
- platform: `Capabilities::lock_screen_live`, `lock_screen::{InstalledState, read_installed, read_installed_at, windows_build_and_ubr}`.
- service: `lock_screen::{LockScreenWorker::{new, view, apply}, Deps, Deps::product, Machine, Resolved, ResolveError, ApplyPlan, Want, resolve_medium, header_of, check_size, apply_plan, view_of, sync_theme}`, `Event::LockScreen`.
- Log lines (05-122 cuts by them): `lock screen apply theme=<key> plan=<nothing|remove|apply>` and `lock screen apply outcome=<applied|refused|failed|medium_missing|busy> ms=<n>` (ms counted from the start of the Apply thread's work; the start line comes after the theme is resolved and its file hashed).
- Tests by exact name: the 12 `lock_screen::tests::*` of apps/sucrose, `portal::tests::{protocol_version_is_19_for_round_f, the_lock_screen_messages_round_trip_under_protocol_19}`, platform `lock_screen::tests::{the_installed_state_reads_config_status_and_the_dll_hash_and_a_bad_file_reads_as_none, an_empty_install_folder_reads_as_nothing_installed, the_real_machine_state_is_read_without_writing_and_agrees_with_the_provider_keys}`.

## Known Stubs

None.

## Threat Flags

None beyond the plan's register: T-05-322 (the key must be one folder name, checked before the library is touched, for the dialog's and for the synced key), T-05-323 (one Apply, Busy for the second, the loop never waits), T-05-324 (views carry keys and enums only).

## Next Phase Readiness

05-116 onward can send `ApplyLockScreen` from the Portal (05-117 adds the dialog state; the Portal only logs the events now). The Sandbox runs (05-121, 05-122) cut the Apply measurement by the two log lines.

## Self-Check: PASSED
