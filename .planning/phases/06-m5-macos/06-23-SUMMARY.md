---
phase: 06-m5-macos
plan: 23
subsystem: platform
tags: [macos, smappservice, launchagent, login-item, setsid, autostart, objc2, startup]

requires:
  - phase: 06-09
    provides: "06-PROBE b_login_adhoc, b_login_selfsigned, b_login_arguments, b_login_child_survives"
  - phase: 06-21
    provides: "the Startup note for a login item that was turned off"
  - phase: 06-22
    provides: "Sucrose.app with the bundled LaunchAgent, BUNDLED_AGENT_FILE and LOGIN_FLAG"
provides:
  - "Normal startup on macOS: the login item inside Sucrose.app (SMAppService), else ~/Library/LaunchAgents/dev.sucrose.Sucrose.plist, never both"
  - "sucrose --login: starts Sucrose in a session of its own when none runs, and ends"
  - "the repair of the start entry at the service start"
  - "D-079"
affects: [06-24, 06-25, 06-29, Round E uninstall and installer, real-Mac session]

actuals:
  tokens: 33700
  tasks: 2
  commits: 2

commits: 2
plan_head_before: 2b746a2e125c978bb336ef3ae313b2ad8244f847
plan_head_after: 9155971d29a9e15209ff0b2ca66807d6b9a80423

tech-stack:
  added: [objc2-service-management 0.3.2]
  patterns:
    - "The decisions of a macOS-only OS feature live in a pure module (login_mac.rs) built into the tests of every OS"
    - "A login item never starts the service itself: a short helper (--login) starts it in a session of its own"

key-files:
  created:
    - crates/sucrose-platform/src/login_mac.rs
    - crates/sucrose-platform/src/os_macos/login_item.rs
  modified:
    - crates/sucrose-platform/src/autostart.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/tests/autostart.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/startup.rs
    - apps/sucrose/src/service.rs
    - Cargo.toml
    - Cargo.lock
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md
    - docs/FEATURES.md

key-decisions:
  - "D-079: the item inside the app, else a LaunchAgent file; the status after registering decides, not the call's error"
  - "An item that waits for approval is kept (OFF_ENTRY_STAYS, macOS only); Windows keeps its read-back rule"
  - "The fallback file names Aqua, Interactive and AbandonProcessGroup as the bundled agent does"
  - "The service drops a connection that closes without a message at debug level, so a login start leaves no warning"

requirements-completed: []

coverage:
  - id: D1
    description: "The decisions of the login item: status to state, which entry is kept, the repair, the refused places, the fallback file's text"
    requirement: "MAC-04"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-platform (login_mac::tests, the seven tests the plan names)"
        status: pass
    human_judgment: false
  - id: D2
    description: "An item that waits for approval is kept and reported as turned off; a Windows entry turned off is still taken back; the repair runs before the read"
    requirement: "MAC-04"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose startup (an_entry_that_waits_for_approval_is_kept_on_macos, an_entry_turned_off_by_windows_is_still_taken_back, the_repair_runs_before_the_state_is_read)"
        status: pass
    human_judgment: false
  - id: D3
    description: "--login is an argument on macOS only; with a running service it starts nothing, and its probe connection logs no warning"
    requirement: "MAC-04"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose (login_is_an_argument_on_macos_only, a_login_start_with_a_running_service_ends_quietly, a_login_probe_that_says_nothing_is_not_a_warning)"
        status: pass
    human_judgment: false
  - id: D4
    description: "On a Mac, turning Normal startup on registers one entry (SMAppService or the file), reads it back and turning it off removes it"
    requirement: "MAC-04"
    verification: []
    human_judgment: true
    rationale: "Type-checked and linted for both Apple targets only. The registration runs in a bundle on a hosted runner (06-25)."
  - id: D5
    description: "Sucrose starts at the next login, and the Sucrose that --login started outlives the launchd job"
    requirement: "MAC-04"
    verification: []
    human_judgment: true
    rationale: "A real login and a real System Settings switch need a Mac."

duration: 22min
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 23: start at login on macOS Summary

**Normal startup on macOS registers the login item inside Sucrose.app and falls back to a LaunchAgent file in the user's folder, and `sucrose --login` starts Sucrose only when none runs; none of the macOS calls has run on a Mac yet.**

## Performance

- **Duration:** about 22 min
- **Started:** 2026-12-23T12:49Z
- **Completed:** 2026-12-23T13:11Z
- **Tasks:** 2 of 2
- **Files:** 16 changed (2 new)

## Accomplishments

- `os_macos/login_item.rs`: `SMAppService.agentServiceWithPlistName` (register, unregister, status), `statusForLegacyURL` for the file, and the repair at the service start; the decisions are in `login_mac.rs`.
- `sucrose --login` and a macOS `spawn_detached` with `setsid`; the renderers still start through `RendererJob`, in the service's session.
- D-079, ARCHITECTURE.md and the FEATURES startup row.

## Task Commits

1. **Task 1 (tracer): one start entry, read back** - `291abb0d` (feat)
2. **Task 2: the login start, the repair, the decision** - `9155971d` (feat)

Tracer feedback gate: the Task 1 `<verify>` command was run again after its commit and exited 0 before Task 2 started.

