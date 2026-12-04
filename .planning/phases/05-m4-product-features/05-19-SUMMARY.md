---
phase: 05-m4-product-features
plan: 19
subsystem: lock-screen-spike
tags: [desk-10, d-16, lock-screen, credential-provider, logonui, xaml-hook, spike, windows-bindgen]
requires:
  - phase: 05-m4-product-features
    provides: "Round A checkpoint 05-18 (no code dependency; the spike is an isolated crate outside the workspace)"
provides:
  - "exp/LockScreen/Sucrose.LockScreenSpike: a separate Cargo project (own empty [workspace], +crt-static) with the dummy ICredentialProvider DLL, the XAML hook worker, spike.exe and the gen-xaml generator"
  - "S0 ready: spike.exe s0 <png> (Windows.System.UserProfile.LockScreen.SetImageFileAsync, no admin) after printing the current picture"
  - "S1 ready: sucrose_lockscreen_spike.dll (spike CLSID, no tile, worker from SetUsageScenario only inside LogonUI.exe and only while the dead-man config is armed) and the installer verbs install, arm, uninstall, clean-legacy and status"
  - "cargo xtask lockscreen-spike package: target/lockscreen-spike/package with the DLL, spike.exe, the runbook, a test picture and SHA256SUMS.txt"
  - "05-19-LOCKSCREEN-RUNBOOK.md: VM setup, S0, S1 and S1-host steps, legacy cleanup, recovery (Hyper-V revert, dead-man, restore point, offline hive from WinRE)"
affects: [05-20, gsd-verify-work, desk-10-round-f]
plan_head_before: d314baa82ae30e0498c7919159fd2a686f12094f
plan_head_after: d6efb865f8d331207572ac7d3c7fe6873fe05b70
key-files:
  created:
    - exp/LockScreen/Sucrose.LockScreenSpike/Cargo.toml
    - exp/LockScreen/Sucrose.LockScreenSpike/Cargo.lock
    - exp/LockScreen/Sucrose.LockScreenSpike/.cargo/config.toml
    - exp/LockScreen/Sucrose.LockScreenSpike/.gitignore
    - exp/LockScreen/Sucrose.LockScreenSpike/src/lib.rs
    - exp/LockScreen/Sucrose.LockScreenSpike/src/config.rs
    - exp/LockScreen/Sucrose.LockScreenSpike/src/paths.rs
    - exp/LockScreen/Sucrose.LockScreenSpike/src/registry.rs
    - exp/LockScreen/Sucrose.LockScreenSpike/src/hook.rs
    - exp/LockScreen/Sucrose.LockScreenSpike/src/xaml.rs
    - exp/LockScreen/Sucrose.LockScreenSpike/src/bin/spike.rs
    - exp/LockScreen/Sucrose.LockScreenSpike/src/bin/gen-xaml.rs
    - exp/LockScreen/Sucrose.LockScreenSpike/tests/dll_load.rs
    - xtask/src/lockscreen_spike.rs
    - .planning/phases/05-m4-product-features/05-19-LOCKSCREEN-RUNBOOK.md
  modified:
    - xtask/src/main.rs
key-decisions:
  - "No DECISIONS entry in this plan (the plan assigns none; D-054 is taken, D-055 is 05-20's)"
  - "The XAML bindings are generated into the spike (src/xaml.rs, 340 KB, committed) because the windows crate 0.62 has no Windows.UI.Xaml namespace; only the Window, UIElement, FrameworkElement, Image, WriteableBitmap and VisualTreeHelper family is emitted and every other type is referenced from the windows crate"
  - "The worker never starts from DllMain; DllCanUnloadNow is always S_FALSE so the hook procedure's code stays mapped"
requirements-completed: []
duration: not measured end to end (one context compaction in the middle)
completed: 2026-12-04
status: complete
actuals:
  tokens: 113000   # chars/4 over the files written: about 28000 hand-written (Rust, runbook, xtask) plus about 85000 generated (src/xaml.rs); Cargo.lock and Cargo.toml add under 2000
  tasks: 2
  commits: 3
---

# Phase 05 Plan 19: Lock screen spike Summary

