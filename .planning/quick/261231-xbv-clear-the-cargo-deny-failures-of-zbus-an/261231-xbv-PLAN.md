---
phase: quick-261231-xbv
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - Cargo.lock
autonomous: true
requirements: [FND-01]  # marked Complete in Phase 1 (CI green incl. cargo-deny); this clears the advisories that turned the deny job red, the status does not change

must_haves:
  truths:
    - "Cargo.lock holds zbus 5.19.3 and 6.12.0 and zvariant 5.15.3 and no older zbus 5/6 or zvariant 5; every other changed entry belongs to what these releases need"
    - "cargo deny --all-features check with cargo-deny 0.22.2 (the version of the CI job) exits 0: advisories ok, bans ok, licenses ok, sources ok"
    - "deny.toml and Cargo.toml are byte-identical to HEAD: no ignore entry, and no floor, because no crate of the workspace names zbus (it comes with gpui-kit)"
    - "On Linux cargo clippy --workspace --all-targets --locked -- -D warnings and cargo test --workspace pass, apart from the five sucrose-portal tests that already fail in this container at HEAD"
    - "One commit holds exactly Cargo.lock; it is pushed only after CI run 53057872477 has ended, because a push cancels that run"
---

<objective>
Clear the deny job of CI run 53057872477: RUSTSEC-2026-0724 and RUSTSEC-2026-0740 (zbus 5.19.0 and 6.5.0) and
RUSTSEC-2026-0741 (zvariant 5.15.1), published from 2026-12-26 on. Windows and macOS are checked by CI after the push.
</objective>

<tasks>
<task type="auto">
  <name>Task 1: move the locked zbus and zvariant to the patched releases</name>
  <files>Cargo.lock</files>
  <action>cargo update -p zbus@5.19.0 --precise 5.19.3 and -p zbus@6.5.0 --precise 6.12.0. Take back any lock line that is
  not theirs. Newest and not the oldest patched releases: 5.19.3 and 6.12.0 also fix the deadlock of GHSA-jpqc-cvpm-8cx4, and
  6.11.1 a regression with the IBus daemon.</action>
  <verify><automated>cargo metadata --locked --format-version 1 > /dev/null && cargo deny --all-features check</automated></verify>
  <done>deny reports four times ok</done>
</task>
<task type="auto">
  <name>Task 2: build, lint and test on Linux, commit</name>
  <files>Cargo.lock</files>
  <action>fmt, clippy, the workspace tests; compare the failing tests with those at HEAD; commit Cargo.lock alone.</action>
  <verify><automated>cargo fmt --all --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked --no-fail-fast</automated></verify>
  <done>no failure that HEAD does not have</done>
</task>
</tasks>
