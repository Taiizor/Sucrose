---
phase: 05-m4-product-features
plan: 113
subsystem: lockscreen
tags: [lock-screen, uninstaller, packaging, xtask, windows-sandbox, ci, desk-10]
requires:
  - phase: 05-m4-product-features
    provides: "05-112 lock_screen::{remove_with, LockMachine, serve_medium, provider_registered}, run_elevated_at, the three lock verbs and the widened MediumHeader"
provides:
  - "MachineEntries::lock_screen and uninstall_machine_with(..., lock): the uninstaller's one elevated step removes the lock screen, and a refused prompt names the provider key and the folder"
  - "package::OWN_LIBRARIES: sucrose_lockscreen.dll in every payload, built, signed by --sign-dev and checked by verify-package"
  - "cargo xtask lockscreen apply|remove|status (the development client on the production helper)"
  - "cargo xtask sandbox --trial round-f-early --app <dir> --media <dir> and its six step files, the sampler and SHA256SUMS.txt"
  - "the DLL import check (check-imports --no-vc-runtime) in cargo xtask ci and in the Windows legs of rust.yml"
affects: [05-114, 05-115, 05-118, 05-121, 05-122]
actuals:
  tokens: 53000
  tasks: 3
  commits: 4
plan_head_before: 6b5a3326cad34e1f75400de83a72956271db5aa7
plan_head_after: ed3cfba37713fee84e5598bb8bae3ba805da64d1
tech-stack:
  added: []
  patterns: ["a fake LockMachine shared across test modules (lock_screen::tests is now pub(crate) under cfg(test))", "step files that write every path out literally so tests can read them"]
key-files:
  created:
    - xtask/src/lockscreen.rs
  modified:
    - crates/sucrose-platform/src/install.rs
    - crates/sucrose-platform/src/lock_screen.rs
    - crates/sucrose-platform/src/os_windows/install.rs
    - crates/sucrose-platform/src/os_windows/lock_screen.rs
    - crates/sucrose-platform/src/os_windows/userinit.rs
    - crates/sucrose-platform/src/userinit.rs
    - apps/sucrose-setup/src/uninstall.rs
    - apps/sucrose-setup/tests/uninstall.rs
    - xtask/src/main.rs
    - xtask/src/package.rs
    - xtask/src/sandbox.rs
    - .github/workflows/rust.yml
    - docs/ARCHITECTURE.md
    - docs/FEATURES.md
key-decisions:
  - "The uninstaller lists two lines for the lock screen (the provider key and the install folder) so the end page and Copy Entry Details name both"
  - "The DLL is treated as one of Sucrose's own files by verify-package (machine type, ProductName, ProductVersion, and not an upstream file for the Foundation rule)"
  - "No D-number taken: nothing in this plan is a new decision (D-069 stays the last)"
requirements-completed: []
coverage:
  - id: D1
    description: "uninstall-machine removes the lock screen last, an install whose only machine-wide entry is the lock screen asks for the prompt, and a refused prompt names the provider key and the folder"
    verification:
      - kind: unit
        ref: "sucrose-platform lib userinit::tests::uninstall_machine_also_removes_the_lock_screen, userinit::tests::uninstall_machine_returns_the_lock_screens_failure_when_nothing_else_failed, install::tests::a_lock_screen_alone_makes_the_uninstaller_ask; sucrose-setup uninstall::tests::{a_refused_prompt_names_the_lock_screen_entry_left, an_unreadable_machine_state_is_asked_and_names_the_lock_screen_too, no_entry_asks_nothing_and_a_done_prompt_leaves_nothing}"
        status: pass
    human_judgment: false
  - id: D2
    description: "Every package carries sucrose_lockscreen.dll beside the four programs; verify-package checks it; ci and the Windows CI legs check its imports"
    verification:
      - kind: unit
        ref: "xtask package::tests::the_payload_holds_the_lock_screen_dll_beside_the_programs, package::tests::the_release_build_names_its_packages_and_never_a_feature"
        status: pass
      - kind: other
        ref: "cargo xtask check-imports --no-vc-runtime target/debug/sucrose_lockscreen.dll: ok"
        status: pass
    human_judgment: false
  - id: D3
    description: "cargo xtask lockscreen apply/remove/status exist on the production path; status is read only and names the provider absent on this PC"
    verification:
      - kind: unit
        ref: "xtask lockscreen::tests::{the_status_names_the_provider_absent_or_present_in_one_line, the_apply_arguments_parse_and_a_bad_fit_is_refused, the_header_names_the_kind_by_extension_and_the_size, the_result_line_is_done_refused_or_failed}"
        status: pass
      - kind: other
        ref: "cargo xtask lockscreen status: provider {EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}: absent"
        status: pass
    human_judgment: false
  - id: D4
    description: "The round-f-early Sandbox trial is generated (wsb, payload, six steps, sampler) and its step texts are right"
    verification:
      - kind: unit
        ref: "xtask sandbox::tests::{the_round_f_early_layout_has_the_files_05_114_uses, the_round_f_early_steps_lock_only_inside_the_sandbox_and_record_every_lock, the_round_f_early_wsb_has_networking_off_and_a_read_only_payload, the_trial_sampler_samples_logonui_and_every_sucrose_process_into_one_file, the_round_f_early_arguments_and_missing_files_are_named}"
        status: pass
    human_judgment: false
  - id: D5
    description: "The generated steps work inside a real Windows Sandbox (net user needs administrator, the UAC prompt of lock-apply, LogonUI start and end, the copies)"
    verification: []
    human_judgment: true
    rationale: "No generated step may run on the host (orchestrator notes 19 and 23); 05-114 runs them with the maintainer"
