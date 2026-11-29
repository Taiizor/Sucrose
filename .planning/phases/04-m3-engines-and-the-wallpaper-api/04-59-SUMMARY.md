---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 59
subsystem: performance-rules
tags: [governor, performance-rules, wts-session, power-broadcast, screen-saver, focus, round-d, perf-02, perf-03, perf-04]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "Governor, RuleSet, Signals, Fleet::performance_changed and the loop timer GOVERNOR_TIMER (04-57, 04-58)"
provides:
  - "LoopEvent::Session(SessionEvent) and LoopEvent::Power(PowerEvent) from WM_WTSSESSION_CHANGE and WM_POWERBROADCAST on the loop window; LoopSignals::watch_session and watch_power (registered only on request)"
  - "Platform::session_snapshot, Platform::screen_saver_running, SessionSnapshot, Capabilities.performance_signals (Windows true)"
  - "RuleSet::needs (session events, power events, sampled conditions), RuleSet::armed_conditions, desktop_has_focus"
  - "Fleet::event_signals kept between evaluations; Fleet::session_event, power_event, read_session, governor_event; GovernorInputs as the one owner of the governor timer and the notifications"
  - "The log line performance rules armed with the armed conditions in the legacy order"
affects: [04-60, 04-65, 04-66, 04-69, 04-70, 04-71]
requirements-completed: []
commits: 2
plan_head_before: fdd6743a9ed41e67bf2615b0a269fe8a55e0b1a3
plan_head_after: 470d754231a9ca39ce2729e4060cdeb691a01821
actuals:
  tokens: 22900
  tasks: 3
  commits: 2
tech-stack:
  added: []
  patterns:
    - "OS events update a persisted Signals (Fleet::event_signals) and evaluate with poll=false; the 1 s tick starts from the same signals, so a locked session stays locked on the next tick"
    - "One place (GovernorInputs::sync, run after every loop event) sets or kills the governor timer and registers or drops the session and power notifications from RuleSet::needs; nothing exists for a rule that is not armed (D-008)"
    - "A rule that holds the wallpaper keeps the timer, so a rule set to Resume while it holds still recovers"
key-files:
  created:
    - crates/sucrose-platform/src/os_windows/session.rs
  modified:
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_windows/event_loop.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/src/os_linux.rs
    - crates/sucrose-platform/src/os_macos.rs
    - apps/sucrose/src/governor.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/render.rs
    - docs/FEATURES.md
key-decisions:
  - "Event-only rule sets (lock, sleep, user switch, log out) run no timer; the screen saver has no OS event, so it is a sampled condition that acts on its first poll (immediate debounce)"
  - "The session state at start is read once, when the session notifications are switched on (read_session), not at service start, so a rule armed later also gets a fresh reading"
  - "Without Capabilities.performance_signals nothing is registered, the screen saver alone starts no timer, and the service logs once that those rules cannot act"
