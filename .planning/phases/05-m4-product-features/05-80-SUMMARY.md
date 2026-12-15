---
phase: 05-m4-product-features
plan: 80
subsystem: updater
tags: [update, download, resume, rate-limit, ed25519, sha256, 7z, authenticode, stop-update, svc-03]
requires:
  - phase: 05-m4-product-features
    provides: "05-79 (the update module, UpdateDeps, UpdateReport, protocol 18) and 05-78 (signature format, release::choose)"
provides:
  - "sucrose_http::Client::download_resumable and HttpError::Stalled / ErrorKind::Stalled; the fake server's Range, cut, ignore-Range and pause routes"
  - "sucrose_update::verify::{check_signature, verify_package, Verified, VerifyError, SEVEN_Z_MAGIC}"
  - "Platform::authenticode_publisher (Windows: WinVerifyTrust leaf signer); PortalRequest::StopUpdate"
  - "apps/sucrose/src/update.rs: the download, verify and publisher stages of a check, with PublisherCheck, EXPECTED_PUBLISHER, BUNDLE_DIR, trusted_keys, limit_bytes"
affects: [05-81, 05-82, 05-83, 05-98, 05-99]
actuals:
  tokens: 35000
  tasks: 2
  commits: 4
plan_head_before: 5653efddfd796bcc759d631fbd8ad9aaf082b2c3
plan_head_after: 76ccac27fa9657d8007f88f1afe3de26c90263fe
commits: 4
tech-stack:
  added: ["sevenz-rust2 as a dependency of sucrose-update; sha2 as a dev-dependency of sucrose (two Cargo.lock dependency lines, no new package)"]
  patterns:
    - "a resumable download reads the body on a thread of its own and paces and watches it from the caller (stall, cancel, limit)"
    - "the product key set is a plain function (trusted_keys) that returns the release keys in every build; tests build the module with another set through UpdateDeps"
key-files:
  created:
    - crates/sucrose-update/src/verify.rs
  modified:
    - crates/sucrose-http/src/lib.rs
    - crates/sucrose-http/tests/client.rs
    - crates/sucrose-http/tests/support/fake_server.rs
    - crates/sucrose-update/src/keys.rs
    - crates/sucrose-update/src/lib.rs
    - crates/sucrose-update/Cargo.toml
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_windows/trust.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/update.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/Cargo.toml
    - Cargo.lock
    - docs/FEATURES.md
key-decisions:
  - "No new decision entry: D-11, D-13 and the 1 GiB / 5 s limits are applied as decided; D-063 stays the last entry"
requirements-completed: []
status: complete
duration: 30 min
completed: 2026-12-15
coverage:
  - id: D1
    description: "The shared client downloads resumably: Range from the part, 206 appends, a 200 or a 206 for another offset starts again from zero, the rate limit paces the average, a stall ends the download"
    requirement: SVC-03
    verification:
      - kind: integration
        ref: "crates/sucrose-http/tests/client.rs#a_download_resumes_with_range_after_a_cut; a_server_that_ignores_range_starts_again_from_zero; a_range_answer_for_another_offset_starts_again; the_rate_limit_keeps_the_average_under_the_limit; a_download_without_a_byte_for_the_stall_time_fails_as_stalled"
        status: pass
    human_judgment: false
  - id: D2
    description: "check_signature and verify_package refuse another release or architecture, a signed size above 1 GiB, a size one byte off, a changed byte, a 7z without the magic and an archive that does not hold exactly the signed installer"
    requirement: SVC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-update verify::tests (eight tests, the six of the plan plus an_archive_with_another_entry_or_two_entries_is_refused and a_signed_size_above_one_gib_is_refused)"
        status: pass
    human_judgment: false
  - id: D3
    description: "A found release is downloaded from the fake server into a new folder of the bundle with Update.State true then false, verified, and a tampered or unsigned package is deleted and reported as Verification Failed; Stop ends a download; the .sig is checked before any package request"
    requirement: SVC-03
    verification:
      - kind: unit
        ref: "apps/sucrose update::tests (a_found_release_downloads_and_verifies_against_the_fake_server, a_tampered_package_is_deleted_and_reported, stop_ends_the_download_and_reports_stopped, the_limit_is_limit_value_times_limit_type_and_0_is_none, the_bundle_folder_is_cleared_when_a_check_starts, the_signature_is_checked_before_the_package_download, the_product_module_verifies_with_the_release_keys_only)"
        status: pass
    human_judgment: false
  - id: D4
    description: "A trusted Authenticode signature of another publisher fails the update; none, an untrusted one or an OS without Authenticode passes; a changed file fails"
    requirement: SVC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-platform trust::tests (an_unsigned_file_has_no_trusted_publisher, a_microsoft_signed_system_file_names_its_publisher); apps/sucrose update::tests::a_trusted_signature_of_another_publisher_is_refused"
        status: pass
    human_judgment: false
  - id: D5
    description: "The real SignPath Foundation signed package is accepted by the OS check and the real release set verifies a real release"
    requirement: SVC-03
    verification: []
    human_judgment: true
    rationale: "No SignPath-signed package and no release key exist yet (05-98 makes both); this plan proves the rule with fakes and test keys only"