## Verification

Run on Windows (through WSL):

- Both `<automated>` commands of the plan, as written: exit 0 (workspace clippy and the Linux container lint of `sucrose-platform`, natively and for both Apple targets; the Linux autostart tests, 18 passed).
- `cargo test -p sucrose -p sucrose-platform -p sucrose-ipc --no-fail-fast` after the last commit: no failure.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` clean.
- `Cargo.lock`: 977 packages. The only new one is `objc2-service-management`; the existing `objc2-security` entry gained two dependency lines (`bitflags`, `objc2`), with no version change, and `cargo tree` does not build it for the Apple target.
- **Not run:** `cargo deny check` (`cargo-deny` is not installed here; CI runs it; the new crate's licence, Zlib OR Apache-2.0 OR MIT, is one `deny.toml` allows through MIT and Apache-2.0, and it comes from crates.io). `cargo test --workspace` as one command (the orchestrator's gate).
- RAM and CPU were not measured: nothing that runs on Windows changed beyond a log level and a trait method.

The `sucrose` crate was not compiled for macOS; it has no `#[cfg]` in the new code, so Windows type-checked all of it.

## Decisions Made

See `key-decisions`. The decision number taken is **D-079**. The precondition held: every hosted image answered `b_login_arguments=yes`, so the plists carry `--login` and no `getppid()` check was needed.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] The login start would have left a warning in the service's log**
- **Found during:** Task 2
- **Issue:** the service logged `dropping a connection whose first message is not valid` as a warning for a connection that only closes, which is what the login start does.
- **Fix:** `service::first_message` logs a closed connection at debug level, with a test on a real listener; the login start holds its connection for 200 ms, so the service takes it while the other end is there.
- **Files:** `apps/sucrose/src/service.rs`, `apps/sucrose/src/main.rs`
- **Commit:** `9155971d`

**2. [Rule 2 - Missing critical functionality] The fallback file got the keys of the bundled agent**
- **Found during:** Task 1
- **Issue:** without `ProcessType Interactive` launchd treats the job and what it starts as background work, and without `AbandonProcessGroup` it ends what the job leaves.
- **Fix:** `launch_agent_plist` writes `AbandonProcessGroup`, `LimitLoadToSessionType Aqua` and `ProcessType Interactive`.
- **Commit:** `291abb0d`

**3. [CLAUDE.md "Keeping the docs true"] ARCHITECTURE.md and FEATURES.md** (not in `files_modified`): the autostart row, the Sucrose.app section, the Processes bullet and the Startup row. **Commits:** `291abb0d`, `9155971d`.

Also beyond the plan's list: a runner test of the detached session (`a_detached_child_has_a_session_of_its_own` in `os_macos.rs`) and `ItemStatus::of_code`.

**Total deviations:** 3 (2 missing functionality, 1 docs rule). No scope creep.

## Names later plans rely on

- `sucrose_platform::repair_autostart(exe, normal_stored)`; `autostart::OFF_ENTRY_STAYS`; `autostart::launch_agent_plist(label, exe, args)` (new `args`).
- `login_mac`: `ItemStatus` (`of_code`), `entry_of`, `Keep`, `plan_enable`, `Repair`, `plan_repair`, `place_refusal`. `os_macos/login_item.rs`.
- `StartupOs::{off_entry_stays, repair}`, `startup::read_entry`; `Mode::Login`, `parse_mode_on`, `login_with`, `login_start`; `service::first_message`; the argument `--login`.
- Test `os_macos::tests::a_detached_child_has_a_session_of_its_own` (macOS only).
- Log lines of the service: `start at login: the login item inside the app is kept` and `start at login: the LaunchAgent file in the user's folder is kept` (both with `status`), `macOS answered the registration of the login item with an error` (with `code`, `domain`), `start at login: the file beside the login item inside the app was removed`, `start at login: the file named another place and was written again`.
- Log lines of the login start (in the Service log): `Sucrose already runs, the login start ends`, `Sucrose was started, the login start ends`.

## Known Stubs

None.

## Issues Encountered

- The first run of Task 1's verify command failed before any build with a WSL interop error (`UtilAcceptVsock ... accept4 failed 110`); the same command passed on the next run.

## User Setup Required

None.

## Next

- **For 06-25 (runner test):** launchd starts `--login` without the environment of the service that registered the item. A service on a scratch `SUCROSE_DATA_DIR` that turns Normal startup on therefore gets a second Sucrose on the runner's default data folder, which may open a Portal. A test has to expect that and end it.
- Not proven yet: `SMAppService` register, status and unregister from a real bundle (the log lines above, on the macOS legs of 06-25); launchd running `--login` and the started Sucrose staying after the job ends; a session of its own on a runner (the line `os_macos: the detached child ... is in session ...`); that the Portal started by such a service gets its window; the read-only and translocation refusals and `statusForLegacyURL` on a real system.
- For `06-REAL-MAC.md` (no row added here; this plan's file list does not have it): whether a user's Mac accepts the item of a self-signed app, that Sucrose starts at the next login, turning the item off in System Settings, and the notification about a new background item.

## Self-Check: PASSED

The two new source files and this file exist, and `291abb0d` and `9155971d` are ancestors of HEAD.
