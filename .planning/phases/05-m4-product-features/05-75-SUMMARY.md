---
phase: 05-m4-product-features
plan: 75
subsystem: round-d-checkpoint
tags: [maintainer-checkpoint, round-d, services, svc-01, svc-02, svc-05, svc-06, svc-07, svc-08, lib-05, measurements, discord, crash-dialog, backup-restore]
requires:
  - phase: 05-m4-product-features
    provides: "Round D plans 05-55..05-74 (consent and installation ID, telemetry, crash reports, crash dialog, notices, cycling, Discord, log bundle, backup, restore, reset, clears, System page, 24 machine translations)"
provides:
  - "The Round D check: machine proofs U0..U4 on the release build of HEAD a07dc6a5 (129 exact test names present), the measurements M1..M3, the maintainer's run (R1..R9, TR, PP) and the log checks G1..G8"
  - "Four requirements marked Complete by the Complete rule: SVC-01, SVC-02, SVC-07, LIB-05. SVC-08 is case 2 (a measured FAIL in R7), SVC-05 and SVC-06 are case 2 (real-server acceptance not checked, maintainer 2026-12-09), TRAY-02 and UI-04 stay partial for Round E"
  - "Round D rows and a reading paragraph in docs/MEASUREMENTS.md; the FEATURES statuses of the Round D rows; the Portal Turkish review marks cleared (D-22); the privacy policy placeholders deferred (D-45)"
  - "Findings: Rust CI red on Linux and macOS since 05-70, the SVC-08 library location, the R9 tray tooltip, the double panic of a crash, the R4 and G4 runbook pattern error"
affects: [gsd-verify-work, gsd-debug, phase-5-verification, round-e-planning]
plan_head_before: a07dc6a5cbeb9ab1999ee646e37bc32806dbd9c5
plan_head_after: c2fa41c002ba6e07c4b7a6498313e5ca27974908
actuals:
  tokens: 39700
  tasks: 3
  commits: 1
tech-stack:
  added: []
  patterns:
    - "A maintainer step that must send nothing real is built so the dangerous switch is flipped by the agent in the scratch file while no process runs (R8 ExceptionData), never by a click on a build that could send"
    - "A runbook check is written from the log lines the code really writes (grep the tracing calls first), not from the plan's wording"
key-files:
  created: []
  modified:
    - docs/MEASUREMENTS.md
    - docs/FEATURES.md
    - apps/sucrose-portal/translation-review.yml
key-decisions:
  - "SVC-01, SVC-02, SVC-07 and LIB-05 are Complete (case 1); SVC-08 is case 2 because the R7 check measured a FAIL (Library.Location empty after the classic restore); SVC-05 and SVC-06 are case 2 for the real-server part, SVC-05 also for the R9 tooltip step answered 'sorun var'"
  - "R4 and G4 count as passed by the log (connected pipe=0, presence sent, presence cleared, module off name=discord) because the plan's expected line 'discord disconnected' is written only on a pipe error; the runbook pattern error is recorded as a deviation"
  - "G1 (panicked only for the crash-test panic, no ERROR line) measured a FAIL: the crash-test panic is logged twice, the second one is the abort of a panic that cannot unwind inside a GPUI callback; it is a finding and a FAIL of the cell, which only touches SVC-05 (already case 2)"
  - "TR: the Portal Turkish review marks are cleared (452 keys) after 'Türkçe tamam'; the service Turkish marks stay, because the two tray notice keys were not seen on screen (the R9 tooltip problem)"
  - "PP deferred ('sonra'): both privacy placeholders stay in .github/PRIVACY_POLICY.md (D-45)"
