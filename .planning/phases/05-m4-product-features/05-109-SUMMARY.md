---
phase: 05-m4-product-features
plan: 109
subsystem: lockscreen
tags: [lock-screen, credential-provider, ffi, logonui, crash-guard, state-machine, desk-10]
requires:
  - phase: 05-m4-product-features
    provides: "05-ROUND-F-S1-RECORD.md (the S1 run), the Round A spike source (read only), apps/sucrose-elevate/build.rs (static runtime pattern), xtask check-imports --no-vc-runtime"
provides:
  - "crates/sucrose-lockscreen: the production credential-provider DLL (sucrose_lockscreen.dll), CLSID {EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}, no tile, DllGetClassObject and DllCanUnloadNow only, inert outside LogonUI.exe and outside a protected folder"
  - "session.rs: the pure end-of-session, fail-safe and crash-guard state machine with the S1 replay, the pinned log vocabulary and the swap bookkeeping"
  - "sucrose_core::lock_screen: the shared contract (names, Fit, MediumKind, LockConfig, LockStatus, CrashGuard, medium header framing, magic check, live_support)"
  - "D-068 (the S1 outcome) and the ARCHITECTURE entry of the new FFI crate"
affects: [05-110, 05-111, 05-112, 05-113, 05-114, 05-115, 05-116, 05-117, 05-118, 05-119, 05-120, 05-121, 05-122]
actuals:
  tokens: 45500
  tasks: 3
  commits: 4
plan_head_before: 4858b1062c3ff7c86a139822321312cbad9c36fc
plan_head_after: 5e437cd57b9637aaf5e2b4d9c6397cadd3376899
tech-stack:
  added: ["windows-core 0.62.2 as a workspace dependency (already locked through windows 0.62.2; no new Cargo.lock package)"]
  patterns: ["a pure OS-independent state machine for a worker that lives in a foreign process", "static VC++ runtime for one cdylib through rustc-link-arg-cdylib, decided by CARGO_CFG_TARGET_OS/ENV", "TDD with stub bodies so RED fails on assertions, not on compilation"]
key-files:
  created:
    - crates/sucrose-lockscreen/Cargo.toml
    - crates/sucrose-lockscreen/build.rs
    - crates/sucrose-lockscreen/src/lib.rs
    - crates/sucrose-lockscreen/src/provider.rs
    - crates/sucrose-lockscreen/src/session.rs
    - crates/sucrose-lockscreen/src/trust.rs
    - crates/sucrose-lockscreen/src/paths.rs
    - crates/sucrose-lockscreen/tests/dll_load.rs
    - crates/sucrose-core/src/lock_screen.rs
  modified:
    - Cargo.toml
    - Cargo.lock
    - crates/sucrose-core/src/lib.rs
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "D-068 (the next free id; D-067 was the last): the S1 outcome, live playback with the still image as the fallback, 26100 the first verified build, D-055's Sandbox build statement corrected"
  - "At the unlock, a gone-class HRESULT means the images are gone (Action::ImagesAway): no restore call, no frame, a quiet end on the window going or after 30 s; only any other error restores and stops"
  - "The crash guard resets only on 1 s of the password screen, on the images going away after a first frame in the same session, or on a quiet end"
requirements-completed: []
coverage:
  - id: D1
    description: "The production DLL builds, imports no VC++ runtime library, loads into a test process and answers DllGetClassObject for its own CLSID only (the spike and legacy CLSIDs get CLASS_E_CLASSNOTAVAILABLE), exports no DllMain, DllRegisterServer or DllUnregisterServer"
    verification:
      - kind: integration
        ref: "crates/sucrose-lockscreen/tests/dll_load.rs#the_built_dll_answers_for_its_own_clsid_only"
        status: pass
      - kind: other
        ref: "cargo xtask check-imports --no-vc-runtime target/debug/sucrose_lockscreen.dll: ok"
        status: pass
    human_judgment: false
  - id: D2
    description: "SetUsageScenario acts only in LogonUI.exe and only from a protected folder; every COM entry runs inside catch_unwind"
    verification:
      - kind: unit
        ref: "provider::tests::{only_logonui_is_the_host, the_provider_has_no_tile_and_starts_nothing_outside_logonui, every_com_entry_runs_inside_the_crash_guard}, trust::tests::{program_files_inheritance_is_trusted_and_a_user_owned_folder_is_not, a_reparse_point_or_a_null_dacl_is_refused}"
        status: pass
    human_judgment: false
  - id: D3
    description: "The end of the lock session, the fail-safe and the crash guard are decided by pure code, and the S1 unlock replays to a quiet end with no restore request and no error line"
    verification:
      - kind: unit
        ref: "session::tests (23 tests, among them the_s1_unlock_sequence_ends_quietly_without_a_restore); also run in Docker on Linux"
        status: pass
    human_judgment: false
  - id: D4
    description: "The shared contract sucrose_core::lock_screen (names, config, status, guard, header framing, magic check, live_support) is pure and tested"
    verification:
      - kind: unit
        ref: "lock_screen::tests (8 tests)"
        status: pass
    human_judgment: false
  - id: D5
    description: "D-068 and the ARCHITECTURE entry are on record; D-055 is byte-identical to a9baedf6"
    verification:
      - kind: other
        ref: "Task 3 verify chain: VERIFY_OK (D-055 hash, HRESULT, 26100 and 26300 in D-068, two or more ARCHITECTURE mentions, LF)"
        status: pass
    human_judgment: false
  - id: D6
    description: "The DLL behaves in a real LogonUI session (no tile, the clean unlock, a registration through the helper)"
    verification: []
    human_judgment: true
    rationale: "Nothing in this plan registers the provider or loads the DLL into LogonUI (CLAUDE.md desktop safety); the Sandbox checkpoints 05-114 and 05-122 prove it"