**The DESK-10 spike is built, tested in-process and packaged but not run on any lock screen: a dummy credential provider DLL with a dead-man config and a crash-proof XAML hook (synthetic 960x540 frames at 30 fps onto `LockLogonImage` and `SwapLockLogonImage`), `spike.exe` with S0 and the guarded installer, generated Windows.UI.Xaml bindings, `cargo xtask lockscreen-spike package` and the recovery runbook. DESK-10 stays open until Round F.**

## What was run and what was only read

Run on this machine (build, in-process test, package, read-only status only):

- `cargo fmt --all` (no diff), `cargo clippy --workspace --all-targets -- -D warnings` (exit 0) and `cargo clippy --all-targets --features gen-xaml -- -D warnings` in the spike (exit 0).
- `cargo test --manifest-path exp/LockScreen/Sucrose.LockScreenSpike/Cargo.toml`: 31 library tests, 4 `spike.exe` tests, 1 DLL load test, 0 failed. `cargo test -p xtask lockscreen`: 2 passed.
- `cargo xtask lockscreen-spike package` (release, `--locked`, static CRT): the package folder holds the DLL, `spike.exe`, the runbook, `test-lockscreen.png` and `SHA256SUMS.txt`. Neither binary imports a vcruntime, msvcp or api-ms-win-crt DLL. The `DLL Name` lines, verbatim:
  - Task 1 build, `target/lockscreen-spike/dll-imports.txt` (the DLL before Task 2 added the hook):

    ```
    DLL Name: kernel32.dll
    DLL Name: combase.dll
    DLL Name: advapi32.dll
    DLL Name: shell32.dll
    DLL Name: api-ms-win-core-winrt-error-l1-1-0.dll
    DLL Name: oleaut32.dll
    DLL Name: api-ms-win-core-synch-l1-2-0.dll
    DLL Name: ntdll.dll
    ```

    and `target/lockscreen-spike/exe-imports.txt` (`spike.exe`):

    ```
    DLL Name: KERNEL32.dll
    DLL Name: combase.dll
    DLL Name: advapi32.dll
    DLL Name: api-ms-win-core-winrt-l1-1-0.dll
    DLL Name: shell32.dll
    DLL Name: oleaut32.dll
    DLL Name: api-ms-win-core-synch-l1-2-0.dll
    DLL Name: ntdll.dll
    ```

  - The package rebuilt after the second review round (`objdump -p` on `target/lockscreen-spike/package/sucrose_lockscreen_spike.dll`; the hook added `user32.dll` and `api-ms-win-core-winrt-l1-1-0.dll`):

    ```
    DLL Name: user32.dll
    DLL Name: kernel32.dll
    DLL Name: combase.dll
    DLL Name: advapi32.dll
    DLL Name: api-ms-win-core-winrt-l1-1-0.dll
    DLL Name: shell32.dll
    DLL Name: oleaut32.dll
    DLL Name: api-ms-win-core-winrt-error-l1-1-0.dll
    DLL Name: api-ms-win-core-synch-l1-2-0.dll
    DLL Name: ntdll.dll
    ```

    and on `target/lockscreen-spike/package/spike.exe` (the same imports as in Task 1):

    ```
    DLL Name: KERNEL32.dll
    DLL Name: combase.dll
    DLL Name: advapi32.dll
    DLL Name: api-ms-win-core-winrt-l1-1-0.dll
    DLL Name: shell32.dll
    DLL Name: oleaut32.dll
    DLL Name: api-ms-win-core-synch-l1-2-0.dll
    DLL Name: ntdll.dll
    ```
- `spike.exe status` (read-only) from the package. The output of the Task 1 build, `target/lockscreen-spike/status.txt`, verbatim except that the repository folder is shortened to `<repository>` (it holds no user-profile path):

  ```
  Sucrose lock screen spike: status (read-only)
  spike CLSID: {5C5047F6-977C-449E-9D72-B73D5EB9B72F}
  spike provider {5C5047F6-977C-449E-9D72-B73D5EB9B72F}
    CLSID key:             absent
    provider list key:     absent
    InprocServer32:        (none)
  legacy provider {7C4B13B8-439D-4F18-A7F0-18DCEE32A001}
    CLSID key:             present
    provider list key:     present
    InprocServer32:        <repository>\src\Sucrose\Package\net11.0-windows\x64\Native\Sucrose.LockScreen.Core.dll (the file is MISSING)
    -> the legacy registration is STALE (its DLL is gone); clean-legacy would back it up and remove it
  config: absent or unreadable (the DLL is disarmed)
  log: none
  current lock screen picture: (none reported: Windows spotlight or no picture is set)
  runbook: <repository>\target\lockscreen-spike\package\05-19-LOCKSCREEN-RUNBOOK.md
  ```

  The spike CLSID is absent, the legacy registration is stale (its InprocServer32 file is missing), the config is absent (the DLL is disarmed), there is no log and no lock screen picture is reported (Windows spotlight or none set).

