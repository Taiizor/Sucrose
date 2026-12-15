---
phase: 05-m4-product-features
plan: 89
subsystem: installer
tags: [setup, vc-redist, prerequisite, microsoft-signature, i18n]
requires:
  - phase: 05-m4-product-features
    provides: "05-86 install engine, 05-88 setup window (Host, Stage, InstallError, ui pages)"
provides:
  - "sucrose_engine::prereq::{vc_redist_url, VC_REDIST_ARGS, ACCEPTED_EXIT_CODES}: the one Visual C++ address, command line and exit codes shared by the service and the setup"
  - "sucrose_setup::prereq runtime stage: check with the service's rule, download, Microsoft signature check, run, check again, before the swap"
  - "Setup window texts and start-page notice for the runtime stage; D-028 amended"
affects: [05-90, 05-92, 05-94, 05-98, 05-99]
requirements-completed: []
actuals:
  tokens: 28700
  tasks: 2
  commits: 4
plan_head_before: 2eabe5073faa867583b5ad197dd364c8befa0aff
plan_head_after: 59c25ed0f2d0bf4d7f415155524151ddf76925d5
tech-stack:
  added: []
  patterns:
    - "InstallOs::runtime() with a default of None: a layer without a runtime check skips the stage; RealOs answers the real one"
    - "RuntimeCheck trait over the registry read, the download, the Microsoft signature check and the installer run, faked in tests"
key-files:
  created:
    - apps/sucrose-setup/src/prereq.rs
  modified:
    - crates/sucrose-engine/src/prereq.rs
    - apps/sucrose/src/install.rs
    - apps/sucrose-setup/src/install.rs
    - apps/sucrose-setup/src/lib.rs
    - apps/sucrose-setup/src/ui/mod.rs
    - apps/sucrose-setup/src/ui/pages.rs
    - apps/sucrose-setup/src/ui/host.rs
    - apps/sucrose-setup/src/i18n.rs
    - apps/sucrose-setup/locales/setup.en.yml
    - apps/sucrose-setup/Cargo.toml
    - apps/sucrose-setup/tests/install.rs
    - docs/FEATURES.md
    - docs/DECISIONS.md
    - Cargo.lock
key-decisions:
  - "D-028 amended in place (no new D-id): the setup installs the VC++ Redistributable when it is missing or older than VC_REDIST_MIN; the WebView2 Runtime stays a user-side prerequisite"
  - "The stage runs after the files are unpacked and checked and before anything is closed, so it is not part of the swap (starts_swap is false for it) and the consent answer is still stored at the first swap stage"
duration: 18 min
completed: 2026-12-15
status: complete
---

# Phase 05 Plan 89: The setup installs the Visual C++ runtime Summary

**The setup now checks the Visual C++ Redistributable with the service's own rule and, when it is missing or too old, installs it through the same checked Microsoft download as the Portal's prerequisite dialog before anything is closed or swapped.**

## Performance

- **Duration:** about 18 min (2026-12-15T08:00Z to 08:18Z)
- **Tasks:** 2
- **Files modified:** 15 (one new)

## Accomplishments
- The address (`https://aka.ms/vc14/vc_redist.<x86|x64|arm64>.exe`), the command line (`/install /passive /norestart`) and the accepted exit codes (0, 1638, 3010) moved into `sucrose_engine::prereq`; the service's `Prerequisite::url` and `::arguments` return the moved values and its local constant is gone. The service's `install::tests` and `engines::tests` pass unchanged (45 passed, 1 ignored).
- `sucrose_setup::prereq`: `RuntimeCheck` (registry read, download with the 128 MiB cap through `sucrose-http`, `verify_microsoft_signature`, `run_installer`), `ensure_runtime`, `RuntimeState`, `runtime_missing`, `arch_of`, `SystemRuntime` (the HTTP client is created at the first download). Log lines `setup runtime present version=`, `setup runtime not needed`, `setup runtime installed`, `setup runtime failed reason=`.
- `Stage::InstallingRuntime` runs only when the runtime is missing, after `Checking` and before `Closing`; `InstallError::{RuntimeRefused, RuntimeFailed}` end the setup with the previous install untouched (staging removed, downloaded file and folder deleted). Silent mode gets the reason through the existing `setup failed` log line.
- The window: progress line "Installing the Microsoft Visual C++ Runtime…" (47 percent), error texts for both errors (the failed one names its reason), and the start-page Info notice below the Priority notice only when the runtime is missing.
- docs/FEATURES.md (Installer and uninstaller row, prerequisite row) and the D-028 amendment.

## Task Commits

1. **Task 1 RED** - `ae75ab7e` (test: engine address test and four setup integration tests; failed to compile because the symbols did not exist)
2. **Task 1 GREEN** - `a224e964` (feat: moved values, setup runtime stage, ui arms and keys)
3. **Task 2 RED** - `70a5c72f` (test: runtime notice and error text tests; failed to compile)
4. **Task 2 GREEN** - `59c25ed0` (feat: Host::runtime_missing, notice, copy details, FEATURES, D-028)

