---
phase: quick-261216-mou
plan: 01
subsystem: test-harness
tags: [tests, harness, update-check, telemetry, discord]
status: complete
requirements-completed: []
key-files:
  modified:
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose/tests/portal.rs
commits: 2
plan_head_before: b43f213de10230342356f93879b72841f50769d8
plan_head_after: f5eabb64c034b987a66aee1044acaa222f687fa2
actuals:
  tasks: 2
  commits: 2
---

# Quick 261216-mou: TestService::start_migrated starts quiet

`TestService::start_migrated` now writes the scratch `Setting/Sucrose.json` before the service starts, so a service started from the maintainer's migrated classic settings no longer starts an automatic update check, an Update post, the telemetry module or the Discord module by itself. Only the two test files changed. No product code, flag or setting was added.

## Commits

- 17371eee test(261216-mou): the harness writes the quiet migrated settings before the service starts (Task 1, tracer)
- f5eabb64 test(261216-mou): start_migrated writes the quiet settings and takes overrides (Task 2)

## What changed

- `common::write_migrated_settings(dir, legacy_root, overrides)` runs `sucrose_config::migrate::migrate` and `keep_legacy_library` (the pair the service's own first start runs), merges the quiet keys (General.ConsentAnswered true, TelemetryData false, ExceptionData false, Hook.DiscordConnect false, Update.Auto false), then the overrides, and writes `Setting/Sucrose.json`.
- `TestService::start_migrated_from(name, legacy_root, overrides)` starts the service on that file.
- `TestService::start_migrated(name, overrides)` takes this machine's classic folder from `sucrose_core::paths::legacy_data_dir()` (read-only) and calls the above. Its one caller, the ignored `a_loop_change_reaches_the_running_renderer`, passes `&json!({})`; its doc comment is rewritten.
- Removed: `TestService::turn_discord_off` (the IPC step that came too late, after the service had already decided its modules) and the portal.rs test `the_harness_turns_discord_off_over_ipc`; the unused `SettingChange` import in common/mod.rs went with them.
- New tests in portal.rs, plus the helper `fake_classic_folder(name)` (a per-process folder in the OS temp folder, outside the repository, with all four switches on):
  - `a_migrated_start_writes_the_quiet_keys_over_the_classic_settings` (every OS, no service): the five quiet keys hold, Portal.LibraryPagination 12, General.AppVisible false and the classic library path survive, `Settings::from_slice` parses the same typed values, and an override (Update.Auto true, LibraryPagination 20) wins while the other quiet keys stay.
  - `a_migrated_start_starts_no_update_check_telemetry_or_discord` (Windows service): the real service started on the fake classic folder.

Log lines of the Windows test (service log in the scratch folder):

```
settings loaded outcome=Loaded volume=100 ... app_visible=false
module off name="update"
module off name="telemetry"
module off name="discord"
```

No `update automatic check`, `module started name="telemetry"` or `discord connected` line; the test asserts that.

## Names later plans rely on

- New public harness items: `common::write_migrated_settings`, `TestService::start_migrated_from`.
- Changed signature: `TestService::start_migrated(name, overrides: &Value)` (was one argument).
- Removed: `TestService::turn_discord_off`, test `the_harness_turns_discord_off_over_ipc`.

## Verification (what was run)

- `cargo fmt --all --check`: pass.
- `cargo clippy -j 4 --workspace --all-targets -- -D warnings`: exit 0 (target/vlog/261216-mou-clippy.txt).
- `cargo test -j 4 -p sucrose --no-fail-fast`: 1286 passed, 0 failed, 83 ignored across all binaries (target/vlog/261216-mou-tests.txt); both new tests ok by name.
- The two new tests looped 20 times together: 20 of 20 passed. No COM, shell, registry, process or pipe FFI was added, so no wider loop was run.
- Gate greps of the plan: no remaining `turn_discord_off`, no old doc phrases; the commits naming 261216-mou touch only the two test files; both files are i/lf w/lf.

## Not run

- The ignored desktop tests, by design (`a_loop_change_reaches_the_running_renderer` plays the maintainer's real wallpaper from the real classic settings). `start_migrated` itself, which reads the real classic folder, was therefore never executed; only `start_migrated_from` on a fake folder was.
- Linux and macOS clippy and tests: left to CI after the maintainer pushes. No cfg arm was added and the cross-OS test uses no OS-specific call.
- The workspace-wide `cargo test --workspace`: only the sucrose package was tested here; the orchestrator runs the workspace gate.

## Deviations from Plan

None. The plan was executed as written. One expected cleanup: clippy flagged the `SettingChange` import in common/mod.rs as unused after the removal, and it was dropped (covered by plan step 3).

## Out-of-scope findings

None.

## Self-Check: PASSED

Both commits exist on develop-rust, both files are present, and the SUMMARY and PLAN are left uncommitted for the coordinator.
