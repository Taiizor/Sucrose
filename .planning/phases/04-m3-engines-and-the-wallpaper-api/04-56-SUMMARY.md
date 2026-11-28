---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 56
subsystem: display-modes-and-properties-editor
tags: [maintainer-checkpoint, round-c, display-modes, per-monitor, properties-editor, measurements, desk-03, desk-04, prop-01, prop-02, prop-03, prop-04]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "Round C plans 04-40..04-55 (monitor ids, placement, Display Preferences, display modes, stretch, the properties editor, its actions and entry points, the measure rows)"
provides:
  - "The final Round C check on one release build (dee5b1ee) with DISPLAY1 and DISPLAY9 attached: Task 1 machine proofs U0..U6, the maintainer's Part D and Part P verdicts, the log checks L1..L8 and the unattended measurements M1..M6"
  - "Six requirements marked Complete by the Complete rule: DESK-03, DESK-04, PROP-01, PROP-02, PROP-03, PROP-04"
  - "Two docs/MEASUREMENTS.md rows (display modes, Portal with the properties editor) and their reading paragraph"
affects: [verify-work, gsd-debug, round-d, round-e]
plan_head_before: dee5b1eedfb7b6c64c8f9a9feaf6f3c9763850b6
plan_head_after: c4787012807e2f1a212648de271e8a34531cc5be
actuals:
  tokens: 1500
  tasks: 3
  commits: 1
tech-stack:
  added: []
  patterns:
    - "A step the maintainer called ok is still read against the Service log (D3 and D4 by the monitor gone / placed lines, P2 by the Cef restart pair, P5 by the audio level lines)"
    - "A measurement that misses its outcome rule is recorded as found with its limits and flagged, never tuned in the checkpoint plan"
key-files:
  created: []
  modified:
    - docs/MEASUREMENTS.md
key-decisions:
  - "Complete rule case 1 applies to DESK-03, DESK-04, PROP-01, PROP-02, PROP-03 and PROP-04: every cell of their rows passed (machine proofs U2 and U4, D1..D4, D6, P1..P4); D5 a and b, the 4 px first-editor offset, the Portal editor-close ERROR lines and the Portal memory finding are findings flagged for /gsd-verify-work, not cells of these requirements"
  - "DESK-02, DESK-05 and PROP-05 are not listed (Round E completes them); D5 a was not checked (no video theme with sound) and D5 b is the maintainer's own hedged glance"
  - "The editor closed after use is not within 10 MB of never opened (152 MB working set above); recorded as found with its limits, nothing tuned (outcome rule of the plan)"
requirements-completed: [DESK-03, DESK-04, PROP-01, PROP-02, PROP-03, PROP-04]
duration: "about 42 min from T0 01:55:28 local (Part D and Part P about 29 min, then the 13 min unattended measurement to 02:37:30); Task 1 and the ready gate were earlier"
completed: 2026-11-29
status: complete
coverage:
  - id: D1
    description: "Release build dee5b1ee carries Round C; fresh scratch migration of the maintainer's settings and read-only library copies; machine proofs U1..U6"
    verification:
      - kind: integration
        ref: "target/round-c-probe (u1, u2, u3, u4/*, ids.txt); 10 ignored integration tests passed run alone; unit runs placement 35, platform geometry 16, portal editor 37, core properties 16"
        status: pass
    human_judgment: false
  - id: D2
    description: "DESK-03 per-monitor wallpapers on the real machine: his video on DISPLAY1, a Web theme on DISPLAY9, DISPLAY9 off and on again, Remove Wallpaper on DISPLAY9"
    requirement: DESK-03
    verification:
      - kind: manual_procedural
        ref: "Part D replies d1..d4 ok; Service log: monitor gone 22:58:56Z, DISPLAY9 placed again with its Web theme 23:00:21Z, wallpaper removed 23:00:56Z; stable id of each monitor equal across all log lines"
        status: pass
    human_judgment: true
    rationale: "What the monitors show is a visual judgment; the log confirms the placements"
  - id: D3
    description: "DESK-04 Working Area / Display Bound moves the running wallpaper without a restart, also in Span"
    requirement: DESK-04
    verification:
      - kind: manual_procedural
        ref: "Part D reply d6 ok; Service log span:all rect 3840x1080 and 3840x1032 alternating (Working Area against Display Bound); U4 04-43 and 04-45 tests passed"
        status: pass
    human_judgment: true
    rationale: "The look at the taskbar edge is a visual judgment"
  - id: D4
    description: "PROP-01..PROP-04 properties editor: ten controls, live changes on CEF, mpv and WebView2, texts in his culture, Restore Default, Refresh Interface, Delete Copy"
    requirement: PROP-02
    verification:
      - kind: manual_procedural
        ref: "Part P replies p1..p5 ok, p6 asked what the editor is and was answered; Renderer logs: property applied keys of all nine value controls, brightness on mpv, his WebView2 theme's keys; Cef restart pair at Delete Copy"
        status: pass
    human_judgment: true
    rationale: "Look and feel of the editor and the page's reaction are visual judgments"
  - id: D5
    description: "DESK-02 / DESK-05 / PROP-05 Round C glances (Duplicate in step with one sound, Stretch Mode None, Sucrose volume)"
    verification:
      - kind: manual_procedural
        ref: "d5 a not checked (no video theme with sound), d5 b hedged, d5 c ok, d7 ok, p5 ok; audio level applied lines in P5"
        status: unknown
    human_judgment: true
    rationale: "Partial in Round C; the requirements complete in Round E and nothing is claimed here"
  - id: D6
    description: "Measurements: display modes (Per display, Duplicate, Span) and the Portal with the properties editor never opened, open and closed after use"
    verification:
      - kind: other
        ref: "docs/MEASUREMENTS.md rows and the reading paragraph (commit c4787012); target/measure/round-c-*.json"
        status: pass
    human_judgment: false