requirements-completed: [SVC-01, SVC-02, SVC-07, LIB-05]
duration: about 80 min wall (stamp 14:22:20Z to 15:41Z; the maintainer's run T0 15:17:06Z to the stop 15:35:12Z was driven by the orchestrator)
completed: 2026-12-10
status: complete
coverage:
  - id: D1
    description: "Machine proofs of Round D: workspace tests, per-crate tests, the 129 exact names of the parts table, the Linux container (clippy ok, one test failed), deny ok"
    requirement: "SVC-01"
    verification:
      - kind: unit
        ref: "target/round-d-proofs/U1-1.log (cargo xtask ci, 3879 passed, 0 failed) and U1-2..U1-10; U1-names.txt (129 ok, 0 MISSING)"
        status: pass
      - kind: other
        ref: "target/linux-check/round-d.log (3694 passed, 1 failed: system_the_backup_is_offered_as_sucrose_backup_with_the_date)"
        status: fail
    human_judgment: false
  - id: D2
    description: "Wallpaper cycling, Add to Cycle and Remove from Cycle, tray Change Wallpaper on the maintainer's desktop (R3)"
    requirement: "SVC-01"
    verification:
      - kind: other
        ref: "checks.py R3 and G3 (9 cycling changed lines, exclusion list 1 folder, Sequential, off at the end)"
        status: pass
    human_judgment: true
    rationale: "The wallpaper changing on the desktop and the card menu need the maintainer's eyes; answered 'tamam'"
  - id: D3
    description: "Discord Rich Presence on the maintainer's real Discord (R4)"
    requirement: "SVC-02"
    verification:
      - kind: other
        ref: "Service log: discord connected pipe=0, discord presence sent, discord presence cleared, module off name=discord (checks.py R4 and G4 failed only on their own pattern)"
        status: pass
    human_judgment: true
    rationale: "What Discord shows on a profile needs the maintainer; answered 'tamam'"
  - id: D4
    description: "Log bundle from the tray, Clear Logs rests on U1 (R5, G5)"
    requirement: "SVC-07"
    verification:
      - kind: other
        ref: "checks.py R5 and G5"
        status: pass
    human_judgment: false
  - id: D5
    description: "Back up, reset, restore (zip and classic folder), clear the store cache and the library (R6, R7, G6, G7)"
    requirement: "SVC-08"
    verification:
      - kind: other
        ref: "checks.py R6, G6, G7 pass; checks.py R7 FAIL: Library.Location empty after the classic restore"
        status: fail
    human_judgment: false
  - id: D6
    description: "The Portal crash dialog, the saved report and the service notice (R8, R9)"
    requirement: "SVC-05"
    verification:
      - kind: other
        ref: "checks.py R8 pass; checks.py R9 pass in the log but the maintainer answered 'sorun var' (no notice line in the tray tooltip); G1 FAIL (double panic)"
        status: fail
    human_judgment: true
    rationale: "SVC-05 is case 2 in Round D whatever the proofs show: the real-server acceptance of the Exception post is not checked (maintainer, 2026-12-09)"
---

# Phase 05 Plan 75: Round D checkpoint Summary

**Round D is proven on one release build of HEAD a07dc6a5: 3879 workspace tests and all 129 named proofs passed, the maintainer ran cycling, Discord, the log bundle, the clears, backup, reset, both restores, the crash dialog and the service notice with nothing sent to Soferity (no status=200 write line), four requirements are Complete (SVC-01, SVC-02, SVC-07, LIB-05) and five findings go to /gsd-verify-work: the Linux and macOS CI failure since 05-70, the empty library location after a classic restore, the missing tray notice line, the doubly logged crash panic and the R4 runbook pattern.**

## Performance

- **Duration:** about 80 min wall. Task 1 (this executor) about 28 min (14:22:20Z to 14:50Z): two release builds, U1, the Linux container (about 5 min, warm volumes), M1 and M2. The maintainer's run, T0 2026-12-10T15:17:06Z to the stop 15:35:12Z, was driven by the orchestrator; Task 3 (M3, docs, SUMMARY) about 6 min.
- **Tasks:** 3 (Task 1 by this executor; Task 2 and the maintainer steps of Task 3 by the orchestrator with the maintainer; the unattended part of Task 3 by this executor).
- **Files modified:** 3 committed (MEASUREMENTS, FEATURES, the Portal review file); everything else was written under target/ only.

## Accomplishments

- Task 1: U0..U4 on HEAD a07dc6a5; `cargo xtask ci` exit 0 (3879 passed, 0 failed, 139 ignored); the Linux container ran clippy clean and 3694 tests with 1 failure; `cargo deny check` ok.
- The maintainer's run covered R1..R9, TR and PP. R1..R8 each ended with the exact label "tamam"; R9 ended with "sorun var" (the tray tooltip had no notice text).
- M1..M3 measured and written into docs/MEASUREMENTS.md; the FEATURES rows and the Portal Turkish review marks are updated.
- No real Soferity write: G2 found no post, publish or report line with status=200 and no post line except the crash-test exception attempt to 127.0.0.1:9. The real `%APPDATA%\Sucrose` had 0 files newer than T0, the real library 0 changes, and the HKCU Run key and the \Sucrose\ tasks are unchanged (the orchestrator's baseline and `startup-state.sh after`: "PASS: no startup entry changed").

## Task 1 proofs (release build of HEAD a07dc6a5, scratch under target/round-d*, logs in target/round-d-proofs)

| Step | Outcome | Evidence |
|---|---|---|
| U0 | passed | scratch of earlier plans with the Round D names removed, stamp touched; HEAD a07dc6a5 and SUMMARYs 05-55..05-74 present; `cargo build --release -p sucrose -p sucrose-portal` exit 0; the crash-test build into target/crash-test exit 0 |
| U1 | passed | `cargo xtask ci` exit 0, 3879 passed 0 failed 139 ignored (U1-1.log); `localize --check` exit 0, only "is current" lines; sucrose-http 69; sucrose-core 184; sucrose-config 103; sucrose-ipc 128; `sucrose --bins` 1125; `--test portal -- --test-threads=1` 57; sucrose-platform 327; sucrose-portal 885; no FAILED line in any log. The exact-name check (U1-names.txt): 129 names, 129 ok, 0 MISSING |
| U2 | Linux FAIL (one test), deny passed | Linux container: `rustc 1.100.1`, clippy -D warnings finished, 3694 passed 1 failed: `settings::system::tests::system_the_backup_is_offered_as_sucrose_backup_with_the_date` (apps/sucrose-portal/src/settings/system.rs:1462, left "C:\\Backups\\Sucrose-Backup-20261209.zip" right "Sucrose-Backup-20261209.zip": `backup_name` splits only on the host separator); `cargo deny check`: "advisories ok, bans ok, licenses ok, sources ok". `Cargo.lock` since f2762482 gains only the dependency lines interprocess, zip, sucrose-core and serde, no package. CI: `gh run list --branch develop-rust --limit 3` shows the Rust workflow failed on the pushes of 05-73, 05-72 and 05-70; the 05-73 run: fmt, deny and the three Windows checks success, ubuntu-latest, ubuntu-24.04-arm and macos-latest failed on that same test (875 passed, 1 failed) |
| U3 | M1 and M2 recorded | M1: 12 `cycling changed` lines in 120 s; M2: 25 `system sizes measured` lines in 60 s; see Measurements |
| U4 | passed, with edits | scratch data written (consent unanswered, Discord off, `Setting/Objectionable.json` sentinel, `out/`); classic copy in target/round-d-classic; a 12 s run on an answered copy placed a wallpaper (`selected theme` and `wallpaper placed` for gif-anim), the copy deleted; the privacy policy has exactly 2 placeholders; see the deviations |

The Task 1 verify command printed VERIFY-PASS. `git status --porcelain` showed no change at the end of Task 1.

## Ready gate (Task 2)

Presented by the orchestrator in Turkish with the step map. Reply, verbatim: "Başla" (English: Start; the C# app was closed) at 2026-12-10T15:16:47Z. T0 = 2026-12-10T15:17:06Z; the release Portal was started with focus on target\round-d. Marks (UTC): R1-start 15:17:27 (R1 and R2 were asked together, no R2-start mark), R3-start 15:19:07, R4-start 15:22:21, R5-start 15:23:42, R6-start 15:24:19, R7-start 15:25:44, R8-start 15:29:02, R9-start 15:30:54, run end 15:35:12. The full record is target/round-d-probe/run-record.md.

## Task 3: the maintainer's run

| Step | Reply (verbatim, English) | Read-only check |
|---|---|---|
| R1 | "tamam" (ok) | PASS: ConsentAnswered true, both data switches false, installation ID created once, no post line |
| R2 | "tamam" (ok) | PASS: the ID changed and is a version 4 GUID, neither ID appears in a log, switches still off |
| R3 | "tamam" (ok) | PASS: 9 `cycling changed` lines, the last 89 s after the first, exclusion list 1 folder, Sequential, cycling off at the end, `module off name="cycling"` |
| R4 | "tamam" (ok) | the check FAILED only on its own pattern (see Deviations); log: `discord connected pipe=0` 15:22:57.240, presence sent 15:22:57.371, presence cleared and `module off name=discord` 15:23:20.776; `Hook.DiscordConnect` false again |
| R5 | "tamam" (ok) | PASS: `log bundle written`; the zip in out/ holds 3 log files and `Setting/Sucrose.json`, no Objectionable.json; the sentinel is still in the data folder |
| R6 | "tamam" (ok) | PASS: `store cache cleared`, `library cleared themes=3 failed=0`, no theme folder left |
| R7 | "tamam" (ok) | FAIL (one real, one pattern): settings backed up, settings reset, `settings restored source="zip"` then `source="folder"` (the check expected another word, a pattern error); no startup line; non-OS values taken from the classic copy (key names: Backgroundog.NetworkAdapter, Backgroundog.GraphicAdapter, Cycling.TransitionTime, Cycling.TransitionType); **real FAIL: Library.Location empty after the classic restore** |
| R8 | "tamam" (ok) | PASS: crash dialog shown reporting=on, `crash report saved`, exactly one report (UserName "-", Sid the installation ID), the crash-test service's `exception post failed ... kind=Unreachable`, no status=200 |
| R9 | first a free-text reply "bu kısmı anlamadım? bildirim alanı neresi?" (English: I did not understand this part; where is the notification area?), treated as a request to explain, not a stop; the orchestrator explained the taskbar tray by the clock and asked again; then "sorun var" (there is a problem); description, chosen label: "İpucu metni yoktu" (the tooltip text was not there) | log PASS: `service notice pending` once (`report_saved=false`), Portal banner shown, `notice dismissed kind=Service`; the first check run came before the Dismiss and failed on that line, the second passed. The maintainer saw no notice line in the tray icon tooltip |
| TR | "Türkçe tamam" (Turkish OK) | the Portal Turkish review marks cleared |
| PP | "sonra" (later) | both placeholders stay |

Round D replies were recorded by the orchestrator; the "bitti" answer is not in the record (the run ended with PP).

### Log checks G1..G8 (target/round-d-logs, copied after stop.sh)

| Check | Outcome |
|---|---|
| G1 | **FAIL** (two sub-lines): the Portal log has two `panicked` lines, the crash-test panic (crash.rs:274:9, note=crash test, 15:29:11.236Z) and 26 ms later a second at library/core/src/panicking.rs:225:5, the abort of a panic that cannot unwind (the first panic unwound into an extern GPUI/Windows callback). Both are logged at ERROR, so "no ERROR line" fails with 2 lines. The crash process had already started and the report was saved, so the behavior the user sees worked |
| G2 | PASS: no status=200 write line; no post line except the crash-test exception attempt |
| G3 | PASS: 9 `cycling changed` |
| G4 | **FAIL as written, passed by the log** (same pattern error as R4) |
| G5, G6, G7, G8 | PASS (G6: both restored lines, source zip and folder) |

## Measurements (docs/MEASUREMENTS.md, "Round D services")

- **M1** (service, cycling every 10 s, 120 s, no warm-up, scratch of 3 playable themes): service 21.8 MB working set (peak 21.9), 7.2 MB private; renderer 162.9 MB (peak 172.7), 253.5 MB private; totals 184.8 MB working set, 260.8 MB private, CPU 0.39 % (peak 2.73 %), GPU 9.8 % (RTX 3050), 12 `cycling changed`.
- **M2** (Portal on the System page, 60 s): working set median 106.3 MB (peak 106.5), private median 83.7 MB (peak 83.9); 25 `system sizes measured` about 3 s apart.
- **M3** (Portal in Turkish on the library after the run, on target/round-d-m1 with the 3 fixture themes and Library Preview on, because the run's own library is empty after R6): working set median 113.5 MB (peak 115.9), private median 89.2 MB (peak 91.7), against 124.9 and 101.9 MB in Round C (39 themes). Nothing looks wrong; no finding for /gsd-debug from the numbers.

## Requirement parts x proof (outcomes)

| Requirement: part | Outcome |
|---|---|
| SVC-01: interval, order, exclusions, several monitors (D-20), the clock under a rule (D-21), the dialog | U1 names all ok; R3 passed, G3 passed. D-20 on two monitors and D-21 rest on U1 model tests (backstop) |
| SVC-02: presence as legacy, Canary and reconnects | U1 names all ok; R4 and G4 passed by the log, the fixed pattern was wrong (Deviations). Canary rests on the fake-pipe test |
| SVC-05: nothing before the answer, the dialog, notices, Exception post | U1 names all ok; R8 passed; R9 the log passed but the maintainer reported no tray tooltip notice; G1 failed; G2 and G8 passed. The real-server acceptance is not checked (case 2) |
| SVC-06: consent, installation ID, payloads | U1 names all ok; R1, R2 passed; G2 passed. The real-server acceptance is not checked (case 2) |
| SVC-07: logs, bundle, Clear Logs | U1 names all ok; R5 and G5 passed; Clear Logs rests on U1 (machine only) |
| SVC-08: back up, restore, reset, clears | U1 names all ok; R6, G6, G7 passed; **R7 FAIL: Library.Location empty after the classic restore** |
| LIB-05: Add to Cycle, Remove from Cycle | U1 names all ok; R3 passed |
| TRAY-02 (partial), UI-04 (partial) | U1 ok, R3 and R5 / R2, R6, R7 recorded, never marked |
| D-22 Turkish review | "Türkçe tamam": Portal marks cleared |
| D-45 privacy placeholders | "sonra": deferred |

## Marks by the Complete rule

- **Complete (case 1):** SVC-01, SVC-02, SVC-07, LIB-05 (listed in `requirements-completed`).
- **SVC-08 (case 2):** the run finished, but a proof measured a FAIL: R7 "Library.Location is the scratch library", after the classic restore the location was empty. Left out of `requirements-completed`, `status: complete` (the run finished), flagged for /gsd-verify-work.
- **SVC-05 (case 2):** real-server acceptance of the Exception post not checked (maintainer, 2026-12-09); also the R9 step ended "sorun var" and G1 measured a FAIL. Left out; flagged.
- **SVC-06 (case 2):** real-server acceptance of the Online and Analytic payloads not checked (maintainer, 2026-12-09); every other proof passed. Left out; flagged.
- **TRAY-02, UI-04:** partial, never marked in Round D (Round E).

## Task Commits

1. **Task 1:** no commit (writes only under target/).
2. **Task 3 documents:** `c2fa41c0` (docs): MEASUREMENTS rows and paragraph, FEATURES statuses, the Portal Turkish review clear.

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md, ROADMAP.md and REQUIREMENTS.md.

## Files Created/Modified

- `docs/MEASUREMENTS.md` - M1, M2, M3 rows and "Round D services, reading the numbers."
- `docs/FEATURES.md` - cycling, Discord, card menu (LIB-05) and logs rows to ✅; the crash, telemetry, consent and backup rows stay 🟨 with the open part named
- `apps/sucrose-portal/translation-review.yml` - 452 Turkish review marks cleared

## Decisions Made

See key-decisions. No new decision entry in docs/DECISIONS.md (D-062 stays the last Round D entry).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] U1-7 command error.** `cargo test -p sucrose --lib --bins` failed with "no library targets found in package `sucrose`" (a command error of mine, exit 101). The log is kept as U1-7a-harness-error.log and U1-7 was re-run as `--bins` (1125 passed).

**2. [Rule 1 - Plan assumption] The library had 8 themes, not 3.** `synth-library --count 3 --media-fixtures` writes 8 valid themes and 2 corrupt ones; the plan's texts say "3" (R6, `themes=3`). I pruned target/round-d/Library (scratch) to the three playable fixtures gif-anim, apng-anim and webp-anim and set `Library.Selected="gif-anim"` (05-63: with nothing selected cycling places no wallpaper). Only 3 themes went to the Recycle Bin. M1 and M2 used the same pruning.

**3. [Rule 2 - Safety] The classic copy.** The real Setting folder also holds the Rust `Sucrose.json` and `Sucrose.json.bak`; I copied only the 13 classic C# files (never Objectionable.json, never the Rust files). The classic files nest their values under `Properties`. Beyond the plan's three edits (Library location, Discord off, RunStartup 0) I set TelemetryData and ExceptionData false, Library.Selected gif-anim and Cycling.Active false in the copy only.

**4. [Rule 2 - Safety] R8's reporting switch.** The agent turned `General.ExceptionData` on and off in the scratch file while no process ran (r8-start.sh, r8-back.sh), instead of the maintainer clicking it on the release build, so the release service could never hold a saved report with reporting on. Every stop also removes the scratch `ServiceRunning` marker so only R9 raises the service notice.

**5. [Plan wording] R3 interval.** The maintainer set the interval to 600 s after the first automatic change so later changes in the step are the tray choice (checks.py asks for at least two `cycling changed` lines).

**6. [Plan wording] G2 pattern.** The plan's regex misses `download post sent status=200` and `search post sent status=200`; checks.py uses `(online|analytic|exception|download|search) post[^\n]*status=200`.

**7. [Plan wording] R4 and G4 expected "discord disconnected".** The code logs `discord disconnected` only on a pipe error (discord.rs:760 and 771); a switch-off logs `discord presence cleared` and `module off name=discord`. The check failed on its own pattern; the log proves connect, presence and clear. R4 and G4 are counted as passed on that evidence (orchestrator instruction), and the wrong pattern is recorded here.

**8. [Plan wording] R7 expected the restored source word.** The check expected another word for the classic folder; the log says `source="zip"` then `source="folder"`.

**9. [Plan wording] M3 library.** The run's library is empty after R6, so M3 ran on target/round-d-m1 (3 fixture themes, Culture TR, Library Preview on).

**10. [Missing file] task3-start.stamp.** The orchestrator marked T0 in marks.txt and did not touch the stamp the plan's verify reads; I created target/round-d-probe/task3-start.stamp with T0's time (15:17:06Z) so the "newer than the stamp" test of the verify means what it says; the rest of the Task 3 verify passes.

**11. [Orchestrator] CI and the Linux test.** The Linux and macOS CI failure of 05-70 is recorded, not fixed here; the orchestrator fixes it after this plan.

---

**Total deviations:** 11 (1 command error, 2 safety additions, 1 plan assumption, 7 plan wording or process notes). **Impact:** none on the proofs themselves; the R4, G4 and R7-source patterns were wrong in my runbook, the plan's G4 text was wrong.

## Issues Encountered

- R7's library location, the R9 tray tooltip and G1's double panic are real findings (below).
- The first R9 answer was a question, not a label; it was answered and R9 asked again, as the run rules allow for a clarification, and the recorded answer is the "sorun var" that followed.
- E: had 57 GB free at the end of Task 1.

## Open findings for /gsd-verify-work

New in this plan (the maintainer decides; none is fixed here):

1. **R7, SVC-08:** after the classic restore `Library.Location` was EMPTY. Verified in code: `migrate(folder, data_dir)` (apps/sucrose/src/backup.rs:301) leaves the location empty when it equals `<legacy_root>/Library` (crates/sucrose-config/src/migrate.rs:143) and the restore passes the data folder as legacy_root, but at run time an empty location resolves to `legacy_data_dir()/Library`, which ignores `SUCROSE_DATA_DIR` (crates/sucrose-core/src/paths.rs:67). In a normal install both are the same folder, so no user impact; under `SUCROSE_DATA_DIR` the scratch service pointed at the real default library (read-only use). The orchestrator stopped the apps after R7 and set the scratch location explicitly before R8; 0 real files changed.
2. **R9, SVC-05:** the tray icon tooltip showed no service-notice line ("İpucu metni yoktu"); the banner and Dismiss worked. Hypothesis for /gsd-debug: the Windows tray tooltip limit (NOTIFYICONDATA szTip, 128 UTF-16 units) cuts the appended line off.
3. **G1, SVC-05:** every panic inside a GPUI callback is logged twice (the first panic unwinds into an extern callback and Rust aborts with a second panic at core/src/panicking.rs:225:5); the crash dialog and report still worked.
4. **CI:** Rust CI on develop-rust is red on Linux, Linux-arm and macOS since 05-70 (`system_the_backup_is_offered_as_sucrose_backup_with_the_date`, `backup_name` splits only on the host separator); Windows green. The orchestrator fixes it after this plan.
5. **R4/G4 runbook pattern** (deviation 7) and the plan's G2, R7 patterns are plan-text defects, not product defects.
6. **PP:** both privacy placeholders remain (D-45).
7. **SVC-05 and SVC-06** need the real-server acceptance of the Exception, Online and Analytic payloads at a later /gsd-verify-work.

Carried from Round D plans (the orchestrator's list):

- 05-60: Clear Logs dates "today" in UTC and takes the keep list when the request is accepted, not when the job runs (possible deletion of a file created in between).
- 05-61: report helpers and the GUID maker copied from apps/sucrose into the Portal; crash dialog title bar shows minimize/maximize although not resizable.
- 05-62: no test for a real renderer crash loop, end-of-pass tray re-show, clean-exit marker removal by a running service; tray tooltip, banners, WM_ENDSESSION not seen on screen (the tray tooltip was seen now: finding 2); Create Log Bundle has no confirmation toast until 05-70.
- 05-63: Own/Same/Target not run on two monitors; unplayable synthetic media stays a cycling candidate (legacy); plan verify needed Library.Selected.
- 05-64: live rule to cycling pause wiring only read.
- 05-66: Discord safety reviewed (real base only in production code; tests use for_test; harness DiscordConnect=false; only start_migrated caller is ignored).
- 05-67: live restore with a wallpaper playing not run; restoring Properties closes an open property editor; a reset leaves the library location empty, so a test service may list the default library under the real legacy data folder read-only (finding 1 shows the same cause after a classic restore).
- 05-68 (maintainer decision): Clear Cache empties all of Cache, including Cache/Report, so crash reports still waiting for consent or upload are deleted (plan truth). Also: Clear Library removes DisplayAssignments entries instead of emptying Theme; clears share the library-move state (tray Exit ignored meanwhile); not run: Clear Library into the real Recycle Bin (this run cleared the 3 scratch themes into it), Clear Library while its wallpaper plays (this run cleared with the wallpaper playing, "tamam", but not read back), quit while a clear waits.
- 05-69: real clears from the page against a real service: only Clear Store Cache and Clear Library ran; Clear Cache and Clear Logs from the page did not; page not seen in ar/he or +40 % pseudo-locale; Clear Logs "current run kept" holds except a process start or UTC midnight between accept and delete.
- debug cycling-cache-misses-theme (b0ad7c4f): the tray Open Wallpaper StartableCheck memo stays stale when a missing selected theme is installed from the store with Auto Start off, and after a Clear Library that stops no wallpaper; tray_state and the Portal view each call cycle_input per event (stamp read twice).

## Names later plans rely on

No source name was added or renamed. The runbook scripts and checks.py under target/round-d-probe/ are scratch and not committed.

## Known Stubs

None.

## Threat Flags

None. T-05-152 held (no status=200 write; the crash-test service wrote only to 127.0.0.1:9); T-05-153 held (Discord switched off after R4, checked in the settings); T-05-154 held (only target/ written; the real data had 0 changes).

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

Round E (installer, updater, SVC-03, SVC-04, TRAY-02 and UI-04 completion) can start after the CI fix. Not run here: macOS and Linux apps, two monitors (D-20), the real Soferity acceptance, Clear Cache and Clear Logs from the page on a real service, the crash dialog at 150 % scaling and on mixed DPI, Arabic and Hebrew on screen.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-10*

## Self-Check: PASSED

Found: docs/MEASUREMENTS.md, docs/FEATURES.md, apps/sucrose-portal/translation-review.yml, the run record, U1-names.txt, round-d.log, round-d-m3-library.json; commit c2fa41c0 is an ancestor of HEAD.
