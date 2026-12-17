---
phase: 05-m4-product-features
plan: 122
subsystem: lock-screen
tags: [lock-screen, sandbox, checkpoint, measurement, turkish-review, desk-10]
requires:
  - phase: 05-m4-product-features
    provides: "05-109..05-121: the lock screen DLL, the helper, the service worker, the Portal dialog, the still-image fallback, the uninstaller and updater steps, the 25-language texts, the final Sandbox trial generator"
provides:
  - "DESK-10 proven end to end: the Windows Sandbox flow F1..F8 on build 26100.9974 and the same flow (video, GIF, Off) on the maintainer's PC on build 26300.9974"
  - "LogonUI and Apply measurements (L1, L2, L3) in docs/MEASUREMENTS.md"
  - "The Turkish Round F review cleared after the maintainer's exact 'Türkçe tamam'"
affects: [verify-work]
actuals:
  tokens: 2900
  tasks: 5
  commits: 2
plan_head_before: ec149ab245a49e5dd5e0bb64af310210507aece3
plan_head_after: 8e7788f7
tech-stack:
  added: []
  patterns: ["per-lock log slices cut at log-before.txt's byte count (K1) in check-122.sh and pc-122.sh, scratch under target/round-f-proofs"]
key-files:
  created: []
  modified: [docs/MEASUREMENTS.md, docs/FEATURES.md, apps/sucrose-portal/translation-review.yml]
key-decisions:
  - "Complete rule case 1: every K check PASS (two of them by the orchestrator's adjudication, named below) and the PC part run with K1-PC and KP3 PASS, so DESK-10 is listed in requirements-completed"
requirements-completed: [DESK-10]
coverage:
  - id: D1
    description: "Live lock screen playback (H.264 video with sound, GIF with Fit, Sync with Desktop) ends cleanly at every unlock in Windows Sandbox and on the maintainer's PC"
    requirement: DESK-10
    verification:
      - kind: other
        ref: "target/round-f-proofs/check-122.sh 2/3/4 (K1 clean-unlock decision on each lock's own log slice) and pc-122.sh check (K1-PC P1, P2)"
        status: pass
    human_judgment: true
    rationale: "What the maintainer saw and heard (a moving video, bars around the GIF, the sound) is their reply, not a script result"
  - id: D2
    description: "Off unregisters the provider and removes the folder; the uninstaller does the same; the still-image fallback removes the provider and restores the earlier picture"
    requirement: DESK-10
    verification:
      - kind: other
        ref: "check-122.sh 5, 6, 7, 8 (K5, K6, K7, K6 F8) and pc-122.sh p3-after (KP3)"
        status: pass
    human_judgment: false
  - id: D3
    description: "No Application Error or WER report names LogonUI or sucrose_lockscreen during the Sandbox run"
    requirement: DESK-10
    verification:
      - kind: other
        ref: "check-122.sh 8 (K8)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The 15 Turkish Round F texts are accepted by the maintainer"
    verification: []
    human_judgment: true
    rationale: "Language quality is the maintainer's judgment; recorded as 'Türkçe tamam'"
duration: 2 sessions (Task 1 and the gate on 2026-12-17 02:19-05:50Z; the run 12:13-13:00Z; Tasks 3-5 after it)
completed: 2026-12-17
status: complete
---

# Phase 5 Plan 122: The final Round F checkpoint Summary

**DESK-10 is proven on a real lock screen: the installed package ran the whole flow in Windows Sandbox (build 26100.9974) and the same video, GIF and Off flow on the maintainer's PC (build 26300.9974), every live lock ended with the DLL's end line, nothing was left registered, and the 15 Turkish Round F texts were approved.**

## Performance