---

# Phase 05 Plan 80: The verified update download Summary

**After a check finds a release the service downloads the package resumably within the user's bandwidth limit, checks the .sig first and the package after it (Ed25519, size, SHA-256, the 7z form, a trusted Authenticode signer must be SignPath Foundation), and deletes anything a check refuses.**

## Performance

- **Duration:** 30 min
- **Started:** 2026-12-15T02:33:00Z
- **Completed:** 2026-12-15T03:03:00Z
- **Tasks:** 2
- **Files modified:** 16

## Accomplishments

- `Client::download_resumable` in the shared client: `Range: bytes=<len>-` from a `.part`, a 206 whose `Content-Range` starts there appends, a 200 or a 206 for another start throws the part away and starts from zero, a body read on a thread of its own so the stall time (5 s in the product) and the cancel flag work while the server is silent, a pacer that holds the average under a limit it asks for again every second, `HttpError::Stalled`.
- `sucrose_update::verify`: `check_signature` (parse, release, architecture, 1 GiB cap, Ed25519) runs before any package byte is requested; `verify_package` checks name, size and the streamed SHA-256, and for the `.7z` form the 7z magic and exactly one entry named like the archive with `.exe`, extracted next to it with the signed size as its cap and checked against the signed `.exe` digest.
- `Platform::authenticode_publisher`: the WinVerifyTrust call is shared with the prerequisite check (whose Microsoft root policy is unchanged); the update refuses a trusted signer other than SignPath Foundation and treats no signature, an untrusted one or an OS without Authenticode as no publisher.
- The update module: Found is now an intermediate state; it clears `<data>/Cache/Bundle`, downloads into a new folder of it, reports Downloading with done and total, sets `Update.State` true and false through the loop, ends in Verifying, and deletes the folder on any failure; `PortalRequest::StopUpdate` ends a download as Failed(Stopped).
- FEATURES: the Updates row states the verified download; the unverified C# download is a legacy problem not to carry over.

## Task Commits

1. **Task 1 (tracer): a found release is downloaded, resumed and verified, a tampered one deleted**
   - RED `af00abd8` (test): 5 http tests, 8 verify tests and 5 update module tests fail on their assertions against stubs (the stubs returned an error or the check ended at Found). No `gsd_run check tdd-red-evidence` adapter fits cargo's report format; the semantic assessment was by reading the failures, which were assertion failures, never build errors.
   - GREEN `e840845a` (feat): the client download, `verify.rs` and the download stage of the module.
2. **Task 2: a trusted Authenticode signer must be SignPath Foundation; FEATURES**
   - RED `28a942f7` (test): the two trust tests and the update module test fail on assertions (the stub answered `Err(Unsupported)`, the pipeline did not ask).
   - GREEN `76ccac27` (feat): the platform read, `publisher_verdict`, the docs.

**Plan metadata:** the docs commits that hold this SUMMARY, STATE and ROADMAP.

## Names later plans rely on