**Plan metadata:** the docs commit that follows this file.

## Names later plans rely on
- `sucrose_engine::prereq::{vc_redist_url, VC_REDIST_ARGS, ACCEPTED_EXIT_CODES}` (module path, no new re-export)
- `sucrose_setup::prereq::{RuntimeCheck, RunError, RuntimeError, RuntimeState, SystemRuntime, ensure_runtime, runtime_missing, arch_of, MAX_INSTALLER_BYTES}`
- `sucrose_setup::install::InstallOs::runtime` (default `None`), `Stage::InstallingRuntime`, `InstallError::{RuntimeRefused, RuntimeFailed}`
- `ui::Host::runtime_missing`, `ui::pages::StartPage::runtime_notice`, `ErrorKind::{RuntimeRefused, RuntimeFailed}`
- Keys `Setup.Stage.Runtime`, `Setup.Start.RuntimeNotice`, `Setup.Error.RuntimeRefused`, `Setup.Error.RuntimeFailed` (`%{reason}` placeholder); `the_error_page`'s reason text for every kind now goes through `tr_with` with `reason`
- Tests: `prereq::tests::the_vc_address_and_the_accepted_codes_are_the_service_ones`, `a_missing_runtime_is_installed_before_the_swap`, `a_refused_runtime_prompt_stops_before_the_swap`, `a_runtime_with_a_bad_signature_is_never_run`, `a_present_runtime_skips_the_stage`, `the_runtime_exit_codes_and_a_runtime_that_stays_missing_are_judged_by_looking_again`, `ui::tests::the_runtime_stage_has_its_line_and_its_error`, `ui::tests::the_start_page_shows_the_runtime_notice_below_the_priority_notice`

## Decisions Made
- Decision id: none taken; D-028 got an "Amended 2026-12-15" bullet (the plan says no new D-id). The next free id is still D-063.

## Deviations from Plan

**1. [Design] The runtime state reaches the window through `Host::runtime_missing`, not a `RuntimeCheck` held by `SetupWindow`.** The window already asks the machine only through `Host` (a fake in tests), so `RealHost` answers from `RealOs::runtime()`; `first_page` asks it only for the start pages, after the payload check, never on the GPUI thread of the window's first draw path beyond what the other Host calls already do. Files: ui/mod.rs, ui/host.rs.

**2. [Design] The runtime check reaches `run_install` through a default method of `InstallOs` (`runtime() -> Option<&dyn RuntimeCheck>`)** instead of a new parameter, so `tests/migrate.rs` and the silent path of `main.rs` needed no edit. `RealOs` returns the real one, so both the window and the silent install run the stage. `ensure_runtime` also takes the work folder and an on-install callback (the plan's `ensure_runtime(arch, check)`), so the stage is entered only when it installs.

**3. [Detail] The download folder is `App.new-runtime-<id>` below the install root**, which the existing leftover recovery of a cut-off setup already deletes. The architecture checked is the package's (`arch_of(manifest.arch)`, fallback `Arch::current()`); the start-page notice uses `Arch::current()` because a setup carries a package of its own architecture.

**Total deviations:** 3 (none changes behavior the plan asked for).

## Issues Encountered
None. First attempts compiled after adding the new `ui/pages.rs` and `ui/mod.rs` arms the plan predicted.

## Verification run
Ran: `cargo test -p sucrose-engine -- prereq::tests` (8 passed), `cargo test -p sucrose-setup --test install` (16 passed), `--test migrate` (12 passed), `--lib` (31 passed), `cargo test -p sucrose -- install::tests engines::tests` (45 passed, 1 ignored; both named service tests ok), `cargo xtask ci` (fmt, clippy -D warnings, workspace tests: 4126 passed, 0 failed), the gate `grep` for OS cfg or Windows-only std in `apps/sucrose-setup/src` (none), FEATURES and D-028 greps, the setup.en.yml flat-line check. Only read, not run: the real Microsoft download, signature check and installer (prohibited; the stage is proven with fakes), the 20-loop of the setup test binary (this plan adds no COM, shell, registry or process call to a test: every OS call is behind a fake; `SystemRuntime` only forwards to `Platform`), Linux and macOS clippy (the new code has no OS cfg and only std, `sucrose-http`, `sucrose-engine` and `Platform` calls). The payload-less dev setup window was not started.

## Known Stubs
None.

## Threat Flags
None beyond the plan's register: T-05-189 is mitigated as planned (https only, size cap, Microsoft signature before `run_installer`, file deleted on every path).

## Next Phase Readiness
- CLAUDE.md non-negotiable 3 still says the VC++ Redist is a user-installed prerequisite; 05-92 Task 3 rewords it (per the plan).
- A clean Windows Sandbox trial (05-99) records whether the PC had the runtime.
- Machine state: no real installer, registry key, task, shortcut or process was touched; nothing was started.

## Self-Check: PASSED