Only read or only compiled, never executed here:

- Not run, by the machine-safety rules: `spike.exe install`, `uninstall`, `arm`, `s0`, `clean-legacy`; `DllRegisterServer` and `DllUnregisterServer`; any HKLM write; any lock, sign-out or LogonUI contact.
- The XAML and Win32 half of `hook.rs` (the worker thread, `EnumWindows`, the `WH_GETMESSAGE` procedure, `Window::Current`, the swap and restore through the generated bindings, the `WriteableBitmap` pixel write) compiles and passes clippy but has never run. It can only run inside `LogonUI.exe`; its first real run is 05-20. The generated vtable layouts and IIDs come from the OS metadata and are unproven until then.
- The executor did not run `cargo xtask ci` or `cargo test --workspace`; it ran only their fmt and clippy steps, plus the spike's and xtask's tests above. The reason given here before ("the CEF dist is not fetched on this checkout") was false: the pinned CEF dist is fetched and verified on this checkout, so `cargo xtask ci`'s precondition holds. The record of the whole-workspace gate is the orchestrator's gate, run on this checkout after the plan: 3109 tests passed, plus the known load-sensitive WebView2 test, which passes when run alone. The spike is outside the workspace and Windows-only, so the Linux and macOS workspace builds are unaffected (the only workspace change is the `lockscreen-spike` subcommand in xtask).

## Accomplishments

- Task 1 (tracer): the crate, the dummy provider (0 fields, 0 credentials, `NO_DEFAULT`, no auto-logon), the four DLL exports each wrapped in `catch_unwind`, the host check (`LogonUI.exe` only), the dead-man config (`valid_until` at most 2 h ahead, 30 min written by the installer), the registry module (refuses a DLL outside `%ProgramFiles%`, deletes exactly two keys), `spike.exe` (elevation gate exit 5, ACL through `icacls`, reparse-point checks, `reg export` backup before the legacy cleanup), the in-process DLL load test and the package step.
- Task 2: the frame generator, the depth-first element search (depth limit 60), the fail-safe `Session` (disarmed config, second start ignored, error restores newest first and stops for good), the 30 s give-up rule, the fps meter, the worker and hook procedure, the generated XAML bindings, `gen-xaml`, and a test that `SetUsageScenario` outside LogonUI starts no worker. The runbook's expected log lines were aligned with what the hook writes, line by line; the end of a normal run (an unlock logs no restore) was corrected in the second review round (MH-2).

## Task commits

| Task | Commit | Content |
|---|---|---|
| 1 | 8237df2f | feat: the spike crate, its installer and the package step |
| 2 RED | 72b0b8dc | test: failing tests for the frame generator, tree search and fail-safe |
| 2 GREEN | d6efb865 | feat: the XAML hook, generated XAML bindings, fail-safe and gen-xaml |

RED evidence (`cargo test --lib` on the stubs, recorded before the GREEN commit): `test result: FAILED. 15 passed; 15 failed` with every hook test panicking on `not implemented: ...` (a new session, the frame generator, the tree search, should_give_up, a new meter). GREEN: 31 library tests pass. The orchestrator's `tdd_mode` is off; Task 2 carries `tdd="true"`, so the cycle was followed by hand.

## Names later plans rely on