- **Tasks:** 5 (Task 1 unattended; Tasks 2, 3 and 4 were the maintainer's gated steps, relayed by the orchestrator; Task 5 here)
- **Files modified:** 3 committed (docs/MEASUREMENTS.md, docs/FEATURES.md, the Portal's review list); records under target/round-f-proofs (scratch, not committed)

## Accomplishments

- **Task 1:** `cargo xtask ci` exit 0 on HEAD a6a3d910; the engines fetched; `cargo xtask package --arch x86_64` (unsigned development package); the scratch library; `cargo xtask sandbox --trial round-f`; the release build for the PC part. The ready gate was returned with the step table, the check, sampler, TR-list and PC scripts (all scratch under target/round-f-proofs). Static review of the real generated folder (the .wsb and the nine step files as the maintainer runs them): no generator defect, so no `fix(05-122)` commit.
- **Tasks 3 and 4:** the run below. Task 3 also produced the MEASUREMENTS rows L1 and L2 and the reading paragraph, Task 4 the L3 row.
- **Task 5:** the FEATURES row ✅, this SUMMARY.

## Task Commits

1. **Task 3 (measurement rows, Turkish review cleared)** - `28247ea8` (docs)
2. **Task 5 (FEATURES row)** - `8e7788f7` (docs)

**Plan metadata:** the commit that carries this file. `commits: 2` is measured (`git rev-list --count ec149ab2..HEAD` before the SUMMARY commit; `ec149ab2` is the orchestrator's fix commit that was HEAD when Task 3's first commit was made; the plan started at a6a3d910 and Task 1 made no commit).

## The record

### Builds

- HEAD at Task 1: `a6a3d910dd9770b7c89c300c7fb3a6f2630611c6` (the package and the PC release build were both made from it; the orchestrator added `e2625d55` and `ec149ab2` test fixes after, which change no shipped code).
- Installer: `target/round-f-package/x86_64/Sucrose_Bundle_.NET_Framework_4.8_x64_26.11.22.1.exe`, SHA-256 `fffe1116cea05a620380212bba446b25cbea7141d297544dea589545d75fa5c8`.
- Package `sucrose_lockscreen.dll` `ccbc56090f06c06457ede3717a44717d209bb0d290093db207d50592e69a63d3`, `sucrose-elevate.exe` `f62fe149caaa39f258c14500c515a16dcfbe8ed8ed04d5027ffc908b79d23b81`, `sucrose.exe` `cdafe0fb…`, `sucrose-portal.exe` `6c74f6e6…`.
- PC release build (`target/release`, a6a3d910): dll `e51903d085395d346a1d8359d3d5075124a2d11bd2b65d012ac6e93e54ab9fad`, elevate `b6905543761ad66f31ea79fc73ac99b9852848df9bdb6a87de7520da4a3aef79`.
- Windows: Sandbox 10.0.26100.9974 (host build 26300); the PC `Microsoft Windows [Version 10.0.26300.9974]` read with `cmd.exe /c ver` at P0.

### Replies (verbatim, translation in brackets)

| Step | Reply | Window (2026-12-17 Z) |
|---|---|---|
| Ready gate | the 04:31Z question closed unanswered at the REPL 2 h limit; then "başla" [start] typed as a message | 12:13 |
| F1 | tamam [ok] | 12:32 |
| F2 | tamam [ok] | 12:32 |
| F3 | tamam [ok] | 12:32 |
| F4 | "bu adımı anlamadım. nasıl kilitte gif değil de masaüstünde seçili video oynayacak amk?" [I did not understand this step: how will the video selected on the desktop play on the lock instead of the GIF? (expletive)] free text, so the run paused and the orchestrator explained Sync with Desktop | 12:32 |
| F4 (clarified) | "videoyu masaüstünde görmemiştim çünkü performans ayarları videoyu kapatıyormuş. performans ayarlarını şuan hepsini de sürdür yaptım" [I had not seen the video on the desktop because the performance settings were stopping it; I have now set all of them to continue] | 12:35 |
| F5, F6, F7 | atla [skip] (not run in that window) | 12:35 |
| F4 (re-lock) | "Aynı video" [the same video as on the desktop] | 12:39 |
| F5 (attempt 1) | "gif ya da video oynuyor hala" [a GIF or video is still playing] | 12:39 |
| F6, F7 | atla [skip] | 12:39 |
| F5 (attempt 2, top switch named) | tamam [ok] | 12:49 |
| F6, F7, F8 | tamam [ok] each | 12:49 |
| TR | "Türkçe tamam" [Turkish is fine], exact label; no fixes | 12:54 |
| P0 | "Onay" [approved], after the silent-UAC note, the restore point request and the recovery commands | 12:54 |
| P1, P2, P3 | tamam [ok] each | 12:57, 12:59, 13:00 |

### Checks (raw lines from `check-122.sh` and `pc-122.sh`; full output in `target/round-f-proofs/run-record-122.json`)

- **S1 F1 PASS** 61 hashes ok, net user, library copy and install exit codes 0, keys pinned, a sucrose service process was running.
- **K1 F2 PASS** clean unlock (error grep exit 1, end grep exit 0, B=0, slice 639 bytes): `12:28:38.718 hook: the lock screen images went away (0x80004003)`, `12:28:38.721 hook: the lock session ended (window gone)`.
- **K2 F2 PASS** theme=video-file fit=cover muted=false kind=video; Status found/hardware/quiet, build 26100.9974; `hook: decoder: hardware, first frame after 2490 ms`, `hook: audio: started`; service `lock screen apply theme=video-file plan=apply` then `outcome=applied ms=229`; both provider keys present after the Apply.
- **K1 F3 PASS** (B=639, slice 445 bytes): `12:30:35.456 hook: the lock screen images went away (0x80004003)`, `12:30:35.458 hook: the lock session ended (window gone)`. **K3 F3 PASS** theme=gif-anim fit=fit kind=gif, Status found/gif/quiet, `outcome=applied ms=93`.
- **K4 F4:** the first run of the check raced the step file's own `done.txt` and printed FAIL (`LK F4 FAIL done.txt does not say done ()`, `K1 F4 FAIL missing or empty log (no LockScreen.log copy; B=1084)`); rerun after the step finished: **K1 F4 PASS** (B=1084, slice 636 bytes, ends `12:32:38.550`/`12:32:38.554`) and **K4 F4 PASS** theme=video-file fit=fit muted=true sync=true kind=video, Status found/hardware/quiet, `hook: audio: muted`. After the maintainer set the performance rules to continue and re-locked: **K1 F4 PASS** again (B=1720, slice 631 bytes, ends `12:37:10.233`/`12:37:10.236`) and **K4 F4 PASS** (first frame 518 ms).
- **K5 F5:** attempt 1 FAIL (12:37:52Z; the Apply carried enabled=true sync=false, so the Sync switch had been turned off instead of the top switch; all five key and folder markers were present; evidence kept in `target/round-f-proofs/122-F5-attempt1`); attempt 2 **PASS** both provider keys and `C:\Program Files\Sucrose\LockScreen` absent after Off, before and after the lock. (The final K5 output's "LockScreen.log grew by 2982 bytes" info line read the stale copy of attempt 1 and is not part of the verdict.)
- **K6 F6:** raw first line **FAIL DLL ran in still mode (slice 585 bytes)** (`12:45:39.049 hook: worker started` ...). **Orchestrator adjudication: PASS.** That slice was a stale copy: `out/6/LockScreen.log` was copied at 15:45:51 local by an earlier run of `6-lock.cmd` made before `6-still.cmd` (a live lock 12:45:39-12:45:51Z with a clean end). The still Apply (12:47:06Z, `plan=picture`) removed the provider and the folder; the second `6-lock.cmd` (lock 15:47:20-15:47:34 local, log-before 0, LogonUI 1.5 s) found the folder absent (`folder-absent.txt`), so no log existed to copy and no DLL could run. The other two K6 lines: **PASS** status `not_found` written, both keys absent after the still Apply and after the lock; **PASS** `lock picture previous saved from original file` (12:47:06Z). Step record line: `K6 F6 PASS (orchestrator adjudication: stale log copy, see SUMMARY)`.
- **K7 F7 PASS** keys and folder absent after the uninstall; `2026-12-17T12:49:11.714101Z INFO sucrose_setup::uninstall: uninstall done`.
- **K8 F8 PASS** no Application Error 1000/1001/1002 and no WER folder naming LogonUI or sucrose_lockscreen (1 filtered event line); sampler.csv 7823 rows. **K6 F8 PASS** `lock picture previous restored` (12:47:56Z): the earlier picture was set back.
- **PC:** **K1-PC P1 PASS** (B=0, slice 717 bytes; ends `12:57:36.273 hook: the lock screen images went away (0x80004003)`, `12:57:36.275 hook: the lock session ended (window gone)`); **K1-PC P2 PASS** (B=717, slice 1727 bytes, two sessions, both ended: `12:58:43.703`/`.705` and `12:59:18.400`/`.402`); **KP3 PASS** both provider keys and the folder absent after Off (`reg query` exit 1 and 1, folder absent). Status on the PC: build 26300.9974, elements found, decoder hardware (P1), gif (P2). P1 applied the `tone-video` card (an AVI video, hardware decoder, Cover), not `video-file`: still a video. The service (pid 16108), the second `sucrose` process (41128, killed with /T) and the Portal (41808) were stopped by id by the orchestrator; no Sucrose process was left, the two keys and the folder were absent afterwards and the real `%APPDATA%\Sucrose` got no new file.

### Complete rule

Case 1: every proof passed (K5 on its second attempt, K4 on a rerun, K6 by the orchestrator's adjudication) and the PC part ran with K1-PC and KP3 PASS, so `requirements-completed: [DESK-10]` and the FEATURES row is ✅. **For /gsd-verify-work:** the two adjudications (K5's repeat after the wrong switch, K6's stale copy) rest on the orchestrator's reading of the records; and one PC observation is unexplained (below). The F4 re-lock and the F5 and F6 order (the first `6-lock.cmd` before `6-still.cmd`) also departed from the plan's order.

### Measurements (rows L1, L2, L3 in docs/MEASUREMENTS.md)

- LogonUI in the Sandbox (peak working set / private bytes / CPU seconds): F2 video 170.2 / 157.5 MiB, 4.500 s; F3 GIF 103.4 / 31.4 MiB, 0.938 s; F4 Sync 166.5 / 133.1 MiB, 2.219 s; F5 baseline 88.2 / 25.1 MiB, 0.562 s; F6 still 88.0 / 24.0 MiB, 0.562 s. The Apply took 229 ms (service timer); portal 115.6 MiB, service 32.0 MiB in that window.
- On the PC: LogonUI peaks 274.1 / 217.6 MiB with the video, 142.1 / 86.0 MiB baseline; LogonUI's CPU time is unreadable for a normal account (the sampler read 0.000 s, which is not a measurement).

### Turkish review

The 15 `Portal.ThemeLockScreen.*` keys of the `tr:` section were shown with their English (target/round-f-proofs/tr-list-122.txt); the maintainer replied "Türkçe tamam" (exact label), no fixes. `cargo xtask localize --target portal --review-clear tr` removed the 15 marks (`^tr:` is gone from the review list; `--review-check` exits 0). Not run: the other 24 languages stay marked "machine translation, needs review" (D-22).

## Decisions Made

- Used the orchestrator's relayed adjudications for K5 and K6 and recorded the raw FAIL lines next to them rather than rewriting them.
- Did not add 26300 to `VERIFIED_BUILDS` (a code change outside this plan); the DLL found the elements there anyway.

## Deviations from Plan

### Auto-fixed Issues

None in code: the static review found no generator defect, so no `fix(05-122)` commit was made.

**Process deviations (not code):**
- The 04:31Z ready-gate question closed unanswered at the REPL's 2 h limit; the maintainer started the run at 12:13Z with "başla".
- F4 and F5 were repeated and the first `6-lock.cmd` ran before `6-still.cmd` (see the checks); the F6 check read a stale copy of the log.
- The PC library kept `Selected=video-file` as the plan's command does, so the test service played the desktop wallpaper while it ran; P1 used the `tone-video` card instead of `video-file`.
- Task 1 ran `cargo xtask ci` once; it exited 0 at HEAD a6a3d910 (no load-sensitive test failed this time).

**Total deviations:** 0 code, 4 process. **Impact on plan:** none on the proofs; the repeats and the stale copy are why K4, K5 and K6 carry notes.

## Issues Encountered

- **check-122.sh defect (follow-up, not fixed here):** the script does not compare a log copy's time with the lock's `locked-at.txt`, so a copy left by an earlier run of a lock step is read as this lock's slice (K6 F6 FAIL above; also the K5 info line). It also races a step file that is still running (K4's first line).
- **Follow-up 1:** the service log line `lock screen apply theme=<key>` names the card the dialog was opened from, not the theme the Sync rule resolved (F4: the log says `theme=gif-anim` while `Config.json` says `video-file` and `sync=true`).
- **Follow-up 2:** on the PC the DLL logged `hook: worker finished, unhook=Err(Error { code: HRESULT(0x00000000), message: "İşlem başarıyla tamamlandı." })` after P1's lock (UnhookWindowsHookEx returned FALSE with last error 0); the line is not in the error vocabulary and K1's decision did not see it as an error.
- **Follow-up 3:** the desktop renderer restarted after each lock on the PC (a new `sucrose` renderer process per lock); out of Round F's scope, for /gsd-verify-work.
- **Follow-up 4 (unexplained, for /gsd-verify-work):** the PC sampler saw three LogonUI processes during P2 (15:58:34, 15:59:13, 15:59:28 local) but the copied DLL log holds only two sessions for them (ends 12:58:43 and 12:59:18Z); the 3-second one at 12:59:28Z left no DLL line in the copy taken afterwards. No error line, no Application Error, the keys and folder were removed at P3.
- **Follow-up 5:** `VERIFIED_BUILDS` is {26100}; live playback also worked on 26300 on the PC.
- **05-118's SignPath items still open (the maintainer's, not done here):** the next push of `.github/workflows/release.yml` starts a real SignPath test-signing request (D-064); the SignPath binaries-artifact configuration must be pasted again from `docs/RELEASE.md` (it now lists `sucrose_lockscreen.dll`) before the next release signing; the signed DLL has not been run (this run used the unsigned development package, where signature parity accepts the unsigned DLL).
- The Sandbox runs used the unsigned development package, so an Authenticode-signed DLL under LogonUI is untested.

## Names later plans rely on

- `target/round-f-proofs/check-122.sh <1..8> [out-root]`, `pc-122.sh before|copy|p3-after|check`, `sampler-122.py`, `pc-sampler-122.ps1`, `pc-sampler-summary-122.py`, `tr-list-122.py` and the step record `steps-122.txt` (scratch, never committed). No code name changed.

## Known Stubs

None.

## Threat Flags

None: no code or manifest was added; the PC part followed T-05-336 (restore point first, consent at the step, production-CLSID recovery steps shown) and T-05-337 (scratch data folder).

## User Setup Required

None.

## Next Phase Readiness

Round F is complete and DESK-10 is marked. Open for /gsd-verify-work: the follow-ups above and the two adjudications. Phase 5's remaining work is its own verification.

## Self-Check: PASSED

- docs/FEATURES.md, docs/MEASUREMENTS.md and the review list exist and were changed; commits `28247ea8` and `8e7788f7` are ancestors of HEAD; the Task 3 and Task 5 verify commands printed their OK lines; `git ls-files --eol` shows `w/lf` for every touched file; nothing was pushed.