duration: "15 min"
completed: 2026-11-29
status: complete
coverage:
  - id: D1
    description: "Lock, unlock, user switch, log off and logon, remote connect and disconnect, suspend and resume reach the service as loop events and the configured Close, Pause or Resume acts at once"
    requirement: PERF-02
    verification:
      - kind: unit
        ref: "crates/sucrose-platform event_loop tests a_posted_session_change_arrives_as_the_session_event_in_order, a_posted_power_broadcast_arrives_as_suspend_or_resume, the_session_and_power_registrations_can_be_switched_on_and_off_again"
        status: pass
      - kind: unit
        ref: "apps/sucrose service tests a_locked_session_pauses_*, a_lock_user_switch_and_log_off_with_close_*, sleep_with_close_*, sleep_with_pause_*, a_tick_keeps_a_locked_session_locked"
        status: pass
    human_judgment: true
    rationale: "Real lock, sleep and user switch on the maintainer's machine are checks at 04-71; the unattended proof is message level (Log Out without ending the session)"
  - id: D2
    description: "The screen saver (first poll) and desktop focus (5 polls to trigger, 3 to recover) are sampled only while armed, and event-only rule sets have no timer"
    requirement: PERF-03
    verification:
      - kind: unit
        ref: "apps/sucrose governor tests the_needs_of_the_maintainers_rules_*, event_only_rules_need_no_timer_*, the_screen_saver_acts_on_the_first_poll_*, a_focus_rule_pauses_on_the_fifth_poll_*, the_desktop_has_the_focus_*; service test the_loop_inputs_follow_the_armed_rules_*"
        status: pass
    human_judgment: true
    rationale: "A real screen saver and a window in front of the desktop are maintainer checks at 04-71"
  - id: D3
    description: "A migrated rule set arms exactly its own signals, and FEATURES.md records the rows and the D-25 behavior change"
    requirement: PERF-01
    verification:
      - kind: other
        ref: "scratch run target/rules-lib: one performance rules armed line naming Lock, Sleep, Console, Session, ScreenSaver, no rule active line, engine started engine=BuiltInGif"
        status: pass
    human_judgment: false
---

# Phase 4 Plan 59: Session, power, screen saver and focus rules Summary

**Lock, user switch, log off and sleep now reach the performance governor as Windows session and power notifications on the service's hidden window (0 polls), the screen saver and desktop focus are sampled on the 1 s tick only while armed, and one place owns the governor timer and the notification registrations so an event-only rule set runs no timer.**

## Performance

- **Duration:** 15 min
- **Started:** 2026-11-29T12:36:00Z
- **Completed:** 2026-11-29T12:51:00Z
- **Tasks:** 3
- **Files modified:** 12 (1 new)

## Accomplishments

- Platform: `WM_WTSSESSION_CHANGE` codes 1..8 decode to `SessionEvent`, `PBT_APMSUSPEND` and the two resume codes to `PowerEvent`; both are queued with a drain post (they are sent messages) and the power message is answered TRUE. `LoopSignals::watch_session` (`WTSRegisterSessionNotification`, this session only) and `watch_power` (`RegisterSuspendResumeNotification`, which also reports on Modern Standby) are idempotent and released with the loop.
- `session.rs`: locked when LockApp.exe owns the foreground window, console connected from `WTSGetActiveConsoleSessionId` against the process's own session, remote from `SM_REMOTESESSION`, the screen saver from `SPI_GETSCREENSAVERRUNNING`. Reported as `Capabilities.performance_signals` (Windows only).
- Governor and service: `RuleSet::needs` names session events, power events and the sampled conditions; the maintainer's rules need session and power events and a timer only for the screen saver. Events update `Fleet::event_signals` and evaluate with poll=false; the tick starts from the same signals and reads memory, focus (class Progman, WorkerW, SHELLDLL_DefView or no foreground window), fullscreen and the screen saver only for armed rules.
- `GovernorInputs::sync` runs after every loop event and is the only place that sets or kills `GOVERNOR_TIMER` and registers or drops the notifications; the earlier timer start and stop sites were removed.
- Scratch run (`target/rules-lib`, GIF fixture, Lock, Sleep, Console, Session = Close, ScreenSaver = Pause, the rest Resume, 15 s):
  `performance rules armed conditions=[Lock, Sleep, Console, Session, ScreenSaver]` (one line), no `rule active` line, renderer `engine started engine="BuiltInGif"`.
- `docs/FEATURES.md`: the three condition rows, the Fullscreen and Tray rows, and the paragraph under the Performance rules heading (behavior change D-25: each condition counts its polls on its own; Performance Counter off disables only the rules, not web data; the log module of the gate is now `performance`).

## Task Commits

1. **Task 1 and Task 2 (built together, one commit):** `aa2a1e78` (feat) - the platform events and queries, the governor needs and the service wiring
2. **Task 3: armed-rules log, scratch run, FEATURES rows:** `470d7542` (docs); the log line itself is in `aa2a1e78`

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md and ROADMAP.md.

