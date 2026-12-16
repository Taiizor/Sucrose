---
phase: quick-261216-mow
plan: 01
subsystem: service-logging
tags: [tracing, notices, ui-spec]
status: complete
requirements-completed: []
key-files:
  modified:
    - apps/sucrose/src/notices.rs
    - .planning/phases/05-m4-product-features/05-UI-SPEC.md
metrics:
  completed: 2026-12-16
actuals:
  tasks: 2
  commits: 2
plan_head_before: 619ea87084d78374fd882eb2b2ab620ef817d9db
plan_head_after: 9c907c2bc75cd28ddd717570b845d367f57bbc4e
---

# Quick 261216-mow: notice dismissed log line names the kind once

The service's dismissed-notice line is now `notice dismissed kind=Service` (kind only as the structured field), pinned by a test that uses the log file's own formatter; 05-UI-SPEC's Notice banners bullet states the shipped tooltip rule.

## Commits
- 73263813 fix(quick-261216-mow): log the dismissed notice's kind once (apps/sucrose/src/notices.rs)
- 9c907c2b docs(quick-261216-mow): 05-UI-SPEC states the shipped tooltip rule for the notice line

## What changed
- `Notices::dismiss`: `tracing::info!(kind = ?kind, "notice dismissed");` (was a message that repeated `kind={kind:?}`).
- New test `notices::tests::dismissing_a_notice_logs_its_kind_once` (private `Sink` writer + `tracing_subscriber::fmt()`, no time/target/level, with `rebuild_interest_cache`): dismiss Service, Renderer, Service gives true, true, false; exactly two "notice dismissed" lines, each with "kind=" once.
- RED (target/vlog/261216-mow-red.log): failed with `notice dismissed kind=Service kind=Service`. GREEN (261216-mow-green.log): passed after the change.
- 05-UI-SPEC line 615: last sentence of the Notice banners bullet replaced (one line changed, 1 added / 1 deleted); no longer says the notice line is dropped.

## Checks run
- `cargo fmt --all -- --check`: clean.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (261216-mow-clippy.log).
- `cargo test -p sucrose -j 4 --no-fail-fast`: all result lines ok, 1197 passed in the main unit binary, 0 failed (261216-mow-test.log).
- `notices::` tests looped 10 times: 7 passed each time, no failure.
- Grep gates of both tasks hold; Cargo.toml, Cargo.lock and apps/sucrose/Cargo.toml unchanged against the base commit. Only read, not run: Linux/macOS clippy (the test has no cfg and no Windows-only item).
- No app was started; no desktop, registry, network or user data was touched.

## Deviations from Plan
None - plan executed as written.

## Out-of-scope finding
The renderer notice line at notices.rs ~171 (`renderer notice monitor={monitor}` with the fields slot and monitor) repeats the monitor the same way. It was left unchanged on purpose: its check text `renderer notice monitor=` (05-62, 05-75) would stop matching.

## Names later plans rely on
No renamed or new public names. New test: `notices::tests::dismissing_a_notice_logs_its_kind_once`.

## Self-Check: PASSED
Both commits are ancestors of HEAD; both files exist; the SUMMARY and PLAN are left uncommitted for the coordinator.
