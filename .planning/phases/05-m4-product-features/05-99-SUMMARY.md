---
phase: 05-m4-product-features
plan: 99
subsystem: round-e-checkpoint
tags: [maintainer-checkpoint, round-e, installer, updater, windows-sandbox, svc-03, svc-04, tray-02, measurements, turkish-review]
requires:
  - phase: 05-m4-product-features
    provides: "Round E plans 05-76..05-98 (updater, signing keys, installer, uninstaller, packages, Sandbox generator, 24 machine translations, the first Round E checkpoint with the SignPath test-signing run)"
provides:
  - "The Sandbox folder built from the SIGNED packages of 05-98 (after a generator fix), and the maintainer's run of S1..S11, RS and TR with every record check and the two measurements"
  - "SVC-03, SVC-04 and TRAY-02 marked by the Complete rule (all three case 1; the S7 Update-window cell and the SVC-04 wording are judged in 'Marks by the Complete rule'); TRAY-04 recorded, not re-marked"
  - "Round E rows M1 and M2 and a reading paragraph in docs/MEASUREMENTS.md; the FEATURES statuses of the Updates, Installer and uninstaller and Tray rows (done) and the Startup row note; the Portal and setup Turkish review marks cleared (D-22); REQUIREMENTS.md SVC-04 reworded to the confirmed SignPath wording"
  - "Four Sandbox generator defects found by reading the step files and fixed with tests before the run"
affects: [gsd-verify-work, gsd-debug, phase-5-verification, round-f-planning]
plan_head_before: a4762c134e5c68172cb46a1afb0bb9a389974d36
plan_head_after: cb962a85afd8277da74c62e959f3355e6feafa6f
actuals:
  tokens: 48900
  tasks: 3
  commits: 7
tech-stack:
  added: []
  patterns:
    - "A Sandbox step file is read for what it would do on the real machine before the maintainer runs it: the four defects of this plan (unsigned installers copied, classic keys written outside Properties, an elevated-only task trigger, a wait that returned before the uninstaller finished) were all found by reading the generated text and the code it drives, not by running it"
    - "A runbook check is written from the log lines the code really writes and is run once against a synthetic out folder (clean and with seeded defects) before it is trusted on the real one"
key-files:
  created: []
  modified:
    - xtask/src/sandbox.rs
    - docs/MEASUREMENTS.md
    - docs/FEATURES.md
    - .planning/REQUIREMENTS.md
    - apps/sucrose-portal/translation-review.yml
    - apps/sucrose-setup/translation-review.yml
key-decisions:
  - "SVC-03, SVC-04 and TRAY-02 are listed in requirements-completed (case 1). The one script FAIL of the run (C7.update-window) is judged not applicable, not a measured FAIL: the plan's own truth asks for 'update window started pid=' only when no Portal window was open at the check, and one was (see Marks by the Complete rule)"
  - "REQUIREMENTS.md SVC-04 was reworded by this plan to the wording the maintainer confirmed on 2026-12-15 (05-CONTEXT D-01, Planner confirmations item 3); nobody else had done it, and the plan lists SVC-04 only when the wording matches what was proven"
  - "The trial packages were rebuilt with --rebuild from HEAD because the ones in target/sandbox/trial-build predated the 05-94..05-97 translations and K1; the product packages in the payload are the signed release files of 05-98, which carry an empty RELEASE_KEYS (built from e15d907c) and are not used to verify any update"
  - "TR: --review-clear tr on the Portal (474 marks) and setup (76 marks) targets after the maintainer's 'Türkçe tamam' for all 98 Round E keys; 452 of the Portal marks are keys that had no mark at 6cb15ec8 and were re-listed by Round E's --review-mark tr"
