---
phase: 05-m4-product-features
plan: 112
subsystem: lockscreen
tags: [lock-screen, elevated-helper, named-pipe, authenticode, hklm, program-files, desk-10]
requires:
  - phase: 05-m4-product-features
    provides: "05-109 sucrose_core::lock_screen (names, header framing, magic check), 05-110 the files the helper must create, 05-111 DecoderKind and Trust::create_new"
provides:
  - "sucrose_platform::lock_screen: LockMachine, apply_with, remove_with, refresh_with, the pure plan of the three elevated verbs"
  - "os_windows::lock_screen: WindowsLockMachine, RuntimeTrust, the one-shot medium pipe (serve_medium, receive_medium), provider_registered"
  - "ElevatedVerb::{LockApply, LockRemove, LockRefresh} and ElevatedVerb::wait_limit_ms (10 minutes for lock-apply)"
  - "D-069 and the ARCHITECTURE helper row"
affects: [05-113, 05-114, 05-115, 05-116, 05-118, 05-121, 05-122]
actuals:
  tokens: 105000
  tasks: 3
  commits: 4
plan_head_before: a66c3a121b338e9fc80a4d7c0b3048b151d2fca8
plan_head_after: 4e54b25da3f29be5f1a5d3dd881810dcae5a90d5
tech-stack:
  added: ["sha2 (already locked) as a Windows dependency of sucrose-platform; windows crate feature Win32_System_IO (no Cargo.lock change)"]
  patterns: ["trait-plus-fake machine for an elevated verb (the power_override pattern)", "overlapped pipe I/O with a cancel flag and an idle limit", "libraries loaded from System32 at run time so the helper's import table stays KnownDLLs"]
key-files:
  created:
    - crates/sucrose-platform/src/lock_screen.rs
    - crates/sucrose-platform/src/os_windows/lock_screen.rs
  modified:
    - Cargo.lock
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/userinit.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_windows/userinit.rs
    - crates/sucrose-platform/src/os_windows/elevate.rs
    - crates/sucrose-platform/src/os_linux.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-core/src/lock_screen.rs
    - apps/sucrose-elevate/src/main.rs
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "D-069 (the next free id; D-068 was the last at HEAD): the production design of the lock screen"
  - "The medium header carries the SHA-256 and the settings (theme key, Fit, Mute, Sync), so the helper can write Config.json without any other input"
  - "A folder others can change is never walked with elevated rights: lock-remove deletes the keys and refuses to delete files there"
requirements-completed: []
coverage:
  - id: D1
    description: "lock-apply, lock-remove and lock-refresh follow the plan's order and refusals (WOW64, untrusted folders, machine and signature parity, medium cap/magic/digest, registration last and read back, Off removes everything, a file in use is deleted at restart, refresh only while registered, nothing touched when not elevated)"
    verification:
      - kind: unit
        ref: "sucrose-platform lib lock_screen::tests (15 tests over the in-memory LockMachine, all named in the plan)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The medium crosses a real named pipe inside one test process with the client opened for identification only; a client that is not the expected image, a second server on the same name and a cancelled wait are refused"
    verification:
      - kind: integration
        ref: "os_windows::lock_screen::tests::{the_medium_crosses_a_real_pipe_with_identification_only, a_client_that_is_not_the_expected_image_is_refused, a_second_server_on_the_same_name_is_refused, the_server_stops_waiting_when_the_helper_has_ended}"
        status: pass
    human_judgment: false
  - id: D3
    description: "RuntimeTrust answers the same signer as the static check and the helper's import table stays KnownDLLs only"
    verification:
      - kind: unit
        ref: "os_windows::lock_screen::tests::runtime_trust_reads_the_same_signer_as_the_static_check"
        status: pass
      - kind: other
        ref: "cargo xtask check-imports target/debug/sucrose-elevate.exe: ok (inside cargo xtask ci)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The real machine side (folders under Program Files, HKLM keys, the DLL swap, the UAC prompt) works when elevated"
    verification: []
    human_judgment: true
    rationale: "No test or run may elevate, write HKLM or write under Program Files (orchestrator notes 16 and 19); the Windows Sandbox steps 05-114 and 05-122 prove it"
duration: 31min
completed: 2026-12-16
status: complete
---

# Phase 5 Plan 112: The elevated machine side of the lock screen Summary

**lock-apply, lock-remove and lock-refresh are typed verbs of sucrose-elevate over a LockMachine trait (all rules tested over an in-memory fake), the medium reaches the helper over a one-shot identification-only named pipe instead of a path, signature parity runs through run-time loaded wintrust and crypt32 so the helper still imports KnownDLLs only, and D-069 records the design.**