duration: 26min
completed: 2026-12-16
status: complete
---

# Phase 5 Plan 109: The production lock screen DLL crate Summary

**The production credential-provider crate exists (CLSID {EFE32BAF-…}, no tile, no DllMain, static VC++ runtime, inert outside LogonUI and outside a protected folder), the unlock defect of the S1 run is fixed in a pure state machine whose replay of the S1 log ends quietly, the shared contract lives in sucrose_core::lock_screen, and D-068 records the S1 outcome.**

## Performance

- **Duration:** 26 min
- **Started:** 2026-12-16T17:02:30Z
- **Completed:** 2026-12-16T17:28Z
- **Tasks:** 3 (Task 2 as RED and GREEN)
- **Files modified:** 14 (9 new)

## Accomplishments

- **The DLL (Task 1, tracer):** `crates/sucrose-lockscreen` is a workspace member (cdylib plus rlib). `provider.rs` ports the spike's dummy provider (0 fields, 0 credentials, `CREDENTIAL_PROVIDER_NO_DEFAULT`, no auto-logon) with the production CLSID built at compile time from `sucrose_core::lock_screen::PROVIDER_CLSID` through the new const fn `guid_u128`. It exports `DllGetClassObject` and `DllCanUnloadNow` only. `SetUsageScenario` records `NotLogonUi`, `Untrusted` or `Ready` and starts nothing (the hook is 05-110). `trust.rs` ports the spike's rule and adds TrustedInstaller as a trusted owner and writer (recognised by its SID parts); `folder_is_trusted` checks the folder itself, `open_trusted_existing` checks the opened handle. `build.rs` links the VC++ runtime statically for the cdylib only (nine `rustc-link-arg-cdylib` lines, decided by `CARGO_CFG_TARGET_OS`/`CARGO_CFG_TARGET_ENV`) and adds the VERSIONINFO resource.
- **The state machine (Task 2):** `session.rs` compiles on every OS. `Session::observe` (window and timers) and `Session::tick` (what the XAML work found) return an `Action`; the S1 sequence (swap, frames, error 0x80004003 with the window still there, window gone) yields `ImagesAway` then `EndQuietly(WindowGone)`, no restore request and no error-vocabulary line. The swap bookkeeping (`Swaps`, `find_named`, `Attach`, `Restore`) is ported generic over the element type, with `Swaps::forget_elements` for the Lost phase.
- **The contract (Tasks 1 and 2):** `sucrose_core::lock_screen` with the names, `Fit`, `MediumKind`, `LockConfig`, `LockStatus`, `CrashGuard`, the framed `MediumHeader`, `magic_matches` and `live_support`.
- **D-068 and ARCHITECTURE (Task 3).**

## Task Commits

1. **Task 1: the DLL loads in a test process and answers only for its own CLSID** - `0c415a8a` (feat)
2. **Task 2 RED: failing tests for the session, the crash guard and the contract models** - `52830f19` (test)
3. **Task 2 GREEN: the state machine and the contract functions** - `ea53a24a` (feat)
4. **Task 3: D-068 and the ARCHITECTURE entry** - `5e437cd5` (docs)

**Plan metadata:** the SUMMARY commit follows this file (docs: complete plan).

## TDD evidence (Task 2)

