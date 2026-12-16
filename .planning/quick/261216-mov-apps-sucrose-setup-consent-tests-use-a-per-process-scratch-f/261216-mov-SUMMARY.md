---
phase: quick-261216-mov
plan: 01
subsystem: apps/sucrose-setup tests
tags: [tests, consent, scratch-folder, linux-readonly]
status: complete
requirements-completed: []
key-files:
  modified:
    - apps/sucrose-setup/src/consent.rs
actuals:
  tokens: 3000
  tasks: 2
  commits: 1
plan_head_before: 302acefcfe1f71fd6d9b518a4129fdd40ec78d12
plan_head_after: 9fcbf1aefeaba8fc5ec2675653cc1cbbfdcbad8b
---

# Quick 261216-mov: consent tests use a per-process scratch folder

The four apps/sucrose-setup consent unit tests now build their scratch folder with `std::env::temp_dir().join("sucrose-setup-consent-{pid}-{tag}")` (removed on drop) instead of a folder below the workspace target, so they run on a read-only checkout. A fifth guard test keeps the folder there. Closes 05-98 open finding (b).

## Commit

- 9fcbf1ae test(quick-261216-mov): consent tests use a per-process scratch folder below the temp folder (apps/sucrose-setup/src/consent.rs only, LF)

## RED and GREEN

- RED (target/vlog/mov-red.log, old helper): `test consent::tests::the_scratch_folder_is_outside_the_repository_and_removed_on_drop ... FAILED`, the four old tests ok (4 passed; 1 failed).
- GREEN (target/vlog/mov-consent.log): five consent::tests tests ok (5 passed; 0 failed).

## What ran

- `cargo test -p sucrose-setup -j 4` on Windows (target/vlog/mov-setup.log): exit 0; result lines 49 + 21 + 12 + 14 passed (plus two empty binaries), 0 failed; 5 consent tests ok.
- `cargo fmt --all -- --check`: clean. `cargo clippy --workspace --all-targets -- -D warnings` (target/vlog/mov-clippy.log): exit 0. No cfg arm was added; the change has no Windows-only code.
- Cargo.toml, Cargo.lock and apps/sucrose-setup/Cargo.toml unchanged (git diff --quiet).
- Linux container proof (target/linux-check/mov.log), run: repository mounted `:ro`, volumes sucrose-linux-target/-registry/-rustup, sucrose-linux-repotarget not mounted. Log shows "mount is read-only", rustc 1.100.1, the five consent tests ok, and all sucrose-setup test binaries ok (49 + 21 + 12 + 14 passed, 0 failed). `Read-only file system` count in the log: 0 (it was 4 at HEAD in round-e.log). The container exited and was removed (--rm).
- Not run: no repeated-run loop (no COM/registry/process/FFI call added; the change is a test folder path).

## Survey of other scratch folders (apps/sucrose-setup, apps/sucrose-elevate)

| Location | What | Why it stays |
|---|---|---|
| tests/install.rs:38, tests/migrate.rs:32, tests/uninstall.rs:31 | Scratch on CARGO_TARGET_TMPDIR with the pid in the name, removed on drop | Cargo's own integration-test scratch, follows CARGO_TARGET_DIR; passed in the read-only container run |
| tests/migrate.rs:748, src/i18n.rs:204 | reads via CARGO_MANIFEST_DIR (sources, locales) | reads only, work on a read-only checkout |
| build.rs of both apps (line 85 / 66) | CARGO_MANIFEST_DIR read | build scripts, no writes below the repository by tests |
| src/main.rs:47, src/uninstall.rs:377 | production temp folder for the relaunch | production code, not a test folder |
| apps/sucrose-elevate | no test makes a scratch folder | nothing to change |

No test writing below a manifest-derived path was found that the planning-time list lacked.

## Deviations from Plan

None - plan executed as written. (The plan-commit ledger of protocol 0c was not created before the commit; plan_head_before is the HEAD at start, 302acefc.)

## Observations outside this item

- crates/sucrose-platform/src/os_windows/install.rs `tests::Scratch` builds a folder below the workspace target from the manifest folder. It is Windows-only and unchanged here.

## Names later plans rely on

No public names changed. Test-only: `consent::tests::Scratch::new(tag)` (now below the temp folder, folder name `sucrose-setup-consent-{pid}-{tag}`) and test `consent::tests::the_scratch_folder_is_outside_the_repository_and_removed_on_drop`.

## Known Stubs

None.

## Self-Check: PASSED

consent.rs present, commit 9fcbf1ae on HEAD, logs target/vlog/mov-*.log and target/linux-check/mov.log present.
