---
status: awaiting_human_verify
trigger: "DESK-09 W2: the Windows slideshow is not turned off when Sucrose applies a wallpaper with Background Image on (05-18 F1). BackgroundType stayed 0x2; disable_slideshow does not log its per-monitor steps, so the cause is not established. Side effect W1: after a restore HKCU\\Control Panel\\Desktop\\WallPaper names Themes\\TranscodedWallpaper instead of the original file. Details in .planning/phases/05-m4-product-features/05-18-SUMMARY.md."
created: 2026-12-05T00:36:25.606Z
updated: 2026-12-05T01:46:43.595Z
goal: find_and_fix
---

## Current Focus

hypothesis: (re-opened after the FAILED human-verify of b8b1bda1) H6 CONFIRMED: BackgroundType is a copy that the Windows Settings app keeps, not the shell. A per-monitor SetWallpaper ends a Settings-made slideshow in the shell (GetSlideshow 1 -> 0 items at once, GetStatus DSS_SLIDESHOW cleared within 3.9 s, slideshow.ini emptied, no tick), but with Settings closed BackgroundType stays 2 until the Settings Background page is opened (it then shows Picture and writes 0). disable_slideshow's success check and slideshow_active (the gate of every toggle/apply) read BackgroundType first, so they report a slideshow the shell has already ended: the toggle is refused after 5 s, and every later toggle/apply re-detects it and sets the pictures again
test: (fix applied: SlideshowReading::active in crates/sucrose-platform/src/os_windows/os_wallpaper.rs; unit tests, clippy, fmt and the workspace tests pass; the mutant that lets the kind decide first is killed) human-verify CHECKPOINT on the real desktop with the new release build: one slideshow made in Windows Settings (DISPLAY9 off) with SystemSettings.exe NOT running, one toggle of the Windows Slideshow row, one read, one watch
expecting: pass = no save-failed toast and the row stays on after ONE click; Service log "os slideshow disable checked background_type=Some(2) status=Some(1) images=Some(0) changed=true off=true waited_ms<5000" (BackgroundType 2 is now expected and fine), read after: GetStatus 1, GetSlideshow S_FALSE 0 items, no tick in a 70 s watch, Settings shows Picture when opened afterwards. Fail = toast/refusal, off=false, or a tick
next_action: return CHECKPOINT REACHED (human-verify, short): release build of the fix commit, scratch target/desk09-verify, Settings-made slideshow with Settings closed, one toggle, one read, one 70 s watch, restore by the maintainer's own pick in Settings and DISPLAY9 back on
bug_class: Bohrbug (deterministic: with Settings closed BackgroundType stays 2 after every per-monitor set)
reasoning_checkpoint:
  hypothesis: "the Windows Slideshow toggle is refused (and every later toggle/apply re-detects a slideshow) because disable_slideshow's success check and slideshow_active decide by HKCU ...Explorer\Wallpapers BackgroundType, which only the Windows Settings app rewrites (when its Background page is open/opened); the shell itself ends the slideshow on the per-monitor SetWallpaper and records that in IDesktopWallpaper::GetStatus (DSS_SLIDESHOW cleared) and GetSlideshow (no item), not in BackgroundType"
  confirming_evidence:
    - "verify run, SystemSettings.exe not running: first call 01:30:56.245 started BackgroundType=2 status=3 images=1, set m0 at .248; checked 01:31:01.268 BackgroundType=2 status=1 images=0 off=false waited 5000 (Service log, verified in the copied file)"
    - "the second call started 01:31:00.151 (3.9 s after the first set) read status=1 images=0: the shell had cleared DSS_SLIDESHOW and its slideshow items with Settings closed, BackgroundType 2"
    - "read 01:32:02 and watch to 01:33:28 (70 s, ticks=0): BackgroundType 2, GetStatus 1, GetSlideshow S_FALSE 0 items, slideshow.ini 0 B written 01:31:40 (the last set); after the maintainer opened Settings > Personalization > Background (dropdown 'Resim' = Picture) read 01:33:47.996 BackgroundType 0; Sucrose logged nothing between 01:31:45 and 01:34:03"
  falsification_test: "with the new build on a Settings-made slideshow (Settings closed) the toggle is still refused after 5 s with GetStatus still 3 or GetSlideshow still holding an item, or a slide ticks after an Ok, or the Settings page shows Slideshow afterwards"
  fix_rationale: "the sets already end the slideshow; only the signal is wrong. Reading the shell's own state (which the shell updates itself, within seconds, with Settings closed) makes the success check true when the slideshow is over and makes the next gate read 'no slideshow' instead of re-detecting a stale 2, without Sucrose writing anything new. BackgroundType still rules a slideshow out for any other kind (legacy parity: Spotlight, picture, colour are never touched) and decides alone when the shell cannot be read"
  blind_spots: "two monitors with a Settings-made slideshow not run (Settings refuses a slideshow with DISPLAY9 on); an API-made slideshow (05-18) whose GetStatus lacked DSS_SLIDESHOW relies on GetSlideshow holding its items (documented, not observed for that state); whether anything other than Settings reads BackgroundType 2 (e.g. explorer at the next sign-in) with an empty slideshow.ini is not run - Settings itself treats the state as Picture; the GetStatus lag bound is known only as < 3.9 s"
  candidate_causes:
    - "code: gate and success check read a value the shell does not maintain (CONFIRMED by the verify run)"
    - "environment: the Settings app as the only writer of BackgroundType 2 -> 0 (CONFIRMED: 0 only after the Background page was opened; Settings was probably open during experiment step 3, which is why that step saw 0 after 3 s)"
    - "code: the bounded wait too short for the shell's write (ELIMINATED: no write came in 2+ minutes)"
    - "data: the 05-18 API-made slideshow a separate stuck state (ELIMINATED as a separate cause: its sets also ran with Settings closed, BackgroundType 2 at 19:25:25 and 0 only after the maintainer's own pick in Settings - the same mechanism)"
  and_gate: "yes, two conditions: (1) Sucrose decides by BackgroundType and (2) Settings is not open when the slideshow ends (the only writer of 0 is then absent). With Settings open the bounded wait passes (experiment step 3). The fix removes (1); (2) is the user's normal state and cannot be required"
