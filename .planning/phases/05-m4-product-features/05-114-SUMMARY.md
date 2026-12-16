---
phase: 05-m4-product-features
plan: 114
subsystem: lockscreen
tags: [lock-screen, windows-sandbox, logonui, checkpoint, measurement, desk-10]
requires:
  - phase: 05-m4-product-features
    provides: "05-113 cargo xtask sandbox --trial round-f-early, the DLL in the package, xtask lockscreen apply/remove/status; 05-109..05-112 the production sucrose_lockscreen.dll and the elevated helper"
provides:
  - "The first real run of the production lock screen DLL inside LogonUI (Windows Sandbox 26100.9974): real H.264 and GIF frames decoded and shown, sound on and off, Off removes the provider keys and the folder, no crash"
  - "One FAIL of the clean unlock: two of three live locks (E3 GIF, E4 video with sound) end without the DLL's end line in the log, and Status.json end stays null on all three (hand-off to /gsd-debug)"
  - "An early LogonUI measurement row in docs/MEASUREMENTS.md"
  - "xtask.exe linked with the static VC++ runtime and a generator guard against a program that imports it; step files whose exit codes are compared as text"
affects: [05-115, 05-122]
actuals:
  tokens: 6500
  tasks: 4
  commits: 4
plan_head_before: 80c73cc196843ed67ced9c1360a7b06ed346b5e6
plan_head_after: eb8e1de80d840e2fe457ac8ae9ac6926a762e655
tech-stack:
  added: []
  patterns: ["a step file reads the exit code into a variable and compares it as text, never with if errorlevel (a negative NTSTATUS passes it)", "the trial generator refuses a program whose import table names the VC++ runtime"]
key-files:
  created:
    - xtask/build.rs
  modified:
    - xtask/src/sandbox.rs
    - xtask/src/pe_imports.rs
    - docs/ARCHITECTURE.md
    - docs/MEASUREMENTS.md
key-decisions:
  - "xtask links the static VC++ runtime for every windows-msvc build (not only the trial's copy): one binary for CI and the trial, the same link arguments as the elevated helper"
  - "The maintainer chose Düzelt: Round F stops for a /gsd-debug session on the missing end lines before 05-115"
requirements-completed: []
coverage:
  - id: D1
    description: "Real Video and GIF frames are decoded and shown on a real lock screen by the production DLL (S2): elements found on build 26100, hardware decoder for the H.264 video and the tone video, gif decoder for the GIF"
    requirement: DESK-10
    verification:
      - kind: other
        ref: "check-114.sh C-b E2, E3, E4 (Status.json elements=found plus the decoder, and the decoder: log line for the videos)"
        status: pass
    human_judgment: true
    rationale: "What the lock screen looked like (a moving video behind the clock, the GIF with its bars) was judged by the maintainer's own eyes: tamam for E2, E3 and E4; no automation reads the screen"
  - id: D2
    description: "Each live lock ends cleanly at the unlock: no error line and the DLL's end line in the lock's own slice of the log"
    requirement: DESK-10
    verification:
      - kind: other
        ref: "check-114.sh C-a E2 (pass), E3 (FAIL end not observed), E4 (FAIL end not observed)"
        status: fail
    human_judgment: true
    rationale: "Two of three locks have no end line; the cause is not known and is handed to /gsd-debug (Task 4: Düzelt)"
  - id: D3
    description: "Mute off starts the sound (audio: started) and the muted video logs audio: muted"
    requirement: DESK-10
    verification:
      - kind: other
        ref: "check-114.sh C-c E2 (audio: muted), E4 (audio: started)"
        status: pass
    human_judgment: true
    rationale: "Whether the tone was heard was not asked of the maintainer (they cannot judge by ear, and the plan says they need not); the log lines prove the audio path started, not its loudness"
  - id: D4
    description: "Off (lockscreen remove) removes both provider keys and the install folder, and the lock after Off shows no DLL"
    requirement: DESK-10
    verification:
      - kind: other
        ref: "check-114.sh C-d E5 (exit code 0, folder-absent.txt, no provider-*-present.txt, provider-checked.txt)"
        status: pass
    human_judgment: false
  - id: D5
    description: "No Application Error 1000/1001/1002 and no WER folder naming LogonUI or sucrose_lockscreen after all locks"
    requirement: DESK-10
    verification:
      - kind: other
        ref: "check-114.sh C-e E6 (application-events.txt is one blank line, wer-folders.txt one blank line)"
        status: pass
    human_judgment: false
  - id: D6
    description: "The early trial generator refuses a VC++-runtime import by name, compares exit codes as text, never locks after a failed apply, and step 1 works for a plain double-click"
    verification:
      - kind: unit
        ref: "xtask sandbox::tests::{a_program_that_imports_the_vc_runtime_is_refused_by_name_and_nothing_is_written, a_failed_apply_or_remove_stops_a_lock_step_before_the_countdown_and_the_lock, the_round_f_early_prep_elevates_itself_and_every_lock_step_records_the_provider_keys}"
        status: pass
    human_judgment: false