- `sucrose_http::Client::download_resumable(url, dest, cap, cancel, progress, limit: &dyn Fn() -> Option<u64>, stall)`; `HttpError::Stalled`, `ErrorKind::Stalled`; `fake_server::Route::{stalling, partial, ranged}` and the field `Route::pause`.
- `sucrose_update::verify::{check_signature(bytes, keys, release, arch) -> (UpdateSignature, KeyRole), verify_package(&UpdateSignature, &Path) -> Verified { installer: PathBuf, sha256 }, VerifyError, SEVEN_Z_MAGIC}`; `sucrose_update::keys::test_seed` is now `pub` and exists under `cfg(test)` or with both features `test-keys` and `signing` (the sucrose tests sign with it).
- `Platform::authenticode_publisher(&Path) -> Result<Option<String>, TrustError>` (trait default `Err(Unsupported)`); `PortalRequest::StopUpdate` (kind `"StopUpdate"`, protocol 18 unchanged).
- `apps/sucrose/src/update.rs`: `BUNDLE_DIR`, `EXPECTED_PUBLISHER`, `trusted_keys()`, `limit_bytes(value, unit) -> Option<u64>`, `PublisherCheck` (private `PlatformPublisher`), `UpdateDeps { sink, source, client, bundle_root: Option<PathBuf>, keys: &'static [TrustedKey], publisher }`, `Snapshot::limit`, `UpdateReport::SetState(bool)`, `UpdateModule::{stop, set_limit}`, private `Control { cancel, limit }`, `Ended::Verified(LegacyVersion)`, `download`, `fetch_and_verify`, `publisher_verdict`, `apply_state`. The test module includes the fake server through a `#[path]` module `fake_server` at the top of update.rs.
- 05-82 hand-over: `Ended::Verified` carries only the version now and the verified file is the single file under `<bundle>/<unique>/`; 05-82 should return the `verify::Verified` from `fetch_and_verify` (add the field when it reads it, so clippy has no unread field).
- Log lines: `update download started`, `update download resumed at=` (only when a part exists in the folder, which a fresh folder never has), `update verified role=`, `update verification failed reason=`, `update stopped`.
- Tests renamed or changed from 05-79: its update module tests now collect reports until the check thread ends (the channel closes) instead of stopping at the first non-Checking state, because Found is intermediate; `deps(scratch, log, list, gate)` takes a scratch folder; `a_newer_release_for_this_architecture_is_found` asserts that Found was reported (its list names addresses the test client cannot reach, so the check then ends in DownloadFailed).

## Decisions Made

None new. The 24 h request total of a resumable download, the unique folder name (clock in hex plus process id) and the `TooLarge` to VerificationFailed mapping are choices inside the plan, recorded here.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The Microsoft-signed system file test named the wrong signer**
- **Found during:** Task 2 (GREEN run)
- **Issue:** the plan says `C:\Windows\System32\vcruntime140.dll` gives `Some("Microsoft Corporation")`; on this machine its leaf certificate is issued to "Microsoft Windows Software Compatibility Publisher" (Get-AuthenticodeSignature agrees; msvcp140.dll and the other VC++ files are the same, mstsc.exe says "Microsoft Windows"). The read is right, the expectation was not.
- **Fix:** the test asserts that the answer is `Ok(Some(name))` with a name that starts with "Microsoft" and keeps the skip when the file is absent.
- **Files modified:** crates/sucrose-platform/src/os_windows/trust.rs
- **Committed in:** 76ccac27

**2. [Rule 3 - Blocking] `UpdateDeps` needs a client, and the loop needs a state report**
- **Found during:** Task 1
- **Issue:** the plan lists the new fields `bundle_root`, `keys` and `publisher`, but the download and the .sig read need a `Client` the tests can point at the fake server, and `Update.State` must go through the loop (D-032).
- **Fix:** `UpdateDeps::client` and `UpdateReport::SetState`; `bundle_root` is an `Option` because `cache_dir()` is one (None ends the check with Failed(TemporaryFolder)).
- **Files modified:** apps/sucrose/src/update.rs
- **Committed in:** af00abd8, e840845a