requirements-completed: [SVC-03, SVC-04, TRAY-02]
duration: about 85 min of agent work (18:00Z to 19:29Z) around the maintainer's run (ready gate 18:41:44Z, 'start' 18:42:06Z, last reply 19:16:37Z)
completed: 2026-12-15
status: complete
coverage:
  - id: D1
    description: "The Sandbox generator takes the signed release installers, pins the classic app's keys below Properties, registers the classic startup task like the classic app, records it right away and waits for the uninstaller's temporary copy"
    requirement: "SVC-04"
    verification:
      - kind: unit
        ref: "xtask/src/sandbox.rs#the_signed_release_copy_wins_over_the_unsigned_stage_artifact, #every_app_step_pins_the_network_keys_first, #the_uninstall_steps_wait_for_the_temporary_copy_and_step_1_registers_the_logon_task (cargo test -p xtask sandbox: 16 passed)"
        status: pass
      - kind: other
        ref: "35 PowerShell snippets of the 13 step files parsed with Parser.ParseInput, 0 errors; the pin snippet run against a scratch APPDATA under target/"
        status: pass
    human_judgment: false
  - id: D2
    description: "The signed packages install over a classic C# install like the classic updater's silent and normal modes, migrate the startup entry, shortcuts and Uninstall entry, store the consent answer, and the x86 package installs and runs"
    requirement: "SVC-04"
    verification:
      - kind: other
        ref: "target/round-e-proofs/run-checks-99.txt: c3.sh 31 PASS, c6.sh PASS, c11.sh 3/3 PASS (read from the Sandbox out folder)"
        status: pass
    human_judgment: true
    rationale: "The run needs the maintainer in Windows Sandbox (D-08); the checks read the records the step files wrote"
  - id: D3
    description: "The windowed and the quiet uninstall remove every startup entry, shortcut, Uninstall entry and GPU-preference value and keep the data"
    requirement: "SVC-04"
    verification:
      - kind: other
        ref: "target/round-e-proofs/run-checks-99.txt: c10.sh 24 PASS"
        status: pass
    human_judgment: true
    rationale: "Run by the maintainer in Windows Sandbox; records read by script"
  - id: D4
    description: "A verified update installs over a real install and Sucrose comes back as 26.11.22.2; the tray shows the update items"
    requirement: "SVC-03, TRAY-02"
    verification:
      - kind: other
        ref: "run-checks-99.txt: c7.sh 11 PASS and 1 not-applicable FAIL (C7.update-window, a Portal window was open)"
        status: pass
    human_judgment: true
    rationale: "The tray labels and the dialog states were seen by the maintainer; no log carries the label text"
  - id: D5
    description: "Installer and updater RAM and CPU measured in the Sandbox"
    verification:
      - kind: other
        ref: "docs/MEASUREMENTS.md rows 'Round E installer (05-99), M1:' and 'Round E updater (05-99), M2:'"
        status: pass
    human_judgment: false
  - id: D6
    description: "The Round E Turkish strings are reviewed and the Portal and setup review marks cleared"
    verification: []
    human_judgment: true
    rationale: "A person's review (D-22); the maintainer answered 'Türkçe tamam' to the 98 keys"
---

# Phase 5 Plan 99: The second Round E checkpoint — the Sandbox trials of the signed packages Summary

**The maintainer's Windows Sandbox run of the SignPath test-signed packages passed every record check except one conditional cell (install over a classic app both ways, sign-in start recorded with the weaker proof, a verified update from 26.11.22.1 to 26.11.22.2, windowed and quiet uninstall, the x86 package), after four defects in the 05-93 Sandbox step files were found by reading them and fixed; SVC-03, SVC-04 and TRAY-02 are marked.**

## Performance

- **Duration:** about 85 min of agent work (18:00Z to 19:29Z) around the maintainer's run; the run itself was 18:42:06Z to 19:16:37Z (about 35 min, the plan's 30 plus the Turkish review)
- **Started:** 2026-12-15T18:00Z
- **Completed:** 2026-12-15T19:29Z
- **Tasks:** 3 (Task 1 unattended, Task 2 the ready gate, Task 3 the run, the checks, the docs, this SUMMARY)
- **Files modified:** 6 (xtask/src/sandbox.rs, docs/MEASUREMENTS.md, docs/FEATURES.md, .planning/REQUIREMENTS.md, the Portal and setup translation-review.yml)

## Accomplishments