- Spike CLSID `{5C5047F6-977C-449E-9D72-B73D5EB9B72F}`, name "Sucrose Lock Screen Spike"; DLL file `sucrose_lockscreen_spike.dll`.
- Data folder `%ProgramData%\Sucrose\LockScreenSpike` (`config.json`, `Logs\spike.log`); install folder `%ProgramFiles%\Sucrose\LockScreenSpike`. Neither was created here.
- Config JSON `{enabled, valid_until}` (Unix seconds); window 1800 s, maximum accepted 7200 s ahead.
- `spike.exe` verbs: `status`, `s0 <png>`, `install`, `arm`, `uninstall [--purge]`, `clean-legacy`.
- Package: `cargo xtask lockscreen-spike package` writes `target/lockscreen-spike/package`.
- Hook: window class `LogonUI Logon Window`, XAML names `LockLogonImage` and `SwapLockLogonImage`, registered message `SucroseLockScreenSpikeTick`, frame 960x540 BGRA at 30 per second; `hook::start_worker`, `hook::worker_started`.
- Log lines (see the runbook, section 4, step 6): `SetUsageScenario: decision=Armed in_logonui=true`, `hook: installed on thread ...`, `hook: swapped LockLogonImage`, `hook: ... fps (target 30)`, `hook: restored ...`, `hook: error ...`, `hook: no lock screen image found within 30 s`.
- The generator: `cargo run --features gen-xaml --bin gen-xaml` (optional `windows-bindgen =0.65.0`) rewrites `src/xaml.rs` with a provenance header.
- Attribution and modification notice for the ported Windhawk mod (GPL-3.0, D-19) sit in `lib.rs` (the LogonUI host check and the crash guard around every entry point) and `hook.rs` (the `LogonUI Logon Window` search and the `WH_GETMESSAGE` hook flow, the `LockLogonImage`/`SwapLockLogonImage` search, the fail-safe restore and the crash guard around the hook procedure). `spike.rs` ports nothing from the mod and carries no notice.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The package step used a 0-byte test picture**
- **Found during:** Task 1 (package)
- **Issue:** the committed `Thumbnail.jpg` fixtures are 0 bytes, so the PNG conversion failed ("Not enough bytes").
- **Fix:** `THUMBNAIL` in `xtask/src/lockscreen_spike.rs` now converts `.images/Template.jpg` to `test-lockscreen.png`.
- **Files modified:** xtask/src/lockscreen_spike.rs
- **Commit:** 8237df2f

**2. [Rule 3 - Blocking] The XAML bindings needed a per-namespace reference list**
- **Found during:** Task 2 (gen-xaml)
- **Issue:** `--reference windows,skip-root,Windows` made bindgen believe the `windows` crate has Windows.UI.Xaml types (1424 compile errors), and a `--no-deps` run referenced `windows_numerics`, `windows_future` and `windows_collections`, which the spike does not depend on.
- **Fix:** `gen-xaml` references every other Windows.* namespace and the needed Windows.Foundation types one by one (skipping `EventRegistrationToken` and `HResult`, which bindgen cannot resolve) and filters to the XAML family; the spike's `windows` features gained the namespaces the generated code names (`Foundation_Collections`, `Foundation_Numerics`, `Media`, `Media_Casting`, `Media_PlayTo`, `ApplicationModel`, `ApplicationModel_DataTransfer`, `UI`, `UI_Core`, `UI_Composition`, `UI_Input`). 867 members whose types fall outside the filter are skipped; none of the members the hook calls is among them.
- **Files modified:** exp/LockScreen/Sucrose.LockScreenSpike/src/bin/gen-xaml.rs, Cargo.toml, src/xaml.rs
- **Commit:** d6efb865

**3. [Rule 1 - Bug] Compile errors on the first Task 1 build**
- **Found during:** Task 1
- **Issue:** the first build had no lock file for `--locked`, `BOOL` was imported from the wrong module, `StorageFile` needs `Storage_Streams`, and `IAsyncOperation::get` does not exist in windows-future 0.3.2.
- **Fix:** generated the lock file once, imported `windows::core::BOOL`, added the feature and used `.join()`.
- **Files modified:** exp/LockScreen/Sucrose.LockScreenSpike/Cargo.toml, src/lib.rs, src/bin/spike.rs
- **Commit:** 8237df2f

**4. [Rule 1 - Bug] Clippy findings in the hook**
- **Found during:** Task 2
- **Issue:** `chunks_exact_mut` with a constant size, a collapsible `if`, a manual `is_multiple_of` and one unsafe block without a SAFETY comment.
- **Fix:** `as_chunks_mut::<4>`, a let-chain, `is_multiple_of` and the missing comment.
- **Files modified:** exp/LockScreen/Sucrose.LockScreenSpike/src/hook.rs
- **Commit:** d6efb865