---

# Phase 04 Plan 56: Round C final check Summary

**Round C (display modes, per-monitor wallpapers, the properties editor) checked on one release build with the maintainer's real monitors: his video on DISPLAY1 and a Web theme on DISPLAY9, Span and Working Area, the ten-control editor live on CEF, mpv and WebView2; DESK-03, DESK-04 and PROP-01..04 are Complete, Duplicate costs about one renderer more, and the Portal does not give its editor memory back (recorded as found).**

## Performance

- **Duration:** about 42 min from T0 01:55:28 local to the end of M6 at 02:37:30 (logs are UTC, local is UTC+3)
- **Started:** 2026-11-29T01:55:28+03:00 (T0, Portal started with focus)
- **Completed:** 2026-11-29T02:37:30+03:00 (last measurement run); close-out later the same day
- **Tasks:** 3 (Task 1 proofs, Task 2 ready gate, Task 3 maintainer run and measurement)
- **Files modified:** 1 (docs/MEASUREMENTS.md)

## Accomplishments

- Task 1 proved on HEAD dee5b1ee that Round C is in the release build, that his settings migrate to Per display on DISPLAY1 with his video, and that the C# property caches are imported (U1..U6 below).
- The maintainer ran Part D (display modes) and Part P (properties editor) on his machine with DISPLAY9 attached; every required step was answered ok, and the logs agree (L1..L8).
- DESK-03, DESK-04, PROP-01, PROP-02, PROP-03 and PROP-04 pass every cell of the requirement-parts table.
- Duplicate costs about one renderer more than Per display; Span costs about one renderer over the union (both in docs/MEASUREMENTS.md).
- Findings recorded for /gsd-verify-work: the Portal's memory after editor use, the editor-close ERROR lines, the misleading "closed for the fullscreen app" message, the first editor window 4 px off, DISPLAY9 as a Span partner of the Working Area rectangle.

## Task 1 proofs (first executor, results in `target/round-c-probe/`)