- Built the Sandbox folder from 05-98's signed packages. The first generator run FAILED U1: it copied the unsigned stage installers (same names, first in sorted order). Fixed and regenerated; the payload `.exe` and `.7z` of x64, x86 and ARM64 are byte-identical to release-x86_64, release-i686 and release-aarch64.
- Found and fixed three more generator defects before the run (below), among them a D-03 gap: the classic app's keys were never pinned off.
- The maintainer ran S1..S11, RS and TR; every reply was "tamam" (and "Türkçe tamam" three times). The checks of run-checks-99.txt hold 122 PASS lines (118 distinct: measure.sh ran once before S7, so its four M1 lines appear twice) and 4 FAIL lines: L.signin-start (the plan's fallback applies), M2 and M2.window (measure.sh ran after S5 and before S7 existed; the rerun after S7 passed every M2 line) and C7.update-window (the one conditional cell, judged below). M1 and M2 were measured.
- Marked SVC-03, SVC-04 and TRAY-02; recorded the sign-in start (TRAY-04) with the weaker proof the plan named.
- Cleared the Portal (474) and setup (76) Turkish review marks; the service list is unchanged.

## What I ran and what I only read

Ran: U0 (`cargo xtask ci` on a4762c13: exit 0, 4192 passed, 0 failed; again after the fixes: exit 0, 4194 passed, 0 failed; and a third time after the docs and the review clear: the first run hit the known load-sensitive a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once, which passed alone (1 passed; the first attempt to rerun it alone overlapped with a second invocation of mine and failed with "no engine report arrived", a collision I caused, not a flake), then `cargo xtask ci` once more into target/vlog/99-ci-final-2.log: exit 0, 4194 passed, 0 failed, clippy and fmt clean); U1 (the generator three times; hashes; the Windows bsdtar listing of the x64 7z on the host: one entry, the 369,881,304-byte signed installer, bsdtar 3.8.9 with liblzma 5.8.3); U2 (no host path or drive other than C: in any step file; the 35 PowerShell snippets parse); the 99-1..99-5 sandbox unit test runs; the pin snippet against a scratch APPDATA under target/ (removed); the runbook scripts once against the empty out folder (0 PASS, 86 FAIL "not there yet") and against a synthetic out folder (selftest.sh: 120 PASS clean, the seeded defects FAIL); the TR re-mark and clear commands.
Only read: everything the Sandbox wrote (target/sandbox/round-e/out, through the orchestrator's script outputs in target/round-e-proofs/run-checks-99.txt and through my own reads of the copied logs), the maintainer's replies (the orchestrator's record), 05-98's SUMMARY, the legacy C# sources (the updater's /s branches, the Commandog scheduler, the setting-file format). Not run: any step file, installer, uninstaller or app on the host; the C# updater's own process; SignPath; anything on ARM64; the compact Update window start in the Sandbox.

## Task 1 proofs (target/round-e-proofs)

| Step | Result | Evidence |
|---|---|---|
| U0 | PASS | U0-head-99.txt a4762c13; U0-ci.log exit 0, 4192 passed, 0 failed; after the fixes U0-ci-after-fixes.log 4194 passed, 0 failed; U0-98.txt quotes 05-98's CI1 and SV sections |
| U1, first run | FAIL (fixed) | U1-first-run-unsigned.txt: the payload held installer-x86_64 (395ef723fd43ec81, 369,872,816 B) and installer-i686 (db97e6e8c1f37f2e) instead of the signed 813f1ef4bd8065cc (369,881,304 B) and 3059d977efdd5145 |
| U1, after eaf1fddd | PASS | U1-sandbox.log prints "rust package <name> <- target/round-e-release\release-<arch>\…" for the nine files; U1-sha.txt: six IDENTICAL lines (exe and 7z of x64, x86, ARM64); the three .sig files are those of 05-98 (678, 678, 684 bytes); the C# package is the cached 357,392,312-byte live asset; the trial packages 26.11.22.1 and .2 were rebuilt with --rebuild from HEAD and signed with the committed test key |
| U2 | PASS | U2-checks.txt; the .wsb maps payload read-only as C:\Trial and out writable as C:\Out; out was empty at the gate |

RELEASE_KEYS and S7: the packages inside release-<arch> carry an empty RELEASE_KEYS (built from e15d907c, before K1 65e091c0). S7 does not use them: apps/sucrose/src/update.rs trusted_keys() returns keys::TEST_KEYS and release_base() returns http://127.0.0.1:8787 under the update-trial feature, which only the local trial packages have. This is a fact of these packages, not of the product at HEAD.

## Ready gate (Task 2)

Presented 18:41:44Z in Turkish with the step map and three options (the orchestrator's text). Reply 18:42:06Z: "Başla" (= "start"; the full run, RS kept). Nothing ran before it.

## Task 3: the maintainer's run

Every reply was one AskUserQuestion with the exact label. Times are UTC.

| Step | Asked | Answered | Reply (verbatim) | Translation | Record check |
|---|---|---|---|---|---|
| Gate | 18:41:44 | 18:42:06 | Başla | start | none ran before it |
| S1 | 18:42:19 | 18:46:25 | tamam | okay | s1.sh 6/6 PASS: installer exit 0; the task \Sucrose\Autorun for Sucrose registered (task-created.txt) and runs the classic Launcher; Launcher running |
| S2 | 18:46:33 | 18:52:08 | tamam | okay | s2.sh 3/3 PASS: silent /s exit 0, 7z magic 377abcaf271c00; setup log: setup started args=/s update=false 18:47:03Z, setup runtime installed 18:51:15Z (the Sandbox lacked the VC++ runtime), setup done version=26.11.22.1 18:51:31Z |
| S3 | 18:52:14 | 18:52:46 | tamam | okay | c3.sh 31 PASS, 0 FAIL |
| RS | 18:52:55 | 18:54:36 | tamam | okay | l.sh FAIL (below); steps-99.txt: "L not recorded by logon.cmd; RS tamam" |
| S4 | 18:54:50 | 18:56:47 | tamam | okay | install-exitcode 0; classic Launcher and Portal running |
| S5 | 18:56:57 | 18:59:40 | tamam | okay | (both switches off as instructed) consent-before ConsentAnswered=False, installer exit 0 |
| S6 | 18:59:45 | 19:00:06 | tamam | okay | c6.sh every cell PASS |
| S7 | 19:00:26 | 19:03:18 | tamam | okay | c7.sh 11 PASS, 1 FAIL (judged below). The question listed the tray items Checking for Updates, Update Progress with the percent, Preparing Update, the update UI states, the setup page Updating Sucrose Wallpaper Engine and About v26.11.22.2; the maintainer reported no problem |
| S7 window question | after 19:03:18 | 19:04:14 | Portal içinde | inside the Portal | the progress was a dialog in the open Portal window, not a separate "Sucrose Update" window |
| S8 | 19:04:19 | 19:05:23 | tamam | okay | Uninstall and Keep Settings, then Close; exit 0, temporary copy waited 0 s |
| S9 | 19:05:29 | 19:06:50 | tamam | okay | silent install, quiet uninstall |
| S10 | 19:06:54 | 19:07:56 | tamam | okay | c10.sh 24 PASS, 0 FAIL |
| S11 | 19:08:04 | 19:13:50 | tamam | okay | c11.sh 3/3 PASS: install exit 0, App\sucrose.exe machine=0x014c running=1 (install 22:08:24 to 22:12:58 local, including the x86 runtime) |
| TR | 19:16:37 | 19:16:37 | Türkçe tamam (three replies, Portal 1-22, setup 23-60, setup 61-98) | Turkish okay | no Turkish text changed; "TR approved" in steps-99.txt |

Language: setup, service and Portal all logged code "tr", source os (target/round-e-proofs/run-checks-99.txt, the C3 and C6 language lines). The Sandbox was Turkish, so every label above was seen in Turkish.

### S3 and S6, the record (C3 and C6)

C3 (after S2, silent): root holds App; App holds sucrose.exe; none of the 18 classic Sucrose.* folders; the task \Sucrose\Sucrose.Service runs `…\Sucrose\App\sucrose.exe` (logon trigger "At logon time"); no task \Sucrose\Autorun for Sucrose; two shortcuts on App\sucrose.exe; `UninstallString` "…\App\sucrose-setup.exe" --uninstall, `QuietUninstallString` "…\App\sucrose-setup.exe" --uninstall -s, DisplayName, DisplayVersion 26.11.22.1, Publisher, InstallLocation, DisplayIcon; no GPU-preference value under a classic folder (none at all); ConsentAnswered=True TelemetryData=False ExceptionData=False DiscordConnect=False UpdateAuto=False; Run key empty, Userinit unchanged (only the Windows token). Setup log: "setup started args=/s update=false", "setup startup converted mode=scheduler", "setup runtime installed", "setup done version=26.11.22.1"; no "setup startup unreadable entry=", no "setup consent stored", no "setup already running". The mode is logged in lower case (the plan text said Scheduler); the check ignores case.
C6 (after S5, windowed): consent-before "ConsentAnswered=False"; setup pages Start, Consent, Progress, Done in that order; "setup started args= window"; "setup consent stored"; "setup done version=26.11.22.1"; no "setup already running"; no error page; the same state fields as C3; ConsentAnswered=True with both switches false.

### RS and L (TRAY-04, recorded, not re-marked)

l.sh FAILED: logon.txt holds only the first-boot block (boot 21:43:28 local), so the .wsb's LogonCommand did not run again at the sign-in after the in-Sandbox restart (05-93's reading of Microsoft Learn did not hold). The plan's fallback applies: steps-99.txt has "L not recorded by logon.cmd; RS tamam" and this is the weaker proof. What it shows: Sucrose started at that sign-in and the maintainer saw its icon in the notification area ("tamam"). Evidence from the copied logs (the service line without its endpoint field, which holds the Sandbox user's SID and is not copied): out/6/Log/Service.2026-12-15.log, line 34: 2026-12-15T18:54:30.455630Z INFO sucrose::service: service started pid=5284 version="26.11.22.1" app_version=26.11.22.1 os="windows"; at 18:54:30.413Z "the service is starting open_portal=true pid=5284". 18:54:30Z is inside the RS window (asked 18:52:55Z, answered 18:54:36Z), after S3 ended (18:52:35Z) and before S4 was asked (18:54:50Z), so no step was running. What it does not show: the log does not name what started the service; the task \Sucrose\Sucrose.Service is the only startup entry in the C3 record (empty Run key, Userinit unchanged), so it is the only candidate. It does not give the 60 s image-path record the plan asked for. TRAY-04 stays as it was (Complete since Round A).

### S7 and C7 (the update trial)

Service log (UTC): 19:02:05.154Z update check started kind="manual"; "update post skipped reason=statistics are not allowed" (the pin works); 19:02:05.179Z update download started; 19:02:25.913Z update verified role=Active; 19:02:25.913Z update check result=verified 26.11.22.2; 19:02:30.956Z update installer started args=--update, "the update installer started, Sucrose closes for it". Setup log: 19:02:30.981Z setup started args=--update window; setup window starts page=Progress update=true; stages unpacking, checking, "setup verified files=607", "setup runtime present version=v14.52.37025.00", closing, finishing; 19:02:41.484Z setup done version=26.11.22.2. out/7/files.json version 26.11.22.2; done.txt "done". The download of the 347 MB archive took about 20 s (19:02:05 to 19:02:25), consistent with the 20 MB/s limit holding. The trial N install (setup started args=-s update=false at 19:01:10.99Z, setup done 19:01:22.34Z) went over the real 26.11.22.1 of S5: the setup does not compare versions, it reinstalled.

## Measurements (docs/MEASUREMENTS.md, "Round E packaging")

M1 (the windowed install, S5, installer process 6044, 166 samples at 500 ms): peak working set 97.2 MiB (101,937,152 bytes), peak private bytes 88.7 MiB (93,028,352 bytes), CPU 6 s, 86.7 s from the first to the last sample (it includes the maintainer's time on the pages). M2 (the service `sucrose`, the trial build): whole trial 175 samples, peak working set 28.1 MiB (median 20.9), peak private bytes 9.0 MiB (median 7.6), CPU 7 s over 95.8 s; inside the window check started to installer started (19:02:05.15Z to 19:02:30.96Z, 25.2 s, 49 samples): 28.1 MiB working set, 9.0 MiB private, CPU 6 s (about 2 s during the 20 s download, about 4 s in the verification burst at the end). The CPU counter reads whole seconds in the Sandbox (every value in the sample files is an integer): plus or minus 1 s. No level looks wrong; no finding for /gsd-debug from the numbers. Two notes: the sample files also carry the process named Idle (id 0) while no installer id exists, which is not used; and the log noise below.

## Requirement parts x proof (outcomes)

| Requirement: part | Proofs | Outcome |
|---|---|---|
| SVC-03: every machine proof of 05-76..05-93 | 05-98 U1, SV | passed in 05-98's SUMMARY (names ok, verified Active x3) |
| SVC-03: a verified update installs over a real install and Sucrose comes back | S7, C7, M2 | PASS: update verified role=Active, update installer started args=--update, setup done version=26.11.22.2, files.json 26.11.22.2, About v26.11.22.2 (the maintainer's "tamam"); the one script FAIL is judged not applicable below |
| SVC-04: every machine proof of the helper, OS calls, engine, migration, window, runtime, uninstaller, packages | 05-98 U1, U3 | passed in 05-98's SUMMARY; the two elevate test names that U1 listed as missing by spelling ran and passed as tests::<name> ... ok (U1-1.log, U1-11.log) |
| SVC-04: the three packages signed through SignPath (test-signing), verified | 05-98 CI1 | PASS (three packages verify; signatures read UnknownError, the SignPath test certificate, as expected) |
| SVC-04: installs over C# like the classic updater's CompleteSilent branch and migrates the startup entry, shortcuts and Uninstall entry | S1, S2, C3 | PASS (31 cells) |
| SVC-04: windowed install the way the updater's other branch starts it, with the consent page and the policy | S4, S5, C6, M1 | PASS |
| SVC-04: the uninstaller, windowed and quiet | S8, S9, C10 | PASS (24 cells) |
| SVC-04: the x86 package installs and runs | S11, C11 | PASS (machine 0x14c, running) |
| TRAY-02: Check for Updates with its progress label | 05-98 U1 (tray_menu names ok), S7 | PASS: the items were seen (the maintainer's "tamam"); the log carries item names, not their text |
| TRAY-04: sign-in start (recorded, no mark) | RS, L | the weaker proof: RS "tamam" and a service start inside the window; L not recorded |
| D-22 Turkish review | TR | "Türkçe tamam", marks cleared |
| Measurements | M1, M2 | recorded |
| The backstop truths | n/a | below |

Backstop truths, unchanged: (1) the classic updater's own process (Sucrose.Update.exe) downloading a published Rust release from Soferity and starting it, in either branch, was not exercised (nothing is published; S2 started the installer the way its CompleteSilent branch does and S5 the way the other branch does; 05-78's tests port its matching rule over the live release list); this is not a cell of SVC-04. (2) A Userinit token with a blank in the profile path and the Priority conversion of a classic token ran only in the fake-OS tests (the Sandbox user's path has no blank and the trial used the Scheduler). (3) The aarch64 package is verified (05-98 CI1) and never started.

## Marks by the Complete rule

The shared rule, verbatim: "(1) the run finished and every proof of the requirement's last part passed → the SUMMARY lists it in requirements-completed; (2) the run finished but a proof of the requirement measured a FAIL or a step of it was not checked → the SUMMARY's front matter says status: complete (the run finished), the requirement is left out of requirements-completed, and the failure or the unchecked step is recorded verbatim and flagged for /gsd-verify-work; (3) the run was skipped or did not finish → a halted SUMMARY (status: halted) with requirements-completed: []".

- **SVC-03: case 1, listed.** How I judged the S7 Update-window cell, plainly: c7.sh printed "FAIL C7.update-window :: no line matches /update window started pid=/". That cell was written without the plan's condition. The plan's truth asks for "update window started pid=" "when no Portal window was open at the check (the service opens the Update window, 05-82)". A Portal window was open: after the silent trial install the service started with open_portal=true (the start rule; 19:01:17Z), the check at 19:02:05Z found it open, the Portal log shows "update dialog state=Checking, Found, Downloading" from 19:02:05Z, the maintainer answered "Portal içinde", and the service code does exactly this ("a Portal that is open gets it as a dialog, otherwise the compact window starts", apps/sucrose/src/service.rs). So the condition did not hold, and I treat the cell as not applicable, not as a measured FAIL of the proof. What that leaves unproven in the Sandbox is only the compact-window start path of 05-82 (the service starting sucrose-portal.exe UpdateWindow when no Portal is open); the dialog that ran is the same code (dialogs/update.rs). That path rests on its unit tests and is flagged below for /gsd-verify-work. A stricter reading would put SVC-03 in case 2; I chose case 1 because the plan's own wording makes the line conditional and the last part of SVC-03 assigned to this plan (a verified update installs over a real install and Sucrose comes back) passed in full. The maintainer or the orchestrator can overrule by removing SVC-03 from requirements-completed before the commit.
- **SVC-04: case 1, listed.** Every cell passed. The wording check: REQUIREMENTS.md still said "signed with signtool" (nobody had applied it), while the maintainer confirmed on 2026-12-15 (05-CONTEXT D-01, Planner confirmations item 3) the wording "signed through SignPath in GitHub Actions (D-14; development builds with local signtool)" with the 05-98 test-signing run as the signing proof while the release certificate is pending. I applied that exact wording in commit 5a74b98c, so the wording now matches what was proven (SignPath test-signing, three packages verified, certificate not yet trusted by Windows). If the maintainer does not want that edit, SVC-04's signed part is case 2 with that reason.
- **TRAY-02: case 1, listed.** The items were seen in the real service during the update and the maintainer reported no problem; the proof rests on that answer, which the SUMMARY states.
- **TRAY-04:** not re-marked.

## Task Commits

1. **Generator: step 1 task with Register-ScheduledTask, steps 8 and 9 wait for the uninstaller's temporary copy** - 91c9013f (fix)
2. **Generator: the signed release installers win over the unsigned stage artifacts; /V task queries** - eaf1fddd (fix)
3. **Generator: the classic keys are written below Properties (pin.cmd and step 1)** - 36d09bf1 (fix)
4. **Generator: step 1 records the task it registered** - a26ca0d3 (fix)
5. **TR: the Turkish review marks of the Portal and setup targets cleared** - bbe99895 (docs)
6. **REQUIREMENTS.md: SVC-04 reworded to the confirmed wording** - 5a74b98c (docs)
7. **MEASUREMENTS rows and the FEATURES statuses** - cb962a85 (docs)

**Plan metadata:** the commit after this file (docs: complete plan)

## Files Created/Modified

- `xtask/src/sandbox.rs` - the four generator fixes and their tests (the file is the only code change)
- `docs/MEASUREMENTS.md` - rows M1 and M2 and the paragraph "Round E packaging, reading the numbers."
- `docs/FEATURES.md` - the Updates, Installer and uninstaller and Tray rows (done, with proven and not proven), the Startup row note
- `.planning/REQUIREMENTS.md` - the SVC-04 wording (the tick boxes follow from requirements-completed)
- `apps/sucrose-portal/translation-review.yml`, `apps/sucrose-setup/translation-review.yml` - the Turkish sections removed
- Scratch under target/ (not committed): target/sandbox/round-e (the Sandbox folder and its out), target/round-e-proofs (U0..U2, steps-99.txt, run-checks-99.txt, TR-keys.md, runbook/)

## Decisions Made

See key-decisions. No docs/DECISIONS.md entry was written by this plan (D-063..D-066 were the planned entries of earlier Round E plans; I took no decision number).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The Sandbox payload held the unsigned installers**
- **Found during:** Task 1, U1 (the hashes differed from release-<arch>)
- **Issue:** find_rust_packages kept the first copy of a package name in sorted order, which in a gh run download is installer-<arch>, the unsigned stage artifact
- **Fix:** rank copies by folder (release-<arch>, then any "signed" folder, then the rest); the generator prints each source; test the_signed_release_copy_wins_over_the_unsigned_stage_artifact
- **Files modified:** xtask/src/sandbox.rs
- **Committed in:** eaf1fddd

**2. [Rule 2 - Missing critical] The classic app's keys were not pinned (D-03)**
- **Found during:** Task 1, reading pin.cmd against docs/legacy/formats.md 1.1 and crates/sucrose-config/src/legacy.rs
- **Issue:** the classic files are {"Properties":{…}} and a file without Properties is reset; pin.cmd and step 1 wrote TelemetryData, ExceptionData, DiscordConnect, Update.Auto and RunStartup at the root, so the classic app would not have been pinned off and the migration would not have read them (C3's ConsentAnswered=True would have failed)
- **Fix:** csharp_set_code writes below Properties and adds the object; checked on a scratch APPDATA
- **Files modified:** xtask/src/sandbox.rs
- **Committed in:** 36d09bf1

**3. [Rule 1 - Bug] Step 1 registered the classic task with schtasks /SC ONLOGON**
- **Found during:** Task 1, comparing with src/Project/Sucrose.Commandog/Helper/Scheduler.cs
- **Issue:** ONLOGON is the any-user trigger, which needs an elevated token for a non-elevated Sandbox user; the classic task is a logon trigger for the current user with no battery or time limit
- **Fix:** Register-ScheduledTask with the same properties; step 1 records the task right away (a26ca0d3)
- **Committed in:** 91c9013f, a26ca0d3

**4. [Rule 1 - Bug] Steps 8 and 9 did not wait for the uninstaller**
- **Found during:** Task 1, reading apps/sucrose-setup/src/uninstall.rs (relaunch_from_temp starts a detached copy and ends)
- **Issue:** Start-Process -Wait returned at once, so done.txt (S8) and the "after" record (S9) were written while the uninstall still ran
- **Fix:** wait for the Sucrose-Uninstall-* process (at most 600 s) and record the seconds waited
- **Committed in:** 91c9013f

### Plan text that the run did not match (not fixed, recorded)

- The plan's setup-log pattern "setup startup converted mode=Scheduler" is lower case in the code (mode=scheduler).
- The plan expected the progress in a separate "Sucrose Update" window; it showed in the open Portal's dialog (see the judgment above).
- The plan expected logon.txt to hold the sign-in record after the restart; it did not (fallback used).
- The plan's REQUIREMENTS.md wording was not applied by any earlier plan; applied here.

**Total deviations:** 4 auto-fixed (2 bugs of the generator text, 1 missing pinning, 1 wait), plus the 3 plan-text mismatches above. **Impact on plan:** all four fixes were necessary for a valid run (a wrong payload, a D-03 hole, a task that might not register, a record taken early); none changed product code.

## Issues Encountered

- The first attempt to rerun the load-sensitive WebView2 test alone overlapped with another invocation of mine and failed (no engine report arrived); the clean single run passed, and cargo xtask ci was then run once more clean.
- Windows Sandbox processes were still running on the host at 19:17Z (the maintainer closes the window); no Sucrose process ran on the host.

## Open findings for /gsd-verify-work

Refer to 05-98's SUMMARY for the Round E list it already holds (not copied here). New in 05-99:
1. LogonCommand of the .wsb did not run again at the sign-in after an in-Sandbox restart (05-93's reading did not hold); the sign-in start is proven only by a service start inside the RS window and the maintainer's tray answer (weaker proof).
2. The compact Update window start path (the service starting sucrose-portal.exe UpdateWindow when no Portal is open) was not exercised in the Sandbox, because the start rule opens the Portal after a silent install; unit tests only.
3. A silent install (-s, also the classic updater's /s) starts the service with open_portal=true and a Portal window opened (service log 18:51:26Z and 19:01:17Z); confirm that is intended for a silent or completely invisible update.
4. During the 25 s download the service logged "tray menu updated" about every 250 ms (about 100 INFO lines), because the percent changes the label.
5. "update check already running manual=true" 8 ms after the first manual request (as 05-98's finding e).
6. The four generator defects fixed here (91c9013f, eaf1fddd, 36d09bf1, a26ca0d3); the unsigned-stage-artifact one would have tested unsigned installers.
7. Setup logs the startup mode in lower case (mode=scheduler); the plan text and the runbook assumed Scheduler.
8. The packages in target/round-e-release/release-<arch> carry an empty RELEASE_KEYS (built from e15d907c, before K1); they verified no update here. Their release-key verification rests on 05-98's update-verify and the unit tests.
9. The S2 silent install took about 4 min from start (18:47:03Z) to the "runtime installed" line (18:51:15Z) (the VC++ runtime was missing and downloaded in the Sandbox); S11 about 4.5 min for the x86 runtime. Not a defect, but a silent install is not instant.
10. The runbook cell C7.update-window lacks the Portal-open condition (scratch under target/, fixed in prose only).
11. The Portal Turkish clear re-approved 452 keys that Round E's --review-mark tr had re-listed (they had no mark at 6cb15ec8); only the 22 new or changed Round E keys were shown.
12. M2's CPU: the one-second counter limits the CPU figures to plus or minus 1 s.

## Names later plans rely on

- xtask/src/sandbox.rs: `csharp_set_code`, `package_rank`; tests the_signed_release_copy_wins_over_the_unsigned_stage_artifact and the_uninstall_steps_wait_for_the_temporary_copy_and_step_1_registers_the_logon_task; new Sandbox record files out/1/task-created.txt and out/<8|9>/uninstall-copy-waited.txt. No name was renamed or removed.
- target/round-e-proofs/runbook/: common.sh, wait-step.sh, s1.sh, s2.sh, c3.sh, c6.sh, c7.sh, c10.sh, c11.sh, l.sh, measure.sh, tr-keys.sh, run-empty.sh, selftest.sh (scratch, not committed).

## Known Stubs

None.

## Threat Flags

None: the only code change is the Sandbox generator under xtask, which writes files under target/ and opens nothing. The REQUIREMENTS.md edit is a wording change, not a new surface.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- Round E (05-76..05-99) is executed: SVC-03, SVC-04, TRAY-02, SVC-06 and UI-04 are Complete after this plan's marks; DESK-10 stays in Round F by the approved deferral.
- Next: /gsd-verify-work 5 (the findings above), and the maintainer pushes the local commits (nothing was pushed here; the three docs commits of 05-98 are still unpushed too).
- The maintainer closes the Windows Sandbox window; its content is deleted.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-15*

## Self-Check: PASSED

Found: xtask/src/sandbox.rs, docs/MEASUREMENTS.md, docs/FEATURES.md, .planning/REQUIREMENTS.md, both translation-review.yml files, target/round-e-proofs/steps-99.txt, run-checks-99.txt, TR-keys.md, runbook/c3.sh, U1-first-run-unsigned.txt; commits 91c9013f, eaf1fddd, 36d09bf1, a26ca0d3, bbe99895, 5a74b98c and cb962a85 are ancestors of HEAD. The Task 3 verify command exits 0; cargo xtask ci (fmt, clippy, tests) exit 0 with 4194 passed, 0 failed; git ls-files --eol shows i/lf w/lf for every touched text file.

## Maintainer decision after the run

On 2026-12-15 at 19:47Z the orchestrator asked the maintainer whether SVC-03 stays Complete, given the judgment on the C7.update-window cell (a Portal window was open at the check, so the service did not start the separate Update window). The answer was "Tamam kalsın (Önerilen)" ("keep it complete, recommended"). SVC-03 stays in `requirements-completed`. The separate Update window path stays an open finding for /gsd-verify-work.

Orchestrator gate after the plan (HEAD df68b101): `cargo build --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all -- --check` clean; `cargo test --workspace --no-fail-fast` 4194 passed, 0 failed, 141 ignored (96 test binaries); the execute:wave:post gates (schema drift, codebase drift, UI safety) did not block; the machine state of the maintainer's PC is unchanged.