**3. [Rule 3 - Blocking] Tests need the test seed and a SHA-256**
- **Found during:** Task 1
- **Issue:** the sucrose tests sign a package with the committed test key pair, but `keys::test_seed` was `pub(crate)` and cfg(test) only, and the crate has no SHA-256 for tests.
- **Fix:** `test_seed` is `pub` behind `any(test, all(feature = "test-keys", feature = "signing"))` (no release build enables both); `sha2` (already locked) is a dev-dependency of sucrose, next to the dev-dependencies on sucrose-update (test-keys, signing) and sucrose-http (test-support).
- **Files modified:** crates/sucrose-update/src/keys.rs, apps/sucrose/Cargo.toml, Cargo.lock
- **Committed in:** af00abd8

### Choices the plan left open

- **Update.State and the live limit:** the settings have no change for the limit yet, so the service refreshes the shared limit after every accepted setting change (one line in the Change arm); the download reads it at most once a second.
- **After the checks the module ends at Verifying** (final report, the files kept): there is no Ready stage in protocol 18 and 05-82 adds the hand-over to the installer.
- **Failed downloads delete the folder too**, not only failed checks: the next check clears the bundle anyway and a new folder is used each time, so a kept part could never be resumed.
- **A body longer than the signed size** (TooLarge from the client) is reported as VerificationFailed; any other download error is DownloadFailed; the cap of the download is the signed size, not the size of the release list.
- **Request total of a resumable download is 24 hours** because a limited download needs more time than MIN_BYTES_PER_SECOND allows; the stall time, the cap and the cancel flag end it.
- **A 206 for another start** is answered by deleting the part and asking again without Range (the plan's "writes from zero" cannot use the body of a 206 that starts elsewhere).
- **Revoked or untrusted certificate** counts as no trusted publisher for the update read (the Ed25519 signature is the anchor); a changed file (BadSignature) fails.

**Total deviations:** 3 auto-fixed (1 bug, 2 blocking). **Impact:** none on scope.

## Issues Encountered

When the five http tests, the verify tests and cargo's "Doc-tests" line share one redirected log, the line of one test can be split by another process's stderr line (seen once: `one_changed_byte_fails_on_the_digest ...    Doc-testsok`); a `grep -F "<name> ... ok"` then misses that test although it passed. A rerun prints it whole; the tests themselves were stable (see below).

## What was run and what was only read

Run: the five http tests, the eight verify tests, the eighteen update module tests and the four trust tests (RED failing, GREEN passing); the plan's Task 1 verify command and acceptance greps (all passed); the five http tests 30 times, the update module tests 60 times, the trust and verify tests 20 times each as executables (0 failures); `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` (exit 0) and `cargo xtask ci` (exit 0: 3970 passed, 0 failed over 90 test binaries); `Get-AuthenticodeSignature` (read only) on three System32 files to find the signer names.
Only read, not run: Linux and macOS builds (the new platform method has a trait default, `verify.rs` and the module code use no OS API, the Windows-only trust code is in `os_windows`); the legacy C# updater.
Not touched or started: any real release download (every download went to the fake server), SignPath, a real installer, HKLM, the maintainer's settings, library or `%APPDATA%` (the module tests use scratch folders under the OS temp folder, and no test code calls `cache_dir` or `data_dir`); no Sucrose process was started, so no process to stop; `authenticode_publisher` was run only on a file written under the temp folder and on `vcruntime140.dll` in System32.

## Known Stubs

None.

## Threat Flags

None beyond the plan's register: T-05-166 (digest, size, release, arch and signature; failure deletes), T-05-167 (publisher), T-05-168 (stall 5 s, signed size as cap, 1 GiB), T-05-169 (magic, one entry, signed cap), T-05-221 (`trusted_keys()` is `RELEASE_KEYS`; `test-keys` only in the dev-dependency, proven by the Cargo.toml awk gate) and T-05-222 (no test code reaches the real data folder) are implemented as written.

## User Setup Required

None.

## Next Phase Readiness

05-81 draws UpdateState (Downloading with done and total, Verifying, Failed with VerificationFailed or Stopped) and sends StopUpdate; 05-82 hands the verified file to the installer and adds the automatic check; 05-98 fills the release key set, after which a product build accepts a real release.

## Self-Check: PASSED