duration: 28min
completed: 2026-12-16
status: complete
---

# Phase 5 Plan 113: The uninstaller's lock screen cleanup, the DLL in every package, xtask lockscreen and the early Sandbox trial Summary

**The uninstaller's one elevated step now removes the lock screen (and asks for its prompt even when it is the only entry), every package and the CI import check carry sucrose_lockscreen.dll, `cargo xtask lockscreen` drives the production helper, and `cargo xtask sandbox --trial round-f-early` writes a six-step Sandbox trial with a LogonUI sampler that nothing on this PC opens.**

## Performance

- **Duration:** 28 min
- **Started:** 2026-12-16T19:51Z
- **Completed:** 2026-12-16T20:19Z
- **Tasks:** 3 (Task 1 tracer)
- **Files modified:** 15 (1 new)

## Accomplishments

- **Task 1 (tracer):** `MachineEntries::lock_screen` (any provider key or `%ProgramFiles%\Sucrose\LockScreen`, read without elevation through the new `lock_screen_installed`), `uninstall_machine_with` takes a `LockMachine` and runs 05-112's `remove_with` last (the first failure's code still wins); the setup's `describe` writes the provider key line and the folder line, and the unknown-read default sets `lock_screen: true`. Tracer gate: the task's verify passed and the workspace tests still pass after Tasks 2 and 3, so expansion was not blocked.
- **Task 2:** `OWN_LIBRARIES`; `-p sucrose-lockscreen` in the release build; the DLL is copied, listed at the payload root, signed by `--sign-dev`, and `verify-package` checks it like a program (machine type, ProductName Sucrose, ProductVersion); `cargo xtask ci` and the Windows legs of `.github/workflows/rust.yml` build it for the leg's own target and run `check-imports --no-vc-runtime`; `xtask/src/lockscreen.rs` (apply, remove, status).
- **Task 3:** `sandbox --trial round-f-early` with `generate_early`, `early_steps`, `early_wsb` and the trial sampler; the round-e trial is untouched (its two named tests and the rest of the 21 sandbox tests pass).

## Task Commits

1. **Task 1: uninstaller cleanup** - `1946e3bd` (feat)
2. **Task 2: DLL in the package and CI, xtask lockscreen** - `08cb7233` (feat)
3. **Task 3: early Sandbox trial** - `7b9d61ab` (feat)
4. **Usage text of the sandbox task** - `ed3cfba3` (docs)

**Plan metadata:** the SUMMARY commit follows this file.

## Files Created/Modified

See the front matter. `xtask/src/lockscreen.rs` is new (562 lines with tests); `xtask/src/sandbox.rs` grew by the early trial and its five tests.

## Decisions Made

- No `docs/DECISIONS.md` entry: D-069 (05-112) is still the last id; this plan applies D-17 and the maintainer's early-checkpoint answer, it decides nothing new.
- `lock_screen::tests` (cfg(test) only) is `pub(crate)` with a `pub(crate)` `Fake`, so `userinit` tests run the real `remove_with` over the same in-memory machine as 05-112's tests.
- `xtask lockscreen status` reads the registry through `reg.exe query /reg:64` (xtask has no registry crate; read only) and the capability rule with `platform_live = cfg!(all(windows, not(target_arch = "x86")))` and the UBR read from the registry.
- The Sandbox steps write every path literally (`C:\Out\<n>\...`) instead of through `%OUT%`, and step 1 is a prerequisite of steps 2..5 (they stop with a message when `C:\Out\1\done.txt` is missing), because a lock without the known password would lock the maintainer out of the Sandbox.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] A test file outside the plan's list had to change**
- **Found during:** Task 1
- **Issue:** `apps/sucrose-setup/tests/uninstall.rs` builds `MachineEntries` with every field in one test; the new field broke its compilation.
- **Fix:** added `lock_screen: true` to that initializer.
- **Files modified:** apps/sucrose-setup/tests/uninstall.rs
- **Committed in:** 1946e3bd

