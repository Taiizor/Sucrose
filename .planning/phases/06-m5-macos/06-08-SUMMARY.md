---
phase: 06-m5-macos
plan: 08
subsystem: testing
tags: [macos, ci, github-actions, tracer, libmpv, opengl, window-server, screencapture, nswindow]

requires:
  - phase: 06-01
    provides: "06-PROBE.md (level desktop, capture case a on all three macOS legs) and the macOS and Intel CI legs"
  - phase: 06-02
    provides: "the mirrored libmpv dylibs fetch-engines places on a Mac"
  - phase: 06-04
    provides: "the private Unix socket the service, its renderer and the test's Portal meet on"
  - phase: 06-05
    provides: "DesktopSurface, window_server_windows, surface_level"
  - phase: 06-07
    provides: "the libmpv render-API player and tests/macos_render.rs"
provides:
  - "apps/sucrose/tests/macos_tracer.rs, the end-to-end macOS tracer"
  - "rust.yml: libmpv, tone fixture, engine test, tracer and evidence steps on every macOS leg"
  - "The first proof on macOS runners of the Round A code; libmpv mac arm64 and mac x86_64 set in FEATURES"
affects: [Round B, Round C engines, Round F Portal, real-Mac session]

# Actuals (#2632): word-level diff of aaa3c269..plan_head_after, chars/4. The plain diff is about five times larger
# because single very long lines of the docs were edited.
actuals:
  tokens: 6550
  tasks: 3
  commits: 7

commits: 7
plan_head_before: aaa3c269172c2206c6d0786df9b93080602b351c
plan_head_after: 7bbbfeda41da6055b5895728ff6d42b9abd29273

tech-stack:
  added: []
  patterns:
    - "A CI step that runs one test binary uses --workspace --test, not -p, so nothing is rebuilt"
    - "A desktop proof on a runner: log lines, the window server list, two screenshots half a loop apart, and evidence uploaded with always()"

key-files:
  created:
    - apps/sucrose/tests/macos_tracer.rs
  modified:
    - .github/workflows/rust.yml
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/engines.rs
    - crates/sucrose-platform/src/os_macos/surface.rs
    - crates/sucrose-platform/tests/macos_main_thread.rs
    - crates/sucrose-engine-gif/src/engine.rs
    - docs/FEATURES.md
    - docs/MEASUREMENTS.md
    - docs/ARCHITECTURE.md
    - .planning/phases/06-m5-macos/06-PROBE.md
    - .planning/phases/06-m5-macos/deferred-items.md

key-decisions:
  - "The macOS tracer proves playback by the service and renderer logs, the window server list, a restart after a kill and two screenshots half a loop of the video apart"
  - "A dropped macOS surface releases its window and view inside the drop's autorelease pool; released outside it, the window server kept listing the window"
  - "rust.yml runs the macOS engine test and tracer with --workspace --test, and a failed libmpv fetch does not skip the rest of the leg"

requirements-completed: []

coverage:
  - id: D1
    description: "On each macOS leg the real service plays a Video theme through libmpv in a desktop-level window of one display, reports Playing, and starts a killed renderer again"
    requirement: MAC-02
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_tracer.rs#a_video_theme_plays_on_the_macos_desktop (CI run 51140744510: macos-latest, macos-15-intel, macos-26-intel)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Every macOS leg caches, fetches and places libmpv, makes the tone fixture, runs macos_render and the tracer and uploads the evidence"
    verification:
      - kind: e2e
        ref: "gh run view 51140744510: all ten jobs success"
        status: pass
    human_judgment: false
  - id: D3
    description: "The picture lies on the desktop under the menu bar and the Dock, with the right orientation and crop, and advances"
    requirement: MAC-01
    verification:
      - kind: automated_ui
        ref: "target/macos-tracer-ci/51140744510/macos-tracer-<os>/desktop.png and desktop-later.png"
        status: pass
    human_judgment: true
    rationale: "No assertion reads the pixels; the maintainer looks at the screenshots at the end-of-phase review (D-01)"
  - id: D4
    description: "A dropped desktop surface leaves the screen and the window server's list"
    requirement: MAC-01
    verification:
      - kind: integration
        ref: "crates/sucrose-platform/tests/macos_main_thread.rs surface_checks (CI run 51140744510, three legs)"
        status: pass
    human_judgment: false
  - id: D5
    description: "The libmpv test of the engine report and the GIF test rig pass on the macOS runners"
    verification:
      - kind: unit
        ref: "cargo test --workspace on the macOS legs of CI run 51140744510: 4315 passed, 0 failed on each"
        status: pass
    human_judgment: false
  - id: D6
    description: "FEATURES libmpv mac cells and Round A sentences, and the MEASUREMENTS row, say what the CI record proves"
    verification:
      - kind: other
        ref: "06-08-PLAN.md Task 3 automated verify command (exit 0)"
        status: pass
    human_judgment: false

