---
phase: quick-261205-di3
plan: 01
subsystem: ci
tags: [ci, rust-cache, rustup, github-actions]
requires: []
provides:
  - "Keep only the pinned toolchain step before Swatinem/rust-cache on all six check legs"
affects: [.github/workflows/rust.yml, docs/ARCHITECTURE.md, .planning/STATE.md]
key-files:
  modified:
    - .github/workflows/rust.yml
    - docs/ARCHITECTURE.md
    - .planning/STATE.md
decisions:
  - "Pin read from rust-toolchain.toml; rustup older than 1.28 installs in rustup show, newer uses a bare toolchain install"
metrics:
  tasks: 2
  commits: 1
  duration: 5min
status: complete
completed: 2026-12-05
actuals:
  tokens: 9000
  tasks: 2
  commits: 1
---

# Quick 261205-di3: keep only the pinned Rust toolchain before rust-cache

Added a "Keep only the pinned toolchain" bash step to jobs.check of rust.yml (between the second "Install rustup if missing" and Swatinem/rust-cache@v2, no if:, so all six legs run it), so the rust-cache key depends only on the toolchain rust-toolchain.toml pins and not on the runner image's own stable Rust.

## What the step does
Reads the channel from rust-toolchain.toml, reads and validates the rustup version, installs the pin (bare `rustup toolchain install --no-self-update` on rustup 1.28+, `rustup show` before), stops with an error before removing anything unless the active toolchain is the pin, uninstalls every other toolchain, sets the pin as default, fails if anything else remains, and prints the list. CR is stripped from the toml line and every rustup output parsed.

## Commit
- e6e643e6: ci(quick-261205-di3): keep only the pinned Rust toolchain before rust-cache (rust.yml blob 10153a1d, docs/ARCHITECTURE.md blob 7f77a387; not pushed)
- plan_head_before: bce65620 (ledger base); commits measured: 1

## Verification (all passed)
- Extracted harness hashes matched the plan; rust.yml blob and LF guard OK.
- check.py (step place and shape): ok.
- sim.sh against a fake rustup: ALL PASS (7 cases).
- actionlint (with shellcheck) exit 0; shellcheck on step.sh exit 0.
- real.sh in rust:latest offline: REAL PASS (only the pin left, active and default).
- Scratch files in the gitignored target/quick-261205-di3/ (step block, harness, per-case logs, STATE.before.md).

## docs / STATE.md
- docs/ARCHITECTURE.md line 19: added the phrase after the "which a failed run still saves ..." clause (not directly after "(Swatinem/rust-cache)") so "which" keeps referring to the cache; it names the step. Last byte unchanged (no final newline).
- .planning/STATE.md: only the ci-cache-review todo part (2) edited (one-line diff vs snapshot); left uncommitted for the orchestrator. The mirror open item was not touched.

## Deviations from Plan
None - plan executed exactly as written.

## Open check (after the maintainer pushes)
On each of the six legs of the first develop-rust run: the step logs "rustup <version>, pinned channel 1.99.0", the image's stable is uninstalled and the final list has only 1.99.0-<host>; rust-cache "Rust Versions:" shows one 1.99.0 line; one cold build saves a new key; a later run hits it exactly; "Add the cargo target" and the macOS x86_64-apple-darwin steps pass. The six old c4032292 Rust caches are then dead; the maintainer is asked before deleting them.

## Known Stubs
None.

## Self-Check: PASSED
- e6e643e6 exists on develop-rust, holds exactly the two files, not an ancestor of origin/develop-rust.
