---
phase: quick-261231-xbv
plan: 01
subsystem: dependencies
tags: [cargo-deny, advisories, zbus, zvariant]
status: complete
requirements: [FND-01]
key-files:
  modified: [Cargo.lock]
decisions:
  - "the newest patched releases, not the oldest: zbus 5.19.3 and 6.12.0 also fix the deadlock of GHSA-jpqc-cvpm-8cx4; no ignore entry, deny.toml unchanged"
metrics:
  completed: 2027-01-01
actuals:
  tasks: 2
  commits: 1
plan_head_before: 37ad5cf566205cd861fe711e4605ee9378f0f3e1
plan_head_after: ee27a525
---

# Quick 261231-xbv: Clear the cargo deny failures of zbus and zvariant Summary

zbus 5.19.0 to 5.19.3 and 6.5.0 to 6.12.0 and zvariant 5.15.1 to 5.15.3 in Cargo.lock; cargo-deny 0.22.2 (the CI version) again reports advisories ok, bans ok, licenses ok, sources ok.

## Commit

- ee27a525 fix(deps): zbus 5.19.3 and 6.12.0 and zvariant 5.15.3 clear cargo deny (Cargo.lock only). Pushed after CI run 53057872477 has ended, because a push cancels that run.

## Baseline (deny job of run 53057872477, 37ad5cf5)

- RUSTSEC-2026-0724 and RUSTSEC-2026-0740 (zbus 5.19.0 and 6.5.0): one message on D-Bus cuts a program off or uses up its memory; local, no confidentiality impact
- RUSTSEC-2026-0741 (zvariant 5.15.1)
- The crates reach Sucrose through gpui-kit only (gpui-pre-linux: accesskit_unix, ashpd, oo7, notify-rust). Run 52053885639 of 2026-12-27 was still green with the same lock file.

## Lock diff

- Updated: zbus, zbus_macros, zbus_utils 6.3.0, zvariant, zvariant_utils 4.2.2, zruntime 0.3.1. New: zocket 0.3.0 (of the zbus maintainer; takes the place of rustix and socket2 there), windows-sys 0.101.0 and windows-link 0.101.0 for its Windows part.
- The releases are of 2026-12-31. Looked at before they were taken: one owner (zeenix) and GitHub trusted publishing for all of them; change logs read; zocket has no build script.

## Verification (Linux cloud container, rustc 1.100.1)

- cargo metadata --locked, cargo fmt --all --check, cargo clippy --workspace --all-targets --locked -- -D warnings: exit 0
- cargo deny --all-features check: exit 0. Warnings left: two license-not-encountered, and serde, serde_core and serde_derive 1.0.229 are yanked (also before this change; not touched here)
- cargo test --workspace --locked --no-fail-fast: 4826 passed, 5 failed, 97 ignored, the same as at 37ad5cf5. The five are `dialogs::create::tests` of sucrose-portal and fail only where neither USERNAME nor USER is set (the Author field of Create starts empty then, `prefill_name`); with USER set all 29 tests of that module pass.
- Logs: target/quick-261231-xbv/, gitignored

## Deviations from Plan

**1. [Rule 1 - Bug] Two stray lock lines reverted.** `cargo update --precise` also moved bindgen 0.73.2 from syn 3.0.10 to 2.0.119 and winapi-util 0.1.11 from windows-sys 0.61.2 to 0.48.0. Both lines are those of HEAD again, as in quick 261208-jwm.

**2.** Planned and executed by the orchestrator itself, without planner and executor agents: one file, two commands.

## Not run locally

Windows and macOS: the next CI run.