duration: 2h 24min
completed: 2026-12-22
status: complete
---

# Phase 6 Plan 08: macOS Round A tracer Summary

**On all three hosted macOS legs the real service plays a Video theme through libmpv in a desktop-level window of one display and starts a killed renderer again, and two screenshots show the counter advancing; hosted runners, software OpenGL, debug build**

## Performance

- **Duration:** 2 h 24 min wall clock, most of it waiting for CI runs and the gif test loops
- **Started:** 2026-12-22T17:38:00Z
- **Completed:** 2026-12-22T20:02:00Z
- **Tasks:** 3 of 3
- **Files modified:** 13 in seven commits

## Accomplishments

- `macos_tracer.rs` starts the real service on a scratch folder, uses a Video theme from a Portal connection, checks the surface in the window server list, takes two screenshots, samples the renderer, kills it and checks that it comes back and that no renderer is left.
- Every macOS leg of `rust.yml` prepares libmpv and the tone fixture, runs `macos_render` and the tracer and uploads screenshots, logs, run paths and any unexpected crash report.
- Round A's macOS code of 06-03 to 06-07 ran on macOS for the first time and is green after three fixes.
- FEATURES: libmpv mac arm64 and mac x86_64 are ✅; MEASUREMENTS has the tracer row. No Status cell changed.

## Task Commits

1. **Task 1: the tracer** - `3e01ea05` (feat)
2. **Task 2: the macOS CI steps** - `a2882068` (ci)
3. **Task 3: pushes, fixes and the record**
   - `1c83972a` (fix): the test libmpv where the loader looks on each OS
   - `ce06b062` (fix): a dropped surface leaves the screen
   - `87cae6f5` (test): the GIF test rig's clock waits for the decoder
   - `7607322e` (test): a second screenshot, and no expected aborts among the crash reports
   - `7bbbfeda` (docs): FEATURES, MEASUREMENTS, ARCHITECTURE, 06-PROBE, deferred-items

Tracer feedback gate (`end-of-phase`, automated verify only): Task 1's verify command was run again on the committed tree, exit 0, then Task 2 started. The orchestrator pushed; this executor pushed nothing.

## CI runs

Round A used three pushes: push 1 in 06-01, pushes 2 and 3 here. Push 4 was not needed. The records are `target/vlog/06-08-ci-<run id>.txt` (not committed).

