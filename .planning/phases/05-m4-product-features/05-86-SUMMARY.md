---
phase: 05-m4-product-features
plan: 86
subsystem: installer
tags: [installer, package, setup, swap, rollback, zip, authenticode, sucrose-setup, sucrose-update]
requires:
  - phase: 05-m4-product-features
    provides: "05-85 (sucrose_platform::install: install folders, processes by image path, terminate, wait_gone, is_under); 05-77/05-78 (sucrose-update crate)"
provides:
  - "sucrose_update::package: the package format (setup stub + zip payload with files.json + 64-byte trailer found before an Authenticode certificate table), writer, reader, per-file size and SHA-256 checks"
  - "apps/sucrose-setup: library + bin sucrose-setup.exe with the silent install engine (stage, verify, swap, roll back), Setup.lock single instance, classic/Rust detection"
  - "D-066 install layout decision; D-053 correction (remove_all_startup_entries has no Round E caller)"
affects: [05-87, 05-88, 05-89, 05-90, 05-91, 05-92, 05-98, 05-99]
requirements-completed: []
actuals:
  tokens: 22900
  tasks: 2
  commits: 3
plan_head_before: e5ba813f4fd7fe7259b8ae7e41f94b7166097798
plan_head_after: fb270e59f9930c0ff236f0573305c5f716cfcc9e
tech-stack:
  added: []
  patterns:
    - "OS access of an engine only through a trait (InstallOs) with a real layer over sucrose_platform and std, tests with a recording fake on a per-process temp root"
    - "single instance by std::fs::File::try_lock on a lock file held for the whole run (no cfg, no unsafe)"
key-files:
  created:
    - crates/sucrose-update/src/package.rs
    - apps/sucrose-setup/Cargo.toml
    - apps/sucrose-setup/src/lib.rs
    - apps/sucrose-setup/src/main.rs
    - apps/sucrose-setup/src/args.rs
    - apps/sucrose-setup/src/payload.rs
    - apps/sucrose-setup/src/layout.rs
    - apps/sucrose-setup/src/install.rs
    - apps/sucrose-setup/tests/install.rs
  modified:
    - crates/sucrose-update/src/lib.rs
    - crates/sucrose-update/Cargo.toml
    - Cargo.lock
    - docs/ARCHITECTURE.md
    - docs/DECISIONS.md
key-decisions:
  - "D-066 (next free id after D-065; D-064 stays reserved for 05-92): per-user install in LocalAppData\\Sucrose\\App with stage, verify and swap"
  - "files.json is written into the staging folder before the swap, not after it, so App is complete the moment it is renamed into place"
duration: 19 min
completed: 2026-12-15
status: complete
---

# Phase 5 Plan 86: Package format and silent install engine Summary