w1: "settled: normal Windows behaviour, same family as W2 (a legacy single-value mirror the per-monitor API leaves to Settings) but a separate value and no Sucrose defect. Verify run: 01:30:00 (Settings-made slideshow, before Sucrose ran) WallPaper = themes-transcoded, so Windows itself names its transcoded copy while its own slideshow runs; it stayed so after the per-monitor sets; after the maintainer's pick in Settings (01:35:01) WallPaper = other with the same hash as m0's GetWallpaper (3DE3795DCB28): Settings writes the source path. Sucrose reads GetWallpaper per monitor (SPI_GETDESKWALLPAPER only where the shell object cannot be created); not changed"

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

- hypothesis: H4 - a per-monitor SetWallpaper of the file the monitor already shows is a no-op and the slideshow keeps running
  evidence: experiment step 3 (Settings-made slideshow, one monitor): after SetWallpaper(m0, same file) hr=0, GetSlideshow went S_FALSE/0 items at once, BackgroundType 2 -> 0 within 3 s, no tick in the 130 s watch (2 ticks 60 s apart in the 130 s before), Settings shows Picture
  timestamp: 2026-12-05T01:13:43.512Z

- hypothesis: H2 - every per-monitor GetWallpaper reads empty while a slideshow runs, so disable_slideshow sets nothing
  evidence: experiment steps 2-3: m0 read hr=0x00000000 with a C:\Windows\Web path (the current slide) during the Settings-made slideshow; the replay set it. (For the 05-18 two-monitor state it is not excluded by a log; the new debug lines show it next time)
  timestamp: 2026-12-05T01:13:43.512Z

- hypothesis: (scope note on the first elimination) "the shell writes BackgroundType asynchronously" was eliminated for the 05-18 state only (BackgroundType 2 still 15 s later); for a Settings-made slideshow it is CONFIRMED (step 3: 2 at +32 ms, 0 at +3 s), see Evidence
  evidence: experiment step 3
  timestamp: 2026-12-05T01:13:43.512Z

