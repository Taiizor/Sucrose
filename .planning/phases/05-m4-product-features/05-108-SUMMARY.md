---
phase: 05-m4-product-features
plan: 108
subsystem: infra
tags: [windows-sandbox, trial-package, xtask-sandbox, verify-package, uat-rerun, runbook]
requires:
  - phase: 05-m4-product-features
    provides: "05-102..05-107 fixes (setup window fallback, service stays up, setup closes Sucrose, adapter lines, fork adapter retry, workspace patch)"
provides:
  - "Trial packages 26.11.22.1 and 26.11.22.2 rebuilt from HEAD b6aac288 (--rebuild), verified, carrying every gap fix"
  - "target/sandbox/round-e/uat-11c.wsb with a new empty writable out-uat3 for the re-run of UAT tests 11 and 12"
  - "The re-run runbook (Open findings for /gsd-verify-work)"
affects: [gsd-verify-work 5]
gap_ids: [G-05-11a, G-05-11b, G-05-12]
actuals:
  tokens: 0
  tasks: 2
  commits: 0
plan_head_before: b6aac2888a09fc3451297b4913af7b1078b13d2e
plan_head_after: b6aac2888a09fc3451297b4913af7b1078b13d2e
tech-stack:
  added: []
  patterns: ["Sandbox re-run config in the form of uat-11.wsb: payload read-only as C:\\Trial, a fresh writable out folder as C:\\Out, no logon command"]
key-files:
  created: []
  modified: []
key-decisions: []
requirements-completed: []
coverage:
  - id: D1
    description: "The trial packages 26.11.22.1 and 26.11.22.2 were rebuilt (no package reused), pass verify-package and the staged programs carry the fixes of 05-102..05-107, including the fork's adapter WARN"
    verification:
      - kind: other
        ref: "Task 1 verify chain over target/vlog/108-sandbox.log, 108-verify-1.log, 108-verify-2.log and grep -a of the staged programs: ALLOK"
        status: pass
    human_judgment: false
  - id: D2
    description: "uat-11c.wsb and the empty out-uat3 are ready; out, out-uat and out-uat2 are untouched"
    verification:
      - kind: other
        ref: "Task 2 verify chain: T2OK; find -newer target/vlog/108-start.stamp over out, out-uat, out-uat2 prints 0"
        status: pass
    human_judgment: false
  - id: D3
    description: "G-05-11a, G-05-11b and G-05-12 are closed on a real Sandbox run (windows draw, the update installs, the adapter fallback works)"
    verification: []
    human_judgment: true
    rationale: "Only the maintainer's eye in the Sandbox re-run (UAT tests 11 and 12) can show the windows; nothing was started by this plan (D-08)"
duration: 28min
completed: 2026-12-16
status: complete
---

# Phase 5 Plan 108: Sandbox re-run preparation Summary

**Both Round E trial packages were rebuilt from the fixed code at HEAD b6aac288 (verified, fixes present in the staged programs) and a fresh uat-11c.wsb with an empty out-uat3 is ready, so /gsd-verify-work 5 can re-run UAT tests 11 and 12 in the Windows Sandbox.**

## Performance

- **Duration:** 28 min (generator about 27 min of it)
- **Started:** 2026-12-16T01:19:09Z
- **Completed:** 2026-12-16T01:47Z
- **Tasks:** 2
- **Files modified:** 0 committed (all outputs are generated under target/)

## Accomplishments

- `cargo xtask sandbox --trial round-e --packages target/round-e-release --rebuild` (run with `CARGO_BUILD_JOBS=4`, see Deviations) finished with exit 0. The log (target/vlog/108-sandbox.log) has no "is reused" line, shows both `cargo build --release --target x86_64-pc-windows-msvc -p sucrose --features update-trial --target-dir target/update-trial` builds and ends with "wrote ...round-e.wsb" and "nothing was started: open the .wsb yourself, ...".
- Trial installers (x64): 26.11.22.1 is 369240968 bytes (.7z 347502521), 26.11.22.2 is 369240960 bytes (.7z 347501910). Payload: trial/from (26.11.22.1 .exe, 369240968 bytes), trial/Release/v26.11.22.2 (.exe 369240960, .7z 347501910, Sucrose_Bundle_x64_26.11.22.2.sig 678 bytes), trial/release.json (777 bytes); all newer than the start stamp.
- `cargo xtask verify-package` passed for both installers: trailer SHA-256 matches, name, the four programs at the root, 607 files match files.json (size and SHA-256), 374 PE files all x64, version 26.11.22.1 and 26.11.22.2, no Visual C++ runtime imports, no upstream file signed by SignPath ("package ok" in 108-verify-1.log and 108-verify-2.log).
- The staged programs of both versions (target/sandbox/trial-build/<v>/x86_64/binaries, all newer than the stamp) were read with `grep -a`: sucrose.exe has "the setup asked Sucrose to close for its install" and "the update installer ended before it closed Sucrose" and no "Sucrose closes for it"; sucrose-setup.exe has "setup window cannot open, the update installs without it", "setup asked Sucrose to close" and "setup window opened"; sucrose-portal.exe has "Update window opened"; Cargo.lock takes gpui-pre-d3d11 from git+https://github.com/Taiizor/gpui-pre rev 72cf839c, and both sucrose-portal.exe and sucrose-setup.exe hold the fork's "trying the next adapter".
- target/sandbox/round-e/uat-11c.wsb written (derived from uat-11.wsb: VGpu Default, Networking Enable, the payload read-only as C:\Trial with the same host path round-e.wsb names, the new empty folder out-uat3 writable as C:\Out, no LogonCommand); out-uat3 is empty.
- Nothing was opened or started: no Sandbox, no installer, no Sucrose program. `find` for files newer than the start stamp under out, out-uat and out-uat2 prints 0.