**A package is the setup stub with a zip payload, `files.json` and a trailer that survives signing; `sucrose-setup` verifies it, installs it into `App\` with a rename swap and rolls back to the previous install when the new service does not run.**

## Performance

- **Duration:** 19 min
- **Started:** 2026-12-15T05:55:19Z
- **Completed:** 2026-12-15T06:14Z
- **Tasks:** 2
- **Files modified:** 14

## Accomplishments

- `sucrose_update::package`: `write_payload`, `append_payload`, `read_trailer` (trailer at the end of the file, or right before the Authenticode certificate table when PE data directory 4 names one, with up to 7 zero bytes of signing padding; PE32 and PE32+), `open_payload` (digest first, then the zip's file list against `files.json`) and `Package::copy_file` (listed size as the cap, size then SHA-256 checked). Unsafe paths (`..`, drive, root, backslash, repeats by case, file-and-folder) refuse the list (T-05-181).
- `sucrose-setup`: silent flags `-s /s -silent /silent` and `--update`; `run_install` refuses a package without the four programs before touching anything, takes `Setup.lock` (second setup: `setup already running`, `InstallError::AlreadyRunning`), stages and verifies into `App.new-<id>` (streamed check, then a second read from disk), ends the processes inside `App\` only, swaps to `App.old-<id>`, starts `App\sucrose.exe`, deletes the previous folder after 5 s of running, and rolls back (and restarts the old service) on a start failure or an exit within 5 s. A failed install on a root that held nothing removes `Setup.lock` and the root.
- `layout::detect` answers None, Rust { version }, Classic (any of the 18 C# folders) or Both.
- The setup crate has no OS `cfg`, no Windows-only std module and no `unsafe`; clippy and tests also pass on Linux (Docker harness).

## Task Commits

1. **Task 1 (tracer, TDD):** RED `de65ec6d` (test), GREEN `41f5753d` (feat)
2. **Task 2:** `fb270e59` (docs: ARCHITECTURE, D-066, D-053 correction)

**Plan metadata:** the SUMMARY commit that follows this file, then the state commit.

## Decisions Made

- D-066 was the next free number after D-065 (D-064 is reserved for 05-92); it is appended after D-065 in `docs/DECISIONS.md`.
- D-053 got one appended "Corrected (2026-12-15, 05-86)" bullet: `startup::remove_all_startup_entries` lives in the service binary and gets no Round E caller; the setup removes the entries through `sucrose_platform` (05-87, 05-90).

## Names later plans rely on

- `sucrose_update::package::{PackageManifest { version, arch, files }, FileEntry { path, size, sha256 }, Trailer { offset, len, sha256 }, Package<R>, PackageError, TRAILER_MAGIC, TRAILER_LEN, MANIFEST_NAME, write_payload(version, arch, &[(&str, &[u8])]), write_payload_with(&manifest, files), append_payload(stub, payload), read_trailer(&mut R), open_payload(R, &Trailer), sha256_of(&mut impl Read), is_safe_relative_path}`; `PackageManifest::{describe, validate, to_json, from_json}`; `Package::{manifest, copy_file}`. `append_payload` expects an unsigned stub and pads so the file ends on a multiple of 8 (05-92: append, then sign).
- `sucrose_setup::args::{Args { silent, update }, ArgsError, parse(&[String])}` (flags compared without letter case; any other argument is an error).
- `sucrose_setup::payload::{OwnPayload = Package<File>, PayloadError, open_path(&Path), open_own()}`.
- `sucrose_setup::layout::{Layout, Installed { None, Rust { version }, Classic, Both }, CLASSIC_FOLDERS, REQUIRED_FILES, APP_FOLDER, LOCK_FILE, STAGING_PREFIX, OLD_PREFIX, SERVICE_EXE, detect(&Path)}`; `Layout::{new, for_current_user, root, app, manifest_path, service_exe, lock_path, staging(id), old(id)}`.
- `sucrose_setup::install::{InstallOs { processes_under, stop, start_service, alive_after }, RealOs, Stage { Closing, Unpacking, Checking, Finishing }, InstallReport { version, replaced_previous }, InstallError { AlreadyRunning, MissingRequired, Package, Io, Os, RolledBack }, run_install(layout, &mut package, &os, &mut progress), STOP_WAIT, RUN_WINDOW}`. Stages are reported in run order Unpacking, Checking, Closing, Finishing.
- Log lines: `setup started args=`, `setup stage=`, `setup verified files=`, `setup swapped`, `setup rolled back reason=`, `setup done version=`, `setup already running`.
- Tests: the eight `package::tests::*` (the four named by the plan plus `a_file_without_a_trailer_has_none`, `a_trailer_that_names_a_payload_outside_the_file_is_refused`, `a_list_with_an_unsafe_or_repeated_path_is_refused`, `a_payload_that_differs_from_its_list_is_refused_or_caught_on_copy`), `args::tests::the_four_silent_flags_and_update_are_understood`, and the eleven integration tests of `apps/sucrose-setup/tests/install.rs` (ten named by the plan plus `the_leftovers_of_a_setup_that_was_cut_off_are_cleaned_or_put_back`).
- Until 05-88 a start without a silent flag, including `--update` alone (the Visible modes of 05-82), is a usage error (exit 64) and no update run happens; silent runs exit 0 or 1.

## Deviations from Plan

**1. [Plan variation] `files.json` is written into the staging folder before the swap** (the plan lists it after the rename). The result is the same and `App` is complete when it is renamed into place; a failed write cannot leave a swapped `App` without its list.

**2. [Rule 2 - Missing critical] Cleanup of a cut-off setup.** `recover_leftovers` deletes stale `App.new-*`, puts the newest `App.old-*` back as `App` when `App` is missing, and deletes stale `App.old-*` otherwise, so a power cut between the two renames does not leave no install. Test `the_leftovers_of_a_setup_that_was_cut_off_are_cleaned_or_put_back`. Limit: if a rollback cannot rename the failed new folder away (a handle held five times), `App.old-*` stays beside a bad `App`, and the next run would delete it; the error text names the failure.

**3. [Plan variation] Dependencies and helpers.** The setup crate depends on `sucrose-log`, `sucrose-platform`, `sucrose-update`, `thiserror` and `tracing` only (`zip`, `sha2` and `sucrose-core` are not needed: the package module does the zip and hashing). `sucrose-update` gained `zip` (workspace, already locked). Extra public items: `write_payload_with` (lets a test write a lying list), `sha256_of`, `is_safe_relative_path`, `Layout::for_current_user`.

**4. [Plan variation] Scratch roots** are `target/tmp/86-<tag>-<pid>` (Cargo's `CARGO_TARGET_TMPDIR`), removed on drop, instead of fixed `target/86-*` names (common note 14).

**Total deviations:** 1 auto-added (Rule 2), 3 plan variations. **Impact:** none on scope.

## TDD notes

- RED (`de65ec6d`): stubs with the final signatures; the named tests failed on their assertions (`target/vlog/86-1-red.log`, `86-2-red.log`: 7 of 8 package tests, the args test and all 11 integration tests failed; `a_file_without_a_trailer_has_none` passed against the stub). The classifier does not read libtest output, so no `RED_EVIDENCE_OK` was produced; the semantic check was reading the failing assertions.
- GREEN (`41f5753d`): all passed at the first run.

## What was run and what was only read

- Run: `cargo test -p sucrose-update -- package::tests` (8 passed) and `cargo test -p sucrose-setup --no-fail-fast` (1 + 11 passed), each named test seen as `... ok`; the integration binary 20 times in a row (11 passed each) and the package unit tests 20 times (8 passed each); `cargo clippy -p sucrose-setup -p sucrose-update --all-targets -- -D warnings` on Windows and, in the Docker harness (rust image, Linux), the same clippy and both test suites (clean, all passed, `File::try_lock` included); `cargo fmt --all`; `cargo xtask ci` (exit 0, 4071 passed, 0 failed over its binaries). The acceptance greps pass (`SUCROSE-PAYLOAD`, `Sucrose.Live.VlcPlayer`, no OS `cfg` or `std::os::windows` in the setup source). `Cargo.lock` gained only the member package `sucrose-setup` and the `zip` line of `sucrose-update`'s dependency list.
- Only read, never run: `RealOs` (no test constructs it; the stop wait of 10 s, the terminate and the real start of `App\sucrose.exe` have no test), `Layout::for_current_user`, `main`'s silent path. `sucrose-setup.exe` was never executed: the built-stub test copies it, appends a payload to the copy and only reads it. No rename failure was injected, so the retry loop of the swap is untested. The macOS build was not compiled here. `sucrose_log::init` is called only by `main`, never by a test.
- Not touched: the maintainer's install, startup entries, registry keys, shortcuts and data; no process was started or stopped by a test; no network call was made.

## Issues Encountered

None. Note for 05-82/05-88: `RealOs::stop` gives the processes inside `App\` 10 s to end on their own before it terminates them, as the plan says; nothing in this plan asks the service to exit, so an update started without a prior close request waits the full 10 s when the service runs.

## Known Stubs

None.

## Threat Flags

None beyond the plan's threat model (T-05-180, 181, 182, 238, 239 mitigated as planned; T-05-SC: no third-party package added).

## Next Phase Readiness

05-87 can build the C# migration on `Layout`, `detect` and `run_install`; 05-88 adds the window and the non-silent start. SVC-04 is marked by 05-98 or 05-99, not here (`requirements-completed: []`).

## Self-Check: PASSED

- Files exist: package.rs, the nine files of apps/sucrose-setup, the two docs.
- Commits de65ec6d, 41f5753d, fb270e59 are ancestors of HEAD.
