---
phase: 05-m4-product-features
plan: 118
subsystem: lock-screen
tags: [lock-screen, setup, updater, signpath, release, desk-10]
requires:
  - phase: 05-m4-product-features
    provides: "05-112 ElevatedVerb::LockRefresh and refresh_with, 05-113 OWN_LIBRARIES and the DLL in the package, 05-115 read_installed"
provides:
  - "The setup's matching elevated step: after a final install, lock-refresh once when the lock screen is on and the DLL changed"
  - "sucrose_lockscreen.dll in both binaries uploads of release.yml, in the three architecture blocks of the binaries configuration of docs/RELEASE.md, and a test that it is one of Sucrose's own files for verify-package"
affects: [05-119, 05-120, 05-121, 05-122]
actuals:
  tokens: 7300
  tasks: 2
  commits: 2
plan_head_before: 77e51685b1353d3c2fbe7724912dba8f21440d46
plan_head_after: 59715c3349216e4eed5b22e5515b8414c50240da
tech-stack:
  added: []
  patterns: ["a pure rule function (refresh_when_changed) under a thin reader of files.json, tested over a fake OS"]
key-files:
  created: []
  modified:
    - apps/sucrose-setup/src/install.rs
    - apps/sucrose-setup/tests/install.rs
    - apps/sucrose-setup/tests/migrate.rs
    - xtask/src/package.rs
    - .github/workflows/release.yml
    - docs/RELEASE.md
key-decisions:
  - "A refused or failed refresh is logged at WARN and never undoes or repeats; the old DLL keeps working and the next Apply installs the new one"
  - "The helper's own Refused answer is reported as Failed with a reason, only a refused Windows prompt is Refused"
requirements-completed: []
duration: 9 min
completed: 2026-12-17
status: complete
coverage:
  - id: D1
    description: "After a final install or update the setup asks for one lock-refresh when the provider is registered and the installed DLL differs from the new App DLL, and logs refreshed, refused or failed (reason)"
    requirement: DESK-10
    verification:
      - kind: unit
        ref: "apps/sucrose-setup/src/install.rs#install::tests (four named tests)"
        status: pass
      - kind: integration
        ref: "apps/sucrose-setup/tests/install.rs#an_update_with_the_lock_screen_on_asks_for_one_refresh_after_the_swap"
        status: pass
    human_judgment: false
  - id: D2
    description: "A refused or failed refresh keeps the installed update in place"
    requirement: DESK-10
    verification:
      - kind: integration
        ref: "apps/sucrose-setup/tests/install.rs#a_refused_or_failed_lock_refresh_leaves_the_installed_update_in_place"
        status: pass
    human_judgment: false
  - id: D3
    description: "The DLL is in the SignPath binaries request, the RELEASE.md configuration and the own-file rule of verify-package"
    requirement: DESK-10
    verification:
      - kind: unit
        ref: "xtask/src/package.rs#package::tests::the_lock_screen_dll_is_one_of_sucroses_own_files_for_signing"
        status: pass
    human_judgment: true
    rationale: "The workflow was not run (no push, no SignPath call); the SignPath-side configuration is pasted by the maintainer"
---

# Phase 5 Plan 118: Lock screen refresh after updates and the DLL in the signed release Summary

**The setup runs one elevated lock-refresh after an update that changed the lock screen DLL (fake-OS tested, never undoing the update), and the release signs sucrose_lockscreen.dll with the programs.**

## Performance

- **Duration:** 9 min
- **Started:** 2026-12-17T00:42:23Z
- **Completed:** 2026-12-17T00:51:30Z
- **Tasks:** 2
- **Files modified:** 6

## Accomplishments

