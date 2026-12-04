# Lock screen spike runbook (plan 05-19, DESK-10, D-16)

This is the recovery and run guide for the lock screen spike. It is shown at the ready gate of plan 05-20 and it must be read before any lock. It is in English; plan 05-20 presents the steps to the maintainer in Turkish.

The spike CLSID (the only provider it registers) is `{5C5047F6-977C-449E-9D72-B73D5EB9B72F}`. It is never the legacy provider `{7C4B13B8-439D-4F18-A7F0-18DCEE32A001}`.

Commands: the terminal Windows 11 opens by default (also Terminal (Admin)) runs PowerShell, which does not start a program from the current folder without `.\`. So every `spike.exe` command below is written as `.\spike.exe <verb>`, run in the package folder; cmd accepts the same form. From another folder give the full path in quotes with `&`: `& "<package folder>\spike.exe" status`. Only the Windows Recovery Environment steps of section 7 run in cmd.

## 1. What the spike is and what it never does

The spike answers one question for Round F: can a Rust DLL that LogonUI loads change the lock screen picture to a moving image, and is the official still-image API enough as a fallback?

- **S0** calls `Windows.System.UserProfile.LockScreen.SetImageFileAsync` from an ordinary unpackaged process. No admin, no DLL. It sets a still picture only.
- **S1** is `sucrose_lockscreen_spike.dll`, a dummy credential provider with no tile (0 fields, 0 credentials, no default, no auto-logon). LogonUI loads it; from `SetUsageScenario` (never from `DllMain`) it starts a worker, only inside `LogonUI.exe` and only while the config says enabled with a `valid_until` in the future. The worker hooks the LogonUI window thread (`WH_GETMESSAGE`) and replaces the Source of the XAML images `LockLogonImage` and `SwapLockLogonImage` with a generated 960x540 gradient at 30 fps.

What it never does:

- It reads no theme, no video and no file of the library: the frames are synthetic (D-18 holds trivially; the protected medium copy is Round F's work).
- It writes only its log, under `%ProgramData%\Sucrose\LockScreenSpike\Logs`, a folder the installer made with SYSTEM and Administrators full control and Users read only. It never creates folders (D-17).
- It never crashes LogonUI on purpose: every entry point and the hook procedure run inside `catch_unwind`, any error restores the original image sources and stops it.
- It turns itself off: 30 minutes after `install` (or after the last `arm`) the DLL is inert, whatever else is broken. A `valid_until` more than 2 hours ahead also counts as disarmed.
- No automated step of the project registers it or loads it into LogonUI. Only the maintainer runs `install`, first in a virtual machine.

## 2. What you need (VM)

- A Hyper-V virtual machine with Windows 11, the build closest to the host's 10.0.26300.9974 that is available; a 23H2, 24H2 or 25H2 image is useful as a second sample.
- A local account with a password, so that Win+L shows a lock screen.
- A Hyper-V checkpoint taken **before** the spike is installed (Standard checkpoint of the powered-off or running VM).
- A way to copy a folder in and out (Enhanced Session drive redirection or a shared folder).
- The package folder `target/lockscreen-spike/package/` of this repository (`cargo xtask lockscreen-spike package` writes it): `sucrose_lockscreen_spike.dll`, `spike.exe`, this runbook, `test-lockscreen.png`, `SHA256SUMS.txt`.

### SB0: does Windows Sandbox count as a VM?

Only if a probe shows that the Sandbox has its own lock screen. Inside Windows Sandbox run `rundll32.exe user32.dll,LockWorkStation`. If the Sandbox window then shows its own lock screen, Sandbox counts as a VM for S1; if nothing happens or the session just stays open, it does not, and the Hyper-V VM is used. When no VM is ready, plan 05-20 runs S0 only and S1 stays not run.

## 3. S0 on the host (the official still-image API)

1. In a normal (not elevated) terminal in the package folder: `.\spike.exe status` (read-only) and note the line "current lock screen picture". That is what you restore afterwards.
2. `.\spike.exe s0 test-lockscreen.png`. It prints the current picture again, then calls `SetImageFileAsync` and prints the result.
3. Press Win+L yourself, look at the picture, unlock.
4. Restore: Settings, Personalization, Lock screen, and choose the previous picture or Windows spotlight again.

If Windows spotlight or a policy owns the lock screen, the call may succeed and still show nothing new: that is a finding, write it down.

## 4. S1 in the VM (the hook proof)

1. Before you change anything, confirm the clean checkpoint from section 2 exists (Hyper-V Manager, Checkpoints).
2. Copy the package folder into the VM. In the VM check the files: `certutil -hashfile sucrose_lockscreen_spike.dll SHA256` and the same for `spike.exe`, and compare with `SHA256SUMS.txt`.
3. Open an **elevated** terminal (Run as administrator) in the package folder and run `.\spike.exe status` (read-only): the spike CLSID must be absent.
4. In the same terminal: `.\spike.exe install`. It checks elevation (exit 5 without it), makes `%ProgramData%\Sucrose\LockScreenSpike` with the protected ACL, removes a stale legacy registration only when its DLL file is missing (after backing it up), copies the DLL to `%ProgramFiles%\Sucrose\LockScreenSpike`, writes the config with `valid_until` = now + 30 minutes and registers the provider. Read its output.
5. Press Win+L. Watch the lock screen for 10 seconds: a moving gradient behind the clock means the hook works. Then unlock with the password.
6. Copy the logs out: `%ProgramData%\Sucrose\LockScreenSpike\Logs` to the host (the log is readable by Users). Every line starts with the Unix time and `pid=` with LogonUI's process id. A good run shows, in this order:
   - `SetUsageScenario: decision=Armed in_logonui=true`, then `SetUsageScenario: worker started=true` and `hook: worker started` (these two come from two threads and can appear in either order). LogonUI can call `SetUsageScenario` more than once; a later call logs `SetUsageScenario: worker started=false`, because the worker starts once per LogonUI process.
   - `hook: installed on thread <id>, 30 ticks per second`, then `hook: first tick on the UI thread; bitmap 960x540`.
   - `hook: swapped LockLogonImage` and, when LogonUI has that element, `hook: swapped SwapLockLogonImage`. Before them `hook: no XAML content yet; looking again every second` when the XAML content was not there on the first tick. `hook: re-attached <name> (LogonUI had set another source)` or `hook: re-attached <name> (a new element)` means LogonUI changed an image and the frames were put back on it; that is fine.
   - Once, 5 s after the first swapped frame: `hook: <frames> frames in <ms> ms = <fps> fps (target 30)`.
   - On unlock: `hook: the LogonUI window is gone` and then `hook: worker finished, unhook=...`, or no end line at all when LogonUI.exe exits first. A normal unlock restores nothing and logs no `hook: restored` or `hook: session stopped` line: the images go away with LogonUI.

   `hook: restored <name> (<why>)`, `hook: left <name> as LogonUI set it (<why>)`, `hook: could not restore <name> (<why>)` and `hook: session stopped (<why>)` appear only when the spike stops itself while the LogonUI window still exists, each time followed by `hook: worker finished, unhook=...`: after `hook: error ...` or `hook: panic in the tick` (why: `error` or `panic`; the spike put the original picture back), after `hook: no lock screen image found within 30 s` (why: `nothing found`; nothing was swapped), or after `hook: the config is no longer armed` when the 30 minutes run out while LogonUI is still open (why: `stop requested`). `hook: no LogonUI window within 30 s` or `hook: no lock screen image found within 30 s` means it never swapped anything; `hook: config not armed on the UI thread; nothing swapped` means the config ran out between `SetUsageScenario` and the first tick.
7. To try again after 30 minutes, in an elevated terminal in the package folder: `.\spike.exe arm`.
8. Clean up, in an elevated terminal in the package folder: `.\spike.exe uninstall --purge` (copy the logs out first), then revert the checkpoint.

## 5. S1 on the host (only after a clean VM run)

Only after a clean VM run **and** the maintainer's explicit consent at that moment: create a restore point first (System Protection, Create), then run `.\spike.exe install` in an elevated terminal in the package folder on the host, and keep the Windows Recovery Environment steps of section 7 at hand. The spike is unsigned and runs as SYSTEM inside LogonUI before anyone signs in; that is why the host comes last.

## 6. The stale legacy provider on the host

The legacy provider `{7C4B13B8-439D-4F18-A7F0-18DCEE32A001}` is registered in HKLM on the host with an InprocServer32 that points to a file that no longer exists. `.\spike.exe status` shows it. `.\spike.exe clean-legacy` (in an elevated terminal in the package folder, with consent at its step) backs both keys up with `reg.exe export` into `%ProgramData%\Sucrose\LockScreenSpike` and deletes them, and only when the DLL file is missing. `install` does the same as its first registry step.

`.\spike.exe status` lists the backup files (`legacy-clsid-<stamp>.reg` and `legacy-provider-<stamp>.reg`) with their full paths, and `uninstall --purge` keeps them. To put the legacy registration back, run `reg import "<a file that status lists>"` in an elevated terminal, once per file.

## 7. Recovery

In order of preference:

1. **Hyper-V VM:** revert the checkpoint. Done.
2. **The dead-man timer:** 30 minutes after the install (or the last `arm`) the DLL does nothing, even when nothing else works. If a lock screen misbehaves, waiting is a valid first step.
3. **Real PC, Windows still starts:** `.\spike.exe uninstall --purge` in an elevated terminal in the package folder, or the restore point (System Restore).
4. **Real PC, sign-in is broken:** boot into the Windows Recovery Environment (hold Shift while choosing Restart, or three failed boots), Troubleshoot, Advanced options, Command Prompt. Find the Windows drive letter (it is often not C: inside the recovery environment):

   ```
   dir C:\Windows\System32\config\SOFTWARE
   dir D:\Windows\System32\config\SOFTWARE
   ```

   Then, with the drive letter you found (D: here):

   ```
   reg load HKLM\OFFSOFT D:\Windows\System32\config\SOFTWARE
   reg delete "HKLM\OFFSOFT\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers\{5C5047F6-977C-449E-9D72-B73D5EB9B72F}" /f
   reg delete "HKLM\OFFSOFT\Classes\CLSID\{5C5047F6-977C-449E-9D72-B73D5EB9B72F}" /f
   reg unload HKLM\OFFSOFT
   ```

   Restart. If `reg unload` says the key is in use, close other Command Prompt windows and run it again before restarting. Optionally delete `%ProgramFiles%\Sucrose\LockScreenSpike` afterwards.

Safe Mode is not relied upon: whether third-party credential providers load in Safe Mode is not verified.

## 8. Exit codes of spike.exe

- 0 ok, 1 the command failed (the message says why), 2 unknown command, 5 the command needs an elevated terminal and the process has none (nothing was touched).