The runbook's awkward "Revert nothing yet" step was reworded in the same commit.

## Known Stubs

None. The `src/xaml.rs` bindings skip members by design (listed in its header), and the hook code that cannot run outside LogonUI is unproven, not stubbed.

## Threat Flags

None beyond the plan's `<threat_model>`: the new surfaces (HKLM provider registration, `%ProgramData%` and `%ProgramFiles%` folders, a hook in LogonUI) are all named there and are only created by `spike.exe install`, which was not run.

## Package hashes (SHA-256, from the final `SHA256SUMS.txt`)

- `sucrose_lockscreen_spike.dll` f676e2d2ae9ccfdd7ca5af8534f7b1f1374b09bcdd6b8001844760338baa67ec
- `spike.exe` f4f2cf07d7aa68a68beea7e870de8af295bd4327a59520dc644c7cabedf54f40
- `05-19-LOCKSCREEN-RUNBOOK.md` 8b38f71f1a7c3a98f4807b04cd1f1f22d03851b033557370f6b6cdaece3ecc8b
- `test-lockscreen.png` e4786d92279d0083098a424835e8c2af5e2af5939315f4d45bc5b20fb557f9eb

These change with every rebuild; 05-20 should regenerate the package and compare against the `SHA256SUMS.txt` inside it.

## Notes for 05-20

- The first S1 run is the first time the XAML half of the hook executes. A null `Window::Current()` or `Content()` is a miss that the hook tries again every second (`hook: no XAML content yet; looking again every second`) until it gives up 30 s after its first tick without an image (`hook: no lock screen image found within 30 s`); a swap that fails logs `hook: error ...` and restores. Either outcome is a finding for Round F, not a bug of this plan.
- `status` shows the legacy provider registration as stale; the runbook's clean-legacy step handles it with a `reg export` backup first.

## Post-execution review

### Code round

Independent reviewers found these defects after the plan ran and skeptics confirmed them against the code. Each fix is one commit, and every new rule has a unit test that runs without LogonUI. The XAML and Win32 half of `hook.rs` and the DLL's check of a protected folder still run for the first time in 05-20 and stay unproven until then. `spike.exe install` and `arm` now apply the DLL's own check to the folder, the log file and the config they wrote, and stop before registering anything when it fails, so a mismatch shows at install time instead of as a silent, disarmed DLL.

| Finding | Title | Commit | What changed |
|---|---|---|---|
| SE-1 | Data folder protection trusted a pre-existing `%ProgramData%\Sucrose` parent that a user controls | 2f0033c0 | The DLL reads `config.json` and appends to `Logs\spike.log` only through the new `trust` module, which needs every folder from `%ProgramData%` down to be no reparse point, needs the data folder, `Logs` and the opened file to be owned by SYSTEM or Administrators with no ACE that lets anyone else write, append, delete, delete a child or change the DACL or owner, and checks the opened handle's final path; the DLL no longer creates the log file (the installer makes it, gives Administrators ownership of everything in the folder and checks it with the same rule), and `install`, `clean-legacy` and `status` warn about an unprotected existing parent without re-protecting it. |
| CO-1 | A null `Window::Current()`/`Content()` on a tick stopped the session on its first try | 5b23ae9f | The root and the image source are read through `null_as_none`, so a null root is a miss tried again every second until the 30 s give-up, and only a real XAML error trips the fail-safe. |
| CO-2 | The swap was never checked again, and the restore overwrote what LogonUI set since | 80df4af0 | The tree is scanned once a second also after both images were swapped; a source LogonUI replaced is re-attached and becomes the new original (the stretch from before the first swap is kept), a rebuilt element is swapped and the old one restored, a source that does not stick is an error, and the restore puts back only images that still show the spike's bitmap (`hook: left <name> as LogonUI set it` otherwise). |
| MH-6 | An image could stay swapped with no restore when `SetStretch` failed after `SetSource` | ef61be1a | The swap logic sits behind an `ImageElement` trait with a generic `Swaps` state, and a swap is recorded before `SetSource`, so a failure half-way is restored by the fail-safe. |
| CO-4 | The fps meter started at the first tick, not at the first swap | d3be3fbd | `FpsMeter` starts at the first frame it counts (the first frame after the first swap), so the one report covers five seconds of swapped frames. |
| MH-5 | Not every `extern "system"` entry ran inside `catch_unwind` | 49a98e2e | Every provider and factory method starts with `guard(`, `DllCanUnloadNow` and the `EnumWindows` callback run inside `catch_unwind`, and a test over the source fails when an entry loses its guard (the "four DLL exports each wrapped in `catch_unwind`" above is now true). |
| MH-4 | `--purge` deleted the only legacy `.reg` backup and no restore step was documented | 8ec61f1d | `uninstall --purge` deletes everything in the data folder except the `legacy-*.reg` backups (the folder goes only when it is empty), `status` lists the backups, and runbook section 6 gives the elevated `reg import` restore step. |
| CO-8 | `gen-xaml` wrote to paths relative to the working directory | d2049069 | `gen-xaml` writes `src/xaml.rs` and its raw output under the crate folder (`CARGO_MANIFEST_DIR`); a run from the repository root with `--manifest-path` rewrote the spike's bindings byte for byte and wrote nothing into the root `src/`. |