- **U0 build:** release build of dee5b1ee; SUMMARYs 04-40..04-55 committed; no build input changed. `cargo xtask fetch-engines` had to run again after the first release build because `target/release/libmpv-2.dll` is placed only once `target/release` exists (before that the Video theme fell back to CEF with `engine fallback ... reason=its files are missing`); after it mpv played.
- **U1 migration:** outcome Migrated: DisplayScreenType PerDisplay, ScreenDevice `\\.\DISPLAY1`, Culture TR, Video MpvPlayerLive, Web CefSharpLive, DeveloperPort 0, Library.Selected his own mp4 (folder `qSf16gVIs0Alul6c2Y33YxTjx`). Library: his selected video, 2 GIF themes and 7 Web themes with a SucroseProperties.json (read-only copies) next to the synthetic fixtures; Engine.Gif set to XavierLive in the scratch file.
- **U2 legacy placement (D-03):** one `wallpaper placed monitor=\\.\DISPLAY1 theme="qSf16gVIs0Alul6c2Y33YxTjx" rect=[0, 0, 1920, 1080]` line, `renderers started count=1 ... connected=2`, the DISPLAY1 stable id stored with his Selected. **Pass.**
- **U3 D-20 import:** the C# `Cache\Properties` held 36 entries; the service logged `the C# property caches were imported copied=36` on its first start and the scratch folder held the same 36 (38 files at the end of the run, after the editor wrote its own copies); the two listings of the C# folder are identical ("C# listing unchanged"). Counts only, no names or contents. **Pass.**
- **U4 Round C tests on HEAD (run alone, `--exact --test-threads=1`):** all ten ignored integration tests passed: the_target_monitor_gets_the_use_and_remove_frees_it, a_display_mode_change_moves_the_wallpaper_to_the_union_and_back, a_stretch_and_a_layout_change_reach_the_running_renderer_without_a_restart, a_property_change_reaches_the_running_web_wallpaper, a_web_theme_on_webview2_applies_a_change_and_restarts_with_it, a_generated_page_change_applies_live_and_is_kept_in_its_cefsharp_copy, a_brightness_change_reaches_the_running_mpv_video (his video, read-only), the_sucrose_volume_of_a_web_theme_without_properties_reaches_its_audio_sessions on CEF and on WebView2, delete_copy_restarts_the_wallpaper_with_the_source_values. Unit runs: `sucrose placement` 35, `sucrose-platform geometry` 16, `sucrose-portal editor` 37, `sucrose-core --test properties` 16 passed (`cargo test -p sucrose-core properties` alone matches 0 tests). The tests print no `engine started` lines.
- **U5 findings of the earlier SUMMARYs:** each listed with its re-check in the table below.
- **U6 reboot comparison (D-08):** the stable ids equal 04-40's spike.txt (DISPLAY1 `BOE0823`, DISPLAY9 `MTT1337` with the same instance paths); the boot time is the same (2026-11-28 15:26:26), so the reboot half is **not checked** (no requirement depends on it).
- No LogonUI.exe (not locked). Audio registry (read-only) before the run: sucrose.exe and msedgewebview2.exe entries hold 1.0 and are unmuted.

## Ready gate (Task 2)

