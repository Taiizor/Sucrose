---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 83
subsystem: engines-built-in-video-player-check
tags: [maintainer-checkpoint, round-e, media-foundation, frame-server, stretch-fill, heavy-pause, measurements, desk-05]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-82: the built-in player in Media Foundation's frame-server mode (Fill stretches, D-044 held frame kept)"
provides:
  - "The short maintainer check of the frame-server mode: K1 (the four Stretch Mode values on stretch-square, DISPLAY1) and K2 (a Heavy pause and resume with Fill), with the log checks L1..L5"
  - "DESK-05 marked Complete by the Complete rule (case 1)"
  - "The frame-server measurement row and reading paragraph in docs/MEASUREMENTS.md against Round E's HWND mode; the D-048 line; the FEATURES Stretch modes sentence and Status; 04-81 F1 closed in deferred-items.md"
affects: [verify-work, phase-4-verification]
plan_head_before: 5ba6f15a3cab04343fdc9ddaf2c37c35f344fdb2
plan_head_after: 7d6029ce4a386508ef13c7b2992e18ec2cb4e4e8
actuals:
  tokens: 4200
  tasks: 3
  commits: 1
tech-stack:
  added: []
  patterns:
    - "A bare 'done' from the maintainer is recorded as 'as expected' only after the orchestrator told them so and they did not correct it, and the logs are read behind it (L3, L4)"
key-files:
  created: []
  modified:
    - docs/MEASUREMENTS.md
    - docs/FEATURES.md
    - docs/DECISIONS.md
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md
key-decisions:
  - "DESK-05 is Complete by the rule, case 1: U4, K1 (all four modes), K2 and L1..L4 passed (K1 and K2 replies were bare 'done' without a per-mode description, recorded below exactly as given; flagged for /gsd-verify-work to re-confirm if it wants a described reply)"
  - "The frame-server mode stays: Fill stretches, the Heavy pause keeps the frozen picture, and the measured cost (one run each) is recorded, not tuned"
requirements-completed: [DESK-05]
coverage:
  - id: D1
    description: "The built-in player shows stretch-square on DISPLAY1 as None, Fill (stretched over the whole surface), Uniform and Uniform to Fill, and the 04-81 F1 placement defect is closed"
    requirement: DESK-05
    verification:
      - kind: integration
        ref: "cargo test --release -p sucrose-engine-mf --test stretch -- --ignored --test-threads=1 (U4: 2 passed, Fill [0,0,960,540])"
        status: pass
      - kind: manual_procedural
        ref: "K1 reply 'k1 done'; renderer log: four stretch changed lines with video fitted destinations (L3)"
        status: pass
    human_judgment: true
    rationale: "That the picture looks right on the screen is a visual judgment of the maintainer; the reply carried no per-mode description, the log shows the four fit rectangles"
  - id: D2
    description: "Under a Heavy pause the stretched picture freezes (not black) and the video plays on stretched after the resume (D-044 kept by the frame-server mode)"
    requirement: DESK-05
    verification:
      - kind: manual_procedural
        ref: "K2 reply 'k2 done'; renderer log: heavy pause frame=1.0, output released, heavy resume, held frame released after_ms=984 and 986 (L4)"
        status: pass
    human_judgment: true
    rationale: "A frozen versus black picture is a visual judgment of the maintainer; the logs show the held frame fraction 1.0 and its release"
  - id: D3
    description: "Resource cost of the frame-server mode on the Round E video against HWND mode (one run each, not a proof)"
    verification:
      - kind: other
        ref: "cargo xtask measure --side rust --warmup 30 --duration 60 --out target/measure/04-83-mf-frame-server.json; row and paragraph in docs/MEASUREMENTS.md"
        status: pass
    human_judgment: false
duration: 40min
completed: 2026-12-01
status: complete
---

# Phase 04 Plan 83: Frame-server mode, the maintainer check and the measurement Summary