- **RED (52830f19):** the state machine and the pure functions were stubs (inert values), so the run failed on assertions, not on compilation. `cargo test -p sucrose-lockscreen --lib -- session::tests`: 17 failed, 6 passed (the carried-over swap tests pass already); `cargo test -p sucrose-core --lib -- lock_screen::tests`: 6 failed, 2 passed. Logs: target/vlog/109-2-red.log and 109-2-red-core.log. The cargo test output is not one of the report formats of `gsd_run check tdd-red-evidence`, so that classifier was not run; the semantic assessment is: each failing test failed on the planned assertion (for example `the_s1_unlock_sequence_ends_quietly_without_a_restore` on the first `Action::Continue` where `ImagesAway` was expected), not on a load or build fault.
- **GREEN (ea53a24a):** 23 session tests and 8 contract tests pass (target/vlog/109-2.log, 109-2-core.log).

## Files Created/Modified

- `crates/sucrose-lockscreen/{Cargo.toml,build.rs,src/lib.rs,src/provider.rs,src/session.rs,src/trust.rs,src/paths.rs,tests/dll_load.rs}` - the crate
- `crates/sucrose-core/src/lock_screen.rs` (new), `crates/sucrose-core/src/lib.rs` - the shared contract
- `Cargo.toml` (workspace dependency windows-core), `Cargo.lock` (only the sucrose-lockscreen package entry)
- `docs/DECISIONS.md` (D-068), `docs/ARCHITECTURE.md` (three mentions of the crate and the unsafe rule)

## Decisions Made