**2. [Rule 2 - Docs kept true, note 13] FEATURES and ARCHITECTURE sentences about `uninstall-machine`, the payload and the package build**
- **Found during:** Tasks 1 to 3
- **Issue:** they listed what the verb removes, "exactly the four programs" and the three packages of the release build.
- **Fix:** each sentence names the lock screen, the DLL and `-p sucrose-lockscreen` (and `lockscreen` and the early trial in the xtask list). FEATURES row "Installer and uninstaller" is edited in place; its last character stays without a newline.
- **Files modified:** docs/FEATURES.md, docs/ARCHITECTURE.md
- **Committed in:** 1946e3bd, 08cb7233, 7b9d61ab

**3. [Rule 1 - Test placement] `uninstall::tests::a_refused_prompt_names_the_lock_screen_entry_left` is a unit test of `src/uninstall.rs`**
- **Issue:** the existing fake OS lives in the integration test binary and cannot be shared; the plan's verify names the test with the `uninstall::tests::` path, which only a unit-test module has.
- **Fix:** a small fake that answers the three calls of the machine step (the others are `unreachable!`) in a new `#[cfg(test)] mod tests`; two more tests next to it.

---

**Total deviations:** 3 auto-fixed (1 blocking, 1 docs, 1 test placement). **Impact on plan:** none on scope.

## Issues Encountered

- `os_windows::memory::tests::memory_detail_counts_live_heap_blocks` (the known load-sensitive test of note 4) failed once inside `cargo xtask ci` (which stops at the first failing binary) and in 2 of 20 loops of the platform test binary; it passed alone 3 of 3 and in the 4364-test workspace run. It does not touch anything this plan changed (it counts the heap blocks of its own process while other tests run in parallel).

## What was run and what was only read

