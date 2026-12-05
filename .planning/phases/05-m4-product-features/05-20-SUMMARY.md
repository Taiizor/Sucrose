---
phase: 05-m4-product-features
plan: 20
subsystem: lock-screen-spike
tags: [desk-10, d-16, lock-screen, spike, s0, s1, windows-sandbox, decision]
requires:
  - phase: 05-m4-product-features
    provides: "05-19 spike package (sucrose_lockscreen_spike.dll, spike.exe, runbook, test PNG, SHA256SUMS.txt)"
provides:
  - "docs/DECISIONS.md D-055: the lock screen spike outcome (S0 and SB0 passed, S1 in Windows Sandbox showed live frames, unlock not checked), S1 pending after its 2026-12-05 correction"
  - "docs/FEATURES.md row Lock screen wallpaper: spike outcome and Round F's path"
  - "docs/legacy/lock-screen.md: the D-19 attribution line for the Windhawk mod code the spike ports"
affects: [round-f, desk-10, gsd-verify-work]
plan_head_before: 52ee223cce3bd8241ba2b707d7467fb525c5df54
plan_head_after: aeebd90f045ed1420219e68bce74ff5b02d4e19f
key-files:
  created: []
  modified:
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - docs/legacy/lock-screen.md
key-decisions:
  - "D-055 (Accepted 2026-12-05, corrected the same day by the 05-20 review with the maintainer's Kabul): S1 pending, the D-16 branch stays open (the entry as first written selected the branch it works provisionally); Round F starts with the full S1 run, unlock included, in a VM or Sandbox with a known password, and its result selects live playback through the DLL or the still-image path; capability never faked (D-002); the production CLSID stays open (D-15)"
requirements-completed: []
duration: not measured end to end (the maintainer steps were run by the orchestrator between two executor sessions)
completed: 2026-12-05
status: complete
actuals:
  tokens: 6500   # chars/4 over the docs text written (the D-055 entry plus the FEATURES and legacy lines)
  tasks: 3
  commits: 1
---

# Phase 05 Plan 20: Lock screen spike checkpoint Summary

**On build 10.0.26300.9974 the official still-image API works and a Rust credential-provider DLL showed live 30.1 fps frames behind the lock clock in Windows Sandbox; the unlock was never checked, so S1 is pending (D-055 and its correction), DESK-10 stays partial and Round F starts with the full S1 run.**

## Performance

- **Tasks:** 3 (Task 1 auto, Tasks 2 and 3 maintainer checkpoints run by the orchestrator)
- **Files modified:** 3 (docs only); scratch under target/lockscreen-spike/ (p1-status.txt, p3-status.txt) is not committed

## What was run and what was only read

Run by me: Task 1 (read-only) and the closing read-only status.
- `sha256sum -c SHA256SUMS.txt` in `target/lockscreen-spike/package/`: all four files OK (`05-19-LOCKSCREEN-RUNBOOK.md`, `spike.exe`, `sucrose_lockscreen_spike.dll`, `test-lockscreen.png`).
- Host build, `cmd.exe /c ver`: `Microsoft Windows [Version 10.0.26300.9974]`.
- `.\spike.exe status` before the run (saved to `target/lockscreen-spike/p1-status.txt`, exit 0): spike CLSID `{5C5047F6-977C-449E-9D72-B73D5EB9B72F}` absent (CLSID key, provider list key, InprocServer32); legacy provider `{7C4B13B8-439D-4F18-A7F0-18DCEE32A001}` CLSID key and provider list key present, InprocServer32 `E:\MyProject\Sucrose\Pro\Sucrose\src\Sucrose\Package\net11.0-windows\x64\Native\Sucrose.LockScreen.Core.dll (the file is MISSING)`, "the legacy registration is STALE"; `legacy registration backups: none`; config absent; `C:\ProgramData\Sucrose` existed before the spike and is not protected (expected warning, the DLL-side check is the guard); the spike's own folders absent; `current lock screen picture: (none reported: Windows spotlight or no picture is set)`.
- Hyper-V (read-only, no admin): `HypervisorPresent = True`; services `vmms`, `vmcompute`, `hns`, `CmService` running; `Get-WindowsOptionalFeature` needs elevation and `Get-VM` was denied (the account is not a Hyper-V Administrator), so existing VMs were not listed. `C:\Windows\System32\WindowsSandbox.exe` exists.
- After the run, `.\spike.exe status` (saved to `target/lockscreen-spike/p3-status.txt`, exit 0): spike CLSID, CLSID key, provider list key all absent; legacy provider CLSID key and provider list key absent, `InprocServer32: (none)`; `legacy registration backups: none`; `config: absent or unreadable (the DLL is disarmed)`; the spike's data folder, Logs folder, config and log absent; `log: none`. The spike is not registered on the PC.
- Plan verify for Task 3 (the p3-status chain plus greps): `grep -c LockScreenSpike` gives 2 in docs/DECISIONS.md and 1 in docs/FEATURES.md; `grep -c grn15RenS docs/legacy/lock-screen.md` gives 1. `git ls-files --eol` shows `i/lf w/lf` for all three files. `cargo fmt --all --check` exit 0 (no Rust file changed).
- Not run: `cargo xtask ci` and the workspace gate; no code changed, and the orchestrator runs the workspace gate after this plan.

