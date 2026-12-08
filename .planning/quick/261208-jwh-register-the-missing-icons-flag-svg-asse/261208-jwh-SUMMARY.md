---
phase: quick-261208-jwh
plan: 01
subsystem: portal-assets
tags: [portal, icons, assets, tests]
requires: []
provides:
  - "icons/flag.svg embedded in the Portal (Flag in PageIcons)"
  - "test every_icon_the_portal_names_is_embedded"
affects: [apps/sucrose-portal, docs/FEATURES.md, docs/GPUI.md]
tech-stack:
  added: []
  patterns: ["source-scan unit test over IconName:: names"]
key-files:
  modified:
    - apps/sucrose-portal/src/assets.rs
    - apps/sucrose-portal/src/theme.rs
    - docs/FEATURES.md
    - docs/GPUI.md
key-decisions:
  - "Reuse the existing theme.rs rust_files walker (visibility only) instead of a new test-support module"
status: complete
commits: 2
plan_head_before: a48e508ad2df912e75afbcbeabe12a031bcac46b
plan_head_after: d6fbc26bfe67629bcf1eeebb40b8d6bf93ba196a
actuals:
  tasks: 2
  commits: 2
completed: 2026-12-08
---

# Quick 261208-jwh: Register the missing icons/flag.svg asset

One-liner: `Flag` is registered in the Portal's `PageIcons`, so the Report Theme menu item's icon loads, and a source-scan test fails whenever any `IconName` the Portal names has no embedded asset.

## What was done

- Task 1 (c1a18606): RED, then GREEN. The new test `every_icon_the_portal_names_is_embedded` (assets.rs) scans all Portal sources for `IconName::<Name>`, maps each through `IconName::ALL` to its path and loads it through `PortalAssets`. `theme.rs` got visibility-only changes (`pub(crate) mod tests`, `pub(crate) fn rust_files`). `Flag` added to `PageIcons` between `Fish` and `FlaskConical`. No SVG copied, no manifest change.
- Task 2 (d6fbc26b): docs/FEATURES.md row "Report a theme (Soferity API)" marked fixed (what was not checked: no running Portal); docs/GPUI.md assets bullet names the test.

## RED / GREEN

- RED (target/quick-261208-jwh/red.txt): failed with exactly one entry, `store/card.rs:119: IconName::Flag -> icons/flag.svg has no embedded asset (add Flag to PageIcons)`.
- GREEN: the test passes; the full `cargo test -p sucrose-portal` passes (688 passed, target/quick-261208-jwh/portal-tests.txt).

## Gates

- cargo fmt --all -- --check: pass
- cargo clippy -p sucrose-portal --all-targets -- -D warnings: pass
- Cargo.toml, Cargo.lock, apps/sucrose-portal/Cargo.toml unchanged against base.txt: pass
- LF line endings confirmed in the index and working copy for all four files

## Deviations from Plan

None - plan executed exactly as written.

## Known Stubs

None.

## Not checked

No GUI run (desktop safety); the visual check of the menu item's icon is left to the orchestrator. Nothing pushed. STATE.md, REQUIREMENTS.md and ROADMAP.md untouched.

## Self-Check: PASSED

Files and commits c1a18606, d6fbc26b exist on develop-rust.
