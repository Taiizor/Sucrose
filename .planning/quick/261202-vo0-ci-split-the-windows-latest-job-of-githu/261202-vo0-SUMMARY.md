---
phase: quick-261202-vo0
plan: 01
subsystem: ci
tags: [github-actions, ci, cache, cef, i686]
requires: []
provides:
  - six-job check matrix with a separate Windows i686 job
  - split CEF restore/save and a Rust cache save gate
affects: [.github/workflows/rust.yml, docs/ARCHITECTURE.md]
key-files:
  modified:
    - .github/workflows/rust.yml
    - docs/ARCHITECTURE.md
decisions:
  - "Windows x86 stays built and tested on the x64 runner (D-027, FND-02), now in its own parallel job"
metrics:
  duration: ~3 min
  completed: 2026-12-02
status: complete
requirements: [FND-02]
estimate:
  tokens: 50000
actuals:
  tokens: 6000
  tasks: 2
  commits: 1
plan_head_before: 77a1797d9d1bcb0240e91eec307e6fffeba131ab
plan_head_after: 5906b4f4c41fbd3469166ec0d860cc6c162421c9
---

# Quick 261202-vo0: Split the windows-latest check job and keep the CI caches warm

The check job of `.github/workflows/rust.yml` is now a six-entry include matrix (`check (windows-latest, x86_64)`, `check (windows-latest, i686)`, `check (windows-11-arm, aarch64)`, `check (ubuntu-latest, x86_64)`, `check (ubuntu-24.04-arm, aarch64)`, `check (macos-latest, aarch64)`). The two windows-latest jobs run in parallel. Commit: 5906b4f4.

## What changed

- i686 job: adds `i686-pc-windows-msvc` after the rust-cache step and runs clippy, the test build and the tests with `--target`. It has no CMake/Ninja check and no CEF restore, fetch or save (CEF is not built for x86, D-036). It has its own Rust cache key (`key: matrix.target`); native jobs keep their existing keys.
- CEF (x86_64 and aarch64 Windows only, `matrix.cef`): `actions/cache/restore@v6` below rust-cache, fetch only when the restore was not an exact hit, `actions/cache/save@v6` right after a successful fetch. Same two-line path (`target/engines/cef`, `!target/engines/cef/downloads`), key `cef-OS-ARCH-hash(engines.toml, fetch_engines.rs)`. The old `actions/cache@v4` step is gone.
- Clippy runs with `--keep-going`; the test build runs after a clippy failure but not after a failed setup step; a gate step sets `CACHE_ON_FAILURE=true` only after the test build succeeded, so rust-cache's post step saves a complete cache even when the tests fail; tests and the macOS x86_64 check run after a clippy failure.
- `docs/ARCHITECTURE.md` CI bullet rewritten. `docs/DECISIONS.md`, `docs/FEATURES.md` and `.planning/REQUIREMENTS.md` are untouched.

## Verification

- Structure check (Task 1 verify) printed `rust.yml structure ok: 6 jobs, 16 steps`; actionlint (rhysd/actionlint:latest in Docker) exit 0; no `matrix.os == 'windows-latest'` gates left, no `actions/cache@v4`, one `CACHE_ON_FAILURE=true`, no CR in either file.
- Action versions checked before use: `actions/cache` v6.1.0 is the latest release, `restore/action.yml` and `save/action.yml` exist at v6; Swatinem/rust-cache@v2 has the `cache-on-failure` input (left unset on purpose, the gate step handles it).
- Nothing was pushed and no CI was triggered. **The real proof is the first CI run after the maintainer pushes.**

## What the first CI run should show

- Six `check` jobs with the new names.
- `check (windows-latest, i686)` red in `sucrose-platform` (`SetWindowLongPtrW` at os_windows/app.rs:777 and surface.rs:715 on 32-bit), with `--keep-going` listing every crate's errors; expected until a separate fix. Since the test build does not succeed, no Rust cache is saved for it.
- `check (windows-latest, x86_64)` and `check (windows-11-arm, aarch64)`: CEF cache miss once, fetch, and `Save the pinned CEF` writing `cef-Windows-X64-...` and `cef-Windows-ARM64-...`; the Rust cache saved by the post step even if the tests fail.
- `check (macos-latest, aarch64)` possibly red on the flaky `signals::tests::the_network_source_is_read_every_tick`, but it still runs the x86_64-apple-darwin check only if the test build succeeded (the gate is the test build, not the tests).
- On the run after that: exact CEF cache hits with the fetch and save steps skipped.

Follow-ups for the maintainer: `gh run view` on the new run, and `gh cache list` to see entries and sizes against the 10 GB budget.

## Notes

- No branch protection or ruleset requires the old `check (...)` names (checked at planning time: protection 404, rulesets empty).
- Caches considered and not added: the rustup toolchain (restoring ~/.rustup is no faster than rustup's CDN and adds six large entries), Linux apt packages (Linux jobs take about 4 min), fmt and deny (no build).

## Deviations from Plan

None - plan executed exactly as written. (Both v6 cache actions exist, so no version substitution was needed.)

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

- .github/workflows/rust.yml and docs/ARCHITECTURE.md exist, both LF; commit 5906b4f4 is HEAD on develop-rust and holds exactly those two files.
