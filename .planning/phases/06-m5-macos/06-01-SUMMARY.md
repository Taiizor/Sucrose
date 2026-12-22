---
phase: 06-m5-macos
plan: 01
subsystem: infra
tags: [macos, ci, github-actions, swift, nswindow, screencapture, opengl, deployment-target]

requires:
  - phase: 05
    provides: the rust.yml check job and its rust-cache, CEF and Windows steps
provides:
  - A probe workflow and Swift probe for the four hosted macOS images
  - The verdict file 06-PROBE.md (level, capture, OpenGL, deployment target, Intel legs)
  - macOS CI legs built for 14.2, two native Intel legs, a Test step that runs every test binary
  - D-070, minimum macOS 14.2 (Sonoma)
affects: [06-03, 06-05, 06-07, 06-08, macOS CI, real-Mac session]

actuals:
  tokens: 9432
  tasks: 3
  commits: 5

commits: 5
plan_head_before: 7879f710c01b6b0f19f6f6ed6e817cf9a88c00cd
plan_head_after: 862ec83ed084653c2985156d103333a422bd9fc1

tech-stack:
  added: []
  patterns:
    - "macOS facts that need a runner are probed by a path-filtered workflow and recorded in a committed verdict file with the run ids"
    - "rust.yml legs that share runner OS and arch set matrix.cache_key"

key-files:
  created:
    - .github/workflows/macos-probe.yml
    - xtask/data/macos-probe/DesktopLevel.swift
    - .planning/phases/06-m5-macos/06-PROBE.md
  modified:
    - .github/workflows/rust.yml
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md

key-decisions:
  - "06-PROBE.md says level: desktop, not the icon-minus-one the research expected: it is the lowest level that was onscreen and visible on all four hosted images"
  - "OpenGL on the hosted runners is the Apple software renderer only; the accelerated pixel format is unavailable"
  - "D-070: minimum macOS 14.2 (Sonoma)"
  - "The deployment-target step reads the binary of the workspace test build and does not run cargo build -p"

patterns-established:
  - "A CI step after the test build reads the built binary instead of rebuilding it with -p, which resolves features differently"

requirements-completed: []

coverage:
  - id: D1
    description: "The probe compiles and runs on macos-latest, macos-15, macos-15-intel and macos-26-intel and uploads probe.json, probe.log and the PNGs"
    verification:
      - kind: e2e
        ref: "gh run view 51064149715 (macOS probe): four jobs success, no failed step"
        status: pass
    human_judgment: false
  - id: D2
    description: "06-PROBE.md holds every verdict line with values from the artifacts and job logs"
    verification:
      - kind: other
        ref: "06-01-PLAN.md Task 3 automated verify command"
        status: pass
    human_judgment: false
  - id: D3
    description: "Every macOS leg builds with minos 14.2, the two Intel legs run clippy and the tests natively, and Test runs with --no-fail-fast"
    verification:
      - kind: e2e
        ref: "gh run view 51064149652 (Rust): all jobs success; minos 14.2 printed on the three macOS legs"
        status: pass
    human_judgment: false
  - id: D4
    description: "The deployment-target step without a rebuild (5ccd5bbb)"
    verification:
      - kind: other
        ref: "step script run locally with a fake otool: passes on 14.2, fails on 11.0, on no load command and on a missing binary"
        status: unknown
    human_judgment: true
    rationale: "The changed step has not run on a macOS runner; the next push (06-08) proves it"
  - id: D5
    description: "docs/DECISIONS.md D-070 records the minimum macOS version"
    verification:
      - kind: other
        ref: "grep 'Minimum macOS 14.2 (Sonoma)' docs/DECISIONS.md"
        status: pass
    human_judgment: false

duration: 53min
completed: 2026-12-22
status: complete
---

# Phase 6 Plan 01: macOS probe and CI legs Summary

**On all four hosted macOS images a desktop-level window is created, seen and captured, OpenGL works only through the Apple software renderer, and every macOS CI leg builds for 14.2 with two native Intel legs added**

## Performance

- **Duration:** 53 min wall clock, about 48 min of it waiting at the Task 3 checkpoint for CI
- **Started:** 2026-12-22T12:57:47Z
- **Completed:** 2026-12-22T13:51:44Z
- **Tasks:** 3 of 3
- **Files modified:** 6

## Accomplishments

- `.github/workflows/macos-probe.yml` and `DesktopLevel.swift` ran on the four images; the verdict is in `06-PROBE.md`: `level: desktop`, capture case a everywhere, `gl_context` software everywhere, `early_real_mac_question: no`.
- `rust.yml` sets `MACOSX_DEPLOYMENT_TARGET=14.2`, runs `macos-15-intel` and `macos-26-intel` natively and runs every test binary.
- D-070 records the minimum macOS version.

## CI results

Both runs are of commit 9c332127.

**macOS probe 51064149715** (conclusion success): probe (macos-latest) success, probe (macos-15) success, probe (macos-15-intel) success, probe (macos-26-intel) success. No failed step in any job.

**Rust 51064149652** (conclusion success): deny success; fmt success; check (windows-latest, x86_64) success; check (windows-latest, i686) success; check (windows-11-arm, aarch64) success; check (ubuntu-latest, x86_64) success; check (ubuntu-24.04-arm, aarch64) success; check (macos-latest, aarch64) success; check (macos-15-intel, x86_64) success; check (macos-26-intel, x86_64) success.