Run by the maintainer and the orchestrator (I read the record, I did not run these): S0, CL1, SB0 and S1 in Windows Sandbox, below. I never ran `install`, `uninstall`, `arm`, `clean-legacy` or `s0`, never locked the session and never wrote HKLM or ProgramData.

## Maintainer replies (verbatim, with translation)

| Step | Reply (verbatim) | English |
|---|---|---|
| Ready gate, start | "Başla" | Start. |
| Ready gate, Hyper-V VM | "Hazır değil" | Not ready. |
| Ready gate, S0 consent and current lock screen | "Onay, resim" | Consent; (the lock screen is) a picture of their own. |
| Ready gate, CL1 and SB0 | "ikisi de olur da eski C# sağlayıcısının bozuk kaydını yedekleme, sil." | Both are fine, but do not back up the broken registration of the old C# provider; delete it. |
| S0 after one lock and unlock | "Test resmini gördüm" | I saw the test picture. (They then chose their own picture again in Settings, Personalization, Lock screen.) |
| CL1 | "Çalıştırdım" | I ran them (the two `reg delete` commands). |
| SB0 | "Kilit ekranı göründü" | The lock screen showed (in the Sandbox window). |
| S1 offer | "Evet, şimdi yapalım" | Yes, let's do it now. |
| S1 look | "Hareketli desen göründü" | The moving pattern showed (behind the lock clock). |
| S1 unlock | "parola istiyor ve parola ne bilmiyorum açıkçası" | It asks for a password and I honestly do not know the password. |
| S1-host offer | "Hayır, gerek yok" | No, not needed. |
| D-055 draft | "Kabul" | Accept. Given 2026-12-04T23:44Z to the question "D-055 karar girdisi yukarıdaki özetle yazılsın mı?" (should the D-055 decision entry be written with the summary above?); the only Turkish rendering of the draft before it was a two-sentence summary, not the entry's text (deviation 5). |
| D-055 correction | "Kabul" | Accept. Given 2026-12-05T00:02Z to a Turkish text of the correction now appended to D-055 (quoted in deviation 5); the other options were "Girdiyi yeniden yaz" (rewrite the entry) and "Değişiklik var" (I have changes). |

## Step results