duration: 51min
completed: 2026-12-16
status: complete
---

# Phase 5 Plan 114: The early Sandbox run of the production lock screen DLL Summary

**The production credential-provider DLL decoded and showed a real H.264 video, a GIF and a video with sound inside LogonUI in Windows Sandbox 26100.9974 and Off removed it cleanly, but two of the three live locks (GIF, video with sound) end without the DLL's end line, so the clean-unlock check FAILED twice and the maintainer chose Düzelt: Round F stops for a /gsd-debug session before 05-115.**

## Performance

- **Duration:** 51 min of agent time (the maintainer's two runs are inside it)
- **Started:** 2026-12-16T20:29Z
- **Completed:** 2026-12-16T21:21Z
- **Tasks:** 4 (Task 1 auto, Tasks 2 and 3 checkpoints, Task 4 the decision)
- **Files modified:** 5 (1 new): xtask/build.rs, xtask/src/sandbox.rs, xtask/src/pe_imports.rs, docs/ARCHITECTURE.md, docs/MEASUREMENTS.md

## Accomplishments

- **Task 1:** `cargo xtask ci` exit 0 (4376 passed, 0 failed), the release build of `sucrose-elevate`, `sucrose-lockscreen` and `xtask`, the media (an 8 s 1280x720 30 fps H.264 clip with a 440 Hz tone by ffmpeg, `tone.avi` and `anim.gif` of `synth-library --media-fixtures`), the trial `target/sandbox/round-f-early/` with an empty `out` folder. Build of the run: HEAD `33511f6ed413d9fb4d148ce453fb06f1113f780a`; `sucrose_lockscreen.dll` sha256 `5308b265e8535ef40ad66c98f4827b6ad3a9af6c9eccb46bd34c4765aaebfde3`; `sucrose-elevate.exe` `563150d2601c1a296deb83fd1f1085495a4894da767590ac4a6707bddbd05c2e`; `xtask.exe` `8a511a3fd072b9e109bb35239c333c344e83c8844d65422ea5b74096539a545e`. The DLL and the helper are the same bytes in both runs; only xtask changed between them.
- **Tasks 2 and 3 (run 2):** E1 to E6 ran in the Sandbox; every step answered `tamam`; checks C-a..C-e are below. Run 2 was the second attempt: run 1 failed in the trial harness (next section).
- **Task 4:** two FAILs of C-a; the maintainer answered `Düzelt`.
- **Measurement:** the `| Round F early (05-114):` row in `docs/MEASUREMENTS.md`.

## Task Commits

1. **Task 1 (deviation fix, before run 1):** `e8170ff2` fix(05-114): the early Sandbox prep step elevates itself and every lock step records the provider keys
2. **Run 1 fix (static runtime):** `1cf37c9c` fix(05-114): xtask.exe links the static VC++ runtime on windows-msvc
3. **Run 1 fix (generator, exit codes):** `33511f6e` fix(05-114): the early trial refuses a program that imports the VC++ runtime and a failed apply never locks
4. **Task 3 measurement:** `eb8e1de8` docs(05-114): the early LogonUI measurement of the production lock screen DLL in Windows Sandbox

**Plan metadata:** the SUMMARY commit follows this file. `commits: 4` is measured (`git rev-list --count plan_head_before..HEAD` at the write, before the SUMMARY commit).

## The two runs (replies verbatim, translations in brackets)

### Run 1 (harness failure, nothing about the DLL)

- Ready gate 20:43:27Z: "Başla" [start].
- E1 20:52:23Z: "xtask.exe sistem hatası adlı pencere açıldı ve vcruntime140.dll bulunamadı dedi." [a window titled "xtask.exe - System Error" opened and said vcruntime140.dll was not found].
- E2, E3, E4: "atla" [skip]. E6: "atla" [skip].
- E5 20:54:22Z: "vcruntime hatası verdi fakat kilitlendi windows" [it gave the vcruntime error but Windows locked anyway].
- After the orchestrator explained the cause the maintainer answered "Düzelt ve tekrar dene" [fix and retry] at 20:56Z. That answer was the go-ahead for run 2; no separate ready gate was asked, so it is also recorded as the Task 2 reply for run 2, with "Başla" as the original gate reply.
- Checks run on the run-1 out folder: E1 `S-1 FAIL net user did not report success` quoting `Komut başarıyla tamamlandı.` (the Sandbox is Turkish; net user DID succeed, the check matched English text); E2/E3/E4/E6 `no out folder`; E5 `C-d FAIL lock-remove exit code is not 0; the install folder is still there; the step did not record the provider keys`, `exitcode.txt` -1073741515 (0xC0000135, STATUS_DLL_NOT_FOUND); the sampler saw 0 LogonUI.exe processes. The run-1 evidence is kept in `target/round-f-proofs/run1-out` (not committed).

### Run 2 (the record of this plan)

- E1..E4 asked in one question window at 21:09:54Z and answered at 21:15:30Z; E5 and E6 asked at 21:15:35Z and answered at 21:17:06Z. Each question held the step's Turkish instructions and the options tamam / sorun var / atla.
- E1 "tamam" [ok], E2 "tamam", E3 "tamam", E4 "tamam", E5 "tamam", E6 "tamam".
- Decision (Task 4) at 21:17:51Z: "Düzelt" [fix], asked at 21:17:40Z with the labels Düzelt / Devam.
- The step record is `target/round-f-proofs/steps-114.txt` (E1..E6 labels, every check line, `D Düzelt`); the failed-check file `114-fails.txt` holds exactly the two C-a FAIL lines; run 1's replies are in `steps-114-run1.txt`. Both are scratch and not committed.

## Checks of run 2 (build 26100.9974, quoted lines from `out/<n>/`)

C-a is the clean-unlock decision on each lock's own slice of `LockScreen.log` (cut at the byte count in `log-before.txt`, error grep exit and end grep exit quoted).

| Check | Result | Evidence |
|---|---|---|
| S-1 E1 | PASS | 6 hashes ok, net user exit code 0, `xtask.exe lockscreen status` exit code 0; `status-before.txt`: provider, list key and folder all absent |
| C-a E2 | PASS | clean unlock (error grep exit 1, end grep exit 0, B=0, slice 546 bytes): `21:14:06.890 hook: the lock screen images went away (0x80004003)`, preceded by `21:14:06.890 hook: no XAML content yet; looking again every second` |
| C-b E2 | PASS | `elements=found decoder=hardware end=None build=26100.9974`; `21:13:40.454 hook: decoder: hardware, first frame after 937 ms` |
| C-c E2 | PASS | `21:13:40.450 hook: audio: muted` |
| C-a E3 | **FAIL** end not observed | error grep exit 1, end grep exit 1; the slice (272 bytes, B=546) ends: `21:14:26.884 hook: first tick on the UI thread; bitmap 960x518`, `21:14:26.885 hook: swapped LockLogonImage`, `21:14:26.886 hook: swapped SwapLockLogonImage`, `21:14:26.886 hook: first frame shown` |
| C-b E3 | PASS | `elements=found decoder=gif end=None build=26100.9974`; the GIF decoder writes no `decoder:` log line by design, so Status.json is the evidence |
| C-a E4 | **FAIL** end not observed | error grep exit 1, end grep exit 1; the slice (415 bytes, B=818) ends: `21:15:02.548 hook: audio: started`, `21:15:02.551 hook: decoder: hardware, first frame after 2783 ms`, `21:15:02.554 hook: cached the first frame`, `21:15:02.554 hook: first frame shown` |
| C-b E4 | PASS | `elements=found decoder=hardware end=None build=26100.9974`; `21:15:02.551 hook: decoder: hardware, first frame after 2783 ms` |
| C-c E4 | PASS | `21:15:02.548 hook: audio: started` |
| C-d E5 | PASS | `lockscreen remove: done`, exit code 0, `folder-absent.txt` "no install folder", no `provider-class-present.txt` or `provider-list-present.txt`, `provider-checked.txt` "checked"; `status-after.txt` of E6 agrees (provider, list key, folder, Config.json, Status.json, log all absent) |
| C-e E6 | PASS | no Application Error 1000/1001/1002 and no WER folder naming LogonUI or sucrose_lockscreen; the "1 filtered event lines" the script printed is one blank line (`application-events.txt` and `wer-folders.txt` are 2 bytes each), not an event |

Other facts read from the out folder: the unlock came 24 s (E2), 12 s (E3) and 19 s (E4) after LogonUI started (`logonui-end-seconds.txt`); `logonui-start-seconds.txt` was 0 for E2/E3 and E4; E2's `Config.json` is `kind video, fit cover, muted true, sync false` for the 3,211,851-byte clip whose sha256 equals the payload's; `Status.json` shows `end: null` on E2, E3 and E4 although E2's log has its end line.

## Measurement (docs/MEASUREMENTS.md)

LogonUI.exe peaks per lock (Sandbox numbers of the production DLL before the Portal exists, one run, 500 ms samples):

| Lock | Peak working set | Peak private | CPU over the lock |
|---|---|---|---|
| E2 video (Cover, muted) | 163.8 MiB | 136.4 MiB | 4.03 s over 27.3 s |
| E3 GIF (Fit) | 105.6 MiB | 61.7 MiB | 0.97 s over 15.9 s |
| E4 video with sound | 177.1 MiB | 146.6 MiB | 3.77 s over 22.7 s |
| E5 after Off (baseline, no DLL) | 87.9 MiB | 21.8 MiB | 0.66 s over 15.9 s |

The orchestrator's sampler output printed CPU as 4.000, 0.000, 3.000 and 0.000 s: the Turkish Sandbox writes the CPU time with a decimal comma, which split each row into seven CSV fields, so the parser kept only the whole seconds. I fixed `target/round-f-proofs/sampler-114.py` (seven fields mean seconds, fraction) and the row uses the corrected figures above; memory figures were never affected.

## Files Created/Modified

- `xtask/build.rs` - static VC++ runtime link arguments for windows-msvc bins (same as `apps/sucrose-elevate/build.rs`), a no-op elsewhere
- `xtask/src/sandbox.rs` - step files (step 1 elevation, exit-code handling, provider markers), `refuse_vc_runtime`, tests
- `xtask/src/pe_imports.rs` - the test image builder is `pub(crate)` so sandbox tests build fake programs
- `docs/ARCHITECTURE.md` - one sentence on the generator guard and the static runtime of xtask
- `docs/MEASUREMENTS.md` - the early LogonUI row

## Decisions Made

- xtask links the static runtime for every windows-msvc build rather than building a separate trial-only xtask: one binary for CI and the trial, and the import table of the payload binary is checked by the generator.
- No `docs/DECISIONS.md` entry (D-069 stays the last): nothing here is a new decision.
- Task 4: the maintainer answered `Düzelt`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Step 1 could not set the Sandbox password on a plain double-click, and the Off step recorded no provider keys**
- **Found during:** the static review before the first ready gate (05-113 had flagged the `net user` assumption)
- **Issue:** `net user` needs an elevated process; step 5 recorded only the folder, so C-d had no record of the provider keys.
- **Fix:** step 1 retries `net user` once through a UAC prompt inside the Sandbox; every lock step writes `provider-class-present.txt`, `provider-list-present.txt` and `provider-checked.txt` after its lock.
- **Files modified:** xtask/src/sandbox.rs
- **Committed in:** `e8170ff2`

**2. [Rule 3 - Blocking] `tools\xtask.exe` imported `VCRUNTIME140.dll` and did not start in the Sandbox (run 1)**
- **Found during:** the maintainer's run 1, step E1 (the system error window)
- **Issue:** only `xtask.exe` of the three payload binaries linked the dynamic VC++ runtime; the Sandbox has none.
- **Fix:** `xtask/build.rs` with the elevated helper's link arguments (bins only, windows-msvc only). The payload's three binaries pass `check-imports --no-vc-runtime`.
- **Files modified:** xtask/build.rs
- **Committed in:** `1cf37c9c`

**3. [Rule 1 - Bug] A failed apply did not stop the step, so run 1 locked the Sandbox anyway; the generator did not catch the import; step 1 judged net user by English text**
- **Found during:** run 1, step E5 (exit code -1073741515)
- **Issue:** `if errorlevel 1` is false for a negative NTSTATUS exit code; nothing refused a program with a VC++ runtime import; the Turkish Sandbox's "Komut başarıyla tamamlandı." did not match the English text check.
- **Fix:** every step reads `set RC=%ERRORLEVEL%` and compares `"%RC%"=="0"` as text; a failed apply or remove writes `done.txt` as `failed` with the exit code and never counts down or locks; step 1 records `net-user-exit.txt` and `status-exit.txt` and stops (without `done.txt`) when `xtask.exe lockscreen status` fails; `generate_early` refuses `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll` and `MSVCP140.dll` imports by name before writing anything; `check-114.sh` reports a failed step as a FAIL with its exit code and judges S-1 by exit codes.
- **Files modified:** xtask/src/sandbox.rs, xtask/src/pe_imports.rs, docs/ARCHITECTURE.md
- **Verification:** 24 sandbox tests and the whole xtask suite (251 passed) pass; `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check` and `cargo xtask ci` (4376 passed, 0 failed) pass; `test-check-114.sh` ALL OK (36 cases, including the failed-apply and exit-code S-1 cases and the real S1 spike log, which FAILs)
- **Committed in:** `33511f6e`

**4. [Rule 1 - Bug, scratch tool] The CPU column of the sampler parser lost the fraction in a Turkish Sandbox** (see Measurement); fixed in `target/round-f-proofs/sampler-114.py`, not committed.

---

**Total deviations:** 4 (3 committed fixes: 2 Rule 1, 1 Rule 3; 1 scratch-tool fix).
**Impact on plan:** run 1 was lost to the harness and cost the maintainer one extra run of about 10 minutes; the fixes are inside the trial generator and xtask's link setup, no product code changed.

## Issues Encountered

- **The clean unlock FAILED on E3 and E4** (the plan's own check; see the table). It is the plan's purpose to find this before more work builds on the DLL.
- **Run 1 harness failure** (above).
- The orchestrator's check script counted one blank line as "1 filtered event lines" in C-e; the file holds no event.

## Threat Flags

None: no new endpoint, auth path or file access beyond the plan's trial; everything ran inside Windows Sandbox with networking off and the payload mapped read-only.

## Known Stubs

None.

## What ran and what was only read

Ran: `cargo xtask ci` (twice before the last fix and once after it), the xtask tests, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`, the release build, the generator, the import checks of the three payload binaries, `check-114.sh` on synthetic folders (36 cases), run 1's and run 2's out folders and the sampler parser. Run by the maintainer in the Sandbox: E1..E6 twice (run 1 harness failure; run 2 as above). Only read, never run on the host: the `.wsb` and the step files (read as text), the Sandbox's records. The Linux and macOS Docker checks were not run here (CI covers them); the generator and `xtask/build.rs` are Windows-gated or target-gated, so those targets compile them as before. No `#[ignore]` test was run.

## Next Phase Readiness

**Not ready: 05-115 does not start before the end-of-lock fix.** The orchestrator runs `/gsd-debug` next with these facts (all from `out/2..4` of run 2, quoted above):

1. **E2** ended with `hook: the lock screen images went away (0x80004003)` (preceded by `hook: no XAML content yet; looking again every second`, same millisecond `21:14:06.890`), but its `Status.json` still says `"end": null`.
2. **E3 (GIF) and E4 (video with sound)** have no end line at all: each log stops at `hook: first frame shown` although LogonUI lived 12 s and 19 s after it started (`logonui-end-seconds.txt`), so the DLL logged nothing after the first frame on those two locks, not even `hook: no XAML content yet`.
3. **`Status.json` has `end: null` on all three live locks** (elements found, decoder hardware / gif / hardware).
4. No error vocabulary in any slice (`hook: error `, `restored `, `could not restore `, `session stopped (`, `hook: panic` all absent) and no crash: C-e passes, no Application Error 1000/1001/1002, no WER folder.
5. No periodic frame-rate line exists in these logs (the S1 spike logged `N frames in ... ms`), so the log cannot show whether frames kept coming between the first frame and the unlock; the maintainer saw moving frames (tamam) on all three.
6. Open questions, not investigated here: why the GIF and sound locks never reach the images-gone path (the lock session may end by LogonUI exiting before the next tick notices; the orchestrator's reading is that LogonUI ends after the unlock before the DLL's next tick), and why `Status.json end` is never written on a quiet end. 05-122's K1 uses the same clean-unlock rule, so the same two locks would fail there.

The scratch records are in `target/round-f-proofs/` (`steps-114.txt`, `114-fails.txt`, `check-114.sh`, `sampler-114.py`, `lock-114-E2.log`..`E4.log`, `run1-out`) and the run-2 Sandbox records in `target/sandbox/round-f-early/out/`.

## Names later plans rely on

- `xtask/build.rs` (static VC++ runtime for the bin, windows-msvc only); `sandbox::refuse_vc_runtime` (named error: "imports <library> and the Sandbox has no Visual C++ runtime"); `pe_imports::tests::image` (`pub(crate)`, builds a fake PE for tests).
- Step files of the round-f-early trial: variables `STATE` (`done` or `failed`) and `RC`; `done.txt` is three lines (`done` or `failed`, `exit code N`, the date); new files `net-user-exit.txt`, `status-exit.txt` (step 1) and `provider-class-present.txt`, `provider-list-present.txt`, `provider-checked.txt` (steps 2..5). 05-121 and 05-122 generate their trial from the same code.
- Tests: `sandbox::tests::a_program_that_imports_the_vc_runtime_is_refused_by_name_and_nothing_is_written`, `sandbox::tests::a_failed_apply_or_remove_stops_a_lock_step_before_the_countdown_and_the_lock`, `sandbox::tests::the_round_f_early_prep_elevates_itself_and_every_lock_step_records_the_provider_keys`.
- Scratch tools (not committed): `check-114.sh <step> [out-root]`, `sampler-114.py [csv]`, `test-check-114.sh` in `target/round-f-proofs/`.

## Self-Check: PASSED

- Files found: xtask/build.rs, xtask/src/sandbox.rs, xtask/src/pe_imports.rs, docs/MEASUREMENTS.md, docs/ARCHITECTURE.md, the step record, 114-fails.txt, check-114.sh, sampler-114.py, run1-out.
- Commits found: e8170ff2, 1cf37c9c, 33511f6e, eb8e1de8 (all ancestors of HEAD).
- The Task 3 and Task 4 verify commands both exit 0 (`VERIFY3_OK`, `VERIFY4_OK`).
- `git diff plan_head_before HEAD -- Cargo.lock` is empty: no new package.
- DESK-10 is not listed in `requirements-completed`; the failed check is flagged for /gsd-debug and for /gsd-verify-work (Complete rule, case 2).

## Addendum: run 3 after /gsd-debug lock-end-not-observed (2026-12-16)

Run 2's record above stays as it was: its two C-a FAILs (E3, E4) and the null `end` in Status.json were handed to `/gsd-debug` (session `.planning/debug/resolved/lock-end-not-observed.md`) and are resolved by this run.

**Cause and fix.** The DLL saw the unlock only on a UI-thread tick that made a XAML call (a frame write or the once-a-second scan) and through the 2 s / 30 s / 5 s waits, while LogonUI removes its XAML and ends its process within a fraction of a second: run 2's 33 ms H.264 frames caught it (E2), the 50 ms GIF (E3) and the 66 ms tone video (E4) did not. Status.json took its end only from a finished session, so E2's images-went-away line left `end: null`. Commits:
- `9e637951` fix(debug): Status.json records the end when the lock screen images go away
- `e871d00b` fix(debug): the lock screen DLL sees the unlock before LogonUI ends (a liveness probe at every tick and every other message of the UI thread, a tick every 10 ms, and a `WH_CALLWNDPROC` hook that reads the window's `WM_DESTROY` and hide)

No timer number, crash guard rule or pinned log line changed (no `docs/DECISIONS.md` entry). `cargo xtask ci` before the run: exit 0, 4387 passed, 0 failed.

**Build of run 3:** HEAD `e871d00b`, release; `sucrose_lockscreen.dll` sha256 `74987ba3cf3ce6f92d86a73cbd1f6ce24be795deb7facc1dd7658bbb0933517c`; `sucrose-elevate.exe` `563150d2601c1a296deb83fd1f1085495a4894da767590ac4a6707bddbd05c2e` and `xtask.exe` `8a511a3fd072b9e109bb35239c333c344e83c8844d65422ea5b74096539a545e` are run 2's bytes. The trial was generated again as in Task 1 with an empty `out` folder (run 2's folder kept as `target/round-f-proofs/run2-out`); the payload hashes, `check-imports --no-vc-runtime` on the three payload programs and `test-check-114.sh` (ALL OK) were checked before the run.

**Replies (verbatim, translations in brackets).** E1..E4 were asked in one window at 22:12:34Z (each question held the Turkish steps and, new, that the picture must keep playing smoothly until the unlock, a freeze being `sorun var`) and answered at 22:16:22Z; E5 and E6 were asked at 22:16:26Z and answered at 22:18:40Z.
- E1 "tamam" [ok]
- E2 "tamam" [ok: it played smoothly until the unlock and the unlock worked]
- E3 "tamam" [ok: it played smoothly until the unlock and the unlock worked]
- E4 "tamam" [ok: it played smoothly until the unlock and the unlock worked]
- E5 "tamam" [ok]
- E6 "tamam" [ok]

**Checks of run 3** (`check-114.sh`, quoted lines from `out/<n>/`; step record `target/round-f-proofs/steps-114-run3.txt`, not committed):

| Check | Result | Evidence |
|---|---|---|
| S-1 E1 | PASS | 6 hashes ok, net user exit code 0, xtask.exe status exit code 0; provider, list key and folder absent |
| C-a E2 | PASS | clean unlock (error grep exit 1, end grep exit 0, B=0, slice 653 bytes): `22:15:23.577 hook: the lock screen images went away (0x80004003)`, `22:15:23.578 hook: the lock session ended (window gone)` |
| C-b E2 | PASS | `elements=found decoder=hardware end=quiet build=26100.9974`; `22:15:09.195 hook: decoder: hardware, first frame after 677 ms` |
| C-c E2 | PASS | `22:15:09.191 hook: audio: muted` |
| C-a E3 | PASS | clean unlock (error grep exit 1, end grep exit 0, B=653, slice 445 bytes): `22:15:43.892 hook: the lock screen images went away (0x80004003)`, `22:15:43.894 hook: the lock session ended (window gone)` |
| C-b E3 | PASS | `elements=found decoder=gif end=quiet build=26100.9974` |
| C-a E4 | PASS | clean unlock (error grep exit 1, end grep exit 0, B=1098, slice 668 bytes): `22:16:10.823 hook: the lock screen images went away (0x80004003)`, `22:16:10.825 hook: the lock session ended (window gone)` |
| C-b E4 | PASS | `elements=found decoder=hardware end=quiet build=26100.9974`; `22:15:59.212 hook: decoder: hardware, first frame after 3011 ms` |
| C-c E4 | PASS | `22:15:59.208 hook: audio: started` |
| C-d E5 | PASS | provider keys and `C:\Program Files\Sucrose\LockScreen` absent; `lockscreen remove: done`, exit code 0 |
| C-e E6 | PASS | no Application Error 1000/1001/1002 and no WER folder naming LogonUI or sucrose_lockscreen (the one filtered event line is blank) |

At every unlock the log has, within 2 ms, `hook: the lock screen images went away (0x80004003)`, `hook: the LogonUI window was hidden` and `hook: the lock session ended (window gone)` (E2 first also `hook: no XAML content yet; looking again every second`, its tick being a scan tick), and no line of the error vocabulary; Status.json says `"end": "quiet"` on E2, E3 and E4. So LogonUI's order on 26100 is: the XAML goes, then the window is hidden, then destroyed. E4 also logged `hook: re-attached LockLogonImage (LogonUI had set another source)` one second after its start (05-109's re-attach, not an error).

**Sampler (run 3, `sampler-114.py`):** four LogonUI.exe processes, one per lock. E2 video: peak working set 163.0 MiB, peak private 157.5 MiB, CPU 2.859 s over 14.9 s. E3 GIF: 103.0 MiB, 31.3 MiB, 1.312 s over 10.9 s. E4 video with sound: 183.8 MiB, 155.0 MiB, 3.266 s over 14.5 s. E5 after Off: 89.5 MiB, 23.2 MiB, 0.469 s over 4.6 s. sucrose-elevate: 8.8 MiB working set, 1.4 MiB private (2 samples). The locks were shorter than in run 2, and the cumulative CPU includes LogonUI's own start, so the CPU per second of the two runs cannot be compared to measure the cost of the 10 ms tick and the probe (one run each). The row is in `docs/MEASUREMENTS.md`.

**Result:** 05-114's checks C-a..C-e all PASS on run 3; the Task 4 decision "Düzelt" is closed, and Round F continues with 05-115. DESK-10 stays out of `requirements-completed` (only 05-122 marks it).