## Task Commits

None. The plan changes no source or committed file (`files_modified: []`; all outputs are generated under target/ and not committed). `commits: 0` is measured (plan_head_before equals plan_head_after). The only commit is the plan-metadata commit of this SUMMARY with STATE.md and ROADMAP.md.

## Files Created/Modified

- Generated, not committed: target/sandbox/trial-build/26.11.22.1 and 26.11.22.2, target/sandbox/round-e/payload (trial/from, trial/Release/v26.11.22.2, trial/release.json), target/sandbox/round-e/round-e.wsb (rewritten by the generator), target/sandbox/round-e/uat-11c.wsb, the empty folder target/sandbox/round-e/out-uat3, target/vlog/108-{start.stamp,sandbox.log,verify-1.log,verify-2.log}.

## Decisions Made

None - followed plan as specified.

## Deviations from Plan

**1. [Rule 3 - Blocking, environment] Generator run with `CARGO_BUILD_JOBS=4`**
- **Found during:** Task 1
- **Issue:** the orchestrator note says this machine's commit limit is tight (os error 1455 on parallel builds); the plan's command has no job limit.
- **Fix:** the same command prefixed with `CARGO_BUILD_JOBS=4 WSLENV="$WSLENV:CARGO_BUILD_JOBS"`, as the note prescribes for xtask's own cargo calls. No failure occurred, so nothing was retried.
- **Files modified:** none.

**Log literal corrections for the runbook (plan wording versus code)**
- "update window started pid=": the code is `tracing::info!(pid = child.id(), "update window started")` (apps/sucrose/src/service.rs:2519); the message is "update window started" and `pid` is a field.
- "update installer started": the message carries an `args` field (apps/sucrose/src/update.rs:616), e.g. `args=--update`.
- "setup could not ask Sucrose to close" is logged at INFO (the plan implies a failure level), with a `reason` field (apps/sucrose-setup/src/install.rs:693).
- "tray menu updated": during a download the service now logs a progress-only change at DEBUG ("tray menu updated" with `update=`, service.rs:2467) and the INFO line only for other changes. The G-05-14 check is therefore: no INFO "tray menu updated" line at about every percent while the download runs (a DEBUG line only shows with SUCROSE_LOG=debug, which the Sandbox does not set).
- The fork lines are not in the Sucrose sources. In the fork rev 72cf839c (gpui-pre-windows src/platform.rs) the WARN is "the window could not be created on adapter {adapter}: {error}; trying the next adapter", the INFO is "next adapter: {name} (software rasterizer: {bool})", the end of the chain is "...and no adapter is left to try: ..." and gpui-pre-d3d11 writes INFO "Using GPU: {name}" (and "Using GPU: {name} (the software rasterizer, WARP)" for WARP). The Portal and setup write the `adapter` and `software` fields on "Portal window opened", "Update window opened" and "setup window opened" (05-105); a window that cannot open logs ERROR "cannot open the Portal window", "cannot open the Update window" or "cannot open the setup window" with an `error` field that names the whole cause chain.
- The exact cmd line the maintainer used on 2026-12-15 to copy the logs is not recorded in the repository (05-UAT.md only says "one cmd line: Log, Setting, app-files, tasklist into C:\Out\now"). The runbook gives an equivalent line.

**Total deviations:** 1 environment adjustment (Rule 3) and five literal corrections. **Impact:** none on scope; no source changed.

## Issues Encountered

None. Disk had about 61 GB free during the build (above the 15 GB stop line).

## Names later plans rely on

New files (generated, not committed): target/sandbox/round-e/uat-11c.wsb, target/sandbox/round-e/out-uat3 (empty, for the re-run), target/vlog/108-*. No source name was added, renamed or moved. round-e.wsb was rewritten by the generator (it still maps out/ and a logon command; it must not be used for the re-run).

## Open findings for /gsd-verify-work

Re-run of UAT tests 11 and 12 (and the log read for test 14). Nothing below was run by this plan.

**What to open.** Only target/sandbox/round-e/uat-11c.wsb (Windows Sandbox). It maps the payload read-only as C:\Trial and the empty out-uat3 as C:\Out, has no logon command and uses the vGPU default. Do not open round-e.wsb (it maps out/, the 05-99 records) and do not reuse out-uat or out-uat2.

