---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 81
subsystem: engines-final-check
tags: [maintainer-checkpoint, round-e, libvlc, media-foundation, application-wallpaper, screen-saver, measurements, eng-04, eng-05, desk-02, play-03, prop-05, wapi-07]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "Round E plans 04-72..04-80 (libVLC, the audio probe and application measure role, Media Foundation, Application wallpapers, input, sound rules and pause)"
provides:
  - "The final Round E check: Task 1 machine proofs U0..U8 on the release build, the maintainer's Parts E, A, V and S, the repeated sound and screen saver proofs, the log checks L1..L8 and the unattended measurement of four runs"
  - "Six requirements marked Complete by the Complete rule: ENG-04, ENG-05, DESK-02, PLAY-03, PROP-05, WAPI-07"
  - "Round E engine rows and a reading paragraph in docs/MEASUREMENTS.md; the FEATURES statuses of the Round E rows"
  - "The offline S7/S8 runbook 04-81-S7-S8-RUNBOOK.md for PERF-02 (completes through a SUMMARY addendum)"
  - "Seven defects and findings for /gsd-debug and /gsd-verify-work (F1..F7), recorded in deferred-items.md"
affects: [gsd-debug, verify-work, phase-4-verification]
plan_head_before: 77e74e69b408225483efd2d3ccebf300fe9016c8
plan_head_after: 7a5519ef9fef7d6242e240ac3410b7e625b61715
actuals:
  tokens: 16600
  tasks: 3
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A step the maintainer called ok is still read against the logs and the probes (E2 by the session levels, A5 by the test app's own log, which showed it never ran the launcher path)"
    - "A sound or level claim is a probe number, never an ear: audible = session level x peak"
key-files:
  created:
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/04-81-S7-S8-RUNBOOK.md
  modified:
    - docs/MEASUREMENTS.md
    - docs/FEATURES.md
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md
key-decisions:
  - "Requirements are marked by the Complete rule cell by cell: a requirement with one failed or unchecked cell stays out of requirements-completed even when the rest of its steps passed (TYPE-06, DESK-05, PLAY-01, PLAY-02, PLAY-04, PLAY-05, PERF-03)"
  - "The Application row of the measurement is written by hand because the row tool refuses a result without a GPU adapter, as in 04-71"
  - "Addendum (2026-12-01): after the F1-F7 fixes and re-checks TYPE-06, PLAY-01, PLAY-02, PLAY-04, PLAY-05 and PERF-03 are Complete by the rule (case 1, every cell passed); DESK-05 stays open for the 04-82 frame-server plan (Fill) and PERF-02 for the offline S7/S8 run"
  - "Addendum (2026-12-01, PERF-02): the maintainer's offline S7 (sleep) and S8 (user switch) run passed the runbook's checks (all checks passed) and both of the maintainer's notes, so PERF-02 is Complete by the runbook's rule (case 1); lock and log out had passed in 04-71"
requirements-completed: [ENG-04, ENG-05, DESK-02, PLAY-03, PROP-05, WAPI-07, TYPE-06, PLAY-01, PLAY-02, PLAY-04, PLAY-05, PERF-03, PERF-02]
coverage:
  - id: D1
    description: "libVLC and the built-in player (Media Foundation) play the maintainer's videos on his desktop; libVLC is pinned, verified, placed and loaded"
    requirement: ENG-04
    verification:
      - kind: integration
        ref: "U3 engines tests (a_brightness_change_reaches_the_running_libvlc_video, a_video_on_libvlc_plays_in_step_on_two_monitors, a_video_plays_on_media_foundation) and U0 fetch-engines (libvlc 3.0.24 sha256 verified, placed next to the release exe)"
        status: pass
      - kind: manual_procedural
        ref: "E1 ok (libVLC, his video), E3 ok (built-in player); U6 no-engine run fell back to the built-in player"
        status: pass
    human_judgment: true
    rationale: "That the picture plays is a visual judgment; the logs show engine started engine=\"Vlc\" and engine=\"MediaFoundation\""
  - id: D2
    description: "Duplicate and Span on libVLC, Media Foundation and Application: one renderer or program per monitor, one over the union in Span, exactly one audible session per Duplicate group"
    requirement: DESK-02
    verification:
      - kind: integration
        ref: "U3 two-monitor tests, Span runs (span-runs.txt), the Application Duplicate and Span tests; U4a audible_sessions=1 on mpv, libVLC, Media Foundation and the test app"
        status: pass
      - kind: manual_procedural
        ref: "E5 ok, A2 ok, A3 ok"
        status: pass
    human_judgment: true
    rationale: "The pictures in step on two monitors are a visual judgment; the follower drift summaries are logged"
  - id: D3
    description: "The desktop-focus sound rule reaches libVLC, Media Foundation and Application wallpapers and the sound comes back on a desktop click"
    requirement: PLAY-03
    verification:
      - kind: integration
        ref: "U4d desktop runs: sound rules muted=true reason=desktop, audible_sessions=0 on all three; U3 a_silenced_application_is_set_to_level_zero_and_comes_back; V1 probe: the audible level toggled silent and 0.049988 three times"
        status: pass
    human_judgment: false
  - id: D4
    description: "Properties of a libVLC theme and the per-wallpaper volume (the VLC built-in set, D-06)"
    requirement: PROP-05
    verification:
      - kind: integration
        ref: "U3 a_brightness_change_reaches_the_running_libvlc_video; E2 probe: session level 0.300 and audible 0.014996 at volume 30, level 1.0 and audible 0.049988 at 100"
        status: pass
      - kind: manual_procedural
        ref: "E2 ok"
        status: pass
    human_judgment: true
    rationale: "That the brightness changes the picture is a visual judgment"
  - id: D5
    description: "Mouse and keyboard input reaches an Application wallpaper"
    requirement: WAPI-07
    verification:
      - kind: integration
        ref: "U3 input_posted_to_an_application_reaches_its_window; the test app's own log counted 2032 input mousemove, 28 lbuttondown, 29 lbuttonup and 28 key lines"
        status: pass
      - kind: manual_procedural
        ref: "A4 ok"
        status: pass
    human_judgment: false
  - id: D6
    description: "Stretch modes on libVLC and Media Foundation (DESK-05) and loop (PLAY-01)"
    requirement: DESK-05
    verification:
      - kind: manual_procedural
        ref: "E4: libVLC right in all four modes; Media Foundation wrong in None, Fill and Uniform (F1). E6: Media Foundation right; libVLC Loop off jumps to the start and freezes, Loop on after the end shows about 1 s black (F2)"
        status: fail
    human_judgment: true
    rationale: "Failed in the maintainer's run; DESK-05 and PLAY-01 stay open"
  - id: D7
    description: "Engine-level pause and the global volume with sound on libVLC, Media Foundation and Application (PLAY-05, PLAY-02) and the others-silent rule (PLAY-04)"
    requirement: PLAY-05
    verification:
      - kind: manual_procedural
        ref: "E7: libVLC shows a black rectangle, a black screen and then the video after a Heavy resume (F3); A6: the test app froze, not black, but its sound was never heard (F4); U4d silent rerun clean on libVLC and Media Foundation only"
        status: fail
    human_judgment: true
    rationale: "Failed or not checked in the maintainer's run; PLAY-05, PLAY-02 and PLAY-04 stay open"
  - id: D8
    description: "Application wallpapers: Per display, Duplicate, Span, launcher, Arguments (TYPE-06) and the screen saver (PERF-03)"
    requirement: TYPE-06
    verification:
      - kind: manual_procedural
        ref: "A1 to A3 ok; A5 never ran the launcher path because a Use from the Portal starts the program without its Arguments (F4); S5b ok, S5a unresolved (F5); U5 proved that SC_SCREENSAVE sets the running state and the rule acts"
        status: fail
    human_judgment: true
    rationale: "Failed or unresolved in the maintainer's run; TYPE-06 and PERF-03 stay open"
duration: about 2h 30m
completed: 2026-11-30
status: complete
---

# Phase 04 Plan 81: Round E final check Summary

**Round E (libVLC, the built-in Media Foundation player and Application wallpapers) checked on the maintainer's machine and measured: ENG-04, ENG-05, DESK-02, PLAY-03, PROP-05 and WAPI-07 pass every cell; the built-in player's stretch placement, libVLC's loop and Heavy resume, and an Application started with Use from the Portal (which drops its Arguments) are defects, so TYPE-06, DESK-05, PLAY-01, PLAY-02, PLAY-04, PLAY-05 and PERF-03 stay open; PERF-02 completes through a SUMMARY addendum after the maintainer's offline S7/S8 run.**

## Performance

- **Duration:** about 2 h 30 min wall clock: Task 1 from about 19:45Z (first U3 test 19:52Z), the maintainer's run from T0 20:51:44Z to about 21:41Z, the unattended measurement 21:56Z to 22:04Z, close-out after that (logs are UTC, local is UTC+3)
- **Started:** 2026-11-30T19:45:00Z (about)
- **Completed:** 2026-11-30T22:11:27Z
- **Tasks:** 3 (Task 1 proofs and runbook, Task 2 ready gate, Task 3 maintainer run, measurement, log checks, docs)
- **Files modified:** 4 (the runbook, docs/MEASUREMENTS.md, docs/FEATURES.md, deferred-items.md)

## Accomplishments

- Task 1 proved on the release build that Round E is in the binary, that his settings migrate with the expected rules, that every Round E ignored test but one passes and that the sound probes read one audible session per Duplicate group on all four engines.
- The maintainer ran Parts E, A, V and S on his desktop; the logs and probes were read against each answer and found three engine defects (F1 to F3), one Application defect (F4) and one unresolved step (F5).
- Six requirements pass every cell and are Complete; seven stay open with the failure or the unchecked step named; PERF-02 waits for the offline run.
- Measured (release, Rust only): the same 4K 60 fps H.264 video costs 353 MB working set and 1067 MB private on mpv, 376 and 824 MB on libVLC, 351 and 356 MB on Media Foundation, at 61.7 to 63.9 percent GPU on all three; the test Application wallpaper costs 60 MB in total.
- The S7/S8 runbook for sleep and user switch is committed (8c905b2b); a later session marks PERF-02 from its logs.

## Task 1 proofs (first executor, scratch under target/round-e-probe)

- **U0 build:** release build of HEAD 77e74e69 (the plan's code; the only later commit is the runbook, docs only); SUMMARYs 04-72..04-80 committed; no build input changed; `cargo xtask fetch-engines`: libmpv v0.42.0-38, CEF 156.0.31 and libvlc 3.0.24 up to date with the pinned SHA256 values and placed next to the release exe (`target/release/vlc` up to date); 170 GB free at the close.
- **U1 migration (u1.json):** Lock, Sleep, Console and Session = Close, ScreenSaver = Pause, every other rule Resume, PausePerformanceType Light, WallpaperVolume 100, VolumeDesktop and VolumeSilent off, VolumeSilentSensitivity 10 (set to 2 in the scratch copy), engines Video mpv, Gif mpv, Url, Web and YouTube CEF, Application AuroraLive, PerDisplay with DISPLAY1 assigned, loop true, stretch UniformToFill. As expected; no difference.
- **U2 library:** scratch library with the media and application fixtures (tone-video, video-file with the H.264 tone clip, stretch-square 720x720, app-plain, app-launcher, app-sound, app-mover, app-engine, app-nowindow, app-recreate) and read-only copies of his selected video, a GIF and others; nothing written to H:\Sucrose or %APPDATA%\Sucrose.
- **U3 tests:** every Round E ignored test of `apps/sucrose/tests/engines.rs` run alone passed except one: a_brightness_change_reaches_the_running_libvlc_video, a_display_mode_change_moves_the_wallpaper_to_the_union_and_back, a_heavy_pause_hides_the_application_behind_its_picture, a_heavy_pause_keeps_the_picture_and_releases_libvlc, a_heavy_pause_keeps_the_picture_and_releases_media_foundation, a_silenced_application_is_set_to_level_zero_and_comes_back, a_video_on_libvlc_plays_in_step_on_two_monitors (61.3 s), a_video_on_media_foundation_plays_in_step_on_two_monitors (51.5 s), a_video_plays_on_media_foundation, a_window_that_keeps_moving_is_put_back_until_the_cap, an_application_plays_at_the_global_volume_and_its_follower_is_silent, an_application_that_exits_ends_its_renderer_as_a_failed_start, an_application_theme_runs_one_process_per_assigned_monitor, an_application_without_a_window_is_closed_and_reported, arguments_reach_the_application_as_one_quoted_argument, duplicate_runs_one_application_per_monitor, input_posted_to_an_application_reaches_its_window, loop_mode_turned_on_after_the_end_plays_a_media_foundation_video_again, span_runs_one_application_over_the_union, the_application_ends_with_its_renderer, the_play_button_of_a_launcher_is_clicked_and_its_window_embeds. **FAILED:** a_recreated_main_window_is_embedded_again (twice, engines.rs:1204): a test-setup defect, see F7; its own log shows the window embedded again. The libVLC crate's ignored tests (8 passed, 28.7 s) and the workspace run (35 test binaries, 0 failed) passed. The existing Duplicate evidence of mpv, the GIF renderer, CEF and WebView2 is the non-ignored placement and service tests (all passed) and the two-monitor display mode test; the 04-44 CEF and WebView2 probes were not rerun on real pages.
- **U3 Span runs:** libVLC (tone-video) `wallpaper placed monitor=span:all ... rect=[0, 0, 3840, 1080]`, one renderer, `engine started engine="Vlc"`, `vlc first frame elapsed_ms=1423`; Media Foundation (video-file) the same rect, `engine started engine="MediaFoundation"`, `media foundation first frame`.
- **U4 sound (u4.txt and the orchestrator reruns):** U4a, one audible session per Duplicate group: mpv audible_sessions=1 (0.035347), libVLC 1 of 2 sessions (0.049988), Media Foundation 1 of 2 (0.006861), test app 1 of 2 (0.049994, the follower's session at level 0.000). U4b, Engine Volume 100: libVLC level 1.000 audible 0.049988, Media Foundation 1.000 and 0.006861, test app 1.000 and 0.049994. U4c, Engine Volume 30: libVLC level 0.300 audible 0.014996, Media Foundation 0.300 and 0.002058, test app 0.300 and 0.014998 (audible in the ratio of the level). U4d desktop rule: audible 0 on all three, `sound rules muted=true reason=desktop volume=0`, foreground window class CASCADIA_HOSTING_WINDOW_CLASS. U4d silent rule: the first run was invalid (another application on his PC was playing: the control run with no source muted at start in 4 of 4 tries); the rerun with the maintainer's sound apps closed (libVLC and Media Foundation only): libVLC quiet baseline, `sound rules muted=true reason=silent` 1.69 s after the outside source started and `muted=false` 1.78 s after it stopped; Media Foundation 1.85 s and 2.30 s. The Application was not rerun.
- **U5 screen saver (s5.txt):** Bubbles.scr selected, ScreenSaveActive=1, ScreenSaverIsSecure=0, ScreenSaveTimeOut=60. `SC_SCREENSAVE` through `WM_SYSCOMMAND`: SPI_GETSCREENSAVERRUNNING became 1 at 0.2 s and stayed 1 for the 12 s of two attempts; `rule active condition=ScreenSaver action=Pause` within 150 ms and `rule recovered` when Bubbles.scr was ended; renderer `pause changed paused=true` then `paused=false`. In the first attempt the screen saver ended after about 1 s (the PC was in use). Pass.
- **U6 (ENG-05, no engine installed):** `target/round-e-noengines/sucrose.exe` alone: `engine chosen kind=Video configured=MpvPlayerLive engine=BuiltInVideo fell_back=true`, `engine started engine="MediaFoundation"`, `media foundation first frame`. Pass. The codec failure tests passed in the workspace run.
- **U7 runbook:** `.planning/phases/04-m3-engines-and-the-wallpaper-api/04-81-S7-S8-RUNBOOK.md` (LF, English, no WSL path), scratch data in `target/round-e-s78`, committed in 8c905b2b.
- **U8 findings flagged by 04-72..04-80 and where they stand:** the 04-75 gap (a Use between two libVLC or mpv themes keeps the previous theme's property values; `LoadSource` carries no properties): no step re-checks it, still open in deferred-items.md for /gsd-verify-work; libVLC's gamma filter may show no effect (legacy limit): no step; the black gap before libVLC's first picture after a Heavy resume (04-74, 04-77): re-checked by E7, now seen (F3); the 04-78 WARN lines at an Application start and the Unsupported pause and volume: closed by 04-80 (A6 shows the pause; the volume part is F4); T-04-172 (a level left at 0 by a killed renderer): not exercised; the screen-saver-driven failures of portal.rs tests: see note 12 of the run, rerun alone when seen.

## Ready gate (Task 2)

Presented in Turkish with the step map and the offer to cut a step. Reply: "başla tam" — "start, full variant" (the full step list, no cuts). Nothing ran before it.

## Task 3: the maintainer's run

T0 (Portal started with focus, scratch data `target/round-e`): 2026-11-30T20:51:44Z. Stopped at about 21:41:30Z. The Portal ran in Turkish.

### Replies (verbatim, with translations)

**Part E**

> e1 ok
> e2 ok
> e3 ok
> e4 none sol üstte oynatıyor, fill sağda ve solda siyahlıklar var, uniform solda oyunuyor sağda siyahlık var, uniform fill videoyu kırpıp ekranı kaplıyor: builtin. vlc: none ortada oynuyor etrafda siyahlıklar var, fill ekrana gerilmiş, uniform yanlarda siyahlıklar, uniform fill videoyu kırpıp tam ekranı kaplıyor
> e5 ok
> e6 vlc de loopu kapatınca video tekrar baştan başlıyor gibi oluyor, sonra video görüntüsü ekranda kalıp duruyor. loopu geri başlatınca da ekranda bir saniyelik falan siyah ekran görünüp video oynamaya başlıyor. builtin'de sorun yok gibi. loop kapatılınca videonun son karesi ekranda görünmeye devam ediyor, loopu açınca da oynamaya başlıyor
> e7 vlc'de durdurma sonrası tekrar devam ederken ekranın sol üstünde siyah dikdörtgen görünüp kayboluyor sonra video siyah ekran görünüp ardından devam ediyor. builtinde sorun yok gibi

Translation: E1, E2, E3 and E5 ok. E4, built-in (Media Foundation): None plays at the TOP-LEFT (expected centred), Fill shows black bars right and left (expected stretched to the screen), Uniform plays on the LEFT with black on the right (expected centred with bars on both sides), Uniform to Fill crops and fills the screen (correct). libVLC: None plays centred with black around, Fill stretched, Uniform bars at the sides, Uniform to Fill crops to full screen (all four correct). E6, libVLC: turning Loop off makes the video seem to start again from the beginning, then the picture stays on screen and stops; turning Loop back on shows about one second of black screen, then the video plays. Built-in seems fine: with Loop off the last frame stays, with Loop on it plays. E7, libVLC: when it resumes after the pause, a black rectangle appears at the top-left of the screen and disappears, then the video shows a black screen and then continues. Built-in seems fine.

**Part A**

> a1 ok
> a2 ok
> a3 ok
> a4 ok
> a5 play tuşunu göremedim ama ana ekran oldu duvar kağıdı olarak
> a6 temanın sesi yok o yüzden sesi doğrulayamam. onun dışında görüntü siyah falan olmadı

Translation: A1 to A4 ok. A5: "I could not see the Play button, but the main screen became the wallpaper." A6: "The theme has no sound, so I cannot verify the sound; apart from that the picture did not go black or anything." A6 repeated at the orchestrator's request: "a6 tamam" — "A6 done".

**Part V:** "V hazır" ("V ready"; the orchestrator then started the probe and said go), "V bitti" ("V done").

**Part S:** "S hazır" ("S ready", S5a on mpv); after S5a: "açıkçası masaüstünü izlemiyordum o yüzden dondu mu siyah ekran oldu mu görmedim. S5b hazır" — "honestly I was not watching the desktop, so I did not see whether it froze or went black. S5b ready"; after S5b: "s5b ok, sorun yok / s5a hazır" — "S5b ok, no problem / S5a ready" (S5a repeated); after the S5a repeat: "siyah ekran oldu gibi ama çok hızlıydı kavrayamadım bile siyah ekran mı oldu video loopdan dolayı başa döndüğü için mi öyle hissettim" — "it seemed to go black, but it was so fast I could not even grasp whether it was a black screen or whether I felt that because the video went back to the start because of the loop".

**Before the measurement rerun:** "ekran koruyucuyu kapattım. ölçüm hazır" — "I turned the screen saver off. Measurement ready."

### What the logs show behind each answer (UTC)

- **E1, E3 (engines):** `engine started engine="Vlc"` 20:53:20Z and `engine="MediaFoundation"` 20:55:32Z on his videos (renderer 0).
- **E2:** the E probe (20 min, 500 ms) read the libVLC renderer at level 1.000 (audible 0.049988), at level 0.300 (audible 0.014996, 20 samples) and a slider ramp through 0.800, 0.310 and 0.080; Service `the wallpaper volume was sent to the renderers volume=30` 20:55:05Z and `volume=100` 20:55:15Z.
- **E4:** `stretch changed` None, Fill, Uniform, UniformToFill at 20:56:34 to 20:58:03Z (Media Foundation, first pass) and again at 20:59:19 to 21:00:26Z (libVLC) and 21:02:14 to 21:02:18Z (Duplicate check). The Service placed stretch-square at `rect=[0, 0, 1920, 1032]` and 1.5 s later `[0, 0, 1920, 1080]` (observation in deferred-items.md).
- **E5:** Duplicate placed 21:01:13Z, `mode=SameDuplicate started=1 failed=0`, DISPLAY1 `[0, 0, 1920, 1080]` and DISPLAY9 `[1920, 0, 3840, 1080]`; follower drift summaries (30 ticks each): libVLC mean 7.72 frames, max 42.1, 2 seeks (the first, 21:01:44Z) then mean 1.21, max 6.46, 0 seeks and mean 1.47, max 4.48, 0 seeks; Media Foundation mean 3.73, max 9.62, 4 seeks (21:03:25Z); GIF Duplicate started `engine="BuiltInGif"` on both renderers 21:03:50Z; back to Per display 21:04:09Z.
- **E6:** `loop changed looping=false` and `looping=true` six times each, 21:07:01Z to 21:10:19Z, across libVLC and Media Foundation. The logs cannot show the picture (jump to the start, freeze, black).
- **E7:** `rule active condition=Focus action=Pause` and `rule recovered condition=Focus` seven times (21:11:36Z to 21:14:35Z); `heavy pause engine="Vlc" frame=1.0` four times (positions 2.375, 4.922, 4.928, 0.277) and `heavy pause engine="MediaFoundation" frame=1.0` three times. The pause kept the picture on both; the black rectangle and black screen after the resume on libVLC are the maintainer's observation only.
- **A1 to A3:** `theme used kind=Some(Application) transition=Restart` 21:17:02Z, `application window embedded class=SucroseAppFixture ... rect=[0, 0, 1920, 1080]`; Span 21:18:01Z `wallpaper placed monitor=span:all ... rect=[0, 0, 3840, 1080]`, `started=1`; Duplicate 21:19:42Z `started=2 failed=0` with windows at `[0, 0, 1920, 1080]` and `[1920, 0, 3840, 1080]`; Per display again 21:20:32Z.
- **A4:** the test app's own log (target/round-e-lib/Library/app-plain/app-wallpaper.log, no timestamps, earlier test runs included): 2032 `input mousemove`, 28 `input lbuttondown`, 29 `input lbuttonup`, 28 `input key` lines and 5 `started pid` lines.
- **A5 (the finding F4):** no `application launcher clicked` line exists in any log; app-launcher/app-wallpaper.log holds 4 `started pid` lines (pids 8512, 24572, 35632, 13324), none with the `launcher` argument and 14 `input mousemove` lines; the main window was embedded directly (`application window embedded` 21:21:57Z to 21:23:35Z, ten of them while the maintainer switched themes). app-sound/app-wallpaper.log: `started pid=28312 cmdline="...\app-sound\app_wallpaper.exe" "sound"` plus `sound on` (Task 1, the service started with the theme selected) against `started pid=10616 cmdline="...\app-sound\app_wallpaper.exe"` with no argument and no `sound on` (the Portal's Use at 21:23:35Z); the Service line is `theme used kind=Some(Application) transition=Restart`. So a Use from the Portal drops the SucroseInfo `Arguments`.
- **A6:** `rule active condition=Focus action=Pause` 21:24:45Z, 21:25:26Z, 21:27:36Z with `application paused level=Light`, `application paused level=Heavy`, `heavy pause engine="Application" frame=0.9994` (0.99935, 0.99935, 0.99937) and `application resumed` 9, 7 and 7 s later. The A6 probe (21:26:12Z, 240 s) read `sessions=0`: the test app had no audio session at all because of F4. The maintainer's own screen saver started by itself at 21:29:00Z (idle 60 s) and ended 21:30:56Z. **Correction:** the orchestrator first told the maintainer that the A6 probe missed because it only follows processes present at its start; that was wrong (the E probe saw 12 sessions); the cause is F4.
- **V1:** V1 probe (21:32:57Z, 120 s, libVLC tone-video, VolumeDesktop on): the audible level toggled between 0.049988 and 0 three times; Service `sound rules muted=true reason=desktop` 21:33:16.844Z and 21:33:32.853Z, `muted=false` 21:33:25.858Z and 21:33:41.215Z (the rule turned off at 21:33:41Z); earlier toggles at 21:32:21Z to 21:33:10Z.
- **S5a, S5b:** S5a mpv first try: `rule active condition=ScreenSaver action=Pause` 21:36:11.406Z, `pause changed paused=true level=Light`; the maintainer was not watching and did not move the mouse, so the orchestrator ended Bubbles.scr after about 85 s; `rule recovered` 21:37:34.407Z, `paused=false`. S5b libVLC: active 21:39:02.418Z, recovered 21:39:16.405Z (mouse moved); ok. S5a repeat: active 21:40:21.407Z, recovered 21:40:37.412Z; the maintainer is unsure what he saw (F5).

## Log findings (logs copied to target/round-e-logs; every check first confirmed the Service, Renderer and Portal logs exist and are not empty)

- **L1 panicked and ERROR:** none in any log. WARN: two `libmpv: client removed during hook handling prefix=cplayer` lines (one in the maintainer run, one in the mpv measurement run).
- **L2 engine started after each engine change:** Mpv 20:51:45Z; Vlc 20:53:20Z (E1); MediaFoundation 20:55:32Z (E3); Vlc 20:59:22Z; MediaFoundation 21:02:59Z; BuiltInGif 21:03:50Z; then Vlc and MediaFoundation again for E6 and E7 (21:06:44Z to 21:13:28Z); Application 21:17:03Z (A1) and eight more through 21:23:35Z; Vlc 21:32:07Z (V1), Mpv 21:35:39Z (S5a), Vlc 21:37:59Z (S5b), Mpv 21:39:58Z (S5a repeat). Renderers 1 and 2 carry the second monitor's starts (Vlc 21:01:13Z, MediaFoundation and BuiltInGif 21:02:59Z and 21:03:50Z, Application 21:18:02Z and 21:19:43Z).
- **L3 follower drift summaries:** listed under E5 above.
- **L4 heavy pause frame fractions:** libVLC 1.0 (four), Media Foundation 1.0 (three), Application 0.9993 to 0.9994 (three); no `no frame captured` line.
- **L5 Application:** the `application window embedded` lines of A1 to A5 above, no `application launcher clicked` line, input counts as in A4; the log holds only message names, no content.
- **L6 screen saver:** `rule active`, `rule recovered` and the renderers' `pause changed` pairs for S5a (twice), S5b and the unplanned idle start of 21:29:00Z, all in step.
- **L7 stretch changed:** the sixteen lines under E4 and E5, each Stretch value in order.
- **L8 loop changed:** twelve lines (six off, six on) under E6.

## Unattended measurement (orchestrator, release; UTC)

Data folder `target/round-e-meas`, `sucrose.exe --no-portal`, Per display with DISPLAY1 only, every rule Resume (including ScreenSaver, Light, VolumeDesktop and VolumeSilent off), Engine Volume 100, Uniform to Fill, hardware acceleration on; each run: wait for `engine started`, `cargo xtask measure --side rust --warmup 30 --duration 60`, taskkill, 0 processes left. A first set (21:42Z to 21:45Z) was discarded: the maintainer's screen saver ran during the mpv run and his input touched the libVLC run; he turned the screen saver off and all four runs were repeated (21:56Z to 22:04Z). No `rule active` line in any final Service log. The C# side was not measured (unattended without C#, the maintainer's choice at planning).

| Run (target/measure/) | Working set avg (peak) | Private | CPU avg (peak) | GPU | GPU memory | dwm.exe GPU |
|---|---|---|---|---|---|---|
| mpv, round-e-mpv.json | 353 MB (407) | 1067 MB | 0.88 % (2.1) | 63.9 % | 697 MB dedicated / 94 shared | 12.0 % |
| libVLC, round-e-vlc.json | 376 MB (481) | 824 MB | 0.61 % (2.0) | 63.6 % | 435 / 108 | 5.0 % |
| Media Foundation, round-e-mf.json | 351 MB (374) | 356 MB | 0.37 % (1.0) | 61.7 % | 479 / 230 | 11.1 % |
| Application (app-plain, round-e-app.json) | 60 MB (60) | 16 MB | 0.02 % (0.3) | 0 % | 0 / 0 | 4.4 % |

The three video runs use the same file (the maintainer's selected H.264 4K 60 fps silent video, folder 04GPovw137ckv8zn6COasdreF) and one GPU. The Application run is the test app (not a real application) with its conhost.exe; the row tool refused it for lack of a GPU adapter, so its row is written by hand. Rows and the paragraph "Round E engines, reading the numbers." are in docs/MEASUREMENTS.md (commit 7a5519ef). Nothing was tuned.

## Requirement parts per engine, with each cell's outcome

"earlier" cells counted as passed only where the quoted SUMMARY (with addenda) marked them passed.

| Requirement: part | Cells | Outcome |
|---|---|---|
| ENG-04: libVLC pinned, verified, placed, detected | U0, U3 | passed (sha256 verified, vlc folder placed, tests ok) |
| ENG-04: libVLC plays video when installed | U3, E1 | passed |
| ENG-05: plays with no engine installed | U6, U3 | passed (fell_back=true to BuiltInVideo, first frame) |
| ENG-05: a missing codec is reported with the hint | U3 | passed (codec failure tests) |
| ENG-05: plays the maintainer's video | E3 | passed |
| TYPE-06: one process per assigned monitor | U3, A1 | passed |
| TYPE-06: one per monitor in Duplicate, one over the union in Span | U3, A2, A3 | passed |
| TYPE-06: real window handles, main window, Play!, timeout, fights, Arguments | U3 (04-79 tests), A5 | FAILED: A5 never ran the launcher path and a Use drops the Arguments (F4); a_recreated_main_window_is_embedded_again fails on its setup (F7) |
| DESK-02: per display | earlier, U3, E1, E3, A1 | passed |
| DESK-02: span | earlier, U3 span runs, A3 | passed |
| DESK-02: duplicate works | U3, U4a, E5, A2 | passed (one audible session per group on all four engines) |
| DESK-05: stretch mapped per engine | U3, E4 | FAILED on Media Foundation (F1); libVLC passed |
| PLAY-01: loop | earlier, U3, E6 | FAILED on libVLC (F2); Media Foundation passed |
| PLAY-01: shuffle | n/a | n/a |
| PLAY-02: global volume | earlier, U3, U4b, U4c, E2, A6 | libVLC, Media Foundation and Application level passed; A6's sound NOT checked (F4) |
| PLAY-03: sound only while the desktop is focused | earlier, U4d, V1, U3 | passed |
| PLAY-04: sound only while other apps are silent | earlier, U4d | libVLC and Media Foundation passed (rerun); Application NOT cleanly measured |
| PLAY-05: engine-level pause, no suspension | earlier, U3, E7, A6 | FAILED on libVLC after a Heavy resume (F3); Media Foundation and Application passed |
| PROP-05: built-in set with the volume | earlier, U3, E2 | passed |
| WAPI-07: input to Application wallpapers | U3, A4 | passed |
| PERF-03: the screen saver | U3, U5, S5a, S5b | U3, U5, S5b passed; S5a unresolved (F5) |
| PERF-02: sleep and user switch | the offline runbook | not run in this session |

## Outcome by the Complete rule

Rule (the shared rule, verbatim): (1) the run finished and every proof of the requirement's last part passed → the SUMMARY lists it in `requirements-completed`; (2) the run finished but a proof of the requirement measured a FAIL or a step of it was not checked (for example no playlist link, an unreachable site, a debug fix that has not landed) → the SUMMARY's front matter says `status: complete` (the run finished), the requirement is left out of `requirements-completed`, and the failure or the unchecked step is recorded verbatim and flagged for /gsd-verify-work; (3) the run was skipped or did not finish → a halted SUMMARY (`status: halted`) with `requirements-completed: []`. The run finished (case 1 or 2 for each ID).

- **Complete (case 1):** ENG-04, ENG-05, DESK-02, PLAY-03, PROP-05, WAPI-07.
- **Open (case 2), failure or unchecked step recorded verbatim:** TYPE-06 (A5 never ran the launcher path, F4, and F7); DESK-05 (E4: "none sol üstte oynatıyor, fill sağda ve solda siyahlıklar var, uniform solda oyunuyor sağda siyahlık var" on the built-in player, F1); PLAY-01 (E6 on libVLC, F2); PLAY-02 (A6 sound never heard, "temanın sesi yok o yüzden sesi doğrulayamam", F4); PLAY-04 (the Application part of U4d not cleanly measured); PLAY-05 (E7 on libVLC, F3); PERF-03 (S5a: "siyah ekran oldu gibi ama çok hızlıydı", F5).
- **PERF-02 completes through a SUMMARY addendum after the maintainer's offline S7/S8 run.** The runbook is `.planning/phases/04-m3-engines-and-the-wallpaper-api/04-81-S7-S8-RUNBOOK.md`; a later session reads `target\round-e-s78\Log`, re-runs its checks and writes the addendum under the Complete rule, as 04-71 did for PERF-08. PERF-02 is not in `requirements-completed`.

## Findings for /gsd-debug

All recorded verbatim in deferred-items.md: **F1** (E4, Media Foundation None, Fill and Uniform placed wrongly), **F2** (E6, libVLC Loop off jumps and freezes, Loop on after the end shows about 1 s of black), **F3** (E7, libVLC black rectangle and black screen after a Heavy resume), **F4** (A5, A6: a Use from the Portal starts an Application theme without its SucroseInfo Arguments; the evidence is the test app's own log), **F7** (the a_recreated_main_window_is_embedded_again test fails on its setup, not on the product). Suggested order: F4 first (it blocks A5 and A6 from being re-checked), then F3, F2, F1.

## Findings for /gsd-verify-work

**F5** (S5a on mpv, a possible very brief black after the screen saver, repeat with a long video); **F6** (the Service logs `embed_application: false` while embedding works; a capability must not lie, D-002); the 1032 versus 1080 first placement height of stretch-square; the PLAY-04 Application silent run on a quiet machine; the 04-75 gap (a Use between two libVLC or mpv themes keeps the previous values); the open items carried from 04-71 (CEF Heavy private bytes above Light; the 5-6 s unmute delay of V3, now 1.8 to 2.3 s on the new engines with a 2 s scan period; the first editor window 4 px off; the duplicate mousedown of 04-39 D13; the WebView2 4K VP9 software decode). Note for the next S5 run: the maintainer's screen saver can start on its own after 60 s idle and pause wallpapers.

## Task Commits

1. **Task 1: prepare Round E and prove it unattended** - `8c905b2b` (docs: the S7/S8 runbook; everything else is scratch under target/)
2. **Task 2: ready gate** - no commit (the reply "başla tam")
3. **Task 3: maintainer run, measurement, log checks and docs** - `7a5519ef` (docs: MEASUREMENTS rows and paragraph, FEATURES statuses, deferred items)

**Plan metadata:** the SUMMARY, STATE.md, ROADMAP.md and REQUIREMENTS.md commit follows this file.

## Files Created/Modified

- `.planning/phases/04-m3-engines-and-the-wallpaper-api/04-81-S7-S8-RUNBOOK.md` - the offline sleep and user switch run for PERF-02 (new, LF)
- `docs/MEASUREMENTS.md` - two rows and the paragraph "Round E engines, reading the numbers." (CRLF kept)
- `docs/FEATURES.md` - 14 rows' notes and statuses (CRLF kept, no final newline kept)
- `.planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md` - F1 to F7 and four more findings (LF)

## Decisions Made

None beyond the marks above; no D-id was added.

## Deviations from Plan

None - plan executed as written, with these recorded events (not deviations of the plan's steps): the U4d silent run on the Application was invalid and was not repeated (PLAY-04 left open); the first measurement set was discarded and repeated; the orchestrator ran the maintainer parts and the measurement itself, and this executor read the results from the logs and files. No step was cut. Files whose line endings were checked before each edit: docs/MEASUREMENTS.md and docs/FEATURES.md are `w/crlf` and were written with CRLF directly (no `cargo fmt` ran, so nothing needed restoring); deferred-items.md and this SUMMARY are LF.

## Issues Encountered

- The first A6 sound proof failed for a product reason (F4), not a probe reason; the orchestrator's first explanation was wrong and is corrected above.
- U4d on the Application was spoiled by another application playing on the maintainer's PC and was not repeated.
- The maintainer's screen saver started by itself during the A6 repeat; the measurement was run with it off.
- Screen saver ending for S5a: Bubbles.scr was ended by taskkill after about 85 s because the maintainer was not watching and did not move the mouse.

## Known Stubs

None.

## Threat Flags

None: no source file changed in this plan; the screen saver was started only through `SC_SCREENSAVE` with a non-secure screen saver and ended through its process; the maintainer's real data was read only.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- Round E is executed. Remaining for Phase 4: the maintainer's offline S7 and S8 run (PERF-02, addendum), the /gsd-debug batch F4, F3, F2, F1 (and the F7 test fix), then the phase code review and /gsd-verify-work with the findings above.
- Open requirements after this plan: TYPE-06, DESK-05, PLAY-01, PLAY-02, PLAY-04, PLAY-05, PERF-03 and PERF-02.

## Addendum 2026-12-01 — fixes and re-checks after the maintainer run

After this plan, F1, F2, F3, F4 and F7 went through /gsd-debug (the maintainer chose "önce düzelt", translation: fix first), F5 and the Application part of PLAY-04 were re-run by the orchestrator, and the failed or unchecked cells of TYPE-06, PLAY-01, PLAY-02, PLAY-04, PLAY-05 and PERF-03 were re-proved. Times are UTC. No code changed in this addendum; the commits below are the fixes that landed before it. All logs and probes named here exist under `target/` and were read for this addendum (no ERROR or panicked line in any of the re-check logs).

### The fixes

| Finding | Debug session (`.planning/debug/resolved/`) | Commits | What it was |
|---|---|---|---|
| F4 (A5, A6, TYPE-06) | app-arguments-dropped-on-use | `976ab81e` (fix), `5fae63e2` (docs) | `Fleet::adopt_job` refreshed a running renderer's stored assignment field by field and left the SucroseInfo `Arguments` out; a restart onto another theme now rebuilds the assignment through the same constructor as a fresh start |
| F1 (E4, DESK-05) | mf-stretch-placement-wrong | `81c5f300` (fix), `20d7c18d` (docs: FEATURES Stretch Partial, D-048 amendment), `b8a49023` | the media engine in HWND mode drops the destination's left and top and keeps the aspect ratio; the player now moves its own child window to the fit destination. Fill moves to frame-server mode in plan 04-82 by the maintainer's decision ("3 seçenek yapalım o zaman", translation: let's do option 3 then) |
| F2, F3 (E6, E7, PLAY-01, PLAY-05) | libvlc-loop-and-resume-black | `d0b3f36e` (fix, with the xtask libvlccore export guard and the runtime read-back guard), `edb81b39` (docs: D-044 and D-047 amendments approved), `de0745e5` | a Loop change during a pass now sets the repeat count of the playing input through libvlccore (read back), Loop on after the end plays a new media without a stop; libVLC plays in a child window under the held frame and the resumed picture is announced by the first time past the saved position |
| F7 (test setup) | recreated-window-test-setup | `aae962c3` (test fix), `3f0c983a` (docs), `418000a0` | the assertion of `a_recreated_main_window_is_embedded_again` read the whole Service log, which joined the setup's first start; it now reads `common::last_start`. Real desktop: the test green 5/5, all 9 `single_app_service` desktop tests pass |

### The re-checks

**F4, A5 and A6 (maintainer, release build, Portal Use path, scratch data `target/round-e`, library `target/round-e-lib`; 2026-11-30 22:41-22:42Z).** Reply: "f4 tamam" (translation: F4 done).

- A5: Service `theme used kind=Some(Application) transition=Restart` for `app-launcher` 22:41:59.514; `target/round-e-lib/Library/app-launcher/app-wallpaper.log` has `started pid=16272 cmdline="...\app-launcher\app_wallpaper.exe" "launcher"`, `launcher shown`, `launcher play clicked`; Renderer `application launcher clicked pid=16272` 22:41:59.852 and `application window embedded class=SucroseAppFixture hwnd=0x310c46 pid=16272 ... rect=[0, 0, 1920, 1080]` 22:42:00.808 (0.96 s later). The launcher path ran for the first time.
- A6 sound: a Use of `app-sound` (22:42:18Z) started it with `"sound"`, the app logged `sound on`, the window was embedded at 22:42:19.642 (pid 22152); the audio probe read `role=application level=1.000 peak=0.049994 audible=0.049994`, `sessions=1 audible_sessions=1` (the orchestrator ran it as `xtask audio-probe --label a6-recheck`; its console output is quoted in the debug session, and the same session reads the same way in `target/round-e-probe/A6b-probe.txt`, label A6b, pid 22152).
- A6 under the Heavy pause (same run, Focus rule on Pause, `target/round-e-probe/A6b-probe.txt`, 923 lines): Service `rule active condition=Focus action=Pause` 22:45:27.665 and 22:45:39.669, `rule recovered` 22:45:32.668 and 22:45:44.667; Renderer `audio level applied sessions=1 level=0.00` 22:45:27.675 and 22:45:39.678, `level=1.00` 22:45:32.677 and 22:45:44.678; the probe read `level=0.000 audible=0.000000` during both pauses (38 samples) and `level=1.000 audible=0.049994` otherwise (882 samples). Reply: "a6 tamam" (translation: A6 done).

**F1, E4 (maintainer eye check, release build, 2026-11-30 23:36-23:41Z, stretch-square 720x720 on DISPLAY1).** Built-in player: None, Uniform and Uniform to Fill right; reply "evet doğru gördüm" (translation: yes, I saw them right). Fill still shows black bars like Uniform because HWND mode cannot stretch (D-048, amended 2026-12-01). The ignored test `each_stretch_mode_shows_the_video_where_the_fit_rectangles_put_it` checks the first three. **DESK-05 stays open: it completes with the 04-82 frame-server plan.**

**F2, E6 and F3, E7 on libVLC (maintainer eye checks, release build; logs `target/vlc-eye/Log-eye1` and `Log-eye2`).**

- Part B (Heavy resume, 2026-12-01 00:41-00:47Z, Log-eye1; last `held frame released engine="Vlc" after_ms=992`): "b sorun yok gibi. cefde de 1saniyelik resimi kabul ettiysek burada da edelim" (translation: B seems fine; if we accepted the 1-second still on CEF, accept it here too). The D-044 and D-047 amendments were approved by the maintainer at `edb81b39`.
- Part A (Loop, 2026-12-01 01:38-01:44Z, Log-eye2): "a1 ok / a2 ok / a3 ok". Loop on after the end: `vlc first frame elapsed_ms=9` and `elapsed_ms=8` (the first run had 1125 to 1472 ms of black before the picture); mid-pass toggles logged `loop changed on the playing input, the pass plays on looping=false/true` and started no media.

**F7.** Test-only change; real desktop runs recorded in the debug session (red 3/3 with the old assertion, green 5/5 after; the 9 `single_app_service` tests 9/9; `cargo xtask ci` passed). `a_recreated_main_window_is_embedded_again` is the 04-79 proof of TYPE-06's "main window recreated" part and now passes.

**PLAY-04 on the Application (orchestrator, unattended, release build at HEAD `418000a0`, data `target/round-e-probe/u4`, logs `target/round-e-probe/u4/Log-play04`).** `app-sound` wallpaper, `VolumeSilent` on, sensitivity 2. The Service log has no `reason=silent` line before the outside source (the baseline was quiet, the Renderer applied `level=1.00` at 02:35:14.656). The outside source `app_wallpaper.exe sound` (minimized, pid 39248) started at 02:35:29.910 (orchestrator's record): `sound rules muted=true reason=silent volume=0` 02:35:31.736 (1.83 s) and Renderer `audio level applied sessions=1 level=0.00` 02:35:31.754; it stopped at 02:35:46.371: `sound rules muted=false volume=100` 02:35:47.871 (1.50 s) and `level=1.00` 02:35:47.880. The probe (`target/round-e-probe/play04-probe.txt`, started late because xtask recompiled) read `level=0.000 audible=0.000000` during the mute (58 samples) and `level=1.000 audible=0.049994` otherwise (106 samples). libVLC and Media Foundation were measured on 2026-11-30 (U4d rerun: 1.69 s and 1.78 s, 1.85 s and 2.30 s).

**PERF-03, S5a on mpv (orchestrator and maintainer, release build at HEAD `418000a0`, data `target/s5-recheck`, logs `target/s5-recheck/Log-s5a`, the maintainer's long video "qSf16gVIs0Alul6c2Y33YxTjx").** Bubbles.scr was started with `SC_SCREENSAVE` at 02:37:18.9; Service `rule active condition=ScreenSaver action=Pause monitors=["\\.\DISPLAY1"]` 02:37:20.243 and Renderer `pause changed paused=true level=Light` 02:37:20.243; the maintainer moved the mouse; `rule recovered condition=ScreenSaver` 02:37:34.242 and `pause changed paused=false level=Light` 02:37:34.242. Reply: "siyahlık yok, kaldığı yerden devam etti" (translation: no black, it continued from where it was). The earlier brief black was the 5 s clip's loop wrap, so **F5 is resolved** (it was not a defect). S5b on libVLC was confirmed on 2026-11-30 ("s5b ok, sorun yok", translation: S5b ok, no problem).

### Cells changed by this addendum

| Cell | Before | After |
|---|---|---|
| TYPE-06: real window handles, main window, Play!, timeout, fights, Arguments | **FAILED**: A5 never ran the launcher path and a Use dropped the Arguments (F4); `a_recreated_main_window_is_embedded_again` failed on its setup (F7) | A5 re-checked ("f4 tamam": `"launcher"`, Play! clicked, window embedded); F7 test fixed and green; U3 04-79 tests pass |
| PLAY-01: loop on libVLC | **FAILED** (E6, F2) | pass (`d0b3f36e`, "a1 ok / a2 ok / a3 ok", `elapsed_ms=8`/`9`); the Media Foundation cell was already passed |
| PLAY-02: global volume on the Application | A6 sound NOT checked (F4) | pass (level 1.000, audible 0.049994, level 0.000 under the Heavy and Focus pause, "a6 tamam") |
| PLAY-04: sound only while other apps are silent, Application | NOT cleanly measured | pass (muted 1.83 s after the outside source started, unmuted 1.50 s after it stopped); libVLC and Media Foundation were already passed |
| PLAY-05: engine-level pause on libVLC | **FAILED** after a Heavy resume (E7, F3) | pass (`d0b3f36e`, "b sorun yok gibi", the still picture of about a second accepted as on CEF); Media Foundation and the Application were already passed |
| PERF-03: the screen saver | U3, U5, S5b passed, **S5a unresolved** (F5) | S5a on mpv with a long video: pass ("siyahlık yok, kaldığı yerden devam etti") |
| DESK-05: stretch mapped per engine | **FAILED** on Media Foundation (F1) | None, Uniform and Uniform to Fill pass; **Fill still letterboxed (open, completes in 04-82)** |
| PERF-02: sleep and user switch | not run | unchanged: waits for the maintainer's offline S7/S8 run |

**Complete rule re-applied (case 1, cell by cell against the requirement text and the earlier proofs):**

- **TYPE-06** (Per display, Duplicate and Span: U3, A1, A2, A3; handles, main window, Play!, timeout, fights, Arguments: U3, A5 after F4, F7 test): every cell passed.
- **PLAY-01** (loop: mpv V5 and its addendum, built-in GIF loop tests, CEF and WebView2 `dc133c6a`, libVLC and Media Foundation U3 and E6 after F2; shuffle: web and YouTube calls only, proved by TYPE-05 in 04-39; an Application has no timeline): every cell passed.
- **PLAY-02** (mpv V1 and `844f02cc`, `3c2c9a5f`; CEF V4; WebView2 U3; libVLC and Media Foundation U4b, U4c, E2; Application U3, U4b, U4c, A6 after F4): every cell passed.
- **PLAY-04** (mpv, CEF and WebView2: the engine-independent governor path, 04-71 V3, observed with an unmute delay of 5-6 s at a 2 s scan period, which stays a finding for /gsd-verify-work and is not a failed cell; libVLC and Media Foundation U4d rerun; Application the run above): every cell passed.
- **PLAY-05** (mpv H1 and CEF H3 after the 04-71 fixes, built-in GIF H2, WebView2 H4; libVLC U3 and E7 after F3, Media Foundation U3 and E7, Application U3 and A6): every cell passed.
- **PERF-03** (U3, U5, S5a, S5b): every cell passed.

So **TYPE-06, PLAY-01, PLAY-02, PLAY-04, PLAY-05 and PERF-03 are listed in `requirements-completed`** (now ENG-04, ENG-05, TYPE-06, DESK-02, PLAY-01, PLAY-02, PLAY-03, PLAY-04, PLAY-05, PROP-05, WAPI-07, PERF-03). **DESK-05 stays open** (Fill on the built-in player, plan 04-82) and **PERF-02 stays open** (the offline S7/S8 runbook).

**Still open for /gsd-verify-work, not part of any cell above:** F6 (the `embed_application: false` capability), the 1032 versus 1080 first placement height of stretch-square, the 04-75 gap (a Use between two libVLC or mpv themes keeps the previous values), and the carried items of 04-71 (CEF Heavy private bytes above Light, the unmute delay of V3, the first editor window 4 px off, the duplicate mousedown of 04-39 D13, the WebView2 4K VP9 software decode).

**Line endings:** docs/FEATURES.md (`w/crlf`, no final newline) was edited byte-exactly in place and keeps both; this SUMMARY, REQUIREMENTS.md, STATE.md and deferred-items.md are `w/lf` and stay so. No `cargo fmt` ran, so nothing needed restoring.

## Addendum 2026-12-01 — PERF-02 after the offline S7/S8 run

The maintainer ran S7 (sleep) and S8 (user switch) offline on 2026-12-01 from `04-81-S7-S8-RUNBOOK.md` in native PowerShell (release `target\release\sucrose.exe --no-portal`, SUCROSE_DATA_DIR `target\round-e-s78`, SUCROSE_LOG debug). No AI agent ran during the sleep and the user switch: Claude Code sat idle and the orchestrator only read logs between the steps. Times are UTC (local is UTC+3). No code changed in this addendum.

### The build and the settings

`target\release\sucrose.exe` was built 2026-12-01 07:40 +03 from `5ba6f15a` (the 04-83 U1 build). The runbook named `77e74e69` and says a rebuild keeps the run valid when its commit is noted. HEAD later moved to `cc32f3f3` through CI-only commits (`8befbea8`, the codeql-action bump, and two merges); the diff `5ba6f15a..HEAD` over `crates`, `apps`, `xtask`, `Cargo.toml` and `Cargo.lock` is empty, so the build is code-identical to HEAD.

Settings read back from `target/round-e-s78/Setting/Sucrose.json`: SleepPerformance Close, ConsolePerformance Close, SessionPerformance Close, LockPerformance Resume, every other *Performance key Resume, PausePerformanceType Light, DisplayScreenType PerDisplay, Library.Selected `qSf16gVIs0Alul6c2Y33YxTjx`.

### What the logs show (UTC)

Logs: `target/round-e-s78/Log/Service.2026-12-01.log` and `Renderer-0.2026-12-01.log` (both exist and are non-empty). Lines are trimmed to the fields that matter.

| Step | Service log | Renderer log |
|---|---|---|
| S0 start | 17:04:54.215997Z `wallpaper placed monitor=\\.\DISPLAY1 theme="qSf16gVIs0Alul6c2Y33YxTjx" rect=[0, 0, 1920, 1080]`; the maintainer's S0 throw-check printed nothing (passed) | 17:04:55.448899Z `engine started engine="Mpv"` |
| S7 sleep, suspend | 17:06:03.977652Z `power change event=Suspend`; 17:06:03.977999Z `rule active condition=Sleep action=Close monitors=["\\.\DISPLAY1"]`; 17:06:03.982053Z `tray shows the rule tooltip=Closed: Sleep Mode` | 17:06:03.978105Z `the service asked this renderer to close` |
| S7 sleep, resume | 17:06:55.651887Z `power change event=Resume`; 17:06:55.651924Z `rule recovered condition=Sleep`; 17:06:55.655500Z `tray restored`; 17:06:55.655676Z `power change event=Resume` (second notification); 17:06:56.786127Z `a renderer exited pid=13516 slot=0 status=exit code: 0`; 17:06:56.786357Z `a renderer the service closed has ended slot=0`; 17:06:56.792278Z `renderer spawned pid=6692 slot=0`; 17:06:56.797494Z `starting a renderer the service had closed slot=0`; 17:06:58.384804Z `a renderer shows its first frame slot=0` (2.7 s after the resume) | 17:06:56.752150Z `the renderer stopped` (1.1 s after the resume: the PC suspended before the close finished, and a sleep action is only queued to the renderers so the suspend is not delayed); 17:06:58.027790Z `engine started engine="Mpv"` (new pid 6692 replacing 13516) |
| S8 user switch, away | 17:08:02.440616Z `session change event=ConsoleDisconnected`; 17:08:02.440644Z `rule active condition=Console action=Close monitors=["\\.\DISPLAY1"]`; 17:08:02.551247Z `tray shows the rule tooltip=Closed: User Switch`; 17:08:02.709777Z `a renderer exited pid=6692 slot=0 status=exit code: 0`; 17:08:03.959976Z `session change event=Locked`; 17:08:04.394294Z and 17:08:04.903183Z `the display configuration is not available status=5` (only a `WinDisc` device was identified); 17:08:04.903460Z `the monitor is gone, closing its renderer slot=0 monitor=\\.\DISPLAY1 told=false` | 17:08:02.440731Z `the service asked this renderer to close`; 17:08:02.684084Z `the renderer stopped` |
| S8 user switch, back | 17:08:21.492593Z `session change event=ConsoleConnected`; 17:08:21.492620Z `rule recovered condition=Console`; 17:08:21.893475Z `tray restored`; 17:08:21.926493Z `session change event=Unlocked`; 17:08:24.949241Z `wallpaper placed monitor=\\.\DISPLAY1 theme="qSf16gVIs0Alul6c2Y33YxTjx" rect=[0, 0, 1920, 1080]` (DISPLAY1 and DISPLAY9, the virtual display, identified again, 3.5 s after `rule recovered condition=Console`; Per display, the theme is assigned to DISPLAY1 only); 17:08:24.957874Z `renderer spawned pid=7704 slot=0`; 17:08:25.536509Z `a renderer shows its first frame slot=0` | 17:08:25.188913Z `engine started engine="Mpv"` (pid 7704) |

Lock is Resume in these settings (first in the rule order, D-25), so the `Locked` and `Unlocked` events of S8 took no action. After the user switch the wallpaper came back through the monitor change once Windows reported the displays again. There are two WARN lines, `libmpv: client removed during hook handling prefix=cplayer`, at 17:06:58.027932Z and 17:08:25.189111Z, right after each restart; this mpv message is already recorded in the 02-14, 04-56 and 04-81 SUMMARYs and is not a defect. There is no ERROR and no panicked line in either log.

### Stop and checks

The maintainer ran `Stop-Process -Name sucrose -Force`; `Get-Process sucrose` printed nothing and `tasklist` shows 0 sucrose.exe. The runbook's check block, run verbatim by the orchestrator through pwsh.exe from the repository root after the stop (the maintainer had asked what the check block was), printed exactly `all checks passed` (exit 0). This quick task's WSL-side re-run of the same seven checks on the same logs (quick 261201-s20) also passed, with 3 engine started lines, both logs present and non-empty, and no ERROR or panicked line.

### The maintainer's notes (verbatim, with translations)

- S7: "uykuya alıp çıktım. sorun yok gibi video devam ediyor, siyahlık falan da görmedim" — translation: "I put it to sleep and came back. No problem it seems, the video continues, I did not see any black or anything."
- S8: "kullanıcı değiştirip geri geldim, duvar kâğıdı oynuyor. sadece uykuya göre duvar kağıdının kapanmış olduğunu ve tekrar açıldığını gördüm" — translation: "I switched user and came back, the wallpaper plays. Only, compared with sleep, I saw that the wallpaper had closed and opened again." Expected: Console = Close closes the wallpaper while the session is away and restarts it on return; during sleep the screen was off, so the close was not visible.
- Approval: asked "Addendum'u şimdi yazıp commit edeyim mi?", the maintainer answered "evet, addendum'u yaz" — translation: "yes, write the addendum".

### Cells changed by this addendum

| Cell | Before | After |
|---|---|---|
| PERF-02: session lock | passed in 04-71 S6 (Close at the lock, recovered on unlock) | unchanged |
| PERF-02: log out | proven by the message and fleet tests of 04-59, accepted in 04-71 | unchanged |
| PERF-02: sleep, S7 | not run | pass: Sleep rule active at the suspend, recovered at the resume, renderer restarted, the maintainer saw the video continue with no black |
| PERF-02: user switch, S8 | not run | pass: Console rule active at the disconnect, recovered at the reconnect, wallpaper placed and started again, the maintainer saw it close and open again as Close does |

**Complete rule re-applied (case 1):** the runbook's rule reads "both checks and both notes pass, then PERF-02 is listed as complete; otherwise the failure is recorded verbatim and flagged for /gsd-debug. Lock and log out already passed in 04-71." Both checks and both notes pass, so PERF-02 is listed in `requirements-completed` (now ENG-04, ENG-05, DESK-02, PLAY-03, PROP-05, WAPI-07, TYPE-06, PLAY-01, PLAY-02, PLAY-04, PLAY-05, PERF-03, PERF-02). The PERF-02 bullet of "Outcome by the Complete rule" and the PERF-02 row of the first addendum's cells table stay as written (history); this addendum states the outcome. Every requirement 04-81 left open is now Complete (DESK-05 through 04-83).

**Line endings:** docs/FEATURES.md (`w/crlf`, no final newline) was edited in place and keeps both; this SUMMARY, REQUIREMENTS.md and STATE.md are `w/lf` and stay so.

## Self-Check: PASSED

- FOUND: the runbook, docs/MEASUREMENTS.md, docs/FEATURES.md, target/measure/round-e-app.json
- FOUND: 8c905b2b and 7a5519ef are ancestors of HEAD
- Acceptance: the runbook has the `condition=Sleep` and `condition=Console` patterns and no WSL path (checked in Task 1); docs/MEASUREMENTS.md holds "Round E engines, reading the numbers"; requirements-completed lists only IDs of the plan's map and never PERF-02; the SUMMARY contains "PERF-02 completes through a SUMMARY addendum after the maintainer's offline S7/S8 run".
- Addendum (2026-12-01, PERF-02) checked: target/round-e-s78/Log holds the Service and Renderer logs of 2026-12-01, both non-empty; the runbook's seven checks re-run with grep pass (3 engine started lines, no ERROR or panicked line); the build 5ba6f15a is code-identical to HEAD; the Task 3 acceptance line above held at the plan's close and PERF-02 is now listed through this addendum; the addendum is docs-only.