**The built-in player's frame-server mode (04-82) was checked on the maintainer's screen (the four Stretch Modes with Fill stretched, and a Heavy pause that holds the picture) and measured on the Round E video (299 MB working set, 1.04 % CPU, 61.0 % GPU against HWND mode's 351 MB, 0.37 % and 61.7 %), so DESK-05 is Complete.**

## Performance

- **Duration:** about 40 min including the maintainer's run (04-82 closed at 04:29Z; this plan's docs and SUMMARY at 05:08Z)
- **Started:** 2026-12-01T04:30Z (approximate)
- **Completed:** 2026-12-01T05:10Z
- **Tasks:** 3 (Task 1 unattended proofs, Task 2 ready gate, Task 3 the maintainer's run, log checks, measurement and docs)
- **Files modified:** 4 (docs/MEASUREMENTS.md, docs/FEATURES.md, docs/DECISIONS.md, deferred-items.md) plus this SUMMARY and the planning state files

## Accomplishments

- K1 and K2 were run by the maintainer on the release build; the logs show Fill drawing over the whole 1920x1080 surface and the Heavy pause keeping and releasing the held frame.
- Measurement M1 of the Round E video on the built-in player in the frame-server mode: row and reading paragraph in docs/MEASUREMENTS.md, D-048 line, FEATURES sentence (Status now the check mark), 04-81 F1 closed.
- DESK-05 is listed in requirements-completed (Complete rule, case 1).

## Task 1 proofs (first executor, unattended, scratch under target/)

HEAD 5ba6f15a carries 04-82 (the frame-server mode kept; its Task 2 contingency was not needed).

| Step | Result |
|---|---|
| U1 | build inputs clean; `cargo build --release -p sucrose -p sucrose-portal` ok (target/mf-fs-build.log) |
| U2 | both scratch settings read back: Engine.Video NebulaLive, DisplayScreenType PerDisplay, PausePerformanceType Light, StretchType UniformToFill, WallpaperVolume 100, Library.Location the scratch Round E library, all 15 *Performance keys Resume; target/mf-fs Library.Selected and the DISPLAY1 Theme stretch-square; target/mf-fs-meas both 04GPovw137ckv8zn6COasdreF; ffprobe: Round E video h264 3840x2160 60/1, stretch-square h264 720x720 30/1 |
| U3 | one unattended release start on target/mf-fs (Log-u3): `wallpaper placed` DISPLAY1 stretch-square rect=[0, 0, 1920, 1080]; `media foundation output created swap_effect="DISCARD" buffers=1 size=1920x1080`; `engine started engine="MediaFoundation"`; `video fitted stretch=UniformToFill native=720x720 dest=[0,0,1920,1080] src=[0,157.5,720,562.5]`; `media foundation first frame`; no panicked, ERROR, WARN or rule active line |
| U4 | both stretch tests on the release profile: `test result: ok. 2 passed; 0 failed`, 0 skipped; boxes None [360,150,600,390], Fill [0,0,960,540], Uniform [210,0,750,540], UniformToFill [0,0,960,540], None again [360,150,600,390]; the edge test: before the first frame None [360,150,600,390], Light pause Fill [0,0,960,540], Heavy resume Uniform [210,0,750,540], resized Fill [0,0,720,540], resized None [240,150,480,390] |

SPI_GETSCREENSAVERRUNNING was 0 before U3 and U4. Only Renderer-0 started (DISPLAY1 only); the first start created target/mf-fs/Properties.

## Ready gate (Task 2)

Presented in Turkish at about 04:43Z with the step map. The C# app was not running (no Sucrose process at all). At dispatch the registry had SCRNSAVE.EXE = Bubbles.scr (60 s); at "start" it was empty (the maintainer set it to None). Reply, verbatim: "start" (translation: "start"), received about 04:56:41Z. T0 = 04:56:42Z (Portal start; the service's `wallpaper placed` is at 04:56:42.960Z).

## Task 3: the maintainer's run (orchestrator ran every interactive and unattended part; times UTC)

Started: `target/release/sucrose-portal.exe` with focus, SUCROSE_DATA_DIR target/mf-fs, SUCROSE_LOG=info; the Portal started the service. Ready lines read before K1: Service `wallpaper placed monitor=\\.\DISPLAY1 ... theme="stretch-square" rect=[0, 0, 1920, 1080]` (04:56:42.960Z); Renderer-0 `media foundation output created swap_effect="DISCARD" buffers=1 size=1920x1080` (04:56:44.455Z), `engine started engine="MediaFoundation"` (04:56:44.465Z), `media foundation first frame` (04:56:44.804Z).

### Replies (verbatim, with translations)

| Step | Reply (verbatim) | Translation | Notes |
|---|---|---|---|
| Gate | "start" | "start" | 04:56:41Z |
| K1 | "k1 done" | "K1 done" | 04:59:11Z. The maintainer wrote no per-mode description (the instructions asked for one when it differed from the expectation). The orchestrator told them in Turkish that it records the bare reply as "all four modes looked as expected" and asked for a correction if wrong; the maintainer did not correct it (their next reply was "k2 done") |
| K2 | "k2 done" | "K2 done" | 05:01:30Z; no difference reported |

### What the logs show behind each answer

- K1 (Renderer-0): `stretch changed` None 04:57:30.560Z (video fitted dest [600,180,1320,900]); Fill 04:57:37.156Z (dest [0,0,1920,1080], src [0,0,720,720]); Uniform 04:57:51.810Z (dest [420,0,1500,1080]); UniformToFill 04:59:01.867Z (dest [0,0,1920,1080], src [0,157.5,720,562.5]).
- K2: Stretch Mode set to Fill at 04:59:49.552Z. Two Heavy pauses (the second when the maintainer returned to the Portal window to set Focus Mode back): `pause changed paused=true level=Heavy` 05:00:22.317Z, `held frame above the engine`, `media foundation output released`, `heavy pause position=6.1466503`, `heavy pause engine="MediaFoundation" frame=1.0`; resume 05:00:38.863Z (output created, `heavy resume position=6.1466503`, first frame 05:00:39.227Z, `video fitted stretch=Fill` dest [0,0,1920,1080], `held frame released after_ms=984`); second pause 05:00:48.333Z (position 5.066007, frame=1.0), resume 05:00:54.863Z (first frame 05:00:55.028Z, `held frame released after_ms=986`). Service: `rule active condition=Focus action=Pause` at 05:00:22.317Z and 05:00:48.333Z, recovered 05:00:37.324Z and 05:00:53.336Z (expected in K2).
- Stopped 05:01:33Z (taskkill of sucrose-portal.exe and sucrose.exe, tasklist count 0); target/mf-fs/Log copied to target/mf-fs-logs (Portal, Renderer-0, Service logs, all present and non-empty: 1354, 6086 and 7810 bytes).

## Log findings (target/mf-fs-logs; every check first confirmed the Service and Renderer logs exist and are not empty)

- **L1** `panicked`, ERROR and WARN lines: none in the Portal, Renderer-0 or Service log. Pass.
- **L2** `engine started engine="MediaFoundation"` once (04:56:44.465Z); `media foundation output created` three times (start, and after each Heavy resume). Pass.
- **L3** The four `stretch changed` lines of K1 are in order None, Fill, Uniform, UniformToFill with their `video fitted` lines; Fill's destination is [0, 0, 1920, 1080], the whole surface, with the whole 720x720 source. Pass.
- **L4** K2: `pause changed paused=true level=Heavy`, `heavy pause engine="MediaFoundation" frame=1.0` (both pauses; no `no frame captured` line), `heavy pause position=` 6.1466503 and 5.066007, `media foundation output released`, `heavy resume position=` the same values, `held frame released after_ms=` 984 and 986. Pass. Compared with D-044's designed still of about one second and the earlier engines' values in earlier SUMMARYs (CEF 990-1015 ms in 04-71, libVLC 992-1003 ms in 04-74 and 04-81, the HWND-mode Media Foundation 995 ms in 04-77, the Application 1001 ms in 04-80, the 04-82 debug run 1006 ms), 984 and 986 ms are within the designed behaviour.
- **L5** The Service's `wallpaper placed` for stretch-square: DISPLAY1 rect=[0, 0, 1920, 1080] once. The 1032 against 1080 height of 04-81 did not show again (noted, not judged).

## Unattended measurement M1 (release, Rust only, C# closed, target/mf-fs-meas, fresh Log folder; times UTC)

Started 05:01:34.7Z: `target/release/sucrose.exe --no-portal`; ready lines: `wallpaper placed` DISPLAY1 theme="04GPovw137ckv8zn6COasdreF" rect=[0,0,1920,1080] (05:01:34.837Z), output created DISCARD 1920x1080, `engine started engine="MediaFoundation"`, first frame (05:01:36.245Z). `cargo xtask measure --side rust --warmup 30 --duration 60 --out target/measure/04-83-mf-frame-server.json` (2 processes: renderer pid 12476, service pid 30844); T0 (the `sampling 60 s` line) between 05:02:21Z and 05:02:26Z (seen by a 5 s poll at 05:02:26Z), the file's own start 05:02:23Z; wrote the file at about 05:03:26Z, exit 0. Stopped 05:03:27Z, tasklist count 0. `rule active` count in the run's Service log: 0 (run kept, the only run); no ERROR or panicked line in the run's logs.

Row (the tool's output, now in docs/MEASUREMENTS.md): service + 1 renderer: RAM 299 MB (peak 435), private 345 MB, CPU 1.04 % (peak 2.4 %), GPU 61.0 %, GPU memory 311 MB dedicated / 64 MB shared; dwm.exe GPU 24.8 % (Intel UHD Graphics, information only).

| Metric | HWND mode (Round E) | Frame-server (this run) |
|---|---|---|
| Working set, average (peak) | 351 MB (374) | 299 MB (435); renderer 278 MB, service 20 MB |
| Private | 356 MB | 345 MB |
| CPU, average (peak) | 0.37 % (1.0 %) | 1.04 % (2.4 %) |
| GPU | 61.7 % | 61.0 % |
| GPU memory dedicated / shared | 479 / 230 MB | 311 / 64 MB |
| dwm.exe GPU | 11.1 % | 24.8 % |

The orchestrator's observation (average working set and GPU memory lower, CPU and dwm.exe higher) was checked against the JSON; the working-set peak is higher in this run (435 against 374 MB). One run each cannot separate noise from an effect of the mode; nothing was tuned; M1 is never a proof.

## Requirement parts per engine, with each cell's outcome (DESK-05)

Cells of earlier plans quote what their SUMMARYs recorded and were not re-run; the built-in player column is this plan's.

| DESK-05 part | mpv | built-in GIF | CEF | WebView2 | libVLC | built-in player (Media Foundation) |
|---|---|---|---|---|---|---|
| None | passed (04-56 D7, 02-11 test) | passed (04-31, 04-56 U4) | passed (04-45, stands) | passed (04-45, stands) | passed (04-74, 04-81 E4) | passed: U4 None [360,150,600,390]; K1 "k1 done", log dest [600,180,1320,900] |
| Fill | passed | passed | passed (stands) | passed (stands) | passed | passed: U4 Fill [0,0,960,540]; K1 "k1 done", log dest [0,0,1920,1080] (**the requirement's last part**) |
| Uniform | passed | passed | passed (stands) | passed (stands) | passed | passed: U4 Uniform [210,0,750,540]; K1, log dest [420,0,1500,1080] |
| Uniform to Fill | passed | passed | passed (stands) | passed (stands) | passed | passed: U4 UniformToFill [0,0,960,540]; K1, log dest [0,0,1920,1080] src [0,157.5,720,562.5] |
| change guard: the frame-server mode keeps the Heavy pause held frame (D-044) | n/a | n/a | n/a | n/a | n/a | passed: 04-82 test; K2 "k2 done"; L4 frame=1.0, output released, held frame released after_ms 984 and 986 |

## Outcome by the Complete rule

The shared rule, verbatim: (1) the run finished and every proof of the requirement's last part passed → the SUMMARY lists it in `requirements-completed`; (2) the run finished but a proof of the requirement measured a FAIL or a step of it was not checked (for example no playlist link, an unreachable site, a debug fix that has not landed) → the SUMMARY's front matter says `status: complete` (the run finished), the requirement is left out of `requirements-completed`, and the failure or the unchecked step is recorded verbatim and flagged for /gsd-verify-work; (3) the run was skipped or did not finish → a halted SUMMARY (`status: halted`) with `requirements-completed: []`.

This plan's addition: DESK-05 is listed only when U4, K1 (all four modes right on the built-in player), K2 and L1..L4 passed; M1 is never a proof. U4 passed, K1 was done and not reported as different (the logs show the four fit rectangles, Fill over the whole surface), K2 was done and not reported as different (the logs show frame=1.0 and the release), L1..L4 passed. **Case 1: DESK-05 is Complete.**

Basis and caveat: the K1 and K2 replies are bare "done" replies; the plan's instructions asked the maintainer to describe what they saw (at least when it differed). I read "done" without a difference as "as expected" because the orchestrator told the maintainer exactly that and asked for a correction and none came, and because the logs agree with every expectation. If /gsd-verify-work wants a described per-mode reply, it can re-ask K1.

## Findings for /gsd-debug

None. No step failed.

## Findings for /gsd-verify-work

- The K1 and K2 replies carry no per-mode description (see the caveat above).
- The rebuild after a real device loss in the frame-server mode is still only unit-tested (04-82); this plan did not provoke one.
- M1's higher CPU (1.04 % against 0.37 %) and dwm.exe GPU (24.8 % against 11.1 %) are single-run readings; a second run of both modes would be needed to read them as an effect of the mode.

## Task Commits

1. **Task 1 (unattended proofs U1..U4)** - no commit (scratch under target/ only)
2. **Task 2 (ready gate)** - no commit (checkpoint)
3. **Task 3 (docs: MEASUREMENTS row and paragraph, D-048 line, FEATURES row, deferred-items F1)** - `7d6029ce` (docs)

**Plan metadata:** the commit that carries this SUMMARY, STATE.md, ROADMAP.md and REQUIREMENTS.md (docs: complete plan). Measured at the SUMMARY write: `git rev-list --count 5ba6f15a..HEAD` is 1; the SUMMARY commit follows.

## Files Created/Modified

- `docs/MEASUREMENTS.md` - the frame-server row and the paragraph "Built-in player in frame-server mode (04-83), reading the numbers." (CRLF kept)
- `docs/DECISIONS.md` - the D-048 line "Amended 2026-12-01 (04-83)" (append only, LF kept)
- `docs/FEATURES.md` - the Stretch modes row: the "04-83 (K1, maintainer):" sentence and Status ✅ (CRLF kept, still no final newline)
- `.planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md` - the 04-81 F1 entry gets a `status: closed (04-83 K1 ...)` line
- Scratch, not committed: target/mf-fs, target/mf-fs-meas, target/mf-fs-logs, target/measure/04-83-mf-frame-server.json

## Decisions Made

- DESK-05 marked by the rule, case 1, with the bare-reply caveat above recorded for /gsd-verify-work.
- The frame-server mode stays; its cost is recorded next to HWND mode's, not tuned.

## Deviations from Plan

None - plan executed exactly as written. (The measurement and the maintainer's run were driven by the orchestrator as the plan's action describes; this executor wrote the log checks, row, docs and SUMMARY. The row tool accepted the run, so no hand-written row was needed.)

## Issues Encountered

- The first attempt to edit the CRLF docs through a text reader dropped the carriage returns from the read value (the reader normalizes line endings), so the edits were redone byte-wise; line endings were checked with `git ls-files --eol` after each edit and before the commit (MEASUREMENTS and FEATURES w/crlf, DECISIONS and the planning files w/lf; FEATURES still has no final newline).
- The Portal background task reported exit code 1 because of the forced taskkill (expected).

## Known Stubs

None. No source file was created or modified by this plan.

## Threat Flags

None. No network, auth, file-access or schema surface was added; every run used scratch SUCROSE_DATA_DIR folders under target/ (T-04-180) and nothing outside target/ and the listed docs was written.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

DESK-05 is Complete; the built-in player's stretch modes and Heavy pause are checked on the maintainer's screen. Left in Phase 4 for /gsd-verify-work: the points under "Findings for /gsd-verify-work" and the earlier plans' open items (for example PERF-02's offline S7/S8 run).

## Self-Check: PASSED

- Commit 7d6029ce exists on HEAD (`git merge-base --is-ancestor` checked below).
- docs/MEASUREMENTS.md, docs/DECISIONS.md, docs/FEATURES.md and deferred-items.md carry the 04-83 text (Task 3's verify command exited 0; no Rust Sucrose process runs, tasklist count 0).