**Steps.**
1. In the Sandbox, start C:\Trial\steps\7-update-trial.cmd by hand (there is no logon command). It installs the trial package 26.11.22.1 silently, then starts the update server on 127.0.0.1:8787 offering 26.11.22.2, and waits by itself (at most 15 minutes) until 26.11.22.2 is installed; it starts a measure.csv sampler (every 500 ms) first.
2. Close the Portal window that the start rule opens (note its adapter first, see below).
3. In the tray, choose Check for Updates.
4. Expect a separate small window titled "Sucrose Update" (not the Portal) with Minimize and Close and no Maximize; it shows the check, the found 26.11.22.2 and the download. Test 12: press Minimize and bring the window back from the taskbar. Then the setup's update page appears, and Sucrose comes back as 26.11.22.2 (the step ends by itself and writes C:\Out\7\done.txt, files.json and C:\Out\7\Log\*.log).
5. Once the update has finished and the setup window shows its Done page, click the setup window's title-bar close mark (it should close the window; apps/sucrose-setup/src/ui/mod.rs:680). If an uninstall step is run in this session, click the uninstaller's close mark too (apps/sucrose-setup/src/ui/uninstall.rs:280). A mark that does not close goes to /gsd-quick (maintainer answer of 2026-12-15, "Sandbox tekrarında bak").
6. Copy the logs by hand if the step did not finish (or in addition), with one cmd line equivalent to the one used on 2026-12-15: `mkdir C:\Out\now\Log & copy /y "%APPDATA%\Sucrose\Log\*.log" C:\Out\now\Log\ & xcopy /e /i /y "%APPDATA%\Sucrose\Setting" C:\Out\now\Setting & dir /s /b "%LOCALAPPDATA%\Sucrose\App" > C:\Out\now\app-files.txt & tasklist > C:\Out\now\tasklist.txt`.

**Lines to read (host side: target/sandbox/round-e/out-uat3/7/Log and now/Log).**
- G-05-11a (the setup window and the update install; Setup log): "setup started" with --update, "setup asked Sucrose to close" (INFO; if the request failed: "setup could not ask Sucrose to close" with reason), "setup window opened" with adapter and software fields, or, when no window could be drawn, "setup window cannot open, the update installs without it" (WARN) after an ERROR "cannot open the setup window" and the install still ends with "setup done version=26.11.22.2". A visible update page is the test-11 pass; the silent fallback is the designed answer when no adapter can draw.
- Service log: "update check started" kind="manual" then "update window started" pid=..., "update installer started" args=--update, "the setup asked Sucrose to close for its install" (not the old line that said Sucrose closes as the installer starts), and, if the installer died early, WARN "the update installer ended before it closed Sucrose". Afterwards a service of version 26.11.22.2 runs again.
- G-05-14 (Service log during the download): no INFO "tray menu updated" line at about every percent (or every 250 ms); only changes of the menu items.
- G-05-11b (Portal log): "Portal window opened" and "Update window opened" with adapter=... software=...; when an adapter failed, WARN "the window could not be created on adapter ...: ...; trying the next adapter", INFO "next adapter: <name> (software rasterizer: <bool>)" and then the "...window opened" line of the adapter that worked. If every adapter fails: "...and no adapter is left to try: ..." and ERROR "cannot open the Update window" (or Portal window) whose `error` names the failing step and HRESULT.
- Test 12 is the visual read of the window (buttons, minimize, restore) and needs the eye.

**Cost of a window that opens after a failed adapter (docs/MEASUREMENTS.md, D-067).** Record a row only for a process start that fell back (a WARN "trying the next adapter" before its "... window opened" line). Per such start: the time from the first gpui_d3d11 "Using GPU" line of that process to its "Portal window opened" / "Update window opened" / "setup window opened" line (log timestamps, same process id), the adapter and software fields of that opened line, and the sucrose-portal working set and private bytes from out-uat3\7\measure.csv (columns time, pid, name, working_set, private_bytes, cpu_seconds) for the pid and the time while the window shows. If no start fell back, no MEASUREMENTS row is written and that is a valid result (the first adapter drew).

## Next Phase Readiness

The gap round is complete as far as executors can take it: G-05-11a, G-05-11b and G-05-12 now wait only for the Sandbox re-run above (run by the maintainer in /gsd-verify-work 5). requirements-completed stays empty.

## Self-Check: PASSED

- uat-11c.wsb, out-uat3 (empty), the payload trial files, the two verify logs and the generator log exist (Task 1 and Task 2 verify chains printed ALLOK and T2OK).
- No commit is claimed for the tasks (commits: 0, nothing to commit under git status before this SUMMARY).
- Ran: cargo xtask sandbox --trial ... --rebuild, cargo xtask verify-package (twice), grep -a of the staged programs, find -newer of the older record folders. Only read, not run: the .wsb, the step scripts and every built program; the log-line behaviour in the runbook is read from source and from the binaries' strings, not observed.
