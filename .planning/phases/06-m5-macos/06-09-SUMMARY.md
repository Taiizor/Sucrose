---
phase: 06-m5-macos
plan: 09
subsystem: testing
tags: [macos, ci, github-actions, probe, swift, virtual-display, span, smappservice, screensaver, dirhelper]

requires:
  - phase: 06-01
    provides: "the macOS probe workflow and 06-PROBE.md (level desktop, software OpenGL, one display at 1x)"
  - phase: 06-08
    provides: "Round A's open items for the real-Mac list"
provides:
  - "06-PROBE.md section Round B verdict: the b_ keys 06-10 to 06-25 read"
  - "06-REAL-MAC.md, the one list of the batched real-Mac session (RM-01 to RM-14)"
  - "xtask/data/macos-probe/RoundB.swift and RoundBApp.swift (throwaway) and the job round_b of macos-probe.yml"
affects: [06-10, 06-11, 06-12, 06-13, 06-14, 06-18, 06-19, 06-22, 06-23, 06-24, 06-25, real-Mac session]

actuals:
  tokens: 23600
  tasks: 3
  commits: 4

commits: 4
plan_head_before: 6e426dc7963fb4af41b94942ea6e417f58f91a2b
plan_head_after: a8c906399c0310ada304529f4462f9ecbb8d0cf2

tech-stack:
  added: []
  patterns:
    - "A desktop check on a runner: one process per check under a time limit, one JSON object per check, notes on stderr"
    - "A second display on a hosted image through the private CGVirtualDisplay classes, in probes and test helpers only (D-52 item 5)"

key-files:
  created:
    - xtask/data/macos-probe/RoundB.swift
    - xtask/data/macos-probe/RoundBApp.swift
    - .planning/phases/06-m5-macos/06-REAL-MAC.md
  modified:
    - .github/workflows/macos-probe.yml
    - .planning/phases/06-m5-macos/06-PROBE.md

key-decisions:
  - "One window cannot span two displays with separate Spaces on; two clipped windows show their own parts for a layer and for OpenGL, so 06-14 builds one renderer per monitor"
  - "The screen saver posts didstart and screenIsLocked but no didstop on any hosted image: 06-10 must not rely on didstop, and a runner test that starts the screen saver goes last in its job"
  - "SMAppService registers the bundled agent with an ad hoc and with a self-signed signature on the hosted images; --login arrives and a child in its own session survives unregister"
  - "Adding a virtual display changes the size of the arm64 runner's main display, so runner tests read the display rectangles again after adding one"

requirements-completed: []

coverage:
  - id: D1
    description: "The job round_b compiles both Swift programs and runs every check on the four hosted images, and the job probe still passes"
    verification:
      - kind: e2e
        ref: "macOS probe run 51208480858: probe and round B jobs success on four images, no compile error, no timeout line"
        status: pass
    human_judgment: false
  - id: D2
    description: "06-PROBE.md has one line per b_ key with a value for each image and the evidence behind it, Round A's block unchanged"
    verification:
      - kind: other
        ref: "06-09-PLAN.md Task 3 automated verify command (exit 0)"
        status: pass
    human_judgment: false
  - id: D3
    description: "06-REAL-MAC.md holds Round A's open items and the two facts no image showed"
    verification:
      - kind: other
        ref: "grep -c '^| RM-' .planning/phases/06-m5-macos/06-REAL-MAC.md prints 14"
        status: pass
    human_judgment: false

duration: 36min
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 09: Round B probe Summary

**On the four hosted macOS images one window cannot span two displays but two clipped windows can, a virtual display works at 1x and 2x, SMAppService accepts an ad hoc and a self-signed bundle, and the screen saver announces its start but not its end**

## Performance

- **Duration:** 36 min wall clock, including the CI push
- **Started:** 2026-12-23T00:09:35Z
- **Completed:** 2026-12-23T00:46:00Z
- **Tasks:** 3 of 3
- **Files modified:** 5 in four commits

## Accomplishments

- The job `round_b` with `RoundB.swift` and `RoundBApp.swift` answered every question of the plan on macos-latest, macos-15, macos-15-intel and macos-26-intel on the first push.
- `06-PROBE.md` has the section "Round B verdict (plan 06-09)"; no key is `unknown`.
- `06-REAL-MAC.md` exists with RM-01 to RM-14.

## Task Commits

1. **Task 1: the desktop facts** - `32e76702` (feat), then `7e782870` (fix)
2. **Task 2: login item, reopen, temp folder cleaning, real-Mac list** - `d526121c` (feat)
3. **Task 3: push and verdict** - `a8c90639` (docs)

Tracer feedback gate (`end-of-phase`, automated verify only): Task 1's verify command was run again after its commit, exit 0, then Task 2 started. The orchestrator pushed; this executor pushed nothing.

## CI runs

Round B push 1, commit `d526121c`. The record is `target/vlog/06-09-ci-51208480858.txt` (not committed).

- **"macOS probe" 51208480858:** success. probe (macos-latest) = success; probe (macos-15) = success; probe (macos-15-intel) = success; probe (macos-26-intel) = success; round B (macos-latest) = success; round B (macos-15) = success; round B (macos-15-intel) = success; round B (macos-26-intel) = success.
- **"Rust" 51208480770** (same commit, no Rust file changed): fmt, deny, the two Ubuntu legs, Windows x86_64, i686 and arm64 and check (macos-latest) = success. check (macos-15-intel) and check (macos-26-intel) were still running at the hand-back; the orchestrator reads their result. They are not recorded as passed here.