- hypothesis: the shell (explorer) writes BackgroundType 2 -> 0 a moment after the per-monitor set, so a bounded wait for BackgroundType is enough (the fix in b8b1bda1)
  evidence: human-verify run 2026-12-05 01:30-01:35Z (SystemSettings.exe not running): four disable calls each set monitor 0 and waited 5000 ms; BackgroundType read 2 at every check and stayed 2 through the 70 s watch (to 01:33:28) while GetStatus went 3 -> 1 and GetSlideshow 1 -> 0 items; it became 0 only after the maintainer opened the Settings Background page (01:33:47.996). The 0 at +3 s in experiment step 3 came from the Settings page being open then
  timestamp: 2026-12-05T01:41:42.582Z

- hypothesis: the 05-18 failure was a separate, stuck BackgroundType state (API-made slideshow over a Settings-chosen folder)
  evidence: its two loops (19:25:02, 19:25:09) also ran with Settings closed (the maintainer opened Settings after 19:25:58), BackgroundType 2 at 19:25:25 and 0 only after the maintainer's own pick in Settings: the same Settings-owned BackgroundType as the verify run; no 19:26:00 transcode, consistent with the sets having ended the cycling
  timestamp: 2026-12-05T01:41:42.582Z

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

- timestamp: 2026-12-05T01:13:43.512Z
  checked: consented real-desktop experiment 2026-12-05 00:56-01:06Z (orchestrator, target/desk09-probe/experiment.ps1), step 0-2 (DISPLAY9 off, Slideshow chosen in Windows Settings over C:\Windows\Web\Wallpaper\Windows, img0 and img19, 1 minute)
  found: Settings-made slideshow reads BackgroundType=2, GetStatus=3 (DSS_ENABLED|DSS_SLIDESHOW), GetSlideshow S_OK 1 item, tick 60000, slideshow.ini 743 B; WallPaper = themes-transcoded; m0 GetWallpaper hr=0 names the current slide (windows-web); 2 ticks in 130 s, 60 s apart. Static picture (step 0) reads BackgroundType=0, GetStatus=1, GetSlideshow S_FALSE 0 items, slideshow.ini 0 B
  implication: the Settings-made state differs from the 05-18 API-made one (GetStatus 1 there); here every signal agrees that a slideshow runs and the per-monitor read names a file (H2 does not hold for this state)

- timestamp: 2026-12-05T01:13:43.512Z
  checked: experiment step 3, replay of disable_slideshow's exact calls (-Mode replay -Consent: per attached monitor GetWallpaper(m), SetWallpaper(m, same file)), then 130 s watch; Settings page re-entered by the maintainer
  found: m0 SetWallpaper hr=0 at ~01:02:03.77Z. +0s (01:02:03.796, 32 ms): BackgroundType=2, GetStatus=3, GetSlideshow S_FALSE 0 items. +3s (01:02:06.814): BackgroundType=0, GetStatus=1, slideshow.ini 0 B written at 01:02:04 (0.2-1.2 s after the set). Watch end 01:04:18: ticks=0, BackgroundType 0. Settings dropdown: "Resim" (Picture)
  implication: the per-monitor set ENDS the slideshow (H4 eliminated); the shell updates BackgroundType and GetStatus asynchronously, GetSlideshow synchronously. disable_slideshow's immediate re-check would have read 2 and reported failure for a slideshow it had ended: the confirmed root cause of a false failure (H1 in its asynchronous form)

