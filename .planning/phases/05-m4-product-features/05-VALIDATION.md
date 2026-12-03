---
phase: "05"
slug: "m4-product-features"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
# audit-milestone §5.5 distinguishes NOT-VALIDATED (draft) from PARTIAL (validated + nyquist_compliant: false) (#2117)
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-03"
---

# Phase 05 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust built-in test harness via cargo (unit tests next to the code, integration tests under each crate's `tests/`); GPUI `TestAppContext` through the Portal's `gpui` `test-support` dev-dependency; OS, desktop and LogonUI behavior gets a pure automated part plus a prepared maintainer step (D-02) |
| **Config file** | none — per-crate `Cargo.toml`, `rust-toolchain.toml`; fixtures under each crate's `tests/fixtures/` (real files with personal data removed) |
| **Quick run command** | `cargo test -p <touched crate>` (Round A: `-p sucrose-core -p sucrose-http -p sucrose -p sucrose-portal -p sucrose-platform`) |
| **Full suite command** | `cargo xtask ci` (fmt, clippy -D warnings, test); `cargo test --workspace --no-fail-fast` for the regression gate |
| **Estimated runtime** | ~2 min warm (Phase 4 close: 2626 tests in 70 suites) |

---

## Sampling Rate

- **After every task commit:** Run `cargo test -p <touched crate>`
- **After every plan wave:** Run `cargo xtask ci`
- **Before `/gsd-verify-work`:** Full suite must be green, and CI on `develop-rust` green (`gh run list --branch develop-rust`)
- **Each round (D-01):** the round's maintainer checkpoint (D-02) runs before the next round is planned
- **Max feedback latency:** 180 seconds

---

## Per-Task Verification Map

Filled per round from the plans' `<automated>` commands. The requirement-level map is in `05-RESEARCH.md` § Validation Architecture.

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [ ] `crates/sucrose-core/src/language.rs` + tests — UI-06
- [ ] `crates/sucrose-http` (new) with `tests/support/fake_server.rs` (std `TcpListener`, applies the real controllers' rules) — SEC-01, SVC-06, STOR-05, THEM-05
- [ ] `apps/sucrose-portal/locales/*.yml` (25 sets), `apps/sucrose/locales`, review list — UI-06
- [ ] fixtures: trimmed live `Pattern.json` and `Release` JSON (public data), an empty legacy `SucroseStore.json`, one archive per `CompatibilityType`, zip-slip and bomb archives, Userinit string vectors, Ed25519 vectors — STOR, FMT-04, SVC-03, TRAY-04
- [ ] `SETTING_ROWS` table and its test — UI-04
- [ ] `exp/LockScreen/Sucrose.LockScreenSpike` and `cargo xtask lockscreen-spike` — DESK-10
- [ ] Framework install: none (cargo test exists)

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| RTL layout of Arabic and Hebrew text with trailing punctuation and numbers | UI-06 | visual; GPUI layout is not asserted pixel by pixel | Round A checkpoint: `PrintWindow` capture of the Portal in Arabic and Hebrew |
| Tray menu mirrored in RTL | TRAY-02 | native menu, visual | Round A checkpoint eye check |
| Scheduler task registered and removed; C# task untouched | TRAY-04 | OS task scheduler state on the maintainer's machine | Round A checkpoint, Round E Sandbox trial |
| Lock screen spike S0/S1 | DESK-10 | LogonUI cannot run in CI | Spike checkpoint: S0 on the maintainer's PC, S1 in a VM first (05-CONTEXT D-16) |
| Installer, update, migration and uninstall | SVC-04, SVC-03 | needs a real C# install | Round E Windows Sandbox trials (D-08) |

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 180s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
