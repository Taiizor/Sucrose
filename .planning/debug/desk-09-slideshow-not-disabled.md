---
status: investigating
trigger: "DESK-09 W2: the Windows slideshow is not turned off when Sucrose applies a wallpaper with Background Image on (05-18 F1). BackgroundType stayed 0x2; disable_slideshow does not log its per-monitor steps, so the cause is not established. Side effect W1: after a restore HKCU\\Control Panel\\Desktop\\WallPaper names Themes\\TranscodedWallpaper instead of the original file. Details in .planning/phases/05-m4-product-features/05-18-SUMMARY.md."
created: 2026-12-05T00:36:25.606Z
updated: 2026-12-05T00:54:21.149Z
goal: find_and_fix
---

## Current Focus

hypothesis: disable_slideshow decides success only by BackgroundType, which its own writes (per-monitor IDesktopWallpaper::SetWallpaper) did not move on build 26300 with two monitors; whether those writes stopped the cycling is not established. Competing: H1 the loop ends the cycling and leaves BackgroundType 2 (false failure, Settings still says Slideshow); H2 every GetWallpaper read empty and nothing was set; H4 a per-monitor set of the same file is a no-op and the slideshow kept running
test: consented real-desktop experiment (CHECKPOINT): slideshow made in Windows Settings (DISPLAY9 off so Settings keeps it), watch 130 s to see ticks, replay disable_slideshow's exact calls (target/desk09-probe/experiment.ps1 -Mode replay -Consent), watch 130 s again; only when needed, the all-monitor call (-Mode all -Consent) and a watch; restore by the maintainer's own pick in Settings, DISPLAY9 back on
expecting: replay -> slides stop + BackgroundType 2 => H1 (fix: success criterion and/or mode write); slides keep changing with hr=0 reads => H4 (fix: another call, -Mode all tells whether the all-monitor call works); m*:hr!=0 or empty reads => H2
next_action: return CHECKPOINT REACHED (human-action) to the orchestrator with the experiment steps; the continuation agent reads the experiment output and the debug log lines ("os slideshow disable started/checked", "os slideshow monitor skipped/set again") and picks the fix
bug_class: Bohrbug (deterministic per OS state; 2 of 2 attempts failed)
reasoning_checkpoint: not written - root cause not confirmed, so fix_and_verify has not started (instrumentation only)

## Symptoms