- D-068 is the next free number (D-067 was the last at HEAD); recorded verbatim with the maintainer's two choices.
- `Action::ImagesAway(i32)` is an extra action (not in the plan's list): the Lost phase needs a log line (IMAGES_AWAY) and a signal to call `Swaps::forget_elements`, and `log_line(&Action)` only sees the action.
- A decoder failure at any time (not only before the first frame) is a fail-safe stop: restoring is the D-055 default, and a frozen last frame on the lock screen is the worse outcome.
- `Swaps::new()` takes no `Session`: the spike's separate `Session` struct (a list of swapped names) is replaced by the new state machine; `Swaps` is self-contained.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The nested cargo build of tests/dll_load.rs found the wrong profile folder**
- **Found during:** Task 1
- **Issue:** the spike's way (the test executable's parent's parent is the profile folder) fails here: this cargo puts test executables under `target/debug/build/<package>/<hash>/out`, so the nested `cargo build --lib` built into a wrong target folder (40 s, no DLL at the expected path).
- **Fix:** the profile folder is the nearest ancestor of the test executable named `debug` or `release`.
- **Files modified:** crates/sucrose-lockscreen/tests/dll_load.rs
- **Verification:** `the_built_dll_answers_for_its_own_clsid_only` passes in 0.4 s; the whole test run was repeated 20 times without a failure.
- **Committed in:** 0c415a8a

**2. [Rule 3 - Blocking] The integration test needs its own unsafe allowance**
- **Found during:** Task 1
- **Issue:** the workspace lint `unsafe_code = "deny"` applies to the test crate; the crate-level allow in lib.rs does not reach it.
- **Fix:** `#![allow(unsafe_code)]` at the top of dll_load.rs (the block keeps its `// SAFETY:` comment).
- **Committed in:** 0c415a8a

### Other notes

- `cargo fmt` ran after the Task 1 commit had been staged for dll_load.rs, so its formatting change is in the Task 2 RED commit (52830f19).
- The plan lists the contract's constants and types under Task 1 and the model tests under Task 2; Task 1 committed the names, the CLSID and `guid_u128` only, the models arrived with Task 2's RED and GREEN.

**Total deviations:** 2 auto-fixed (both Rule 3). **Impact on plan:** none on scope.

## Issues Encountered

None beyond the two fixes above.

## What was run and what was only read

- **Run:** `cargo build -p sucrose-lockscreen`; `cargo test -p sucrose-lockscreen` (32 unit tests and the dll_load test), repeated 20 times (0 failures) because the plan adds FFI and ACL calls; `cargo test -p sucrose-core --lib -- lock_screen::tests`; `cargo clippy -p sucrose-lockscreen -p sucrose-core --all-targets -- -D warnings` (clean); `cargo xtask check-imports --no-vc-runtime target/debug/sucrose_lockscreen.dll` (ok; imports are advapi32, kernel32, combase, oleaut32, ntdll and api-ms-win-* only); the Task 3 verify chain (VERIFY_OK); `cargo xtask ci > target/vlog/109-ci.log` (exit 0: fmt, clippy -D warnings, the workspace tests: 4299 passed, 0 failed, 142 ignored, which is 4258 plus the 41 new tests; the import check of the helper).
- **Linux:** `cargo clippy -p sucrose-lockscreen -p sucrose-core --all-targets --locked -- -D warnings` and `cargo test` of both crates in the Docker rust image with the repository mounted read-only (target/linux-check/109-lockscreen.log, exit 0; the crate builds as an empty library plus the session module, 23 session tests pass on Linux).
- **Only read, not run:** macOS (not run; the crate's only non-Windows code is the pure session module and the contract, which compile on Linux without a cfg); i686 and aarch64 Windows builds (CI builds them; the static-runtime arguments are the helper's, which builds on all three).
- **Machine state:** the tests read the ACL of the Program Files known folder (read only, to prove TrustedInstaller recognition) and the folder of the test executable; nothing else outside target/ and the temp folder was touched. No registration, no registry write, no HKLM access, no DLL load outside the test process, no UAC prompt, no desktop capture, no network. The real credential-provider keys, %ProgramFiles%\Sucrose, %ProgramData%\Sucrose and the lock-screen picture were neither read nor written.
- **Cargo.lock:** git diff a9baedf6 -- Cargo.lock adds only the sucrose-lockscreen package entry (dependencies embed-resource, sucrose-core, windows 0.62.2, windows-core 0.62.2); target/vlog/109-1-lock.diff.

## Names later plans rely on

**Crate** `sucrose-lockscreen` (library name `sucrose_lockscreen`, DLL `sucrose_lockscreen.dll` in the profile folder). Modules: `session` (every OS); `provider`, `trust`, `paths` (Windows only).

- `provider`: `PROVIDER_GUID`, `Decision {None, NotLogonUi, Untrusted, Ready}`, `decide(image_path, folder_is_trusted: impl FnOnce() -> bool)`, `is_logonui_image`, `last_decision`; private `on_usage_scenario` (05-110 starts the worker when the decision is `Ready`); exports `DllGetClassObject`, `DllCanUnloadNow`.
- `trust`: `Principal {System, Administrators, TrustedInstaller, Other}`, `Ace`, `CHANGE_RIGHTS`, `is_trusted`, `Security`, `security_of_path`, `is_reparse_point`, `folder_is_trusted(&Path)`, `open_trusted_existing(&Path, write: bool) -> Option<File>` (write opens for append).
- `paths`: `own_folder`, `config_file`, `status_file`, `guard_file`, `media_folder`, `cache_folder`, `log_file` (all `Option<PathBuf>`, all inside the DLL's own folder; the log is `Logs\LockScreen.log`).
- `session`: `Session` (`new`, `guard(strikes) -> GuardDecision`, `observe(WindowState, now_ms) -> Action`, `wants_scan(now_ms)`, `tick(TickOutcome, now_ms) -> Action`, `take_strike_change() -> Option<u8>` (the guard file value to write), `strikes`, `phase`, `first_frame_shown`, `is_finished`, `elements() -> Option<Elements>` and `end_kind() -> Option<EndKind>` (the status fields), associated `log_line(&Action)`, `restore_line(name, Restore, FailReason)`, `stopped_line(FailReason)`); `Phase {Idle, Searching, Showing, Lost{since_ms}, Suspended{since_ms}, Ended(EndReason), Stopped(FailReason), Inert}`; `WindowState {Gone, Hidden, Visible}`; `TickOutcome {Scanned{found, password_screen}, FrameShown, Error(i32), Panic, DecoderFailed}`; `Action {Continue, SkipXaml, ImagesAway(i32), EndQuietly(EndReason), FailSafe(FailReason)}`; `EndReason {WindowGone, WindowHidden, ImagesGone}` (`text()`); `FailReason {Error(i32), Panic, Decoder, NoFrame, NothingFound}` (`why()`); `GuardDecision {Inert, Start{strikes}}`; `Swaps<I>` (`new`, `has`, `any`, `forget_elements`, `attach`, `scan`, `restore_all`), `Attach`, `Scan`, `Restore`, `TreeNode`, `ImageElement` (methods return `Result<_, ElementError>`, `ElementError(pub i32)`), `find_named`, `TARGET_NAMES`, `MAX_DEPTH`, `FRAME_RATE`, `is_gone_hresult`, `GONE_HRESULTS` and the five code constants, `QUIET_END`, `IMAGES_AWAY`, `ERROR_VOCABULARY`, `HIDDEN_END_MS`, `LOST_END_MS`, `GIVE_UP_MS`, `FIRST_FRAME_MS`, `PASSWORD_RESET_MS`, `SCAN_INTERVAL_MS`.
- **How 05-110 drives the machine:** call `guard(strikes read from Guard.json)` once; on `Start` write `take_strike_change()` to the file; every tick call `observe`, and on `Continue` do the XAML work (scan when `wants_scan`, else a frame) and report it with `tick`; on `ImagesAway` call `Swaps::forget_elements` and write `log_line`; on `FailSafe(reason)` write `log_line`, call `Swaps::restore_all`, write `restore_line` for each result and `stopped_line`; after every call write `take_strike_change()` when it is `Some`. `observe(Gone)` ends the session in every active phase, also while searching: the worker must not report `Gone` before it has found the LogonUI window once (report `Hidden` or do not call `observe` until then). Status after the session: `elements()` and `end_kind()`.
- `sucrose_core::lock_screen`: `PROVIDER_CLSID`, `PROVIDER_NAME`, `DLL_FILE`, `INSTALL_FOLDERS` (["Sucrose","LockScreen"] under %ProgramFiles%), `CONFIG_FILE`, `STATUS_FILE`, `GUARD_FILE`, `MEDIA_FOLDER`, `MEDIUM_STEM` ("Medium": the copy is Media\Medium.<ext>), `CACHE_FOLDER`, `LOGS_FOLDER`, `LOG_FILE`, `guid_u128`, `Fit {Cover, Fill, Fit, Center}` (`ALL`, `as_str`, `parse`; JSON lowercase, lenient), `MediumKind {Video, Gif}` (`for_extension`), `MEDIA_EXTENSIONS`, `is_media_extension`, `MAX_MEDIUM_BYTES`, `CONFIG_VERSION`, `ConfigError`, `LockConfig {version, enabled, kind, medium: Option<String>, fit, muted}` (`parse`; `muted` defaults to true), `Elements {Found, NotFound, CrashGuard}`, `DecoderKind {MediaFoundation, Gif}`, `EndKind {Quiet, FailSafe}`, `LockStatus {build, ubr, elements, decoder, end}`, `CrashGuard {strikes}` (`is_on`), `MAX_STRIKES`, `HEADER_MAGIC` ("SLM1"), `MAX_HEADER_BYTES` (512), `MediumHeader {kind, extension, size}`, `encode_header` (magic, u32 little-endian JSON length, JSON; validates) and `decode_header` (returns the header and the bytes taken), `FramingError`, `magic_matches`, `LiveSupport`, `VERIFIED_BUILDS` ([26100]), `live_support`.
- **Tests later plans may run by name:** the 23 `session::tests::*` (RED list of the plan plus `the_five_gone_class_codes_are_recognised_and_only_those`, `a_rebuilt_element_after_the_images_went_away_keeps_its_own_source`, `no_first_frame_within_thirty_seconds_restores_and_stops`, `the_search_finds_both_images_at_any_depth_and_stops_at_the_depth_limit`, `a_swap_that_fails_half_way_is_still_restored_and_a_source_that_does_not_stick_is_an_error`, `a_picture_logonui_sets_later_is_the_new_original_and_is_left_alone_on_restore`, `a_rebuilt_element_is_swapped_and_the_old_one_restored`), `provider::tests::*` (also `the_guid_is_the_contracts_clsid_and_not_a_foreign_one`), `trust::tests::*` (also `the_real_program_files_folder_is_trusted_and_a_scratch_folder_the_user_made_is_not`), `paths::tests::every_file_lies_inside_the_folder_of_the_dll`, `lock_screen::tests::*` (8), and the integration test `the_built_dll_answers_for_its_own_clsid_only` (`cargo test -p sucrose-lockscreen --test dll_load`).
- **Build:** `cargo build -p sucrose-lockscreen` writes `target/debug/sucrose_lockscreen.dll`; `cargo xtask check-imports --no-vc-runtime <dll>` proves the import table.

## Out-of-scope findings

- None that need action. For 05-110: the plan's `window gone at any phase` rule is implemented literally (see "How 05-110 drives the machine").

## Known Stubs

None.

## Threat Flags

None: the new surface (the provider, the folder trust check) is the plan's own threat model (T-05-300..304, T-05-339); the `trust` tests read only the ACL of the Program Files folder.

## Next Phase Readiness

05-110 (the hook and the worker in LogonUI) can call the state machine and the swap bookkeeping as described above; 05-112 (the elevated helper and registration) owns `DllRegisterServer`-equivalent registry work and D-069; nothing in the DLL needs a change for them.

---
*Phase: 05-m4-product-features, Plan 109*
*Completed: 2026-12-16*

## Self-Check: PASSED