- timestamp: 2026-12-05T01:13:43.512Z
  checked: experiment step 4 (-Mode all -Consent, W1 question only): SetWallpaper(NULL, the picture of m0) on the now static desktop
  found: hr=0; +0s WallPaper still themes-transcoded; +3s WallPaper = the original windows-web path (hash C55311608ADE = m0's GetWallpaper). BackgroundType 0 throughout. One monitor only
  implication: W1: the legacy single-picture value is written with the source path by the all-monitor call (asynchronously), not by a per-monitor call (step 3 left it themes-transcoded through the 130 s watch); per-monitor GetWallpaper names the source path either way. With 05-18 W1 (two monitors, per-monitor restore -> Transcoded) and the 21:32:35 all-monitor set by another program (-> the path): normal behaviour of the shell's per-monitor API, a different value and mechanism from W2, no effect on what Sucrose reads (it reads GetWallpaper(m); SPI_GETDESKWALLPAPER only in the fallback where the shell object cannot be created)

- timestamp: 2026-12-05T01:13:43.512Z
  checked: experiment step 5 (restore by the maintainer's own pick in Settings, DISPLAY9 back on) and the final read
  found: BackgroundType 0, GetStatus 1, GetSlideshow S_FALSE 0, WallPaper = other (the original kind), both monitors content 357559D77BC6 as in step 0 (path hash differs: Settings stored the same content through another path, as in 05-18)
  implication: the real desktop is back to the pre-experiment picture; no further desktop write is consented

- timestamp: 2026-12-05T01:13:43.512Z
  checked: the 05-18 state against the new data (Evidence 00:48:47 entries; run-05.json W2_api/W2_d)
  found: 05-18: SetSlideshow over C:\Windows\Web\Wallpaper\Windows, GetStatus 1 right after (today GetStatus lagged a set by >32 ms, so 1 may be the lag), BackgroundType 2, the cycled images came from an H: folder Settings had chosen (not the API's folder), Settings could not keep a slideshow with DISPLAY9 on, BackgroundType 2 still about 15 s after the two loops
  implication: the 05-18 desktop was a mixed state reached through a failed Settings attempt plus an API call on two monitors with a virtual display; its stuck BackgroundType is not the asynchronous write (15 s >> 3 s) and is not decidable from the 05-18 data. A bounded wait does not cover it: the fixed code reports it as a failure after the bound (as before), now with the shell's status and slideshow image count in the debug line to tell next time whether the shell still holds a slideshow

- timestamp: 2026-12-05T01:22:03.189Z
  checked: fix in crates/sucrose-platform/src/os_windows/os_wallpaper.rs (settle(), settle_bound(), slideshow_images(); disable_slideshow waits for the gate signal after its sets) and 5 new unit tests; cargo fmt --all --check EXIT 0; cargo clippy --workspace --all-targets -- -D warnings EXIT 0 (target/desk09-probe/clippy3.log); cargo test --workspace --no-fail-fast EXIT 0, 3094 passed, 0 failed, 129 ignored (target/desk09-probe/test3.log)
  found: the driving test the_shell_writing_the_kind_late_is_waited_for_and_passes replays the experiment's reading order (slideshow, slideshow, slideshow, picture) and passes with the bound, and asserts that the immediate check of the old code fails on the same readings; a mutant at the fix site (settle_bound(true) returning zero, i.e. the old immediate check) fails 2 tests (target/desk09-probe/test-mutant.log), restored afterwards
  implication: the decision logic is proven on the seam; the real-desktop behaviour of the fixed build is not run yet (no consent for desktop writes in this run)

- timestamp: 2026-12-05T01:41:42.582Z
  checked: human-verify run of b8b1bda1 (release, scratch target/desk09-verify, SUCROSE_LOG=info,sucrose_platform=debug), copied logs target/desk09-probe/verify-logs/Service.2026-12-05.log and Portal.2026-12-05.log, against the orchestrator's reads
  found: (verified in the files) first call: started 01:30:56.245 background_type=2 status=3 images=1, monitors attached=1 detached=1, "set again monitor=0" at .248, checked 01:31:01.268 background_type=2 status=1 images=0 changed=true off=false waited_ms=5000, WARN and "Windows Slideshow stays off". Second call started 01:31:00.151 (while the first still waited) with background_type=2 status=1 images=0, set monitor 0 again, refused 01:31:05.177. Two more at 01:31:25 and 01:31:40, same readings, same refusal. The Portal log has the four rejections at the same instants (01:31:01.268, 01:31:05.178, 01:31:30.279, 01:31:45.288). No Sucrose log line between 01:31:45.288 and 01:34:03 (portal disconnected)
  implication: the shell cleared DSS_SLIDESHOW and its slideshow items within 3.9 s of the first set with Settings closed; only BackgroundType stayed 2. Each later call passed the gate through BackgroundType alone (status 1, 0 images) and wrote the monitor's picture again for nothing; the toggles also overlapped (each spawn_toggle is its own thread)

- timestamp: 2026-12-05T01:41:42.582Z
  checked: orchestrator reads of the verify run (experiment.ps1 read/watch): 01:30:00.446 (before Sucrose), 01:32:02.042, watch end 01:33:28.126, 01:33:47.996 and 01:33:52.602 after the maintainer opened Settings, final 01:35:01.186
  found: before: BackgroundType 2, GetStatus 3, GetSlideshow S_OK 1 item, slideshow.ini 743 B @01:29:41, WallPaper themes-transcoded. After the toggles: BackgroundType 2, GetStatus 1, GetSlideshow S_FALSE 0 items, slideshow.ini 0 B @01:31:40 (the last set), 70 s watch ticks=0. Settings opened: dropdown "Resim" (Picture), BackgroundType 0 (GetStatus, GetSlideshow, WallPaper unchanged). Final after the maintainer's own pick: BackgroundType 0, WallPaper = other with the same hash as m0's GetWallpaper (3DE3795DCB28)
  implication: H6 confirmed: Windows Settings derives the kind from the shell's state (it showed Picture while BackgroundType was 2) and then writes BackgroundType; explorer does not write it when a per-monitor set ends the slideshow. Windows itself treats BackgroundType 2 + no DSS_SLIDESHOW + empty GetSlideshow as a picture. The gate and the success check must read the shell (GetStatus/GetSlideshow); BackgroundType can only rule a slideshow out

- timestamp: 2026-12-05T01:41:42.582Z
  checked: legacy Skylark.Wing BackgroundImage.cs (whole file) and its callers in src/ (Shared.Live Helper/Run.cs:43, Portal WallpaperSettingViewModel.cs:716, Shared.Space Helper/Background.cs:88)
  found: DisableSlideshow gates and decides its result by GetModeRegistry (BackgroundType) alone, right after the loop, exceptions swallowed; every caller ignores the returned bool; Skylark has no setter for BackgroundType (it writes only Control Panel\Desktop WallPaper/TileWallpaper/WallpaperStyle, and SPI_SETDESKWALLPAPER)
  implication: the legacy app had the same false "still a slideshow" answer but never showed it to the user (the slideshow was ended, the result ignored), and with a stale 2 it set each monitor's picture again at every later call. Writing BackgroundType would be new behaviour (not in the legacy app): not taken; reading the shell's state instead keeps the legacy's visible behaviour (slideshow ended, no error) and fixes the refusal

- timestamp: 2026-12-05T01:41:42.582Z
  checked: W1 against the verify-run reads (WallPaper kind/hash at 01:30:00, after the sets, after the maintainer's pick) with experiment steps 3/4 and 05-18 W1
  found: WallPaper named the shell's transcoded copy while Windows' own Settings-made slideshow ran (before Sucrose did anything), stayed so after the per-monitor sets, and named the source path (= m0's GetWallpaper hash) after the pick in Settings; 05-18: per-monitor restore -> transcoded, a later all-monitor/SPI set by another program -> the path
  implication: W1 is normal Windows behaviour: the single-picture value is a legacy mirror the shell points at its transcoded copy for its own slideshow and per-monitor sets, and Settings (or a whole-desktop/SPI set) writes the source path. Same family as W2 (a global mirror the per-monitor API leaves to Settings), a different value, no Sucrose defect (Sucrose reads GetWallpaper per monitor); not changed. (Step 4's +3 s path write may also have been the open Settings page; the classification does not depend on it)

- timestamp: 2026-12-05T01:46:43.595Z
  checked: fix in crates/sucrose-platform/src/os_windows/os_wallpaper.rs (SlideshowReading {kind, status, images}, active(), kind_stale(); slideshow_active and disable_slideshow's started/settle/checked use it) and 2 new unit tests (a_slideshow_ended_with_the_kind_left_at_slideshow_reads_off with the verify run's readings, the_shell_decides_and_the_kind_only_rules_a_slideshow_out); cargo fmt --all (then --check EXIT 0, target/desk09-probe/fmt4c.log), cargo clippy --workspace --all-targets -- -D warnings EXIT 0 (clippy4.log), cargo test -p sucrose-platform --lib os_wallpaper 10 passed (test-platform4.log), cargo test --workspace --no-fail-fast EXIT 0, 3117 passed, 0 failed, 129 ignored (test4.log)
  found: mutant at the fix site (active() returns self.kind.map(|_| true).or(shell), i.e. a readable kind decides first, the b8b1bda1 and legacy rule) fails both new tests (test-mutant4.log), restored afterwards; read-only probe of the real desktop now (experiment.ps1 -Mode read, 01:43:54Z): BackgroundType 0, GetStatus 1, GetSlideshow S_FALSE 0 items, both monitors the maintainer's picture (DISPLAY9 on), no Rust Sucrose process started
  implication: the decision is proven on the readings observed on the real desktop; the real-desktop run of the new build is pending the human-verify checkpoint

## Resolution

root_cause: two conditions together (AND-gate): (1) disable_slideshow's success check and slideshow_active (the gate of every Windows Slideshow toggle and of the slideshow rule of every apply) decided by HKCU Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers BackgroundType (the legacy GetModeRegistry rule), and (2) that value is kept by the Windows Settings app, not by the shell: the per-monitor SetWallpaper ends the slideshow in the shell (GetSlideshow empty at once, GetStatus DSS_SLIDESHOW cleared within 3.9 s, slideshow.ini emptied, no new slide), but BackgroundType stays 2 until the Settings Background page is open/opened, which shows Picture and writes 0. With Settings closed (the normal state) the check reported "still a slideshow" (at once before b8b1bda1, after the 5 s wait with it) and refused the toggle, and every later gate re-detected the stale 2 and set the pictures again. The experiment's 2 -> 0 after 3 s came from the open Settings page; the 05-18 failure is the same mechanism (sets with Settings closed). W1 (WallPaper naming Themes\TranscodedWallpaper) is normal Windows behaviour of the same family (a legacy single-value copy Settings keeps), a different value, no Sucrose defect; not changed
fix: the slideshow state is now SlideshowReading::active over (BackgroundType, GetStatus bits, GetSlideshow image count): the shell decides (DSS_SLIDESHOW set or images > 0); a kind other than 2 rules a slideshow out (legacy parity: picture, colour and Spotlight are never touched); the kind decides alone only when the shell cannot be read; nothing readable = unknown (nothing written). slideshow_active short-circuits on a non-2 kind without COM, otherwise asks the shell and logs a stale kind at debug level; disable_slideshow settles (100 ms steps, 5 s bound, unchanged) on the shell reading through its own IDesktopWallpaper object. Sucrose writes nothing new: no BackgroundType write (the legacy app had none either; writing it would be a new behaviour needing a decision). docs/FEATURES.md OS wallpaper row: the gate rule, the failed first verify and its cause, the behaviour change against the legacy, W1 as a Settings-kept copy
verification:
  target_test: { result: pass, test: "crates/sucrose-platform/src/os_windows/os_wallpaper.rs: tests::a_slideshow_ended_with_the_kind_left_at_slideshow_reads_off (+ tests::the_shell_decides_and_the_kind_only_rules_a_slideshow_out)" }
  mutation_check: { result: pass, reason_if_skipped: "no Stryker for Rust; one manual mutant at the fix site", mutant_killed: true, mutant: "SlideshowReading::active returns self.kind.map(|_| true).or(shell) (a readable kind decides first: the b8b1bda1 / legacy rule)", killed_by: [a_slideshow_ended_with_the_kind_left_at_slideshow_reads_off, the_shell_decides_and_the_kind_only_rules_a_slideshow_out] }
  no_op_deletion: { result: pass, deletion_justified_by_rca: yes, note: "removes the kind-first decision of slideshow_active and the BackgroundType-only success check; both replaced by the shell reading" }
  adjacent_tests: { result: pass, suites_run: ["cargo test --workspace --no-fail-fast: 3117 passed, 0 failed, 129 ignored (target/desk09-probe/test4.log)", "cargo clippy --workspace --all-targets -- -D warnings (clippy4.log)", "cargo fmt --all --check (fmt4c.log)"] }
  revert_and_reconfirm: { result: pass (unit level), bug_returned_on_revert: true, fixed_on_reapply: true, note: "revert = the mutant above fails the driving test; real desktop: the bug was observed in the failed human-verify run (off=false, BackgroundType 2, status 1, images 0); fixed-on-reapply on the real desktop pending the human-verify checkpoint" }
  guardrail_verdict: accepted
  oracle_type: derived (the readings observed on the real desktop in the human-verify run and experiment step 3, and the Settings page's own verdict "Picture" for kind 2 + no shell slideshow)
files_changed: [crates/sucrose-platform/src/os_windows/os_wallpaper.rs, docs/FEATURES.md]
