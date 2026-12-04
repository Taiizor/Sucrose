---
phase: 05-m4-product-features
plan: 20
subsystem: lock-screen-spike
tags: [desk-10, d-16, lock-screen, spike, s0, s1, windows-sandbox, decision]
requires:
  - phase: 05-m4-product-features
    provides: "05-19 spike package (sucrose_lockscreen_spike.dll, spike.exe, runbook, test PNG, SHA256SUMS.txt)"
provides:
  - "docs/DECISIONS.md D-055: the lock screen spike outcome (S0 and SB0 passed, S1 in Windows Sandbox showed live frames, unlock not checked)"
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
  - "D-055 (Accepted 2026-12-05): the D-16 branch it works is selected provisionally for the hook mechanism; the unlock check is Round F's first step; the still-image API is the fallback; capability never faked (D-002); the production CLSID stays open (D-15)"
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

**On build 10.0.26300.9974 the official still-image API works and a Rust credential-provider DLL showed live 30.1 fps frames behind the lock clock in Windows Sandbox; the unlock was never checked, so DESK-10 stays partial and Round F starts with that check (D-055).**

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
| D-055 draft | "Kabul" | Accept (given 2026-12-04T23:44Z, after the Turkish summary of the draft). |

## Step results

- **S0** (2026-12-04T22:42Z, `.\spike.exe s0 test-lockscreen.png`, no admin, exit 0): `SetImageFileAsync completed for ...\test-lockscreen.png`; the previous picture was reported as none. After Win+L the maintainer saw the test picture. Passed.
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
- **S1-host:** offered, declined. Not run. No Hyper-V VM run, no second Windows build.

## Outcome

D-055 (Accepted 2026-12-05) selects, provisionally, the D-16 branch "it works": Round F builds live playback through a Rust credential-provider DLL with the still-image API as fallback; the unlock check in a VM or Sandbox with a known password is Round F's first step and a failure there switches Round F to the still-image fallback. Capability reported only where verified (D-002); production CLSID open (D-15). The "Lock screen mechanism (D-026)" open question was removed from DECISIONS. The FEATURES row and the D-19 attribution line in `docs/legacy/lock-screen.md` are written.

## Deviations from Plan

**1. [Maintainer request] CL1 without a backup.** The plan's CL1 runs `spike.exe clean-legacy` (which backs the keys up). The maintainer asked for no backup, so they ran two `reg delete` commands instead. No `.reg` file exists, so the legacy registration cannot be restored with `reg import`; the legacy DLL it pointed to was already missing. Both keys read back absent.

**2. [Plan branch] S1 in Windows Sandbox, not a Hyper-V VM.** No VM was ready; SB0 showed the Sandbox's own lock screen, which D-16 and the plan allow. The orchestrator's `.wsb` file is scratch and not committed.

**3. [Gap] The S1 unlock was not checked.** The plan's S1 success line includes a working unlock; the Sandbox password was unknown. Recorded in D-055 as unproven; the plan truth "S1 success" is therefore only partly met.

**4. [Plan branch] S1-host not run** (declined); no restore point was needed.

**Total deviations:** 1 maintainer-requested change, 1 plan branch, 1 gap, 1 declined optional step. **Impact:** none on the repository; the outcome entry states every unproven point.

## Requirements

`requirements-completed: []`. DESK-10 is spike only in Round A (partial, completes in Round F), and the unlock proof is open.

## Known Stubs

None (docs only).

## Threat Flags

None. T-05-39: S1 ran in a Sandbox, not on the PC; the maintainer's sign-in was never at risk and the spike was never installed on the host. T-05-40: the legacy registration was removed by the maintainer's own elevated step; the plan's backup mitigation was waived by the maintainer (deviation 1).

## Names later plans rely on

None renamed or moved.

## Self-Check: PASSED

- `docs/DECISIONS.md`, `docs/FEATURES.md`, `docs/legacy/lock-screen.md` exist and are `i/lf w/lf`.
- Commit aeebd90f is an ancestor of HEAD; it deletes no file.
- Acceptance greps: LockScreenSpike in DECISIONS (2) and FEATURES (1), grn15RenS in the legacy file (1), the spike CLSID absent in p3-status.txt.