- InstallOs gained lock_screen_registered, installed_lock_dll_sha256 and refresh_lock_screen; RealOs reads the provider and the installed DLL digest through sucrose_platform::lock_screen (no elevation, nothing written) and runs run_elevated_at(helper, ElevatedVerb::LockRefresh).
- maybe_refresh_lock_screen(layout, os) runs in install_locked right after the "setup done" line. The new DLL's digest is its entry of the installed files.json; the helper is the new App\sucrose-elevate.exe. Outcomes NotNeeded, Refreshed, Refused and Failed(reason) give the lines "setup lock screen refreshed", "setup lock screen refresh refused" and "setup lock screen refresh failed (<reason>)" (none for NotNeeded).
- Release: both binaries jobs upload sucrose_lockscreen.dll beside *.exe; RELEASE.md has a pe-file entry per architecture, the note to paste the configuration again, and corrected sentences (payload, step 3, step 6, development signing). verify-package already treated the DLL as own (05-113's OWN_LIBRARIES is in its signer, version and machine checks); the new test pins that rule.

## Task Commits

1. **Task 1: lock-refresh after an update** - 33aeeb65 (feat)
2. **Task 2: the DLL in the SignPath binaries request** - 59715c33 (feat)

**Plan metadata:** the docs commit that carries this SUMMARY.

## What a failed refresh does (exit 7 and the open case)

A lock-refresh over a DLL that LogonUI has loaded fails with exit 7 (EXIT_FILES) and keeps the old DLL (05-112). That reaches the setup as ElevateError::Failed("a file step failed"). The setup logs "setup lock screen refresh failed (a file step failed)" at WARN, does not retry, does not roll back and does not show an error: the old DLL keeps working with the new app (the config format is versioned, 05-109) and the next Apply in the Lock Screen dialog installs the new DLL. The same holds for a refused Windows prompt ("... refresh refused"). A silent update (-s, --update -s) also shows the one Windows prompt, because Windows owns it. The InstallReport has no new warning for this (the plan names the log only).

## Names later plans rely on

- sucrose_setup::install::{RefreshOutcome, refresh_log_line, maybe_refresh_lock_screen}; the private refresh_when_changed(new_digest, helper, os) is the rule.
- InstallOs::{lock_screen_registered, installed_lock_dll_sha256, refresh_lock_screen} are required methods (no defaults): any new fake of InstallOs must implement them.
- Tests: install::tests::{an_update_with_the_lock_screen_on_and_a_new_dll_runs_lock_refresh_once, an_update_without_the_lock_screen_or_with_the_same_dll_asks_nothing, a_refused_lock_refresh_keeps_the_update_and_logs_it, a_failed_lock_refresh_logs_its_reason}; integration tests an_update_with_the_lock_screen_on_asks_for_one_refresh_after_the_swap and a_refused_or_failed_lock_refresh_leaves_the_installed_update_in_place (tests/install.rs); package::tests::the_lock_screen_dll_is_one_of_sucroses_own_files_for_signing.

## Decisions Made

- The installed DLL digest comes from sucrose_platform::lock_screen::read_installed().dll_sha256 (lower-case hex SHA-256, read-only) instead of sha256_of in the setup; the setup's Cargo.toml is unchanged either way. The digest format is the same as the manifest's.
- Only a refused Windows prompt is Refused; the helper refusing (ElevateError::Refused: provider not registered for the installed DLL or untrusted folder) is Failed with its reason, because it names a different cause.
- The unit tests drive the pure rule refresh_when_changed; reading files.json and the call site are covered by the two run_install tests.

## Deviations from Plan

None - plan executed as written. (The plan's tests are named install::tests::... but the setup's fakes live in tests/; the four named tests are in-module unit tests with a small unreachable-stub fake, and the end-to-end proof was added to tests/install.rs as two extra tests. tests/install.rs and tests/migrate.rs are outside the plan's files_modified because their fakes had to implement the new trait methods.)

## Maintainer follow-ups (for the maintainer, not done by this plan)

1. **The next push of .github/workflows/release.yml starts a SignPath test-signing request.** Each such run is a real SignPath submission (D-064); no agent pushed, tagged or ran the workflow, and no SignPath call was made.
2. **The binaries artifact configuration in SignPath must be pasted again** from docs/RELEASE.md (it now lists sucrose_lockscreen.dll as a pe-file for x86_64, i686 and aarch64) **before the next release-signing**; with the old configuration the DLL would not be signed or the request would fail on the unlisted file.

## What was run and what was only read

- Run: cargo test -p sucrose-setup (62 unit, 23 install, 12 migrate, 14 uninstall tests, all pass; the four named tests and the two end-to-end tests have "... ok"), cargo test -p xtask -- package::tests (the named test "... ok"), clippy -D warnings on sucrose-setup and xtask, cargo fmt --all, and cargo xtask ci (exit 0, log in target/vlog/118-ci.log). Task verifies: release.yml names the DLL 2 times, RELEASE.md has 3 pe-file entries, setup Cargo.toml unchanged, "grep -c unsafe install.rs" is 0.
- Read only: the real RealOs readers were not started (no test reaches them); reg.exe query of the production provider CLSID key under the HKLM Credential Providers path says the key is absent, so the real reader would answer not registered. release.yml and the SignPath configuration were not run. The FFI test-binary loop of note 4 was not run: this plan adds no new FFI code (it calls existing platform functions that only RealOs reaches).
- Nothing elevated, no setup, uninstaller, sucrose-elevate or cargo xtask lockscreen was started; no Sucrose process was started; the machine state of note 16 was not touched.

## Known Stubs

None.

## Threat Flags

None - no new endpoint, auth path or file access beyond the planned refresh (T-05-330: same helper verb and checks as an Apply, asked only for a registered provider and a changed hash; T-05-331: the DLL is in the Foundation-signed binaries and in verify-package's own-file checks).

## Issues Encountered

None.

## Next Phase Readiness

05-119 and 05-120 translate the 05-117 keys; 05-121 generates the Sandbox trial, which needs the DLL in the package (already there since 05-113). The refresh step's real behavior (the prompt, exit 7 over a loaded DLL) is only provable in the Sandbox/PC run of 05-122.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-17*

## Self-Check: PASSED

- FOUND: 33aeeb65, 59715c33 (ancestors of HEAD); all six modified files exist; git rev-list --count 77e51685..HEAD is 2.