- **Ready gate (Task 2, 2026-12-04T22:16Z):** before S0's lock, the gate message showed the maintainer in Turkish the recovery section of `05-19-LOCKSCREEN-RUNBOOK.md`, with the path to the whole runbook: in a VM, go back to the checkpoint; the DLL is inert 30 minutes after the install (the dead-man timer); on a PC that still starts, `.\spike.exe uninstall --purge` in an elevated terminal or a restore point; if sign-in breaks, the Command Prompt of the Windows Recovery Environment with `reg load HKLM\OFFSOFT <sürücü>:\Windows\System32\config\SOFTWARE` (sürücü: drive), the two `reg delete` commands for the spike CLSID `{5C5047F6-977C-449E-9D72-B73D5EB9B72F}` (named, not spelled out; the runbook has them in full), `reg unload HKLM\OFFSOFT` and a restart. Nothing ran before the replies to the gate.
- **S0** (2026-12-04T22:42Z, `.\spike.exe s0 test-lockscreen.png`, no admin, exit 0): `SetImageFileAsync completed for ...\test-lockscreen.png`; the previous picture was reported as none, although the maintainer had answered at the gate that their lock screen shows their own picture ("Onay, resim"): `LockScreen.OriginalImageFile` returned nothing before S0 and again after they had put their picture back (p3-status.txt), so the previous choice is known only from their answer (a spike defect for Round F, recorded in the D-055 correction). After Win+L the maintainer saw the test picture. Setting the picture passed; reading the previous one did not.
- **CL1:** done by two `reg delete ... /f` commands (the Credential Providers key and the CLSID key of `{7C4B13B8-439D-4F18-A7F0-18DCEE32A001}`) in the maintainer's elevated terminal, no `.reg` backup, at their request. Read-back by the orchestrator and by my final status: both keys absent.
- **SB0:** `rundll32.exe user32.dll,LockWorkStation` in Windows Sandbox showed the Sandbox's own lock screen. Passed; Sandbox counted as the VM (D-16).
- **S1 in Windows Sandbox** (orchestrator's scratch `target/lockscreen-spike/sandbox-s1.wsb`: package read-only at `C:\SpikePackage`, a writable `C:\SpikeOut`, networking off; build 10.0.26300.9974). `.\spike.exe install` output (copied out): data folder made with SYSTEM and Administrators full control and Users read only; `legacy provider: not registered, nothing to remove`; DLL copied to `C:\Program Files\Sucrose\LockScreenSpike\sucrose_lockscreen_spike.dll`; `dead-man timer armed` (30 minutes); `the DLL's folder check accepts the config: armed`; `registered the spike provider {5C5047F6-977C-449E-9D72-B73D5EB9B72F}`. The maintainer saw the moving pattern behind the lock clock. Log (copied out every 2 s):
  ```
  1796427669 pid=7796 SetUsageScenario: decision=Armed in_logonui=true
  1796427669 pid=7796 SetUsageScenario: worker started=true
  1796427669 pid=7796 hook: worker started
  1796427669 pid=7796 hook: installed on thread 7064, 30 ticks per second
  1796427669 pid=7796 hook: first tick on the UI thread; bitmap 960x540
  1796427669 pid=7796 hook: swapped LockLogonImage
  1796427669 pid=7796 hook: swapped SwapLockLogonImage
  1796427670 pid=7796 hook: re-attached LockLogonImage (LogonUI had set another source)
  1796427674 pid=7796 hook: 151 frames in 5020 ms = 30.1 fps (target 30)
  ```
  Found window, found elements, swap and the fps line are all present; no error line. **Not proven:** the unlock (password unknown), hence no `LogonUI window is gone` line. The Sandbox was closed and everything inside discarded.
- **S1-host:** offered before any clean S1 run, against the plan's branch rule (deviation 4), and declined. Not run. No Hyper-V VM run, no second Windows build.

## Outcome

D-055 (Accepted 2026-12-05) records the step results. Its correction of the same day (05-20 post-execution review, accepted by the maintainer with "Kabul") sets the outcome to "S1 pending": the Sandbox S1 was not clean because the unlock was not checked, so the D-16 branch stays open and no build counts as verified; the entry as first written had selected the branch "it works" provisionally. Round F starts with the full S1 run (unlock included) in a VM or Sandbox with a known password, and its result selects live playback through a Rust credential-provider DLL or the still-image path. Capability reported only where verified (D-002); production CLSID open (D-15). Commit aeebd90f removed the "Lock screen mechanism (D-026)" open question; it is back as "Lock screen live playback (D-055, S1 pending)". The FEATURES row and the D-19 attribution line in `docs/legacy/lock-screen.md` are written.

## Deviations from Plan

**1. [Maintainer request] CL1 without a backup.** The plan's CL1 runs `spike.exe clean-legacy` (which backs the keys up). The maintainer asked for no backup, so they ran two `reg delete` commands instead. No `.reg` file exists, so the legacy registration cannot be restored with `reg import`; the legacy DLL it pointed to was already missing. Both keys read back absent.

**2. [Plan branch] S1 in Windows Sandbox, not a Hyper-V VM.** No VM was ready; SB0 showed the Sandbox's own lock screen, which D-16 and the plan allow. The orchestrator's `.wsb` file is scratch and not committed.

**3. [Gap] The S1 unlock was not checked.** The plan's S1 success line includes a working unlock; the Sandbox password was unknown. Under Task 3's branch rule S1 was therefore not clean and the outcome entry had to record "S1 pending" with the D-16 branch open; D-055 as first written selected the branch "it works" provisionally instead and called 10.0.26300.9974 verified. The D-055 correction of 2026-12-05 records "S1 pending"; the plan truth "S1 success" is only partly met.

**4. [Orchestrator deviation] S1-host offered before a clean run.** At 2026-12-04T23:41Z the orchestrator offered S1 on the maintainer's PC in the same question as the Sandbox unlock, before the unlock result was known and without a clean S1 run, against Task 3's branch rule ("S1-host is not offered"); the offer added "Sandbox sonucu karar için zaten yeterli veri sağlıyor" (the Sandbox result already gives enough data for the decision). The maintainer declined ("Hayır, gerek yok"), so S1 never ran on the PC and no restore point was needed.

**5. [Orchestrator deviation] D-055 was written after a two-sentence Turkish summary, not after the entry's text.** Truth 6 and Task 3 ask that the entry itself be shown in Turkish and written after the maintainer's "Kabul". At 2026-12-04T23:44Z the only Turkish rendering of the draft was: "Round F'nin canlı oynatmayı Rust DLL'i ile deneyeceği kararı taslaklandı; S0, SB0 ve Sandbox'taki S1 denemeleri geçti, kilit açma ve diğer Windows sürümleri ise henüz kanıtlanmadı. Kilit açma denetimi ve durağan resim yedeği eklenmeden üretime geçilmeyecek, FEATURES satırı da güncellenecek." (The decision that Round F will try live playback with the Rust DLL is drafted; the S0, SB0 and Sandbox S1 trials passed, while the unlock and the other Windows versions are not yet proven. Nothing goes to production before the unlock check and the still-image fallback are added, and the FEATURES row will be updated too.) It said that S1 passed and showed neither the branch choice, nor "end to end", nor the capability rule naming 10.0.26300.9974 as verified. The entry was written unchanged after the "Kabul" (commit aeebd90f). After the post-execution review the maintainer was shown this Turkish text of the correction and accepted it ("Kabul", 2026-12-05T00:02Z); the entry itself has still not been shown to them bullet by bullet:

> "Düzeltildi (2026-12-05, 05-20 incelemesi): Planın dal kuralına göre S1 temiz değildi (kilit açma denetlenemedi), bu yüzden sonuç 'S1 pending': D-16 dalı açık kalır. Elde olan kanıt: S0 geçti; Sandbox'ta canlı kareler 30.1 fps ile kilit saatinin arkasında göründü ve LogonUI resmi değiştirdiğinde yeniden bağlandı. 10.0.26300.9974 'doğrulanmış sürüm' sayılmaz. Round F, parolası bilinen bir sanal makinede veya Sandbox oturumunda S1'in tamamıyla (kilit açma dahil) başlar; sonuca göre canlı oynatma ya da durağan resim yolu seçilir. Kabul edilen metin, size gösterilen Türkçe özetti. Bilgisayarınızda S1 temiz çalıştırma olmadan önerildi (planın dışında; reddedildi). S0, mevcut kilit ekranı resminizi 'yok' diye okudu (spike hatası, Round F'te düzeltilecek)." Bu düzeltme yazılsın mı?

(Corrected (2026-12-05, 05-20 review): under the plan's branch rule S1 was not clean (the unlock could not be checked), so the outcome is "S1 pending": the D-16 branch stays open. The evidence so far: S0 passed; in the Sandbox live frames showed behind the lock clock at 30.1 fps and re-attached when LogonUI changed the image. 10.0.26300.9974 does not count as a "verified build". Round F starts with the full S1 (unlock included) in a virtual machine or Sandbox session with a known password; its result selects live playback or the still-image path. The accepted text was the Turkish summary shown to you. On your PC, S1 was offered without a clean run (outside the plan; declined). S0 read your current lock screen picture as "none" (a spike defect, to be fixed in Round F). Should this correction be written?)

**Total deviations:** 1 maintainer-requested change, 1 plan branch, 1 gap, 2 orchestrator deviations (an S1-host offer against the branch rule, declined; D-055 written after a summary). **Impact:** D-055 as first written claimed more than the S1 run showed, and its correction of 2026-12-05 records "S1 pending"; the S1-host offer changed nothing on the PC (declined).

## Requirements

`requirements-completed: []`. DESK-10 is spike only in Round A (partial, completes in Round F), and S1 is pending (D-055 correction): the unlock proof is open.

## Known Stubs

None (docs only).

## Threat Flags

None. T-05-39: the runbook's recovery section was shown at the ready gate before any lock; S1 ran in a Sandbox, not on the PC; S1-host was offered against the branch rule (deviation 4) and declined; the maintainer's sign-in was never at risk and the spike was never installed on the host. T-05-40: the legacy registration was removed by the maintainer's own elevated step; the plan's backup mitigation was waived by the maintainer (deviation 1).

## Names later plans rely on

None renamed or moved.

## Post-execution review

Independent reviewers found these defects after the plan ran and skeptics confirmed them. Every fix is docs only (no code changed, so no test applies). D-055 is append-only, so the findings about the entry are fixed by one correction bullet appended to it, not by rewriting it; the maintainer was shown a Turkish text of that correction first and accepted it ("Kabul", 2026-12-05T00:02Z; the reply table and deviation 5). The outcome is now "S1 pending" with the partial evidence, and FEATURES, STATE and this SUMMARY follow it. Still true after the fixes: the maintainer has not seen the D-055 entry itself bullet by bullet; the correction they accepted says so.

| Finding | Title | Commit | What changed |
|---|---|---|---|
| MH-2 (CO-1, RP-1) | D-055 selects the D-16 "it works" branch although S1 was not clean; the plan's rule is "S1 pending" | f2b4cfa0 | The correction bullet appended to D-055 records "S1 pending" with the D-16 branch open and Round F starting with the full S1 run, the open question "Lock screen live playback (D-055, S1 pending)" replaces the one aeebd90f removed, and the FEATURES row, the Outcome, deviation 3 and the frontmatter of this SUMMARY follow it. |
| MH-3 (RP-3) | D-055 overclaims: says the hook works "end to end" and lists 10.0.26300.9974 as a verified build while the unlock is unproven | f2b4cfa0 | The same bullet says that the Sandbox run covers the DLL's load, the element swap and about 5 s of frames only, and that no build, 10.0.26300.9974 included, counts as verified until a full S1 run passes. |
| MH-7 | D-055 says the maintainer accepted "this text"; the SUMMARY says acceptance came after a Turkish summary of the draft | f2b4cfa0 | The bullet says that the first "Kabul" answered a two-sentence Turkish summary and that the entry was never shown bullet by bullet; this SUMMARY quotes that summary and the Turkish correction text the maintainer accepted (deviation 5) and gives each "Kabul" its own row. |
| MH-4 (CO-4) | S0 read of the previous lock-screen picture failed (reported none while the maintainer had their own picture); D-055 and the SUMMARY omit it | f2b4cfa0 | The bullet records that `LockScreen.OriginalImageFile` returned nothing before S0 and after the restore, a spike defect for Round F that the still-image fallback cannot rely on to restore the user's picture, and the S0 step result here says so. |
| MH-5 (CO-3, RP-5) | S1-host offered without a clean VM run; D-055 drops the clean-VM precondition from the host rule | f2b4cfa0 | The bullet restates the D-16 rule for the maintainer's PC (only after a clean VM or Sandbox run that includes the unlock, with explicit consent at that moment and a restore point first), and deviation 4 now records the offer as an orchestrator deviation. |
| RP-4 | FEATURES and D-055 disagree on how live playback is reported on unverified builds | 8f99fa74 | The FEATURES row states the capability rule of D-055: supported on builds where a full S1 run passed (none yet) or, in production, where the DLL's first-tick search finds the XAML elements, "still image only" elsewhere. |
| MH-8 (RP-6) | The docs/legacy attribution line lists fewer ported parts than the spike's own notices | 561eff9d | The D-19 line in `docs/legacy/lock-screen.md` names every part `lib.rs` and `hook.rs` port: the LogonUI host check, the `LogonUI Logon Window` search and the `WH_GETMESSAGE` hook flow, the `LockLogonImage`/`SwapLockLogonImage` search, the fail-safe restore and the crash guard. |
| MH-1 (CO-2, RP-2) | STATE.md calls Phase 5 complete and ready for phase verification after Round A only | 80c4a514 | STATE.md says `status: executing` and "Round A executed (plans 05-01..05-20); Rounds B–F not planned yet", the next step is `/gsd-plan-phase 5` for Round B, and the open items (the 05-18 findings, UI-06 R1, the powercfg decision, DESK-10 S1 pending) stay listed; ROADMAP.md already says "In Progress" and is unchanged. |
| MH-6 (CO-5, RP-7) | SUMMARY does not record that the recovery runbook was shown at the ready gate before any lock | c97c9fb3 | Step results open with the ready gate: the runbook's recovery section, with the offline-hive steps, was shown in Turkish at 2026-12-04T22:16Z, before S0's lock; the T-05-39 threat flag says so too. |

## Self-Check: PASSED

- `docs/DECISIONS.md`, `docs/FEATURES.md`, `docs/legacy/lock-screen.md` exist and are `i/lf w/lf`.
- Commit aeebd90f is an ancestor of HEAD; it deletes no file.
- Acceptance greps: LockScreenSpike in DECISIONS (2) and FEATURES (1), grn15RenS in the legacy file (1), the spike CLSID absent in p3-status.txt.
