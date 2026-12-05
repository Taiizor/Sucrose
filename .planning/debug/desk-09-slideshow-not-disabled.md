---
status: awaiting_human_verify
trigger: "DESK-09 W2: the Windows slideshow is not turned off when Sucrose applies a wallpaper with Background Image on (05-18 F1). BackgroundType stayed 0x2; disable_slideshow does not log its per-monitor steps, so the cause is not established. Side effect W1: after a restore HKCU\\Control Panel\\Desktop\\WallPaper names Themes\\TranscodedWallpaper instead of the original file. Details in .planning/phases/05-m4-product-features/05-18-SUMMARY.md."
created: 2026-12-05T00:36:25.606Z
updated: 2026-12-05T01:22:59.298Z
goal: find_and_fix
---

## Current Focus

hypothesis: CONFIRMED for a slideshow made in Windows Settings (one monitor): disable_slideshow's per-monitor SetWallpaper(m, current slide) does end the slideshow (GetSlideshow S_FALSE/0 items at once, no tick in 130 s, Settings shows Picture), but the shell writes BackgroundType (and the DSS_SLIDESHOW bit of GetStatus) after SetWallpaper returned: still 2/3 at +32 ms, 0/1 at +3 s. The re-check runs within milliseconds of the last set, reads 2 and reports "still a slideshow": a false failure on every Settings-made slideshow
test: (fix applied, commit b8b1bda1; unit tests pass) human-verify CHECKPOINT on the real desktop with the fixed release build: slideshow made in Windows Settings with DISPLAY9 off, then the Settings app CLOSED (SystemSettings.exe not running) before the Windows Slideshow row is turned on with a wallpaper applied and Background Image off. Competing H6: BackgroundType 2 -> 0 is written by the open Settings app, not by explorer (Settings may have been open in experiment step 3; in 05-18 it probably was not, and BackgroundType stayed 2): with Settings closed H6 predicts the row is refused after 5 s with BackgroundType still 2, the async-shell hypothesis predicts off=true within about 1 s
expecting: pass = no save-failed toast, the row stays on, "os slideshow disable checked ... off=true waited_ms<5000", BackgroundType 0, GetStatus 1, GetSlideshow S_FALSE 0, no tick in a 70 s watch, Settings shows Picture when opened afterwards. Refused with BackgroundType 2 at the bound => H6 (read BackgroundType again after the maintainer opens the Settings Background page: 2 -> 0 then confirms H6; the success signal must then change, e.g. to the shell's GetSlideshow/GetStatus, and the 05-18 failure is explained by it)
next_action: return CHECKPOINT REACHED (human-verify): fixed release build on a slideshow made in Windows Settings (DISPLAY9 off), Windows Slideshow row turned on with a wallpaper applied; expect no toast, "os slideshow disable checked ... off=true", BackgroundType 0, no tick in the watch; restore by the maintainer's own pick in Settings and DISPLAY9 back on
bug_class: Bohrbug (deterministic: the re-check always precedes the shell's asynchronous write)
reasoning_checkpoint:
  hypothesis: "disable_slideshow reports 'the desktop background is still a slideshow' for a slideshow it has just ended, because it re-reads BackgroundType within milliseconds of SetWallpaper while the shell writes BackgroundType 2 -> 0 asynchronously (between 32 ms and 3 s later)"
  confirming_evidence:
    - "experiment step 3 (01:02:03.764-01:02:06.814Z): SetWallpaper(m0, same file) hr=0; +0s (32 ms) BackgroundType=2 GetStatus=3 GetSlideshow=S_FALSE items=0; +3s BackgroundType=0 GetStatus=1, slideshow.ini rewritten 0 B at 01:02:04"
    - "130 s watch after the replay: ticks=0 (2 ticks in the 130 s before it, 60 s apart); Settings dropdown shows 'Resim' (Picture) after re-entering the page"
    - "disable_slideshow (crates/sucrose-platform/src/os_windows/os_wallpaper.rs) calls slideshow_active() right after the loop, with no wait; slideshow_active reads BackgroundType first"
  falsification_test: "with the fixed build on a Settings-made slideshow, the toggle is still refused after the 5 s bound while the slideshow stopped (BackgroundType stays 2), or the slideshow keeps ticking after an Ok"
  fix_rationale: "the sets already do the right thing (they end the slideshow); only the success check is premature. Waiting, bounded, for the same signal the gate reads makes the answer match what Windows records, and keeps the gate and the next check in agreement (the next slideshow_active() reads 0, not a stale 2)"
  blind_spots: "the experiment ran with one monitor (DISPLAY9 off, because Settings cannot keep a slideshow with it on); two monitors with a Settings-made slideshow is not run. The 05-18 state (API SetSlideshow, GetStatus 1 right after, BackgroundType 2 still 15 s after the loops) is not explained: the fix still reports it as a failure after 5 s. Who writes BackgroundType 0 (explorer or the open Settings app) is not observed; Settings may have been open during step 3"
  candidate_causes:
    - "code: premature re-check of an asynchronously written value (CONFIRMED by step 3)"
    - "environment: the 05-18 desktop state (API-made slideshow over a folder Settings had chosen, two monitors with a virtual display that makes Settings refuse a slideshow) leaves BackgroundType at 2 after the sets (open, not reproducible without a new consented run)"
    - "code: per-monitor set is a no-op for the same file (H4) - ELIMINATED by step 3"
    - "data: per-monitor GetWallpaper reads empty while a slideshow runs (H2) - ELIMINATED for the Settings-made state (m0 hr=0, a C:\Windows\Web path)"
  and_gate: "no for the confirmed false failure (the premature check alone fails every Settings-made slideshow); the 05-18 failure needed the stuck BackgroundType as well, which a bounded wait does not cover and which stays a separate, unconfirmed state"
w1: "normal Windows behaviour of the per-monitor API, not the W2 mechanism and no Sucrose defect: a per-monitor SetWallpaper keeps the source path per monitor (GetWallpaper(m)) and leaves HKCU Control Panel\Desktop\WallPaper naming the shell's TranscodedWallpaper copy (step 3: stayed themes-transcoded through 130 s); only the all-monitor call (or Settings) writes the source path there (step 4: within 3 s, asynchronously)"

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

## Resolution

root_cause: disable_slideshow decided success by reading BackgroundType right after its per-monitor SetWallpaper calls, but the shell records the end of the slideshow in BackgroundType (and in the DSS_SLIDESHOW bit of GetStatus) asynchronously, between 32 ms and 3 s after the call (experiment step 3; slideshow.ini rewritten 0.2-1.2 s after). The sets themselves end the slideshow (GetSlideshow empty at once, no tick in 130 s, Settings shows Picture), so every slideshow made in Windows Settings was reported as "still a slideshow" and the Windows Slideshow row was refused (and an apply with Disable Windows slideshow ticked failed). Not covered: the 05-18 state (API SetSlideshow after a failed Settings attempt on two monitors with a virtual display), whose BackgroundType still read 2 about 15 s after the sets; the fix still reports that as a failure after its 5 s bound. W1 (WallPaper names Themes\TranscodedWallpaper after a per-monitor restore) is normal Windows behaviour of the per-monitor API (step 3 vs step 4), a different value and mechanism, no Sucrose defect; not changed
fix: after the per-monitor sets, disable_slideshow reads the same state the gate reads (slideshow_active: BackgroundType, GetStatus when that is unreadable) every 100 ms until it says off, for at most 5 s (settle(), settle_bound(changed): no wait when no monitor was set); failure only when it still reads as a slideshow at the bound, with the time waited in the error text. The debug lines add the shell's GetSlideshow item count before and after, off and waited_ms. Restore path unchanged (per monitor), per-display behaviour unchanged, D-040 (web profile) not touched. docs/FEATURES.md OS wallpaper row records the finding, the fix, the 05-18 state left open and W1
verification:
  target_test: { result: pass, test: "crates/sucrose-platform/src/os_windows/os_wallpaper.rs: tests::the_shell_writing_the_kind_late_is_waited_for_and_passes" }
  mutation_check: { result: pass, reason_if_skipped: "no Stryker for Rust; one manual mutant at the fix site instead", mutant_killed: true, mutant: "settle_bound(true) returns Duration::ZERO (the old immediate check)", killed_by: [the_shell_writing_the_kind_late_is_waited_for_and_passes, with_nothing_set_the_state_is_read_once] }
  no_op_deletion: { result: pass, deletion_justified_by_rca: n/a, note: "adds a bounded wait and log fields; the only line removed is the immediate re-check, replaced by the settled one" }
  adjacent_tests: { result: pass, suites_run: ["cargo test --workspace --no-fail-fast: 3094 passed, 0 failed, 129 ignored", "cargo clippy --workspace --all-targets -D warnings", "cargo fmt --all --check"] }
  revert_and_reconfirm: { result: pass (unit level), bug_returned_on_revert: true, fixed_on_reapply: true, note: "revert = the mutant above (the old immediate check) fails the driving test; real desktop: bug present was observed in experiment step 3 (+32 ms still 2), fixed-on-reapply on the real desktop pending the human-verify checkpoint" }
  guardrail_verdict: accepted
  oracle_type: derived (the reading order observed on the real desktop in experiment step 3)
files_changed: [crates/sucrose-platform/src/os_windows/os_wallpaper.rs, docs/FEATURES.md]
