---
phase: quick-261205-cbx
plan: 01
subsystem: ci
tags: [ci, github-actions, cef, cache]
status: complete
requires: []
provides:
  - "CEF dist cached under cef-dist-v1 (OS, arch, xtask/engines.toml) with a one-time restore-keys fallback"
  - "Step that drops target/engines/cef/downloads before the save"
key-files:
  modified:
    - .github/workflows/rust.yml
    - docs/ARCHITECTURE.md
decisions:
  - "Toolchain-pruning step of the ci-cache-review stays a later quick task"
metrics:
  completed: 2026-12-05
actuals:
  tokens: 3000
  tasks: 2
  commits: 1
plan_head_before: 816e8d7f1b72a4a164ad7a6f7af80bbf886b3e35
plan_head_after: 64281ee9c6a0b6fe67ccf7f62158c2fa28ae6ef4
---

# Quick 261205-cbx: CEF dist cache migration Summary

The Windows CEF jobs now cache the pinned dist under `cef-dist-v1-<os>-<arch>-<hash of xtask/engines.toml>` and save it without the downloaded archive.

## What was done

- Task 1: the uncommitted key change was kept byte for byte. The CEF hunks of the reviewed patch (extracted sha256 91c7962e...) were applied with `git apply` from the checkout root (offset -15 on both hunks, as expected). The result is blob cff0c873, LF. It corrects the rust-cache pre-clean and path-list comments, widens the vN bump comment, rewrites the restore-keys comment as a one-time migration, and adds the step "Drop the CEF archive before saving" (bash, `rm -rf target/engines/cef/downloads`, the Save step's exact condition) between Fetch and Save.
- Task 2: docs/ARCHITECTURE.md line 19 now describes the key (arch, engines.toml, `cef-dist-vN`), why the archive is not saved and the save point (blob 961539ce). One commit, 64281ee9, holds exactly the two files.

## Verification

- Task 1 and Task 2 automated gates passed. actionlint ran through Docker (not skipped) and passed.
- xtask/ unchanged since 816e8d7f, so the restore-keys fallback hash still matches. Nothing pushed (`git branch -r --contains HEAD` empty).

## Deviations from Plan

None - plan executed exactly as written.

## Open check (after the maintainer pushes)

First develop-rust run: each of the three CEF jobs should restore from the old `cef-Windows-<arch>-...` key (cache-hit false), run the Drop step, and save `cef-dist-v1-Windows-<arch>-...` at about half the old size. The next run should get an exact hit and skip Drop and Save. Only then is the toolchain step due, as its own quick task.

## Known Stubs

None.

## Self-Check: PASSED

- Commit 64281ee9 is HEAD on develop-rust; both files match the planned blobs.