## Performance

- **Duration:** 31 min
- **Started:** 2026-12-16T19:11Z
- **Completed:** 2026-12-16T19:42Z
- **Tasks:** 3
- **Files modified:** 16 (2 new)

## Accomplishments

- **Pure plan (`sucrose_platform::lock_screen`):** `apply_with` refuses a WOW64 helper and an untrusted existing folder before anything is written, makes the five folders, copies the DLL to `sucrose_lockscreen.new` and keeps it only when its PE machine is native and its signer equals the helper's (both unsigned also passes), receives and verifies the medium (cap, magic, SHA-256, size), writes `Config.json` and `Guard.json` atomically, creates `Status.json` and the log when missing and registers last with a read-back (a mismatch removes the keys again). `remove_with` deletes the two keys first, then the folder (files in use at the next restart), then an empty `Sucrose`; it is idempotent. `refresh_with` replaces only the DLL and only while the provider is registered for the installed DLL.
- **Windows side:** `WindowsLockMachine` (folder rule mirrored from the DLL's own, 64-bit-view HKLM keys, delete-without-following-links), `RuntimeTrust` (wintrust.dll and crypt32.dll via `LoadLibraryExW(LOAD_LIBRARY_SEARCH_SYSTEM32)` and `GetProcAddress`; a library that does not load fails the check closed), and the pipe: first instance only, remote clients rejected, DACL for the user, Administrators and SYSTEM, the client image checked, a cancel flag, 30 s idle limit; the helper opens it with `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION`.
- **Verbs:** `ElevatedVerb` gained the three variants and `wait_limit_ms`; `run_elevated_at` waits 10 minutes for `lock-apply`, 60 s for the rest; the helper's command line is unchanged.
- **D-069** and the ARCHITECTURE helper row (verbs, the one pipe, exit codes 6 and 7, the 10-minute wait).

## Task Commits

1. **Task 1 (tracer): lock-apply over a fake machine and a real pipe** - `023e894d` (feat)
2. **Task 2: lock-remove, lock-refresh, the verbs in the helper, the 10-minute wait** - `fb509321` (feat)
3. **Task 3: D-069 and the ARCHITECTURE helper row** - `52f2fd91` (docs)
4. **Post-task fix: wait for the pipe in the squatter test, sha2 Windows-only** - `4e54b25d` (fix)

**Plan metadata:** the SUMMARY commit follows this file.

Tracer gate: Task 1's `<verify>` was re-run end to end after Task 2 (inside `cargo xtask ci`), passes; expansion was not blocked.

## Files Created/Modified

See the front matter; the two new files are the pure plan with its 15 tests and the Windows side with its 8 tests.

## Decisions Made

- D-069 taken as the next free id (D-068 was the last entry at HEAD).
- Exit codes: the plan's `EXIT_MEDIUM = 6` plus `EXIT_FILES = 7` for a file or folder step (the old codes would have read "a registry call failed" for a copy error); `elevate_result` maps both to `ElevateError::Failed` with their own text.
- `FolderState` has a third value `Missing` and the trait has `folder_state` plus `create_folder` (instead of one "ensure" call), so the plan can refuse an untrusted existing folder before it creates anything.
- `signer_of` returns `Result<Option<String>, _>`: a signature library that cannot be loaded is an error and refuses the Apply, never "unsigned equals unsigned".
- `Status.json` is created as a zero-byte file ("empty"); the DLL replaces it in place, and every reader already treats unparsable status as no status.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The contract's header had no digest and no settings**
- **Found during:** Task 1
- **Issue:** 05-109's `MediumHeader` is `{kind, extension, size}` and `LockConfig` lacks the theme key, size, SHA-256, Sync and the time, but the plan requires "the SHA-256 it computes equal to the header's" and a `Config.json` with all of them; the helper takes no other input (no path, no arguments), so the settings can only come over the pipe.
- **Fix:** `sucrose_core::lock_screen::MediumHeader` gained `sha256`, `theme`, `fit`, `muted`, `sync` (serde defaults; `encode_header`/`decode_header` refuse a missing or non-hex digest and an empty, over-long or control-character theme key: new `FramingError::{BadDigest, BadTheme}`, `MAX_THEME_BYTES` 128); `LockConfig` gained `theme`, `extension`, `size`, `sha256`, `sync`, `written` (the DLL ignores unknown fields, so it is unaffected). One new core test, the existing ones adjusted. This matches what 05-113's `header_for(medium, theme, fit, mute, sync)` and 05-115's Config.json comparison already assume.
- **Files modified:** crates/sucrose-core/src/lock_screen.rs
- **Committed in:** 023e894d

**2. [Rule 1 - Bug] The squatter test raced the first server**
- **Found during:** loop of the test binary (1 of 20 runs failed once while a Docker build ran in parallel; 0 of 230 afterwards)
- **Issue:** `a_second_server_on_the_same_name_is_refused` slept 300 ms and assumed the first server had made the pipe by then.
- **Fix:** it polls `WaitNamedPipeW` until an instance listens. I did not keep the one failing log, so the cause of that single failure is inferred (this race), not observed.
- **Committed in:** 4e54b25d

**3. [Rule 3 - Blocking] sha2 reported unused on Linux and macOS**
- **Fix:** `sha2` moved to the `cfg(windows)` dependencies of sucrose-platform; Cargo.lock unchanged.
- **Committed in:** 4e54b25d

---

**Total deviations:** 3 auto-fixed (2 blocking, 1 bug). **Impact on plan:** deviation 1 widens the shared contract in sucrose-core, which is outside this plan's files_modified list but required by its truths; no other plan's names change.

## Issues Encountered

None beyond the deviations.

## What was run and what was only read

- **Run:** the three task verifies (`VERIFY1_OK`, `VERIFY2_OK`, `VERIFY3_OK`); `cargo clippy -p sucrose-platform -p sucrose-core -p sucrose-elevate --all-targets -- -D warnings` (clean, also fixes the `missing_transmute_annotations` the first run found); `cargo xtask ci` (target/vlog/112-ci.log, exit 0: fmt, clippy -D warnings, the workspace tests 4357 passed / 0 failed / 143 ignored (4332 before, 25 new), the import check of the helper); the platform test binary 20 + 60 + 80 times and 6 x 15 in parallel (one failure in the first 20, none in the 230 after the fix of deviation 2) because the plan adds pipe, registry-read, signature and process FFI; Linux in Docker (`cargo clippy -p sucrose-platform -p sucrose-core --all-targets --locked -- -D warnings` and the lock_screen and userinit tests: exit 0, target/linux-check/112-lockscreen.log; the log shows the `sha2` unused-dependency note that commit 4e54b25d removes, not re-run after it).
- **Helper import list** (`cargo xtask check-imports target/debug/sucrose-elevate.exe`, ok): KERNEL32.dll, shell32.dll, combase.dll, api-ms-win-core-synch-l1-2-0.dll, ntdll.dll, advapi32.dll, oleaut32.dll, api-ms-win-crt-string-l1-1-0.dll, api-ms-win-crt-runtime-l1-1-0.dll, api-ms-win-crt-heap-l1-1-0.dll, api-ms-win-crt-math-l1-1-0.dll, api-ms-win-crt-stdio-l1-1-0.dll, api-ms-win-crt-locale-l1-1-0.dll. No wintrust.dll or crypt32.dll.
- **Not run (by rule):** nothing elevated: no real `WindowsLockMachine` writer was called (no folder, copy, rename, delete, ACL or registry write), `sucrose-elevate.exe` was never started with a lock verb, `run_elevated` was never called, no UAC prompt, no HKLM or %ProgramFiles% write. The real side ran only through the pipe round trip (one process, a per-process pipe name, a scratch folder under target/), read-only registry reads (`provider_registered` answered false on this PC) and read-only ACL reads of the Program Files folder (trusted) and of a scratch folder (untrusted). **macOS** was not run (the new non-Windows code is the `unsupported.rs` stubs and the pure module, which compile on Linux).
- **Machine state of note 16:** untouched (no provider key, no %ProgramFiles%\Sucrose, no Sucrose process started).

## Names later plans rely on

- `sucrose_platform::lock_screen`: `LockMachine` (`program_files`, `is_wow64`, `native_machine`, `now_secs`, `folder_state`, `create_folder`, `copy`, `write_atomic`, `create_empty_if_missing`, `rename_over`, `remove_file`, `remove_tree`, `remove_dir_if_empty`, `delete_at_restart`, `signer_of`, `pe_machine`, `set_provider`, `read_provider`, `remove_provider`, `receive_medium`), `FolderState {Missing, Trusted, Untrusted}`, `ProviderEntry {dll, threading_model, listed}`, `LockError {context, code}`, `MediumError`, `Received {header, bytes, sha256, head}`, `verify_received`, `apply_with(elevated, helper, machine) -> u8`, `remove_with(elevated, machine)`, `refresh_with(elevated, helper, machine)`, `install_folder`, `installed_dll`, `pipe_name(session)`, `PIPE_PREFIX`, `PIPE_IDLE_MS`, `NEW_DLL_FILE`, `NEW_MEDIUM_FILE`, `THREADING_MODEL`, `class_key`, `inproc_key`, `provider_list_key`, `pe_machine_of`, `EXIT_MEDIUM` (6), `EXIT_FILES` (7), `MediumServer {pipe, source, header, expected_client}` with `MediumServer::for_this_session(source, header, helper)`, `ServeOutcome {Sent{bytes}, Cancelled, ClientRefused}`, `current_session()`, and the OS-neutral wrappers `serve_medium(&MediumServer, &AtomicBool, &mut dyn FnMut()) -> Result<ServeOutcome, PlatformError>`, `receive_medium(dest, session)`, `provider_registered() -> bool` (non-Windows: unsupported, false).
- `os_windows::lock_screen`: `WindowsLockMachine::new()`, `RuntimeTrust::{load, publisher}` (private to the crate), the test-visible `serve_with_probe`.
- `sucrose_platform::ElevatedVerb::{LockApply, LockRemove, LockRefresh}` (`lock-apply`, `lock-remove`, `lock-refresh`), `ElevatedVerb::wait_limit_ms`.
- **Contract changes in sucrose_core::lock_screen:** `MediumHeader {kind, extension, size, sha256, theme, fit, muted, sync}` (05-113's `header_for` must fill all of them; `sha256` is 64 lower-case hex of the medium bytes; `theme` 1..=128 bytes without control characters, data only), `FramingError::{BadDigest, BadTheme}`, `MAX_THEME_BYTES`; `LockConfig` gained `theme`, `extension`, `size`, `sha256`, `sync`, `written` (05-115 reads them from Config.json).
- **Pipe protocol:** the encoded header, then exactly `header.size` bytes, nothing after; the server closes after `FlushFileBuffers`.
- **Files the helper writes in `%ProgramFiles%\Sucrose\LockScreen`:** `sucrose_lockscreen.dll`, `Config.json` (pretty JSON of `LockConfig`), `Guard.json` (`{"strikes": 0}`), `Status.json` (zero bytes when new), `Logs\LockScreen.log` (zero bytes when new), `Media\Medium.<ext>`, folders `Media`, `Cache`, `Logs`.
- **Tests later plans may run by name:** the fifteen `lock_screen::tests::*` (including `the_pe_machine_is_read_from_the_header_bytes`, `an_apply_over_an_older_one_resets_the_guard_and_drops_a_medium_of_another_extension`, `the_pipe_name_carries_the_session_and_the_keys_are_the_legacy_layout`), the Windows `os_windows::lock_screen::tests::*`, `userinit::tests::the_lock_verbs_parse_and_lock_apply_waits_ten_minutes`, the helper's `tests::the_lock_verbs_reach_the_helper_and_take_no_argument`, core's `lock_screen::tests::a_header_needs_a_digest_and_a_plain_theme_key`.
- **For 05-115 (service):** run `serve_medium` on its own thread, run `run_elevated_at(helper, ElevatedVerb::LockApply)`, set the cancel flag when that returns, and join the server; `MediumServer::expected_client` must be the helper path passed to `run_elevated_at`.

## Out-of-scope findings

- `Capabilities::lock_screen_live` (named in D-069 item 4) does not exist yet; 05-115 adds it.
- `lock-apply` replacing a DLL that LogonUI currently holds loaded fails (sharing violation) and answers exit 7 with the old DLL kept; a deferred replace at restart is not implemented. LogonUI normally runs only while the session is locked or signing in, and the maintainer's runs (05-114, 05-122) will show whether this needs handling.
- Unsigned or foreign DLL protection rests on parity: a development helper and an unsigned DLL pass by design (D-069 item 4); 05-118's release-signing rule makes the release helper strict.

## Known Stubs

None.

## Threat Flags

None beyond the plan's own threat model: T-05-312 (copy checked where it landed: machine and signer parity), T-05-313 (identification-only client, proven by a server-side impersonation-level probe in the pipe test), T-05-314 (first instance only, DACL, client image check, squatter test), T-05-315 (reparse point, foreign owner or write ACE refuse the Apply; remove never walks such a folder), T-05-316 (keys last and read back; keys deleted before files).

## Next Phase Readiness

05-113 can build `cargo xtask lockscreen` and the uninstaller step on `remove_with`, `serve_medium` and `provider_registered`; 05-115 can serve the medium from the service. The first real run of any elevated write is the Sandbox step of 05-114.

---
*Phase: 05-m4-product-features, Plan 112*
*Completed: 2026-12-16*

## Self-Check: PASSED