## Files Created/Modified

- `crates/sucrose-platform/src/os_windows/session.rs` - snapshot, screen saver query, notification registrations
- `crates/sucrose-platform/src/os_windows/event_loop.rs` - decoders, `LoopSignals`, tests with posted messages
- `crates/sucrose-platform/src/lib.rs`, `os_windows.rs`, `unsupported.rs`, `os_linux.rs`, `os_macos.rs`, `Cargo.toml` - types, trait methods, stubs, two windows features
- `apps/sucrose/src/governor.rs` - `Needs`, `RuleSet::needs`, `armed_conditions`, `desktop_has_focus` and tests
- `apps/sucrose/src/service.rs` - event arms, `event_signals`, `GovernorInputs`, `input_wish`, fleet tests
- `apps/sucrose/src/render.rs` - no-op arm for the two new events
- `docs/FEATURES.md` - rows and the D-25 behavior change

## Decisions Made

See key-decisions. Nothing outside the plan's settled decisions.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Tasks 1 and 2 share one commit**
- **Found during:** Task 1
- **Issue:** the new `LoopEvent` variants make the exhaustive match in the service fail to compile until the service handles them, and the service wiring needs `RuleSet::needs` from Task 2, so neither task builds alone.
- **Fix:** one commit for both; the tests of each task are named as the verify commands filter them (`event_loop`, `session`, `sleep`, `governor`, `focus`, `screen_saver`).
- **Commit:** aa2a1e78

**2. [Rule 2 - Missing critical] Existing timer start and stop sites replaced by one owner**
- **Found during:** Task 2
- **Issue:** with an event-only rule set the old `timers.set(GOVERNOR_TIMER)` sites (startup, Use, a saved rule change) would have started a timer the plan forbids, and a second owner would fight the first.
- **Fix:** they were removed in favour of `GovernorInputs::sync`; the unused `UseDone.arm_governor` field went with them. `Fleet::performance_changed` still returns its `GovernorTimer` (its tests keep reading it).
- **Commit:** aa2a1e78

**3. TDD note:** the tests were written together with the code, not as a separate failing commit before it (the plan is `type: execute`, only the tasks carry `tdd="true"`).

**Total deviations:** 2 auto-fixed (1 blocking, 1 missing critical), 1 process note. **Impact:** none on behavior.

## Issues Encountered

- `Fleet`-level tests cannot show a real Close going out: `perform_rule_actions` only closes a slot the supervisor runs, and a test supervisor runs none. Close is therefore proven through the rule state (`RuleState::Closed`, `Governor::closes`) and Pause through what the recording renderer was sent. The Close and Respawn actions themselves are proven at governor level.
- A session event that arrives during a library move is remembered but not evaluated (the tick is skipped then as well); with an event-only rule set no tick follows, so it is acted on at the next event. Not changed; the move is short and user-started.

## Known Stubs

None.

## Threat Flags

None. T-04-129 (forged messages) is accepted as planned; T-04-130 is mitigated: the suspend handler only queues renderer commands (`power_event` is tested not to wait).

## Next Phase Readiness

- Ready for 04-60. The real lock, screen saver, sleep, user switch and focus checks are the maintainer's steps in 04-71; this plan marks no requirement (`requirements-completed: []`).

## Self-Check: PASSED

- `session.rs` exists; commits `aa2a1e78` and `470d7542` are on HEAD.
- `cargo test -p sucrose -p sucrose-platform` and `cargo xtask ci` pass (exit 0); the verify filters `event_loop`, `session`, `sleep`, `governor`, `focus`, `screen_saver` each ran at least one test.
- Scratch run: armed line quoted above, no `rule active`, processes stopped (`tasklist.exe` shows no sucrose).
- `docs/FEATURES.md` is still CRLF with no final newline.

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-29*
