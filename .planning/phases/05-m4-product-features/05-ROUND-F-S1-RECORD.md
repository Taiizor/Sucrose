# Round F S1 run record (DESK-10, D-055, 2026-12-16)

The full S1 run that D-055 asks Round F to start with. It ran before the Round F planner, at the maintainer's choice ("S1'i şimdi koş", 2026-12-16), with no code change: the same spike package as Round A. The first Round F plan records the outcome in `docs/DECISIONS.md` (D-055 is append-only and is not rewritten).

## Setup

- Package: `target/lockscreen-spike/package/` (built 2026-12-05 by `cargo xtask lockscreen-spike package`). SHA-256 checked against its `SHA256SUMS.txt` on the host (WSL `sha256sum`) and again inside the Sandbox (`Get-FileHash`): all four files OK.
  - `sucrose_lockscreen_spike.dll` 94e8f6085100bb671d354fe926c06b3a5576b97ec74e9635787961ea2a71603a
  - `spike.exe` 2b8d3a1f4d762030e350e8872768c3175f504b6d5119bfa238e0c1b89d4263c3
- Windows Sandbox, networking off, three mapped folders: the package (read-only, `C:\SpikePackage`), the run scripts (read-only, `C:\SpikeRun`), an empty output folder (`C:\SpikeOut`, `target/lockscreen-spike/sandbox-out-f/`). Config: `target/lockscreen-spike/sandbox-s1-unlock.wsb`; scripts: `target/lockscreen-spike/run-f/s1-prep.ps1`, `s1-install.ps1`, `s1-after.ps1` (orchestrator-written, not in the repository).
- Known password: `s1-prep.ps1` set a password on the Sandbox account `WDAGUtilityAccount` with `net user` (exit 0) in an elevated PowerShell (`admin=True`).
- Windows versions: the Sandbox reports `Microsoft Windows [Version 10.0.26100.9974]`, CurrentBuild 26100, UBR 9974, DisplayVersion 24H2. The host reports `10.0.26300.9974` (`cmd.exe /c ver`, 2026-12-16). D-055's statement that Windows Sandbox "runs the host's build" does not hold for the build number: the Sandbox reports 26100 with the same UBR.

## Steps and results (times +03:00)

| Step | Time | Result |
|---|---|---|
| Prep (hashes, `spike.exe status`, password) | 18:15:51 | hashes OK; spike and legacy providers absent; current lock screen picture `file:///C:/Windows/Web/Screen/img100.jpg` |
| U0: lock without the spike (`rundll32.exe user32.dll,LockWorkStation`), unlock with the password | 18:15:52 → 18:16:22 | unlocked (maintainer) |
| `spike.exe install` | 18:16:22 | exit 0; protected data folder, DLL copied to `C:\Program Files\Sucrose\LockScreenSpike`, dead-man timer 30 min, folder check "armed", provider `{5C5047F6-977C-449E-9D72-B73D5EB9B72F}` registered |
| S1: lock with the spike, watch, unlock with the password | 18:16:23 → ~18:16:42 | the maintainer saw the moving pattern and unlocked ("Desen göründü, kilit açıldı") |
| After: copy logs, events, `status`, `uninstall --purge`, `status` | 18:16:51 → 18:16:57 | uninstall exit 0; provider keys absent afterwards |

## The spike log (`%ProgramData%\Sucrose\LockScreenSpike\Logs\spike.log`, complete)

```
1797434185 pid=5872 SetUsageScenario: decision=Armed in_logonui=true
1797434185 pid=5872 SetUsageScenario: worker started=true
1797434185 pid=5872 hook: worker started
1797434185 pid=5872 hook: installed on thread 1308, 30 ticks per second
1797434185 pid=5872 hook: first tick on the UI thread; bitmap 960x540
1797434185 pid=5872 hook: swapped LockLogonImage
1797434185 pid=5872 hook: swapped SwapLockLogonImage
1797434190 pid=5872 hook: 151 frames in 5014 ms = 30.1 fps (target 30)
1797434202 pid=5872 hook: error Geçersiz işaretçi (0x80004003)
1797434202 pid=5872 hook: could not restore SwapLockLogonImage (error)
1797434202 pid=5872 hook: could not restore LockLogonImage (error)
1797434202 pid=5872 hook: session stopped (error)
```

1797434185 is 18:16:25 +03:00, 1797434202 is 18:16:42 +03:00 (the unlock).

## Reading

- **The unlock works with the hook installed.** The password was accepted and the session continued; the U0 baseline shows that the Sandbox itself unlocks with the password.
- **Live frames:** both XAML elements swapped, 30.1 fps with synthetic 960x540 frames; no re-attach line this time (Round A logged one).
- **The end is not clean in the log:** at the unlock the next tick failed with `0x80004003` (E_POINTER) because the lock screen's image elements were already gone; the fail-safe then tried to restore both elements and could not (the elements no longer existed) and stopped the session with `error`. Neither `hook: the LogonUI window is gone` nor `hook: worker finished, unhook=...` was written; the runbook allows a missing end line when LogonUI.exe exits first.
- **No crash:** the Application event log had no event 1000, 1001 or 1002 and no LogonUI or `sucrose_lockscreen` entry in the two hours before the read; the WER ReportArchive and ReportQueue folders held nothing; LogonUI.exe was not running 5 s after the unlock.
- **Consequence for Round F (maintainer's choice "Canlı oynatma", 2026-12-16):** the D-16 branch "it works" is selected for live playback through the DLL, with the still-image API as the fallback where the hook finds no element. The production DLL must detect the end of the lock session (the unlock) and stop sending frames without an error and without restore attempts on elements that are gone; an error line at the unlock is a FAIL in Round F's final checkpoint.
- Not covered by this run: real video or GIF decoding inside LogonUI (S2), the maintainer's PC (planned in Round F's final checkpoint after a clean Sandbox run, with a restore point and the maintainer's consent at that step), other Windows builds.
