---
phase: quick-261208-jwm
plan: 01
subsystem: dependencies
tags: [cargo-deny, advisories, serde_json, pin-project-lite]
status: complete
requirements: [FND-01]
key-files:
  modified: [Cargo.toml, Cargo.lock]
decisions:
  - "serde_json floor raised to 1.0.157 in [workspace.dependencies]; no ignore entry, deny.toml unchanged"
metrics:
  completed: 2026-12-08
actuals:
  tokens: 1200
  tasks: 2
  commits: 1
plan_head_before: dd0e75f98be05191442d14876670d1d6c4f7e75a
plan_head_after: 42444b6ac3cb250593386959cbb0a59d7d4b1bbe
---

# Quick 261208-jwm: Clear the cargo deny failures Summary

serde_json 1.0.154 to 1.0.157 and pin-project-lite 0.2.18 to 0.2.19 in Cargo.lock, with the serde_json workspace floor raised to 1.0.157; cargo-deny 0.22.2 (the CI version) now reports advisories ok, bans ok, licenses ok, sources ok.

## Commit

- 42444b6a fix(deps): serde_json 1.0.157 and pin-project-lite 0.2.19 clear cargo deny (Cargo.toml, Cargo.lock only). Not pushed.

## Baseline (live, deny-before.log)

`advisories FAILED, bans ok, licenses ok, sources ok`, exit 1:
- RUSTSEC-2026-0649 (serde_json 1.0.154, RawValue from Map skips validation)
- RUSTSEC-2026-0650 (serde_json 1.0.154, stack overflow parsing Value from untrusted input)
- RUSTSEC-2026-0659 (serde_json 1.0.154, bool map key error message). This one is newer than CI run 47933974493.
- warning[yanked]: pin-project-lite 0.2.18
- two license-not-encountered warnings (deny.toml lines 22 and 28), out of scope.

## After (deny-after.log)

`advisories ok, bans ok, licenses ok, sources ok`, deny-exit=0; zero error[ markers, zero yanked warnings; only the two license-not-encountered warnings remain.

## Lock diff

4 added / 4 removed lines, version and checksum lines only:
- serde_json 1.0.157, checksum debc07d7854b58dfc9e9b75c1ed833dbc8fa7e5a1458fc0c7e33d217567eb9cc
- pin-project-lite 0.2.19, checksum f120c8d5021b34abd2f2ffd7ee96687cbcd6c54a3e68d86b6169f4a5cd480ffe
- Cargo.toml: serde_json requirement 1.0.157 with preserve_order kept, plus a comment naming the three advisories. `cargo metadata --locked` passes. deny.toml unchanged; no ignore entry.

## Verification

- Windows: cargo build --workspace ok; cargo fmt --all --check ok; cargo clippy --workspace --all-targets -- -D warnings ok (clippy-exit=0); cargo test --workspace --no-fail-fast exit 0: 83 result lines ok, 0 FAILED, 3326 passed, 0 failed, 136 ignored.
- Linux container (rust:latest, rustc 1.100.1): cargo clippy --workspace --all-targets --locked -- -D warnings exit 0. It printed one pre-existing cargo::unused_dependencies warning (tracing in sucrose-platform manifest), unrelated to this change.
- Logs: target/quick-261208-jwm/ (deny-before, deny-after, build, clippy, test, linux-clippy), gitignored.

## Deviations from Plan

**1. [Rule 1 - Bug] Stray lock line reverted.** `cargo update -p ... --precise` also rewrote bindgen 0.73.2's dependency entry from "syn 3.0.10" to "syn 2.0.119" (both satisfy bindgen's req >=2, <4), which made the lock diff 5/5. I restored the HEAD line so the diff holds only the two planned packages; `cargo metadata --locked` accepts it. A later cargo update may re-pick syn 2.0.119 for bindgen; harmless.

## Not run locally

macOS (gpui-pre-macos and gpui-fast-macos depend on pin-project-lite), Windows i686 and ARM64 CI legs, Linux tests. CI checks these after the maintainer pushes.

## Known Stubs

None.

## Self-Check: PASSED

Commit 42444b6a is HEAD; Cargo.toml and Cargo.lock are the only files in it; working tree clean; git diff HEAD on deny.toml is empty.