**Check the macOS deployment target (D-09):**

| Leg | LC_BUILD_VERSION |
|---|---|
| macos-latest | platform 1, minos 14.2, sdk 26.5 |
| macos-15-intel | platform 1, minos 14.2, sdk 15.5 |
| macos-26-intel | platform 1, minos 14.2, sdk 26.5 |

**Tests:** 4266 passed, 0 failed, in 100 test summaries on each macOS leg. No macOS or Intel failure to flag.

## Task Commits

1. **Task 1: probe workflow and Swift probe** - `97552a98` (feat)
2. **Task 2: deployment target, Intel legs, --no-fail-fast, D-070** - `afcfa83b` (ci)
3. **Before push 1, orchestrator commit: import ApplicationServices in the probe** - `9c332127` (fix)
4. **Task 3: deployment-target step without a rebuild** - `5ccd5bbb` (ci)
5. **Task 3: probe verdict** - `862ec83e` (docs)

The orchestrator pushed 7c158331..9c332127. `5ccd5bbb` and later commits are not pushed.

## Files Created/Modified

- `.github/workflows/macos-probe.yml` - the probe job; runs only when its own files change
- `xtask/data/macos-probe/DesktopLevel.swift` - session, screens, three window levels with captures, OpenGL, Metal
- `.github/workflows/rust.yml` - deployment target, Intel legs, `cache_key`, `--no-fail-fast`, the D-09 step
- `.planning/phases/06-m5-macos/06-PROBE.md` - the verdict and its evidence
- `docs/DECISIONS.md` - D-070
- `docs/ARCHITECTURE.md` - the CI sentence lists the new legs and the minimum

## Decisions Made

- `level: desktop` follows the plan's rule. 06-RESEARCH Pitfall 2 expected the plain desktop level to be at risk of sitting behind Apple's wallpaper; the probe did not show that on 15.8.3 or 26.7.3. The runners have a black desktop without icons and 14.x is unobserved, so the real-Mac session should check the level.
- D-070 is the decision number taken; 06-02 takes the next free one.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The deployment-target step rebuilt the binary**
- **Found during:** Task 3, from the job logs of run 51064149652
- **Issue:** the plan assumed `cargo build -p sucrose` was cheap after the test build. `-p` resolves features differently from `--workspace`, so it rebuilt: 1 min 43 s on macos-latest, 2 min 46 s on macos-15-intel, 4 min 42 s on macos-26-intel
- **Fix:** the line is gone; the step fails with an `::error::` when `target/debug/sucrose` is missing; comment corrected
- **Files modified:** `.github/workflows/rust.yml`
- **Verification:** Task 2's verify command passed again; the step script was run locally with a fake `otool`. Not run on a runner: the next push (06-08) proves it
- **Committed in:** `5ccd5bbb`

### Other differences from the plan

- The orchestrator committed `9c332127` (one `import ApplicationServices` line) before the first push, so the probe does not depend on AppKit re-exporting ColorSync. No compile without it was tried.
- `actions/upload-artifact@v7`, the version the repository already uses, instead of the plan's `@v4`.
- `docs/ARCHITECTURE.md` was updated (not in `files_modified`): its CI sentence had become incomplete.
- `swiftc` also gets `-Xcc -DGL_SILENCE_DEPRECATION`; Swift source cannot define the macro.
- The probe records more than asked: `fbo_readback_ok`, `fbo_read_rgba`, `default_framebuffer_status`, `on_screen_windows`, `quarter_rgb`. The "Facts" step writes into `probe.log`, so it is in the artifact.

**Total deviations:** 1 auto-fixed (1 bug), plus the differences listed above.
**Impact on plan:** none on scope.

## Names later plans rely on

No rename. New names:

- Workflow `.github/workflows/macos-probe.yml` ("macOS probe", job `probe`, artifacts `probe-<os>`) and `xtask/data/macos-probe/DesktopLevel.swift`
- `rust.yml`: env `MACOSX_DEPLOYMENT_TARGET`, matrix field `cache_key`, legs `macos-15-intel` and `macos-26-intel`, step "Check the macOS deployment target (D-09)"
- `.planning/phases/06-m5-macos/06-PROBE.md` with the keys `run_probe`, `run_rust`, `window_server`, `level`, `capture`, `gl_context`, `deployment_target_macos_latest`, `deployment_target_macos_15_intel`, `deployment_target_macos_26_intel`, `intel_legs`, `early_real_mac_question`
- `probe.json` keys `session`, `screens`, `levels` (with `capture_status`), `opengl`, `metal`
- D-070 in `docs/DECISIONS.md`

## Issues Encountered

None.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- **06-05:** the surface level is `CGWindowLevelForKey(DesktopWindow)` (`level: desktop`, run 51064149715), not icon level minus one.
- **06-07:** CI exercises only the software-renderer fallback; the accelerated path stays unproven until a real Mac. `gl_context: macos-latest=software`, so its Task 3 adds no software render path.
- **06-08:** capture case a holds on all three macOS Rust legs. Its push also proves the changed deployment-target step. A cold `macos-26-intel` leg took about 45 min.
- Every hosted screen has backing scale 1, so Retina scaling cannot be observed in CI.
- MAC-01 and MAC-02 are partial and stay unmarked (Round A rule).

---
*Phase: 06-m5-macos*
*Completed: 2026-12-22*

## Self-Check: PASSED

The six files exist and the five commits are ancestors of HEAD.
