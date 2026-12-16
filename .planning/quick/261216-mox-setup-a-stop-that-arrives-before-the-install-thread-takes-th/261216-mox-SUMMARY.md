---
phase: quick-261216-mox
plan: 01
status: complete
subsystem: apps/sucrose-setup
tags: [setup, update, single-instance-lock, stop-gate]
requirements-completed: []
commits: 4
plan_head_before: 1f3919632e0efc2c6fd096d7ea70574e09cca47b
plan_head_after: 1a60673f055296308a744e95baea8fe9f8cc683f
key-files:
  modified:
    - apps/sucrose-setup/src/ui/mod.rs
    - apps/sucrose-setup/src/install.rs
    - apps/sucrose-setup/tests/install.rs
    - docs/FEATURES.md
actuals:
  tasks: 2
  commits: 4
---

# Quick 261216-mox: a stop before the setup lock waits for it

In an --update setup window, a Stop Setup or close mark that comes before the install thread has decided Setup.lock no longer starts Sucrose while another setup (or the uninstaller) owns the install. This closes the open finding of 05-102 (STATE.md "Gap-round leftovers", the lock item).

## What changed

- `RunTracker` gets `launch()` and `launched()` and a `launched` field. `SetupWindow::begin_install` launches the tracker right after creating it, before the slot stores it and before the job is handed to the runner.
- `RunTracker::wait_quiet`: a stage of None is quiet only when no install was launched. A launched install with no stage is waited for: its first stage means this setup holds Setup.lock, its end (AlreadyRunning gives `UpdateEnd::OtherSetup`) means another setup owns the install and nothing is started. A timeout with no stage or at Closing is decided before the swap (WARN now carries `launched`), at a swap stage after the swap. `QUIET_WAIT` and `RunTracker` doc comments updated.
- `install.rs`: one comment at the `lock_root` call (no stage before the lock is held). No code change.
- `tests/install.rs`: `a_second_setup_on_the_same_root_ends_at_once` records the stages: none with the lock held, first stage Unpacking with it free.
- `docs/FEATURES.md`: one sentence in the Installer and uninstaller row. `docs/DECISIONS.md` unchanged.

## Commits

- 41f7206c test: a stop before the setup lock must start nothing beside another setup (red)
- bb31c1d4 fix: a stop before the setup lock waits for it
- 3cce8ab7 test: every other early end keeps the before-the-swap rule and a held lock reports no stage
- 1a60673f docs: the Installer row

## Tracer evidence

- Red (target/vlog/261216-mox-red.log, product code at HEAD): `a_stop_before_the_lock_starts_nothing_beside_another_setup ... FAILED`, assertion "another setup owns the install, nothing is started", left 1, right 0.
- Green (target/vlog/261216-mox-green.log): `... ok`.

## Deviations from Plan

**1. [Rule 3 - Blocking] GPUI test scheduler rejects the install thread's wake-up.** With a real install thread the first green run panicked in the test scheduler ("Detected activity on thread ... Your test is not deterministic"): the thread's final `try_send` woke the window's listener task from another thread. The tracer test therefore drops the window's listener task (`setup.run = None`, then `run_until_parked`) right after it takes the tracker, as a closing window does, so the send wakes nothing. This went into the fix commit; the red run was unaffected (it fails earlier, at the started assertion). The plan's fallback (a spawn_install test) was not needed.

## Verification

Ran (Windows toolchain, from the repository root, logs in target/vlog/):
- `cargo fmt --all --check`: clean.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (261216-mox-clippy.log).
- `cargo test -p sucrose-setup -j 4 --no-fail-fast`: exit 0; 53 lib, 21, 12 and 14 integration tests passed, 0 failed (261216-mox-test.log). The four new tests and the five 05-102 / install guards show `... ok`.
- Loop: the three new test filters (four tests) 20 rounds in a row, 20 ok, 0 failed (261216-mox-loop.log).

Only read: the real RealHost lock timing with the real package (package verification before the lock); two real setups were not run (the batch forbids a real install). No installer, sucrose.exe or sucrose-setup.exe was started; nothing pushed. Not run: Linux and macOS clippy and tests, i686 and ARM64 (CI after the maintainer pushes; the change adds no cfg).

## Names later plans rely on

- `RunTracker::launch(&self)`, `RunTracker::launched(&self) -> bool`.
- Test-only: `FakeHost::before_lock: Duration`.

## Out of scope findings

None.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

Commits 41f7206c, bb31c1d4, 3cce8ab7, 1a60673f exist on develop-rust; DECISIONS.md unchanged; BATCH.json not touched by this plan.
