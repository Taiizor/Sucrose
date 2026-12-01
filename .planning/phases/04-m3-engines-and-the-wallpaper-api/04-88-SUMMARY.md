---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 88
subsystem: engine-mf-vblank-bound
tags: [gap-closure, T-04-179, FLAG-04-82, D-048, media-foundation, dxgi, WaitForVBlank, shutdown]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-87: HEAD ed88021a; 04-82: the frame-server mode and its WaitForVBlank pacing"
provides:
  - "vblank::BoundedWait and Wait { Blank, Failed, TimedOut }: a blocking wait on one helper thread, answered within a bound"
  - "Output::wait_for_vblank bounded by VBLANK_WAIT_BOUND (100 ms), with the short-sleep fallback and a once-logged warning"
  - "The real-monitor test a_player_stops_and_starts_again_and_each_stop_returns_in_time"
affects: [04-91, verify-work, phase-4-verification]
plan_head_before: ed88021a5bc9c23fe316dcd1275a33d4717a17ae
plan_head_after: 73356740c814d1b9408a4957cd3c8cb5fac6da62
actuals:
  tokens: 14643
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A blocking OS wait that must not stall shutdown runs on a helper thread that is never joined; the caller waits with recv_timeout and a still-blocked helper is never asked twice"
key-files:
  created:
    - crates/sucrose-engine-mf/src/vblank.rs
  modified:
    - crates/sucrose-engine-mf/src/lib.rs
    - crates/sucrose-engine-mf/src/output.rs
    - crates/sucrose-engine-mf/src/player.rs
    - crates/sucrose-engine-mf/tests/stretch.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md
key-decisions:
  - "D-048 amended (no new D-id): the wait for a vertical blank is bounded at 100 ms by a helper thread and the pacing falls back to the 4 ms sleep after a timeout"
requirements-completed: []
coverage:
  - id: D1
    description: "The built-in player's wait for a vertical blank gives up within 100 ms (T-04-179); a second wait while the first is stuck answers at once and starts no second helper; dropping a stuck waiter returns at once"
    requirement: ENG-05
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-mf/src/vblank.rs#a_wait_that_never_returns_gives_up_within_the_bound"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-mf/src/vblank.rs#a_second_wait_while_the_first_is_stuck_returns_at_once"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-mf/src/vblank.rs#dropping_a_stuck_waiter_returns_at_once"
        status: pass
    human_judgment: false
  - id: D2
    description: "On the real monitor (DISPLAY1) the player opened three times and each Player::shutdown returned within 2 s (232, 224, 223 ms)"
    requirement: DESK-05
    verification:
      - kind: e2e
        ref: "cargo test -p sucrose-engine-mf --test stretch -- --ignored --test-threads=1 (a_player_stops_and_starts_again_and_each_stop_returns_in_time)"
        status: pass
    human_judgment: false
duration: 5min
completed: 2026-12-02
status: complete
---

# Phase 04 Plan 88: Bounded vertical-blank wait Summary

**The built-in player's WaitForVBlank runs on a never-joined helper thread behind a 100 ms bound (vblank::BoundedWait), so Player::shutdown returns even when the display delivers no blanks; three real-monitor stop and start cycles returned in about 225 ms each.**

## Performance

- **Duration:** about 5 min
- **Tasks:** 2
- **Files modified:** 7 (one new)

## Accomplishments

- `vblank::BoundedWait` (std only, tested on every OS): one helper thread started on first use; `wait(bound)` answers `Blank`, `Failed` or `TimedOut`; while an earlier request is still blocked it answers `TimedOut` at once and queues nothing; the stale answer of a stuck call that finally returns is dropped and the next wait asks again; dropping never joins.
- `Output::wait_for_vblank` uses it (`VBLANK_WAIT_BOUND` = 100 ms) on a helper that owns a `SendOutput` reference to the `IDXGIOutput` (`unsafe impl Send` with a SAFETY comment, D-011). After a timeout the player sleeps 4 ms per turn and logs one warning naming the bound; a blank resets that. A resize or a failed wait builds a new waiter. `Player::shutdown` warns when the join takes more than 1 s.
- Six unit tests (the five of the plan plus `a_stuck_call_that_returns_late_lets_the_next_wait_ask_again`) and the ignored real-monitor test, which printed `stop returned elapsed_ms=232`, `224`, `223` for its three cycles. The two existing stretch tests still pass (3 passed together).
- D-048 amended ("Amended 2026-12-02 (04-88, T-04-179)"), FEATURES row Video has "Gap closure (04-88, T-04-179):".

## Task Commits

1. **Task 1: Tracer, BoundedWait to Output::wait_for_vblank to Player::shutdown** - `66faad29` (fix)
2. **Task 2: Real-monitor stop and start test, D-048 line, FEATURES sentence** - `73356740` (test)

The tracer gate was an automated-only verify (interactive, end-of-phase mode): the unit tests, the bound constant and clippy were re-run and passed before task 2.

## Verification

- `cargo test -p sucrose-engine-mf --lib vblank`: 6 passed. `cargo clippy -p sucrose-engine-mf --all-targets -- -D warnings`: clean.
- `cargo test -p sucrose-engine-mf --test stretch -- --ignored --test-threads=1 --nocapture` (log `target/gap-04-88-t2.log`): `test result: ok. 3 passed`, three `stop returned` lines, no skip line.
- `cargo xtask ci`: rc 0, 2576 passed / 0 failed (2570 before plus the 6 new tests).
- No `sucrose.exe` or test binary is left running (`tasklist.exe` checked).

## Files and line endings

`git ls-files --eol` at dispatch: every crate file and `docs/DECISIONS.md` were `w/lf` and stayed LF (`cargo fmt` changes nothing there); `docs/FEATURES.md` was `w/crlf` with no final newline and still is (edited in place, one line). No file needed CRLF restoration; `vblank.rs` is new and LF.

## Decisions Made

None new. D-048 amended as the plan says, with no new D-id.

## Deviations from Plan

None - plan executed exactly as written. (One added unit test beyond the five listed, `a_stuck_call_that_returns_late_lets_the_next_wait_ask_again`, to prove "when a blank comes again it waits on vertical blanks again".)

## Issues Encountered

None.

## Requirements

`requirements-completed: []` by the plan's own rule: ENG-05 and DESK-05 are listed by 04-91, whose unattended U3 repeats the real-monitor stop and start on the release build. This plan's own run passed every proof it names.

## Known Stubs

None.

## Threat Flags

None. T-04-191 mitigated (the bound and the tests). T-04-192 accepted as planned: the helper holds one output reference, no lock, and ends when its call returns or the process exits.

## Out-of-scope findings

None.

## Next Phase Readiness

04-91 can run the unattended release-build stop and start (U3).

## Self-Check: PASSED

- vblank.rs, the stretch test, `target/gap-04-88-t2.log` found; commits `66faad29` and `73356740` are ancestors of HEAD.

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-12-02*