Why the DLL-side check is enough for SE-1: whoever controls `%ProgramData%\Sucrose` can rename the spike's folder away and put a folder or a junction of their own in its place, but a folder a standard user creates is owned by that user and a junction is a reparse point, so the DLL refuses both, stays disarmed and writes nothing. A standard user cannot write into the protected folder or its files and cannot make a file there that SYSTEM or Administrators own, and the owner, DACL, attributes and final path are read from the opened handle, so a swap between the check and the open is refused too. The existing parent is deliberately not re-protected: that would push the protected inheritance down to the legacy `LockScreen` folder that the unelevated C# app writes.

Checks after the round: in the spike, `cargo test` 52 library, 5 `spike.exe` and 1 DLL load tests passed, 0 failed; with `--features gen-xaml` the same plus 1 `gen-xaml` test; `cargo clippy --all-targets -- -D warnings` with and without `gen-xaml` and `cargo fmt --check` clean. From the root, `cargo fmt --all` (no diff), `cargo clippy --workspace --all-targets -- -D warnings` (exit 0), `cargo test -p xtask lockscreen` (2 passed) and `cargo xtask lockscreen-spike package` (exit 0; the DLL and `spike.exe` still import no vcruntime, msvcp or api-ms-win-crt DLL). `spike.exe status` (read-only): the spike CLSID absent, the legacy registration stale, no legacy backups, this machine's `%ProgramData%\Sucrose` reported as not protected (the warning above) and the spike's own folders absent. Nothing was installed, registered or armed.

Package hashes after the round (they replace the list above and change again with every rebuild): `sucrose_lockscreen_spike.dll` 33116a54838aa51216ca1138aff5bb609f5219216ee07a57b472741a84a9e387, `spike.exe` d6551d42888fdfede6fc37f5b2992dd086eb15e724dbf50910a9d5f61dc9d6fc, `05-19-LOCKSCREEN-RUNBOOK.md` f41e1560fbca39871d8f6c5a97bf923bf8f3ae9b4e3c7eb989ea0c79ef6b503c, `test-lockscreen.png` e4786d92279d0083098a424835e8c2af5e2af5939315f4d45bc5b20fb557f9eb (unchanged).

### Second round

The reviewers checked the code round and the docs again, and skeptics confirmed the findings below against the code at HEAD. Each fix is one commit; all of them change text only (the runbook, this SUMMARY and the D-19 notice in `hook.rs`), so no behaviour changed and no test was added.