**Run 51117374998** (the maintainer's own push of `000c5f6d`, 06-07; not a Round A push): Windows, Linux, fmt and deny success; check (macos-latest), check (macos-15-intel) and check (macos-26-intel) failure, in Test only. All three passed the `macos_main_thread` event loop and identity checks. Failed on all three: `engines_next_to_the_executable_are_found_without_loading_anything` and `macos_main_thread` ("the window stays"). Failed on macos-15-intel also: three time-base tests of `sucrose-engine-gif`.

**Run 51128019865** (push 2, `a2882068`): deny, fmt, check (windows-latest, x86_64), check (windows-latest, i686), check (windows-11-arm), check (ubuntu-latest), check (ubuntu-24.04-arm) success; check (macos-latest), check (macos-15-intel), check (macos-26-intel) failure, in Test only. On all three the engine test and the tracer passed and `minos 14.2` was printed. The Test failures were the two above (not pushed fixes yet) and, on macos-15-intel and macos-26-intel, the GIF time-base tests.

**Run 51140744510** (push 3, `7607322e`): success. check (macos-latest, aarch64) = success; check (macos-15-intel, x86_64) = success; check (macos-26-intel, x86_64) = success; deny, fmt and the five Windows and Linux check jobs success. 4315 tests passed, 0 failed on each macOS leg. In the first attempt macos-26-intel hung in `actions/checkout` before any of our code ran; the orchestrator cancelled and reran that job only.

**Lines of run 51140744510:**

| Line | macos-latest | macos-15-intel | macos-26-intel |
|---|---|---|---|
| `surface checks passed`, dropped window no longer listed | yes | yes | yes |
| `macos_render: render checks passed frames=12` | size=1024x674 | size=1920x970 | size=1920x959 |
| `a_video_theme_plays_on_the_macos_desktop` | ok | ok | ok |
| first frame reported after Use | 2.3 s | 3.7 s | 4.8 s |
| second screenshot after the first | 12.6 s | 12.6 s | 17.6 s |

```
macos-latest   macos tracer measurement renderer_rss_mib_avg=102.4 cpu_avg=97.2 samples=10
macos-15-intel macos tracer measurement renderer_rss_mib_avg=84.6 cpu_avg=100.0 samples=10
macos-26-intel macos tracer measurement renderer_rss_mib_avg=103.2 cpu_avg=97.4 samples=10
```

`tracer_screenshot` is set on the three macOS legs, the case-a legs of 06-PROBE.md: `capture: macos-latest=a macos-15=a macos-15-intel=a macos-26-intel=a` (macos-15 is not a Rust leg).

**Screenshots** (viewed by the executor and by the orchestrator): the counter video lies on the desktop under the menu bar and the Dock, upright, cropped as UniformToFill on 1024x768. The counter reads 5 then 14 on macos-latest, 0 then 19 on macos-15-intel and 0 then 16 on macos-26-intel. On macos-15-intel the Finder icon of a mounted volume lies above the wallpaper (06-PROBE.md updated).

## End-of-phase human check

The maintainer opens `target/macos-tracer-ci/51140744510/macos-tracer-<os>/desktop.png` and `desktop-later.png` of the three legs: the tone video's counter is on the desktop under the menu bar and the Dock (and, on macos-15-intel, under a volume icon), and it differs between the two. The orchestrator shows them on 2026-12-22.

## What is NOT proven

- Accelerated OpenGL: no hosted image has it; only Apple's software renderer ran.
- VideoToolbox decoding: the logs say `hwdec=no`.
- Audio and video in step on a GPU (see below).
- A Retina backing scale above 1, and several displays.
- macOS 14.x.
- A real wallpaper picture behind the surface, and Finder icons on macOS 26.
- Release-build memory and CPU: these are debug numbers.
- A second macOS user refused by the socket, and the `PlayerError::RenderContext` path (06-04, 06-07).

## For the real-Mac session and Rounds B and C

From the renderer logs of run 51140744510:

- With the software renderer libmpv warns "Audio/Video desynchronisation detected!" and "Audio device underrun detected" on all three legs. The first frame came 1.2 to 4.4 s after "playback started" (two renderers per leg). Expected from software OpenGL at about a core; nothing in CI shows that a GPU avoids it. The real-Mac session checks that its log has neither warning.
- `hwdec=no`: VideoToolbox decoding is unproven.
- The renderer has two off-screen layer-0 windows besides the surface (one of size 0, one of the display's size). Round B's fullscreen detection reads the window list, so it has to skip them.
- Round B attaches and drops surfaces on display changes: count the process's windows over several cycles (`deferred-items.md`).

## Decisions Made

No new entry in `docs/DECISIONS.md`; D-074 is still the last one of Round A. The choices of this plan are in `key-decisions`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The engine report test put libmpv where macOS does not look**
- **Found during:** Task 3, run 51117374998
- **Fix:** the test takes the file's place from `loader::candidates`; on Windows it is the same file as before.
- **Files modified:** apps/sucrose/src/engines.rs
- **Committed in:** `1c83972a`

**2. [Rule 1 - Bug] A dropped surface stayed in the window server's list**
- **Found during:** Task 3, runs 51117374998 and 51128019865
- **Issue:** the window and its view were released after the drop's autorelease pool had closed.
- **Fix:** they are released inside it (`ManuallyDrop`). The test now requires that no window of the process is on screen and prints whether the server still lists the dropped one; in run 51140744510 it no longer does on any leg.
- **Files modified:** crates/sucrose-platform/src/os_macos/surface.rs, crates/sucrose-platform/tests/macos_main_thread.rs
- **Committed in:** `ce06b062`

**3. [Rule 1 - Bug] GIF time-base tests depended on the runner's speed**
- **Found during:** Task 3, runs 51117374998 and 51128019865 (both Intel legs)
- **Issue:** the rig's virtual clock moved on whether or not the decode thread had delivered.
- **Fix:** the rig waits for the decoder's next message, for at most 5 s. Test code only. Approved by the orchestrator; no Round A plan lists the file.
- **Verification:** the old binary failed 1 of 20 runs under 32 busy loops with CI's own assertion; the new one passed 60 of 60 idle and 20 of 20 loaded.
- **Files modified:** crates/sucrose-engine-gif/src/engine.rs
- **Committed in:** `87cae6f5`

### Other differences from the plan

- The tracer waits up to 60 s for each log line, not 20 or 30 s.
- It looks for libmpv beside `CARGO_BIN_EXE_sucrose`, where the renderer looks (`target/debug/mpv` in CI).
- Window, screenshot, sampling and leftover-renderer failures are collected and asserted at the end, and the logs are printed on any failure, so one run shows everything.
- A second screenshot, `desktop-later.png`, was added at the orchestrator's request. Byte-identical files are reported, a weak check: the menu bar alone can differ, so the counters are compared by eye.
- The CI test steps use `--workspace --test`, not `-p`, and have time limits of 10 and 15 minutes.
- The libmpv fetch step has `continue-on-error`, and the cache is saved only after a successful fetch.
- A step "Collect the macOS tracer evidence" was added (orchestrator's request): crash reports, run paths, the libmpv folder listing and the scratch logs go into `target/macos-tracer/`. It leaves out the reports of `crash::tests::child_entry_of_the_unwind_test`, which aborts on purpose.
- `actions/upload-artifact@v7`, the version in the repository, not `@v4`.
- `docs/ARCHITECTURE.md` (not in the plan's list): the CI sentence, and the sentence that still listed libmpv on macOS and the Application embedder as planned.
- `06-PROBE.md` and `deferred-items.md` got the lines the orchestrator asked for.

**Total deviations:** 3 auto-fixed (Rule 1), plus the differences above. **Impact:** one file outside Round A (the GIF test rig); no change of product scope.

## Issues Encountered

- The hung checkout of macos-26-intel in run 51140744510 (a runner fault).

## What was run

On the Windows host: both task verify commands of Tasks 1 and 2 and the final verify command of Task 3 (exit 0); `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check`; `cargo test -p sucrose -p sucrose-platform --no-fail-fast` (1746 passed, 0 failed, 94 ignored, after the two fixes); the `sucrose-engine-gif` tests and loops; the tracer type-checked by clippy as a temporary copy with its macOS `cfg` removed and `sucrose_platform::macos` stubbed. In the Linux container: clippy of `sucrose-platform` for both Apple targets after the surface fix.

Read, not run here: the job logs (`gh api`), the artifacts and the screenshots of the CI runs. Not run here: `cargo test --workspace` (the orchestrator's gate) and any macOS code. No Sucrose app was started on the maintainer's machine outside `cargo test`.

## Names later plans rely on

No plan name was renamed. New:

- `apps/sucrose/tests/macos_tracer.rs`, test `a_video_theme_plays_on_the_macos_desktop`; run with `cargo test --workspace --test macos_tracer -- --ignored --test-threads=1 --nocapture`
- Environment variable `SUCROSE_TRACER_SCREENSHOT` (read by the test process only); files `desktop.png` and `desktop-later.png`
- Output lines `macos tracer sample`, `macos tracer measurement`, `macos tracer: all checks passed`
- `rust.yml`: matrix field `tracer_screenshot`; steps "Restore the pinned libmpv (macOS)" (id `libmpv-cache`, key `libmpv-macos-v1-...`), "Fetch the pinned libmpv and place it (macOS)" (id `libmpv-fetch`), "Save the pinned libmpv (macOS)", "Make the tone video fixture (macOS)", "macOS engine test (Round A)", "macOS tracer (Round A)", "Collect the macOS tracer evidence", "Upload the macOS tracer evidence" (artifacts `macos-tracer-<os>`)
- `process_alive` and `kill_process` work on macOS (`apps/sucrose/tests/common/mod.rs`)
- Renderer log line "DPI awareness not applicable on this OS"

## Requirements

MAC-01 and MAC-02 stay partial and are not marked, as the plan's Complete rule says for Round A (MAC-01 completes in Round B, MAC-02 in Round C). `requirements-completed` is empty and REQUIREMENTS.md is unchanged.

## User Setup Required

None - no external service configuration required.

## Known Stubs

None.

## Threat Flags

None. The artifacts hold the runner's desktop and the logs of a synthetic theme (T-06-25).

## Next Phase Readiness

Round A is executed: 06-01 to 06-08 have summaries. Rounds B to F of Phase 6 are still to be planned (`/gsd-plan-phase 6`, "Add more plans").

---
*Phase: 06-m5-macos*
*Completed: 2026-12-22*

## Self-Check: PASSED

The created file, the CI record and the screenshots exist, and the seven commits are ancestors of HEAD. The final verify command of the plan exits 0.