The orchestrator presented the gate in Turkish with the step map and recommended cutting D5, D7 and P5. The maintainer replied verbatim **"start"** (2026-11-29): no cut, so D5, D7 and P5 ran. Before the start no Sucrose process ran (the C# app was closed) and both DISPLAY1 and DISPLAY9 were connected. **T0 = 01:55:28 local**: the orchestrator started `target/release/sucrose-portal.exe` with focus on `target/round-c`.

## Task 3: the maintainer's run

### Replies (verbatim, with translations)

Part D (one message; he did not type "Part D done"; the D5 sub-steps were 1 same video in step with one sound, 2 GIF same frame on both, 3 seam at the shared edge, answered a, b, c):

```
d1 ok
d2 ok
d3 ok
d4 ok
d5 a: video temalarında ses olan yoktu o yüzden test edemedim. b: aynı kareler görünüyor gibi duruyor ama ben yanılıyor da olabilirim. c: ok
d6 ok
d7 ok
```

- d1..d4: ok. d6: ok. d7: ok.
- d5 a: "none of the video themes had sound, so I couldn't test it" -> **not checked** (one sound).
- d5 b: "it looks like the same frames, but I may be wrong" -> **a hedged glance, not a clean pass**; recorded as given.
- d5 c: ok (no seam, gap or overlap at the shared edge).
- D5 marks nothing in Round C either way.

Part P (verbatim):

```
p1 ok
p2 ok
p3 ok
p4 ok
p5 ok
p6 düzenleyici ne anlamadım
```

- p1..p5: ok. p6: "I didn't understand what 'editor' means". The orchestrator explained it is the small window Customize opens (title "Sucrose Property", still open then); after it was closed he replied verbatim **"part p done"**. The Portal's MainWindowTitle went from "Sucrose Property" to "Sucrose Wallpaper Engine", so the editor was closed.
- In P3 he was told the Volume part could be skipped if his video had no sound (d5 a says his video themes have none), so the mpv Volume was not checked by ear; PROP-05 is not marked in Round C anyway.
- He was asked to note his view on the color picker, the editor offset, Delete File and the shared audio session; he made **no comment** on any of them (no comment is not approval; the audio-session decision of 04-51 stays open). He also did not answer the question about anything odd when the editor closed.
- P4 theme: Critter Crossing-1 (the first Web theme with a TR culture and a C# copy; the theme with an API-key box was skipped for P4 and its values are never quoted).
- E5 (UI Considerations, backstop): d2 ok = the canvas showed both monitors in proportion and the smaller tile was readable; no further words. E7 (backstop): p1 ok = the ten controls looked as the contract describes and the editor opened at the corner next to the taskbar (L8).

### What the logs show behind each answer (UTC)

- **D1:** 22:55:25 `wallpaper placed` DISPLAY1 with his video, `renderers started count=1`.
- **D2:** 22:57:32 `setting changed ScreenDevice(DISPLAY9)`; 22:57:49 `theme used kind=Some(Web) started=1`, a renderer assigned to DISPLAY9 [1920, 0, 3840, 1080] on CEF while DISPLAY1 kept its video.
- **D3:** 22:58:56 `the monitor is gone, closing its renderer` DISPLAY9 (DISPLAY1 untouched); 23:00:21 DISPLAY9 placed again with its Web theme by itself (D-08), the stable id unchanged.
- **D4:** 23:00:56 `the wallpaper of a monitor was removed` for DISPLAY9.
- **D5:** 23:01:25 `display mode was applied mode=SameDuplicate started=1 failed=0`, two renderers; 23:02:11 both on Mpv (his video), 23:02:39 both on the built-in GIF renderer.
- **D6:** 23:04:50 `span:all` rect [0, 0, 3840, 1080]; Working Area gave [0, 0, 3840, 1032] (23:06:45) and Display Bound [0, 0, 3840, 1080] again (23:06:52), toggled several times to 23:07:57 without a renderer restart. The 48 px difference means his taskbar is **not** auto-hidden (the edge truth: Working Area moves the wallpaper). Back to Per display at 23:10:03.
- **P1..P5:** see L4 and L7.

## Log findings (copied to `target/round-c-logs/partDP` and `m4`..`m6`; every check first confirmed the logs exist and are not empty)

- **L1:** no `panicked` in any log. ERROR lines: only in the Portal log, 35 in total (26 x `Geçersiz pencere işleci. (0x80070578)` and 9 x `Geçersiz pencere işleci (0x80040102)`, "invalid window handle"), in 9 bursts at 23:02:35, 23:06:16, 23:10:15, 23:10:17, 23:11:15, 23:17:09, 23:18:55, 23:21:00 and 23:23:13; there are 9 `editor placed` lines, and each burst follows one editor window, so it is one burst per editor window, most likely on its closing. No visible effect was reported. **Found; flagged for /gsd-verify-work.** WARN lines: 3 in the Service log (`cannot send a message to a renderer, its writer stops error=the connection is closed slot=0` at 23:03:21, 23:04:19 and 23:16:56, each in the same instant a restart or theme change closed that renderer), 11 libmpv `client removed during hook handling` in the Renderer logs (each at an mpv engine start, plus 3 in M5/M6 starts), 1 platform `the surface lies outside the desktop window` at 22:58:53 (DISPLAY9 being switched off, target [1920, 0, 3840, 1080] outside the parent [0, 0, 1920, 1080]; harmless, the renderer closed 3 s later).
- **Fullscreen message (checked in apps/sucrose/src/service.rs):** the Service logged `the renderer closed for the fullscreen app ended` 28 times in Parts D and P although `module off name="fullscreen"` was logged (the fullscreen module was off, so the fullscreen rule never fired). The message is written at service.rs:1504 for every renderer exit whose slot is in `rule_closed`, and `rule_closed.close(slot, false)` is also called by the intentional closes (`restart_slot`, `restart_with`, `close_for_move`: display-mode and theme restarts, Delete Copy, library moves). So the message is **misleading for intentional closes**; the fullscreen rule did not fire. **Found; flagged for /gsd-verify-work** (a log wording fix, nothing tuned here).
- **L2:** `monitor identified` shows two monitors at the start (22:55:25), one at 22:58:56 (DISPLAY9 off) and two again from 23:00:21; DISPLAY9 had a single stable id across all 13 of its lines and DISPLAY1 across all 17: the same before and after D3. **Pass.**
- **L3:** `wallpaper placed` in the order of the steps: 22:55:25 DISPLAY1 video (D1); 22:58:56 DISPLAY1 alone (D3 off); 23:00:21 DISPLAY1 video + DISPLAY9 Web theme (D3 on); 23:01:25 both on the Web theme (Duplicate, D5); 23:04:50 `span:all` 3840x1080 (D6); 23:06:45..23:07:57 `span:all` alternating 1032/1080 (Working Area/Display Bound); 23:10:03 DISPLAY1 video (Per display, P1). (D2's Use on the target logs `theme used`, not a `wallpaper placed` line.)
- **L4:** `property applied` keys (keys only), in the order of his changes: P1 on the all-controls theme: go (button), amount (slider), şarkıİsmi (text), amount, go, enabled (checkbox), mode (dropdown), count (number), secret (password), picture (file), tint (color), then repeats of go, tint, picture and a re-apply of all nine at 23:16:26 (Restore Default / Refresh Interface); the label (intro) has no value and the unknown type (knob) shows its muted line, so the nine value-bearing control types all reached the page. The drag of amount ended on one final apply (one change per interval, 04-52 cadence). P3 on his video: video-zoom, saturation, hue, sharpen, brightness (78 applies), gamma, speed, with the full set re-applied at 23:17:59, 23:18:32 and 23:18:47 (editor opened and after restarts); the volume and mute of mpv were not changed by him. P4 on his WebView2 theme: cameraZoom, quality, eagleMode, ambientLife, cycleSpeed, timeMode, showScore, gameSpeed, character. P5: muted, volume, muted. Earlier at 23:05:42..23:06:10 (during Part D's Span step, before Part P) an editor window was also used on his video in Span (video-zoom, saturation, hue, speed, volume, mute, sid): not a plan step, recorded as seen. All lines are in time order per renderer.
- **L5:** `audio level applied` appears only in P5 (60 lines, both CEF renderers, `sessions=1`): 0.00 at mute (23:21:44), 0.99 falling to 0.09 with the Volume slider (23:21:46..23:22:20), 0.00 at the last mute (23:22:21). The Sucrose volume and mute reached the audio session on CEF. **Pass.**
- **L6:** 0 `GPU process exited` in the CefRenderer logs (both non-empty, only the OAuth-client WARNING of Chromium).
- **L7:** `engine started` after each change: Mpv 22:55:25; Cef 22:57:50 and 23:00:22 (D2, D3); Mpv/BuiltInGif/BuiltInGif/Mpv at 23:02:11, 23:02:39, 23:03:23, 23:04:19 (D5, theme changes in Duplicate); Mpv at 23:04:51 (Span); BuiltInGif then Mpv in Span (23:07:27..23:07:33); Mpv 23:10:03 (Per display); Cef 23:10:20 and 23:12:41/23:13:13 (all-controls, P1) and 23:16:57 (Delete Copy restart, P2); Mpv 23:17:12/23:17:22 and 23:18:03 (P3); WebView2 23:19:11 and 23:19:15 (P4); Cef 23:21:08 and 23:21:19/23:21:24 (P5); Mpv 23:23:51/23:23:54 (back on his video at the end).
- **L8:** nine `editor placed` lines, all `origin=(1504, 536) size=(400, 480) edge=Bottom scale=1.0 monitor=\\.\DISPLAY1`; the first reported `bounds=((1504, 532), 400, 480) agree=false` (4 px off), all later ones `agree=true`. **Found, first window only; flagged for /gsd-verify-work** (04-48 flagged the same).

## Unattended measurement (orchestrator, release dee5b1ee; local times, logs UTC)

Part D/P logs were copied to `target/round-c-logs/partDP` before M1. M1 02:24:12-02:25:34 (the Part P Portal, editor closed after use; 160 samples). M2 02:25:47-02:27:08 (fresh Portal `--no-focus`, editor never opened). M3 02:27:25-02:28:46 (`SUCROSE_MEASURE_EDITOR=all-controls`; the Portal log had exactly one `editor opened (measurement switch)` line). M1..M3 ran with the settings as Part P left them (Per display, DISPLAY1 and DISPLAY9 both on the selected video, Web CEF). M4 02:29:02-02:31:40 (Per display, `renderers started count=1`, Mpv); M5 02:31:57-02:34:35 (SameDuplicate, count=2, two Mpv); M6 02:34:52-02:37:30 (SpanAcross, count=1 `span:all` [0, 0, 3840, 1080], Mpv). Sampling starts (UTC): M4 23:29:33, M5 23:32:28, M6 23:35:23 (after the 30 s warm-up), Portal series 23:24:14 (after use), 23:25:48 (never), 23:27:26 (open). GPU adapter: NVIDIA GeForce RTX 3050 Laptop GPU for every GPU-using process; dwm.exe on the Intel UHD (M4 14.4 %, M5 12.4 %, M6 26.4 %). The M4..M6 logs (`m4`, `m5`, `m6`) show no ERROR and only the libmpv hook WARN at engine starts in M5 and M6; the M2/M3 logs were not kept.

The rows below came from `cargo xtask measure --rust-row` and `--portal-steady` (accepted, no adapter refusal) and are in docs/MEASUREMENTS.md:

| Run | Working set (peak) | Private | CPU | GPU | GPU memory dedicated / shared |
|---|---|---|---|---|---|
| Per display, DISPLAY1 only (service + 1 renderer) | 285 MB (313) | 1077 MB | 0.70 % | 30.3 % | 779 / 140 MB |
| Duplicate (service + 2 renderers) | 495 MB (555) | 2041 MB | 1.44 % | 56.9 % | 1558 / 223 MB |
| Span (service + 1 renderer) | 309 MB (333) | 1107 MB | 0.91 % | 30.5 % | 779 / 241 MB |

| Portal series | Working set median (peak) | Private median (peak) |
|---|---|---|
| never opened | 111 MB (113) | 103 MB (105) |
| editor open | 125 MB (126) | 122 MB (123) |
| closed after use | 263 MB (263) | 455 MB (457) |

Reading: Duplicate is about one renderer more than Per display (1.74 x working set, 1.88 x GPU time); Span is one renderer over the union (1.08 x working set, 1.01 x GPU time), while dwm.exe on the Intel UHD rose from 14.4 % to 26.4 %. **Outcome rule for the editor:** closed after use is 152 MB working set (352 MB private) above never opened, not within the 10 MB bound, so it is **recorded as found and flagged for /gsd-verify-work**: D-18's "the editor releases its resources" is not shown on this run. Limits: the closed-after-use Portal ran about 29 minutes with other use (Display Preferences, theme changes, Settings, nine editor uses) and the other two series were fresh Portals, so the excess cannot be attributed to the editor alone; one run each. Nothing was tuned.

## Open findings at the start of Round C and where they stand

| Finding | Re-checked by | Outcome on this run |
|---|---|---|
| D13 occasional duplicate mousedown (04-39) | none | not re-checked: no fix exists, no Round C requirement |
| WebView2 software decode of the 4K VP9 clip | none | not re-checked: Round D (performance) |
| BROWSER_EXIT_WAIT exceeded on a saturated CPU | none | not re-checked: expected degraded behaviour (D-040 amendment) |
| S3 expired.badssl.com slow | none | not re-checked: no Round C step uses it |
| C2/F3 Web theme appears 0.7..2.4 s after a switch on WebView2 | none | not re-checked: accepted by the maintainer on 2026-11-28 |
| 04-51 shared msedgewebview2.exe session volume | P5, audio registry | P5 was driven on CEF only (one session per renderer, L5); the shared WebView2 session was not driven; the maintainer made no comment, the decision stays open |
| 04-48 first editor window 4 px off | L8 | seen again: first window `agree=false` (532 against 536), later windows `agree=true`; flagged |
| 04-52 fixed color palette | P1 | p1 ok, no comment on the palette |
| 04-53 file picker without filter, Delete File enabled with one file | P1 | p1 ok, no comment |
| 04-54 Customize icon only on hover or icon focus | P1, P2 | p1 and p2 ok, no comment |
| 04-43 auto-hidden taskbar; fullscreen release not driven | D6 | taskbar is not auto-hidden (Working Area 1032 against Display Bound 1080); the fullscreen module was off in this run, so the release was not driven |
| 04-44 DESK-02 edge seam | D5 c, D6 | d5 c ok, d6 ok (no seam reported) |
| 04-45 Span stretch on real hardware | D6, D7 | d6 ok, d7 ok |
| 04-42 D-08 real unplug | D3 | d3 ok; the log shows the renderer closed and DISPLAY9's Web theme coming back by itself |
| 04-41 live assignment edit from Display Preferences | D2, D3 | d2 and d3 ok |
| 04-53 addendum fix 574dcf69 (properties host writes) | HEAD | an ancestor of HEAD; Delete Copy test passed in U4 |

## Requirement parts per engine, with each cell's outcome

"pass" = the proof passed; "not checked" = no evidence; "deferred" = Round E.

| Requirement: part | mpv | built-in GIF | CEF | WebView2 |
|---|---|---|---|---|
| DESK-03: a different wallpaper on each monitor | D2: pass | U4 `the_target_monitor_gets_the_use_and_remove_frees_it`: pass | D2: pass | engine-independent tests: pass |
| DESK-03: one renderer per monitor | U2: pass | U4: pass | D2: pass | placement tests: pass |
| DESK-03: stable monitor id, back when it returns (D-08) | D3: pass | D3: pass | D3: pass (Web theme back by itself) | D3: pass |
| DESK-03: removed per monitor (D-07) | D4: pass | D4: pass | D4: pass | D4: pass |
| DESK-03: migrated Per display + ScreenDevice (D-03) | U2, D1: pass | - | - | - |
| DESK-04: working area or display bounds | D6: pass | U4 `a_stretch_and_a_layout_change...`: pass | unit tests: pass | unit tests: pass |
| DESK-04: in Span (union of the chosen areas) | D6: pass | U4 `a_display_mode_change_moves_the_wallpaper_to_the_union_and_back`: pass | pass (engine-independent) | pass (engine-independent) |
| PROP-01: the ten control types | 04-52 editor tests: pass | n/a (no set) | P1: pass | 04-52 tests: pass; P4 shows his theme's controls: pass |
| PROP-02: live over IPC | P3 and U4 brightness: pass | n/a | P1 and U4 (04-48, 04-49): pass | P4 and U4 (04-49): pass |
| PROP-03: texts in the user's language | `localized_text` tests: pass | n/a | P1 (Turkish): pass | P4 (his theme's texts): pass |
| PROP-04: restore defaults, refresh, delete the copy | 04-53 tests: pass | n/a | P2 and U4 (04-53): pass | same restart path: pass |
| DESK-02 (partial): per display | D2: pass | U4: pass | D2: pass | engine-independent: pass |
| DESK-02 (partial): span | D6: pass | U4: pass | pass | pass |
| DESK-02 (partial): duplicate | D5 a **not checked** (no sound in his video themes), D5 b hedged, 04-43 | D5 b hedged ("may be wrong"), 04-43 probe | 04-44 probes (stand) | 04-44 probes (stand); libVLC, Media Foundation, Application: deferred to Round E |
| DESK-05 (partial): stretch per engine | D7: ok | 04-31 tests, U4: pass | 04-45 (stands) | 04-45 (stands); libVLC, Media Foundation: deferred to Round E |
| PROP-05 (partial): built-in sets with the volume | P3: volume not checked by ear (no sound); 04-50 | n/a | P5 ok, L5 audio levels: pass; U4 04-51: pass | U4 04-51: pass; the VLC set: deferred to Round E |

## Edge truths and their evidence

- **E5 visual (backstop):** d2 "ok", no further words; the smaller tile readable.
- **E7 visual and placement (backstop):** p1 "ok"; the editor opened at the bottom edge next to the taskbar on DISPLAY1 at scale 1.0 (L8); other edges, 150 percent and RTL rest on the `editor_origin` unit tests (04-48).
- **Shared edge (DESK-02, adjacency):** d5 c "ok" and d6 "ok": no seam, gap or overlap reported.
- **Auto-hide (DESK-04):** his taskbar is not auto-hidden; Working Area and Display Bound differ by 48 px, so D6 shows a move.
- **U6 reboot half (D-08):** not checked (same boot time); the ids equal 04-40's spike.txt.
- **Concurrency (PROP-02):** the amount drag in P1 ended on one last apply and the `property applied` lines are in time order per renderer (L4); no wrong final value was reported.

## Outcome by the Complete rule

- **DESK-03: Complete** (case 1): U2, U4 (04-41, 04-42), D1, D2, D3 (DISPLAY9 attached), D4 all passed.
- **DESK-04: Complete** (case 1): U4 (04-43, 04-45) and D6 passed; the taskbar is not auto-hidden.
- **PROP-01: Complete** (case 1): U4 (04-48, 04-52, 04-53) and P1 passed. The 4 px first-window offset and the editor-close ERROR lines are findings of the backstop and the log checks, not cells of PROP-01.
- **PROP-02: Complete** (case 1): U4 (04-48, 04-49, 04-50), P1, P3 (brightness) and P4 passed.
- **PROP-03: Complete** (case 1): U4 (04-52), P1 and P4 passed.
- **PROP-04: Complete** (case 1): U4 (04-53) and P2 passed.
- **DESK-02, DESK-05, PROP-05:** partial in Round C, not listed; they complete in Round E.

## Findings for /gsd-debug and /gsd-verify-work

1. **Portal memory after editor use:** closed after use is 263 MB working set / 455 MB private against 111 / 103 MB never opened (outside the 10 MB bound); with the limits above, needs a controlled re-measure (a fresh Portal that opens and closes the editor once).
2. **Editor-close ERROR lines:** `Geçersiz pencere işleci` (0x80070578 and 0x80040102), 35 lines in 9 bursts, one burst per editor window; no visible effect.
3. **Misleading log message:** `the renderer closed for the fullscreen app ended` is logged for intentional closes (restart_slot, restart_with, close_for_move share `rule_closed`) while the fullscreen module is off.
4. **First editor window 4 px off** (`agree=false`), later windows exact.
5. **Span with Working Area** gave [0, 0, 3840, 1032] (the DISPLAY1 work area height) although DISPLAY9 has no taskbar; matches 04-43's "union of the work areas" wording only if the union is meant to follow the shorter work area; maintainer did not object (d6 ok). **dwm.exe on the Intel UHD rose to 26.4 % in Span** (1.8 x Per display), not investigated.
6. **D5 a (one sound in Duplicate) was not checked** and D5 b was hedged; Round E should re-check Duplicate with a theme that has sound.
7. **04-51 shared WebView2 audio session** decision stays open (no comment; WebView2 session not driven).

## Task Commits

1. **Task 1: Prepare and prove Round C unattended** - no commit (scratch under `target/` only; HEAD dee5b1ee)
2. **Task 2: Ready gate** - no commit
3. **Task 3: Maintainer run, measurement, log checks** - `c4787012` (docs: the two MEASUREMENTS rows and the reading paragraph)

**Plan metadata:** the commit that adds this SUMMARY and the STATE, ROADMAP and REQUIREMENTS updates follows.

## Files Created/Modified

- `docs/MEASUREMENTS.md` - the "M3 display modes, 2 monitors (DISPLAY1 + DISPLAY9), same video" row, the "Portal with the properties editor" row and the paragraph "Round C display modes and the properties editor, reading the numbers" (CRLF kept: `i/lf w/crlf` before and after)
- Scratch, not committed: `target/round-c`, `target/round-c-lib`, `target/round-c-probe`, `target/round-c-logs`, `target/measure/round-c-*.json`

## Decisions Made

- The six requirements of the Complete rule are listed; the editor-memory outcome rule is recorded as found, not tuned.
- No new product decision; the open 04-51 audio-session decision is carried forward.

## Deviations from Plan

- **Rule 3 (blocking), Task 1:** `cargo xtask fetch-engines` had to be run again after the first release build, because `target/release/libmpv-2.dll` is placed only once `target/release` exists (the first run fell back to CEF).
- **Orchestrator, M4..M6:** before each run `setmode.py restore` (the U2 state) and then `setmode.py <mode>` were run, because `setmode.py` alone would have kept the DISPLAY9 assignment left by Parts D and P; after M6 the settings were restored again.
- **Maintainer:** D5 a was not checked and D5 b is hedged; he did not type "Part D done" (all seven steps came in one message). D5, D7 and P5 were not cut.
- **Executor, this close-out:** the Part P Portal log also shows an editor window used on his video during Part D's Span step (recorded under L4); M2 and M3 logs were not kept, so L-checks on them rest on the orchestrator's note.
- **Line endings:** docs/MEASUREMENTS.md edited with a byte-level script, stays CRLF; no file needed a CRLF restore. `.planning` files are LF and are changed through the gsd-tools verbs.

**Total deviations:** 1 auto-fixed (Rule 3) plus the orchestrator and maintainer notes above. **Impact:** none on the verdicts.

## Issues Encountered

- A Portal memory excess and editor-close ERROR lines (findings 1 and 2); nothing blocked the run.

## Known Stubs

None.

## Threat Flags

None. No property value, password or API key was read into a SUMMARY, log line quote or commit; the theme with an API-key box is named by neither its values nor its log lines beyond the folder name.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- Round C is complete. Round D (performance and sound rules) and Round E (libVLC, Media Foundation, Application wallpapers, the VLC set) are still unplanned; phase verification and phase completion are not run here.
- The C# app may be started again.

## Self-Check: PASSED

- docs/MEASUREMENTS.md present with both rows and the paragraph; `target/measure/round-c-*.json` (6 files) and `target/round-c-logs` present.
- Commit c4787012 is an ancestor of HEAD; no Rust Sucrose process runs (`tasklist.exe` shows none).