No `unknown` value. Values that are not a positive answer:

| Key | Image | Value | What is known about the reason |
|---|---|---|---|
| b_fullscreen_native | macos-26-intel | not-reached | `didEnterFullScreenNotification` did not arrive within 12 s |
| b_finder_restart | macos-26-intel | no | Finder ran again after 1.3 s, no desktop window within 20 s; locked session, lock or image not known |
| b_desktop_picture | macos-26-intel | no | the picture stayed `DefaultDesktop.heic` with no error; locked session, lock or image not known |

`b_screen_saver` is `yes` on all four for the arrival of the start: `didstop` arrived on none (06-PROBE.md).

## Decisions Made

No new entry in `docs/DECISIONS.md`; D-074 is still the last one. The choices and findings later plans rely on are in `key-decisions`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The window child could inherit main-actor isolation on its exit thread**
- **Found during:** Task 1, second reading of the Swift file
- **Fix:** the child's self-exit uses a dispatch block instead of a plain thread.
- **Files modified:** xtask/data/macos-probe/RoundB.swift
- **Committed in:** `7e782870`

### Other differences from the plan

- The plan says the Rust workflow does not run for these files. It does: `rust.yml` lists `xtask/**`, which matches `xtask/data/macos-probe/`. Later plans of the round that change only the probe will start it too.
- The certificate comes from a config file instead of `-addext`, and `openssl pkcs12` gets `-legacy` only where the option exists.
- The Span check makes its virtual display as large as the main display at that moment. On the arm64 images the main display then grew to 1920 x 1080, so the two displays were uneven; each still showed its own colour.
- The temp folder check makes the six entries both inside `round-b` and beside it. The fallback that runs the program directly was not needed.
- Beyond the listed facts the checks record the window server's own composition of each display, the notifications with both delivery behaviours, the lock state, and how a 2x scale was reached.
- `06-REAL-MAC.md` got RM-13 (end of the screen saver) and RM-14 (held picture without the Screen Recording permission), facts no image showed.

**Total deviations:** 1 auto-fixed (Rule 1), plus the differences above. **Impact:** no change of scope.

## Issues Encountered

- **The order of my checks confounds two values.** The screen saver check ran before the desktop picture, login item, reopen, Finder and temp folder checks, and it left the session locked. The login, reopen and cleaning answers were positive anyway; the two `no` values of macos-26-intel cannot be told apart from the lock. 06-19 and 06-25 are to try both again in an unlocked session. A job that starts the screen saver must do so last.
- **Design risk for 06-10 (not fixed here, out of scope):** its plan keeps the screen saver state from `didstart` and `didstop`, and drops the observers only when nobody asked for 5 s, while the governor asks every second. Without `didstop` the state would stay "running" after the saver ends. It needs another source (the process list, `screenIsUnlocked`).
- **For 06-12:** in native fullscreen the application has a second layer-0 window with alpha 0 above the display.

## What was run

On the Windows host from WSL: the three task verify commands (exit 0); `bash -n` over every run step; the embedded Python compiled; the `limited` and `check` helpers and the temp folder entry script run on WSL with stand-ins. No Rust file changed, so no cargo build, clippy or test was run for this plan (a `cargo metadata` call only located crate sources). No Sucrose app was started. Read, not run here: the artifacts and job logs of run 51208480858.

## Next

The probe programs are throwaway; what they did not prove:

- `didstop` on a screen saver a person dismisses: RM-13.
- Own-window capture without the Screen Recording permission: RM-14.
- The desktop picture round trip and Finder's desktop window on macos-26-intel in an unlocked session: the runner tests of 06-19 and 06-18, at the pushes of 06-25.
- Native fullscreen on macos-26-intel: 06-13 adds its row.
- Unregistering an agent that is still running, and a login item on a Mac with System Integrity Protection on: the real-Mac session (06-23 adds its row).

## Names later plans rely on

No plan name was renamed. New:

- `xtask/data/macos-probe/RoundB.swift`: `round-b virtual-display|span|fullscreen|capture|notifications|desktop-picture|finder`, `round-b window borderless|native|zoomed <state file>`; `makeVirtualDisplay`, `arrange`, `desktopWindow`
- `xtask/data/macos-probe/RoundBApp.swift`: `probe --child|--login|--register|--unregister|--status`
- `.github/workflows/macos-probe.yml`: job `round_b`, functions `limited` and `check`, artifacts `round-b-<os>` with `round-b.json`
- `06-PROBE.md`: section "Round B verdict (plan 06-09)" and its `b_` keys
- `06-REAL-MAC.md`: ids RM-01 to RM-14

## Requirements

MAC-01 and MAC-04 are not marked (only 06-29 decides them); `requirements-completed` is empty and REQUIREMENTS.md is unchanged.

## User Setup Required

None - no external service configuration required.

## Known Stubs

None.

## Next Phase Readiness

06-10 can start. It should read the `b_screen_saver` evidence before it builds the screen saver state (see Issues Encountered).

---
*Phase: 06-m5-macos*
*Completed: 2026-12-23*

## Self-Check: PASSED

The created files, the CI record and the four commits exist (the commits are ancestors of HEAD), and the Task 3 verify command exits 0.