- **Run:** the three task verifies (platform tests `userinit::tests`/`install::tests`, `cargo test -p sucrose-setup -- uninstall`, `cargo test -p xtask -- lockscreen::tests package::tests` and `sandbox::tests`, each `... ok` line checked by name, logs in target/vlog/113-*.log); `cargo xtask lockscreen status` (read only); `cargo clippy -p sucrose-platform -p sucrose-setup -p sucrose-elevate --all-targets -- -D warnings` and `cargo clippy -p xtask --all-targets -- -D warnings`; `cargo fmt --all --check`; `cargo xtask ci` (target/vlog/113-ci.log: fmt, workspace clippy -D warnings and the build passed, then it stopped on the load-sensitive test above); then `cargo test --workspace --no-fail-fast -j 4` (target/vlog/113-ws.log: **4364 passed / 0 failed / 142 ignored**, 4357 before this plan) and, by hand, the two import checks `cargo xtask check-imports target/debug/sucrose-elevate.exe` (ok) and `cargo xtask check-imports --no-vc-runtime target/debug/sucrose_lockscreen.dll` (ok; the DLL imports user32, ole32, combase, d3d11, advapi32, kernel32, mfplat, mfreadwrite, ntdll, oleaut32 and api-ms-win-* sets, no vcruntime or msvcp); the platform test binary 20 times (18 clean, 2 the known test above); the generation of the early trial once from fake files under target/ (checked by reading step 4, then `target/sandbox/round-f-early` and the scratch removed again).
- **Quoted status output** (`cargo xtask lockscreen status`, target/vlog/113-2-status.txt): `provider {EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}: absent`, `provider list key: absent`, the install folder `absent`, Config.json `absent`, Status.json `absent or empty`, log `absent`, then `lockscreen status: done` (the live_support line is not copied: it holds this PC's build numbers).
- **Not run, by rule:** `xtask lockscreen apply` and `remove` (UAC), any generated step file, the `.wsb`, `WindowsSandbox.exe`, `cargo xtask package` / `verify-package` (a full package needs the fetched engines and a 350 MB build; the payload and verify logic were run over fake PE files in the unit tests), Linux and macOS builds (Docker not run for this plan: the new xtask code has no `cfg` and every function is used on every target, and `lockscreen::run` returns early off Windows; the platform change is under the existing Windows `cfg`). The real uninstaller was never started.
- **Machine state of note 16:** untouched (no provider key, no %ProgramFiles%\Sucrose, no Sucrose process started; only `reg.exe query` reads and `xtask lockscreen status`).

## Names later plans rely on

- `sucrose_platform::install::MachineEntries::lock_screen`; `sucrose_platform::userinit::uninstall_machine_with(elevated, exe, userinit, overrides, keys, lock)` (new last parameter: `&mut impl LockMachine`); `os_windows::lock_screen::lock_screen_installed()` (crate-private).
- `apps/sucrose-setup/src/uninstall.rs`: `LOCK_SCREEN_SETTING` (the provider key) and `LOCK_SCREEN_FOLDER_SETTING`.
- `xtask::package::OWN_LIBRARIES` (`["sucrose_lockscreen.dll"]`, pub); `release_build_args` now lists four `-p`.
- `xtask::lockscreen::{run, parse_apply, ApplyArgs, header_for(medium, theme, fit, muted, sync), provider_line}`; output lines `lockscreen <verb>: done` / `refused` / `failed (<reason>)` (done on stdout, the others on stderr; exit 0 only for done).
- Sandbox trial layout (05-114 relies on it): `target/sandbox/round-f-early/round-f-early.wsb`; `payload\app\sucrose-elevate.exe`, `payload\app\sucrose_lockscreen.dll`, `payload\tools\xtask.exe`, `payload\media\h264.mp4`, `tone.avi`, `anim.gif`, `payload\SHA256SUMS.txt` (`<hex> *<relative path with backslashes>`, app, tools and media only); steps `payload\steps\1-prep.cmd`, `2-video.cmd`, `3-gif.cmd`, `4-sound.cmd`, `5-off.cmd`, `6-record.cmd`; `out\` empty. The themes of steps 2..4 are `RoundF-Video` (cover, muted), `RoundF-Gif` (fit, muted), `RoundF-Tone` (cover, `--unmute`); the password is `Sucrose-F1!` for `WDAGUtilityAccount`.
- Files each step writes in `C:\Out\<n>\`: `apply.txt`, `exitcode.txt`, `log-before.txt`, `locked-at.txt`, `logonui-start-seconds.txt`, `logonui-end-seconds.txt`, `lock-failed.txt` (LogonUI did not start in 30 s), `unlock-failed.txt` (still running after 15 min), `folder-absent.txt`, the copies `LockScreen.log`, `Status.json`, `Config.json`, and `done.txt` last; step 1 adds `hash-check.txt`, `net-user.txt`, `status-before.txt`; step 6 adds `provider-class.txt`, `provider-list.txt`, `folder.txt`, `status-after.txt`, `application-events.txt`, `wer-folders.txt`, `Guard.json`; the sampler writes `C:\Out\sampler.csv` (stopped by `C:\Out\sampler.stop`).
- Tests later plans may run by name: the ones listed under coverage D1..D4.

## Out-of-scope findings and open points

- **Setup text (needs a locale change, note 15):** `Setup.Uninstall.EntryLeft.Body` says the entry left "does nothing now that Sucrose is gone". That is true for the Userinit token and the overrides, but not for the lock screen: a refused prompt leaves a registered provider and its DLL, which LogonUI still loads. I did not change the string; the page now names the entry (`Credential Providers {EFE32BAF-...}, Sucrose LockScreen`), and the wording is for the maintainer or the plan that owns the setup locale.
- **05-118 (release signing):** `.github/workflows/release.yml` signs the four programs; the DLL has to be added to the signing request and to the `--binaries` folder of `--stage installer`, or that stage stops with "sucrose_lockscreen.dll is missing". `--sign-dev` already signs it, so the helper's signature-parity check holds for development packages.
- **Setup `REQUIRED_FILES`** (apps/sucrose-setup/src/layout.rs) still names four programs; the DLL is installed with every other payload file, but nothing in the setup refuses an install without it. That is 05-118's or 05-115's call.
- **ASSUMED:** step 1's `net user` needs an elevated window (the S1 run used an elevated PowerShell); the step says so and stops without writing `done.txt` when it fails, so the lock steps refuse to run. Whether a double-clicked `.cmd` in the Sandbox is elevated is unproven until 05-114.
- **05-112's open edge case** (lock-apply over a DLL LogonUI has loaded fails with exit 7) is why steps 3..5 wait for LogonUI to end before the next verb; not tested here.

## Self-Check: PASSED

- Files: `xtask/src/lockscreen.rs` exists; the four commits (`1946e3bd`, `08cb7233`, `7b9d61ab`, `ed3cfba3`) are ancestors of HEAD; `git diff 6b5a3326..HEAD -- Cargo.lock` is empty; the acceptance criteria hold (every `uninstall_machine_with` caller compiles in the workspace build; `113-2-status.txt` reports the provider absent; no verify ran `lockscreen apply` or `remove`).

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-16*
