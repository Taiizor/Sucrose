# Round E offline run: sleep (S7) and user switch (S8) for PERF-02

Plan 04-81 of phase 04. This is the part of the Round E check that an automated session must not do: putting the PC to sleep and switching the Windows user both end the session an AI agent runs in. You run it yourself, from native PowerShell, with no AI agent running. PERF-02 stays out of the 04-81 SUMMARY and completes through a SUMMARY addendum after this run.

## Before you start

- Close Claude Code and any other agent that works in this repository. Close the C# Sucrose app from its tray icon and make sure it stays closed.
- Plug the laptop into the charger. Save your other work: the PC sleeps and your session is switched away.
- The release build used here is `target\release\sucrose.exe`, built from commit `77e74e69b408225483efd2d3ccebf300fe9016c8` (every Round E plan 04-72..04-80 is in it). If you rebuilt since, the run is still valid; note the commit you used.
- Prepared by plan 04-81 under `target\` (scratch, never committed): `target\round-e-s78` is the data folder (a copy of the migrated settings of the 04-81 preparation, with the selected video theme on the first monitor only), and `target\round-e-lib\Library` holds a read-only copy of that theme. Nothing outside `target\` is read or written.
- The rules in that settings file: Session Lock is set to Resume (it is first in the rule order, D-25, and both a wake from sleep and a user switch lock the session, so the rule under test must be the first match), Sleep = Close, Console (user switch) = Close, Session (log out) = Close, Screen Saver = Resume, every other rule Resume, pause type Light.
- If `target\round-e-s78` or `target\round-e-lib` is missing (for example after a clean), ask a session to recreate it from plan 04-81 Task 1 before you start.

## Start the wallpaper

Open native Windows PowerShell (not WSL) and run:

```powershell
Set-Location '<the repository folder, the one that contains Cargo.toml>'
$env:SUCROSE_DATA_DIR = (Resolve-Path .\target\round-e-s78).Path
$env:SUCROSE_LOG = 'debug'
Start-Process -FilePath .\target\release\sucrose.exe -ArgumentList '--no-portal'
Start-Sleep -Seconds 15
if (-not (Select-String -Path .\target\round-e-s78\Log\Renderer-*.log -Pattern 'engine started')) { throw 'S0: the wallpaper did not start (no engine started line)' }
```

`SUCROSE_LOG = 'debug'` makes the service write the `power change` and `session change` lines the checks below need. The wallpaper must play on your first monitor before you go on.

## S7: sleep

1. Start menu, Power, Sleep. Leave the PC asleep for at least 30 seconds.
2. Wake it, sign in, wait 15 seconds.
3. Note whether the wallpaper came back and plays (yes or no, and anything odd, for example a black frame or a missing window).

## S8: user switch

1. Start menu, your account picture, Switch user. With only one account on the PC, press Win+R and run `tsdiscon` instead (it disconnects your session to the sign-in screen).
2. Stay on the sign-in screen for 10 seconds, then sign in again and wait 15 seconds.
3. Note whether the wallpaper came back and plays (yes or no, and anything odd).

## Stop

```powershell
Stop-Process -Name sucrose -Force
Start-Sleep -Seconds 2
Get-Process sucrose -ErrorAction SilentlyContinue
```

The last command must print nothing. (`Stop-Process -Name sucrose` ends only `sucrose.exe`; the C# app's processes are named `Sucrose.*` and are not touched.)

## Checks

Each check fails (throws) when the logs are missing, so a missing log never reads as a pass. Run them from the repository folder, in the same PowerShell window:

```powershell
$svc = Get-ChildItem .\target\round-e-s78\Log\Service.*.log
if (-not $svc) { throw 'no Service log' }
if (-not (Select-String -Path $svc -Pattern 'power change')) { throw 'S7: power change missing' }
if (-not (Select-String -Path $svc -Pattern 'rule active condition=Sleep action=Close')) { throw 'S7: rule active condition=Sleep action=Close missing' }
if (-not (Select-String -Path $svc -Pattern 'rule recovered condition=Sleep')) { throw 'S7: rule recovered condition=Sleep missing' }
if (-not (Select-String -Path $svc -Pattern 'session change')) { throw 'S8: session change missing' }
if (-not (Select-String -Path $svc -Pattern 'rule active condition=Console action=Close')) { throw 'S8: rule active condition=Console action=Close missing' }
if (-not (Select-String -Path $svc -Pattern 'rule recovered condition=Console')) { throw 'S8: rule recovered condition=Console missing' }
if ((Select-String -Path .\target\round-e-s78\Log\Renderer-*.log -Pattern 'engine started').Count -lt 3) { throw 'S7/S8: fewer than 3 engine started lines (the first start and one after each step)' }
'all checks passed'
```

## What to report back

- The output of the checks (`all checks passed`, or the exact error line).
- Your two notes: S7 (the wallpaper came back or not) and S8 (the wallpaper came back or not).
- The commit you ran (if you rebuilt), and anything else you noticed.

## How PERF-02 is marked

A later session reads `target\round-e-s78\Log`, re-runs the checks above, and writes a 04-81 SUMMARY addendum under the Round E complete rule, the same way 04-71 marked PERF-08: both checks and both notes pass, then PERF-02 is listed as complete; otherwise the failure is recorded verbatim and flagged for /gsd-debug. Lock and log out already passed in 04-71.