expected: With the Windows Slideshow row on ("disable the Windows slideshow", Engine.DisableSlideshow / DisableSlideshowLive), applying a wallpaper turns an active Windows slideshow off: BackgroundType goes 0x2 -> 0x0, the service logs `os slideshow checked active=true changed=true` (G6), and the setting is saved.
actual: BackgroundType stayed 0x2. The service logged WARN `os slideshow disable failed error=disabling the Windows slideshow failed: the desktop background is still a slideshow` at 19:25:02 and 19:25:09 (2026-12-04) and refused the Windows Slideshow row with the save-failed toast (`the service did not apply a setting reason=The Windows slideshow could not be turned off.`, `Windows Slideshow stays off: the slideshow could not be turned off`). No SetWallpaper error was logged; disable_slideshow does not log its per-monitor steps (a monitor whose picture reads empty is skipped silently, then the re-check fails with the same error).
errors: WARN os slideshow disable failed error=disabling the Windows slideshow failed: the desktop background is still a slideshow (twice); the service did not apply a setting reason=The Windows slideshow could not be turned off.
reproduction: 05-18 maintainer run (05-18-SUMMARY.md, W2 row, F1, Deviation 5). Two monitors (DISPLAY1 physical + DISPLAY9 virtual). Windows Settings would not keep the Slideshow choice (reverted to Picture, "your settings could not be saved"), so the orchestrator turned the slideshow on through IDesktopWallpaper::SetSlideshow with the folder C:\Windows\Web\Wallpaper\Windows; BackgroundType 0x2, GetStatus 1 (DSS_ENABLED only, not DSS_SLIDESHOW). Then the Windows Slideshow row was turned on and tone-video used with Background Image on. Release build at HEAD 3f71a439.
started: First real-machine run, 05-18 on 2026-12-04. Never worked on a real desktop; the unit tests with the recording fake (OsWallpaperOps) pass. Side effect seen in W1: after a restore, HKCU\Control Panel\Desktop\WallPaper names Themes\TranscodedWallpaper instead of the original file (both monitors show the saved picture's content).

## Eliminated

- hypothesis: the shell writes BackgroundType asynchronously and the immediate re-check in disable_slideshow raced it
  evidence: the orchestrator's W2_d check (run-05.json r18.checks.W2_d, about 19:25:25, 15 s after the second loop) still read BackgroundType 0x2
  timestamp: 2026-12-05T00:48:47.264Z

- hypothesis: an IDesktopWallpaper call of disable_slideshow failed (COM, monitor list or SetWallpaper HRESULT)
  evidence: each of those returns its own context ("creating IDesktopWallpaper", "reading the monitors of the desktop wallpaper", "setting the current desktop wallpaper as a static picture"); both warnings carry only the re-check text "the desktop background is still a slideshow", so the list was read and every SetWallpaper that ran returned success
  timestamp: 2026-12-05T00:48:47.264Z

## Evidence

- timestamp: 2026-12-05T00:39:28.866Z
  checked: target/round-a-logs/Service.2026-12-04.log lines 467-530 (the 05-18 W2 run)
  found: Background Image went off at 19:17:18 (restored monitors=2); the service restarted at 19:24:21 and logged no "os wallpaper set" afterwards; the two failures at 19:25:02.617 and 19:25:09.905 are each paired with "Windows Slideshow stays off: the slideshow could not be turned off", i.e. the spawn_toggle path (slideshow_toggle -> disable_slideshow), not an apply job; no "setting the current desktop wallpaper as a static picture" error context was logged
  implication: W2 ran with Background Image OFF (the trigger's "Background Image on" is not what the log shows); each SetWallpaper call either succeeded or was skipped (empty picture); the failure is the BackgroundType re-check

- timestamp: 2026-12-05T00:39:28.866Z
  checked: crates/sucrose-platform/src/os_windows/os_wallpaper.rs slideshow_active / disable_slideshow
  found: slideshow_active reads BackgroundType first and only falls back to IDesktopWallpaper::GetStatus when the registry value cannot be read; disable_slideshow gates on it, sets GetWallpaper(m) again through SetWallpaper(m, file) per attached monitor (skipping empty pictures silently, unwrap_or_default on a read error), then re-checks BackgroundType; no per-monitor logging
  implication: the outcome is decided only by whether something writes BackgroundType away from 2

- timestamp: 2026-12-05T00:39:28.866Z
  checked: Skylark.Wing Helper/BackgroundImage.cs DisableSlideshow / GetModeRegistry (legacy)
  found: the same algorithm: GetModeRegistry (BackgroundType) gate, per-monitor GetWallpaper/SetWallpaper(same file), GetModeRegistry re-check; exceptions swallowed, returns false
  implication: a port faithful to the legacy; if the mechanism is wrong it was wrong in C# too (the C# just returned false quietly)

- timestamp: 2026-12-05T00:39:28.866Z
  checked: .planning/debug/knowledge-base.md
  found: no entry about the slideshow, BackgroundType or IDesktopWallpaper
  implication: no known-pattern candidate

- timestamp: 2026-12-05T00:48:47.264Z
  checked: run-05.json (05-18 orchestrator run state) r18.steps/checks W2_*; transcript 43f266dc lines 29098-29107
  found: W2_a 19:19:08 maintainer "slayt gösterisini seçemiyorum, nedense geri resim olarak açılıyor" (Settings reverts Slideshow to Picture; BackgroundType 0x0 at 19:19:10); W2_api: SetSlideshowOptions(0, 60000) + SetSlideshow(folder C:\Windows\Web\Wallpaper\Windows) at 19:22:31-35, GetStatus returned 1 right after, BackgroundType 0x2 at 19:22:35.652; W2_d at ~19:25:25 BackgroundType 0x2; W2_end after the maintainer's own pick: BackgroundType 0x0
  implication: BackgroundType 0 -> 2 was caused by IDesktopWallpaper::SetSlideshow (or a Settings retry in the same 3 minutes): the shell's slideshow API does maintain BackgroundType, while the per-monitor SetWallpaper loop of disable_slideshow did not move it back

- timestamp: 2026-12-05T00:48:47.264Z
  checked: read-only probe now (target/desk09-probe/probe.ps1, meta*.ps1): IDesktopWallpaper per monitor, GetStatus/GetSlideshow/GetSlideshowOptions, HKCU Explorer\Wallpapers, Control Panel\Desktop, Personalization\Desktop Slideshow, %APPDATA%\Microsoft\Windows\Themes (names, sizes, mtimes, .meta source paths classified and hashed), key LastWriteTimes
  found: now BackgroundType 0, GetStatus 1 (static picture also reports DSS_ENABLED only), GetSlideshow S_FALSE 0 items, both monitors the snapshot picture (path B89EF06C4D8B, content 357559D77BC6), WallPaper = the original path (not Transcoded), Desktop Slideshow key last written 19:22:33.376Z (= SetSlideshowOptions). TranscodedWallpaperCache holds 4 entries: 19:24:00.433Z and 19:25:00.393Z (images #2 and #3 by name of one 57-image folder on H:, not C:\Windows\Web\Wallpaper\Windows), 19:26:13.72Z (the maintainer's pick, H: copy), 21:32:35Z (the original C: path, an all-monitor set by another actor; Control Panel\Desktop last written then)
  implication: (1) a real slideshow was cycling every 60 s on whole minutes at 19:24-19:25, but over a folder the maintainer's Settings attempts had chosen, not the folder handed to SetSlideshow: the 05-18 reproduction state was not a clean shell slideshow (GetStatus without DSS_SLIDESHOW, a folder other than the API's); (2) no image was transcoded between 19:25:00.39 and 19:26:13.72; if the cache keeps the newest 4 entries (19:24:00 survived two later additions), the 19:26:00 tick did not happen, so something stopped the cycling between 19:25:00 and 19:26:00: Sucrose's loops at 19:25:02/19:25:09 are candidates, and so is the maintainer opening Windows Settings after 19:25:58.8 ("Ben seçerim"): not decidable from the files

- timestamp: 2026-12-05T00:48:47.264Z
  checked: Raymond Chen, "Connecting some blocks: Tell me more about the current image in my wallpaper slide show" (2015-03-02) and the IDesktopWallpaper::GetWallpaper documentation (web search summary)
  found: with a slideshow running GetWallpaper(NULL) answers S_FALSE with an empty string, and the per-monitor GetWallpaper(monitorID) is the documented way to name the current slide
  implication: H2 (every monitor read empty, nothing set) is unlikely by documentation, but not excluded on build 26300 without a per-monitor log

- timestamp: 2026-12-05T00:48:47.264Z
  checked: legacy src/Shared/Sucrose.Shared.Space/Helper/Background.cs (SetWallpaper, ResetDefault, SetSetting) and Run.cs
  found: the legacy picture set and the restore go through SystemParametersInfo(SPI_SETDESKWALLPAPER, path, SPIF_UPDATEINIFILE|SPIF_SENDWININICHANGE) for all monitors plus WallpaperStyle/TileWallpaper registry writes; the slideshow is ended only by Skylark DisableSlideshow (the same per-monitor loop as Rust)
  implication: the legacy restore wrote HKCU Control Panel\Desktop\WallPaper = the original path; the Rust restore uses the per-monitor IDesktopWallpaper::SetWallpaper

- timestamp: 2026-12-05T00:48:47.264Z
  checked: run-05.json r18.checks.W1_regNote / W1_off (W1 restore at 19:17:18 through restore_background, one SetWallpaper per monitor)
  found: both monitors' per-monitor GetWallpaper read the snapshot path and content after the restore, but HKCU Control Panel\Desktop\WallPaper named ...\Themes\TranscodedWallpaper; after the later all-monitor set (21:32:35Z, not Sucrose) WallPaper names the original path again (probe now)
  implication: the W1 side effect follows the per-monitor set: the shell keeps the original path per monitor but records only the transcoded file in the legacy single-picture value; an all-monitor set records the path. Same family as W2 (per-monitor IDesktopWallpaper writes leave the global single-picture state - WallPaper, BackgroundType - to the shell), different value and symptom

- timestamp: 2026-12-05T00:54:21.149Z
  checked: instrumentation added to crates/sucrose-platform/src/os_windows/os_wallpaper.rs disable_slideshow (debug level, monitor index only, BackgroundType and GetStatus before/after, per monitor: skipped "no picture" / "picture unreadable" with the error, set again, set failed with the HRESULT); cargo fmt --all, cargo clippy --workspace --all-targets -D warnings (EXIT 0), cargo test --workspace --no-fail-fast (EXIT 0, no failure; log target/desk09-probe/test.log)
  found: builds and passes; behaviour unchanged (same skips, same re-check, same errors)
  implication: a Sucrose run with SUCROSE_LOG=info,sucrose_platform=debug now shows each step of the loop

- timestamp: 2026-12-05T00:54:21.149Z
  checked: target/desk09-probe/experiment.ps1 (read, watch, replay, all); read and watch run now (read-only), replay and all refused without -Consent
  found: read: BackgroundType 0, GetStatus 1, GetSlideshow S_FALSE 0 items, both monitors the same picture, WallPaper the same path; watch 11 s: no tick
  implication: the experiment script is ready for the consented run; it prints kinds and hashes only

## Resolution

root_cause: (not confirmed) disable_slideshow's success test reads only BackgroundType, which the per-monitor SetWallpaper loop did not change in 05-18 W2; whether the loop stopped the slideshow is open (H1/H2/H4)
fix: (pending) instrumentation only so far: per-monitor debug logging in disable_slideshow
verification: fmt, clippy -D warnings and cargo test --workspace pass; no real-desktop write made
files_changed: [crates/sucrose-platform/src/os_windows/os_wallpaper.rs, docs/FEATURES.md]