| Finding | Title | Commit | What changed |
|---|---|---|---|
| MH-2 | The runbook's good-run log expected a restore that never happens on a normal unlock | fdf910d3 | Runbook section 4 step 6 now lists the lines the hook writes on a normal run, ending on unlock with `hook: the LogonUI window is gone` and `hook: worker finished, unhook=...` (or with no end line when LogonUI.exe exits first), and says that `hook: restored` and `hook: session stopped` appear only on the error, panic, give-up and disarm paths. |
| SE-5 | The runbook's `spike.exe ...` commands fail as written in PowerShell | b3378317 | Every `spike.exe` command in the runbook is now `.\spike.exe <verb>`, run in the package folder, with a note on PowerShell and on the quoted full path with `&`; only the Windows Recovery Environment commands stay in cmd form. |
| RP-4 | The D-19 attribution statements named `spike.rs` and gave `hook.rs` the notice of `lib.rs` | 67593925 | The `hook.rs` notice now names what that file ports (the `LogonUI Logon Window` search and the `WH_GETMESSAGE` hook flow, the `LockLogonImage`/`SwapLockLogonImage` search, the fail-safe restore and the crash guard around the hook procedure), and the attribution line under "Names later plans rely on" names only `lib.rs` and `hook.rs`. |
| MH-3 | A false reason for skipping `cargo xtask ci`, and two more false claims | 0bc7b689 | "What was run" no longer says the CEF dist is missing (it is fetched and verified) and cites the orchestrator's workspace gate; the `spike.rs` attribution claim was corrected in 67593925; "the four DLL exports each wrapped in `catch_unwind`" needed no change, because it is true since 49a98e2e. |
| MH-7 | The SUMMARY paraphrased the import lists and the status output that the criteria asked it to quote | f4ad1a96 | "What was run" now quotes the `DLL Name` lines of the Task 1 import files and of the rebuilt package binaries, and the Task 1 `spike.exe status` output, each named with the build it comes from. |

Not changed in this round:

- N-1 (the DLL would never write its log, because the append-only handle could not read its attributes) did not hold on this machine. `CreateFileW` adds `FILE_READ_ATTRIBUTES` and `SYNCHRONIZE` to the access it asks for, so a file opened the way `trust::open_trusted` opens the log (`append`, `FILE_FLAG_OPEN_REPARSE_POINT`) can read its metadata. A scratch probe (not committed) opened a file under the spike's `target` folder that way and got `metadata()` (a plain file), the owner and DACL through `GetSecurityInfo` and the expected final path; `file_is_trusted` refused the file only because the current user owns it. The SE-1 sentences of the code round stand.
- 05-20-PLAN.md still asks for "the restore" in a successful log (truth line 22) and still writes bare `spike.exe install` and `spike.exe uninstall --purge` in its S1-VM prompt. This round does not edit another plan's files; 05-20 should read a log without a restore line as a good run and give the `.\spike.exe` form, as runbook section 4 now does.

Checks after the second round: in the spike, `cargo test` 52 library, 5 `spike.exe` and 1 DLL load tests passed, 0 failed; with `--features gen-xaml` the same plus 1 `gen-xaml` test; `cargo clippy --all-targets -- -D warnings` with and without `gen-xaml` and `cargo fmt --check` clean. From the root, `cargo fmt --all` (no diff), `cargo clippy --workspace --all-targets -- -D warnings` (exit 0), `cargo test -p xtask lockscreen` (2 passed) and `cargo xtask lockscreen-spike package` (exit 0; `sha256sum -c SHA256SUMS.txt` passes for all four files in the package folder, and the packaged runbook is byte for byte the committed one). `spike.exe status` (read-only) from the rebuilt package shows the same registration lines as the Task 1 output above, plus `legacy registration backups: none`, the warning that `%ProgramData%\Sucrose` existed before the spike and is not protected, and the spike's own folders and files absent. Nothing was installed, registered or armed.

Package hashes: this round changed the runbook and `hook.rs`, so the values listed above belong to earlier builds. The reference is the `SHA256SUMS.txt` that `cargo xtask lockscreen-spike package` writes into `target/lockscreen-spike/package/`; 05-20 regenerates the package and checks against that file.

## Self-Check: PASSED

- Files found: the spike's `Cargo.toml`, `src/hook.rs`, `src/xaml.rs` (tracked: `git ls-files --error-unmatch` succeeds), `src/bin/spike.rs`, `src/bin/gen-xaml.rs`, `xtask/src/lockscreen_spike.rs`, the runbook (also in the package folder).
- Commits found as ancestors of HEAD: 8237df2f, 72b0b8dc, d6efb865.
- Acceptance greps: `reg load HKLM` is in the runbook, the runbook names the spike CLSID, `LockLogonImage` is in `hook.rs`, the full legacy CLSID text is absent from `lib.rs` (count 0), every changed text file is `i/lf`.
