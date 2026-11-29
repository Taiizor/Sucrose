---
phase: quick-261129-6zn
plan: 01
subsystem: service
tags: [logging, service, renderer-exit]
status: complete
requires: []
provides:
  - "neutral log message for the exit of a renderer the service closed on purpose"
affects: [apps/sucrose/src/service.rs]
key-files:
  modified:
    - apps/sucrose/src/service.rs
decisions: []
requirements: [DESK-03]
metrics:
  duration: 3m
  completed: 2026-11-29
actuals:
  tokens: 400
  tasks: 1
  commits: 1
plan_head_before: a1f63b09
plan_head_after: fa01f6132888d789b22b86e1affc4d19c8f8d9aa
---

# Quick 261129-6zn: Neutral service log message for a service-closed renderer

The exit log for a renderer the service closed on purpose now reads "a renderer the service closed has ended" (info level, slot field kept), and the comment above it names all three causes (fullscreen rule, restart transition, library move) instead of only the fullscreen rule.

## What changed

- apps/sucrose/src/service.rs: the `rule_closed.note_exit` branch got one new message string and a corrected two-to-three line comment. No statement was changed, so the slot is still marked stopped, shell bookkeeping is forgotten, `respawn_closed` is still called and the exit stays out of the restart budget.
- Commit: fa01f613.

## Verification

- Old message and old comment opening: 0 occurrences; new message: 1 occurrence.
- apps/sucrose/src/service.rs stays LF (`git ls-files --eol`: i/lf w/lf), no carriage returns.
- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test -p sucrose` (568 passed, 0 failed, 21 ignored across its three test binaries; rechecked by the orchestrator) all passed.
- No Sucrose app was started; a constant log string needs no desktop run.

## Deviations from Plan

None - plan executed exactly as written. The comment runs to three lines instead of two so it stays within the line width.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: apps/sucrose/src/service.rs
- FOUND: commit fa01f613
