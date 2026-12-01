---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 71
subsystem: performance-rules-and-sound
tags: [maintainer-checkpoint, round-d, performance-governor, heavy-pause, sound-rules, measurements, perf-01, perf-04, perf-06, perf-07, perf-08, perf-09, wapi-03]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "Round D plans 04-57..04-70 (the governor, session and process rules, processor, graphics and network thresholds, the data groups, Heavy pause, per-page mute, Engine Volume and the two sound rules, the Performance page)"
provides:
  - "The final Round D check: Task 1 machine proofs U0..U6 on HEAD fa9c96c3, the maintainer's Parts P, H, V and S on HEAD 2be13437 (with the two volume fixes), the log checks L1..L7 and the unattended measurement of 15 runs"
  - "Seven requirements marked Complete by the Complete rule: PERF-04, PERF-06, PERF-07, PERF-09, WAPI-03, PERF-08 via the 2026-11-30 addendum after the debug fix 7c9018ed, and PERF-01 via the 2026-11-30 addendum after the debug fixes db946390, 518d0a9d and 7ccd28b5"
  - "Four pause-level rows and a governor row with a reading paragraph in docs/MEASUREMENTS.md; the FEATURES statuses of the performance and sound rows"
  - "Five defects for /gsd-debug (Heavy resume black gap on mpv, CEF page black after a Heavy resume, first-start volume level, loop switched back on after the end, battery saver never fires) and the findings for /gsd-verify-work"
affects: [gsd-debug, verify-work, round-e]
plan_head_before: 2be134376a881396dc686421fc514a40addcd5ea
plan_head_after: 45b8ed2a6b5243b75ac994b6fea8807b3ec767bf
actuals:
  tokens: 17000
  tasks: 3
  commits: 1
tech-stack:
  added: []
  patterns:
    - "A paused renderer has no GPU adapter evidence, so the row tool refuses Light and Heavy results; the rows are written from the result files in the tool's own format and the refusal is recorded"
    - "A step the maintainer called ok is still read against the Service log (P2 by the Focus lines, H1..H4 by the frame fractions, S1..S6 by the rule lines)"
key-files:
  created: []
  modified:
    - docs/MEASUREMENTS.md
    - docs/FEATURES.md
key-decisions:
  - "Complete rule case 1 for PERF-04, PERF-06, PERF-07, PERF-09 and WAPI-03: every cell of their rows passed (U3, U4, U5, P2, S1, S2)"
  - "Complete rule case 2 for PERF-01 (H1 and H3 failed), PERF-02 (S7 and S8 not checked), PERF-03 (S5 not checked) and PERF-08 (S4 failed): left out of requirements-completed, failures and unchecked steps recorded verbatim below"
  - "Addendum (2026-11-30): after the debug fix 7c9018ed the maintainer re-checked S4 on the fixed build on AC and on battery (both passed) and chose to mark PERF-08 Complete on those checks (rule case 1)"
  - "Addendum (2026-11-30): after the debug fix 98d0495f the maintainer re-checked V5 on the fixed build (passed); PLAY-01 stays partial and is not listed (Round E)"
  - "Addendum (2026-11-30): a follow-up check of V5 on CEF and WebView2 found the web Video defect (loop on after the end stays on the last frame); after the debug fix dc133c6a the maintainer re-checked it on the fixed build on both engines (passed); PLAY-01 stays partial and is not listed (Round E)"
  - "Addendum (2026-11-30): after the debug fixes db946390 (H1, mpv) and 518d0a9d plus 7ccd28b5 (H3, CEF) the maintainer re-checked H1 and H3 on the fixed release builds (both passed) and chose to mark PERF-01 Complete on those checks (rule case 1)"
  - "PLAY-01..05 stay partial and are never listed (Round E)"
  - "CEF Heavy private bytes (534 MB) above its Light ones (514 MB) are recorded as found and flagged, nothing is tuned here"
requirements-completed: [PERF-04, PERF-06, PERF-07, PERF-09, WAPI-03, PERF-08, PERF-01]
duration: "Task 1 about 15 min (HEAD fa9c96c3); maintainer run T0 21:57:16 local to about 22:47, unattended measurement 22:48:46 to about 23:14 local"
completed: 2026-11-29
status: complete
coverage:
  - id: D1
    description: "Release build and machine proofs: scratch migration of the maintainer's settings, read-only library copies, 16 Round D ignored tests, package tests, graphics rule on the migrated adapter, virtual rule on this machine"
    verification:
      - kind: integration
        ref: "target/round-d-probe/u3 (14 of 16 ignored tests passed on fa9c96c3; the two global-volume tests failed there and pass after 844f02cc per the orchestrator's rerun; full workspace 2330 passed, 0 failed at 2be13437); u4 gpu and gpu2 logs; u5 virtual log"
        status: pass
    human_judgment: false
  - id: D2
    description: "PERF-04 desktop focus, PERF-06 thresholds, PERF-07 network thresholds, PERF-09 remote and virtual machine rules and WAPI-03 data groups act on the maintainer's machine"
    requirement: PERF-04
    verification:
      - kind: manual_procedural
        ref: "P2 ok; U3 tests; U4 graphics rule fired on the RTX 3050; S1 and S2 ok with rule active and recovered lines; U5 vmms.exe matched; system_data tests on CEF and WebView2"
        status: pass
    human_judgment: true
    rationale: "The tray, banner and wallpaper reaction are visual judgments; the Service log confirms each rule line"
  - id: D3
    description: "PERF-01 Light and Heavy pause on mpv, the built-in GIF renderer, CEF and WebView2"
    requirement: PERF-01
    verification:
      - kind: manual_procedural
        ref: "H1 black gap after the resume, H3 black page after the resume; H2 and H4 ok; M light and heavy runs of all four engines"
        status: fail
      - kind: manual_procedural
        ref: "Addendum 2026-11-30: H1 re-checked on the fixed build db946390 (mpv, three Heavy cycles, held frame released 16-47 ms after mpv's first frame; target/round-d/Log-h1-check) and H3 on the fixed builds 518d0a9d and 7ccd28b5 (CEF, Voxel Heat: the page came back on every resume and every later Heavy pause captured frame 1.0, target/round-d/Log-h3-check-1; no black at the resume, target/round-d/Log)"
        status: pass
    human_judgment: true
    rationale: "What stays on screen after a pause is a visual judgment; H1 and H3 failed"
  - id: D4
    description: "PERF-02 session events, PERF-03 screen saver and PERF-08 battery and battery saver"
    verification:
      - kind: manual_procedural
        ref: "S6 ok, S3 ok, S4 failed (saver=false in every power sampled line), S5 not checked, S7 and S8 skipped"
        status: fail
      - kind: manual_procedural
        ref: "Addendum 2026-11-30: S4 re-checked on the fixed build 7c9018ed on AC and on battery, rule active and rule recovered lines at every toggle (target/saver-check/Log-ac, target/saver-check/Log)"
        status: pass
    human_judgment: true
    rationale: "System events on the maintainer's PC; S4 failed and S5, S7, S8 were not checked"
  - id: D5
    description: "Pause-level measurement per engine and the governor cost"
    verification:
      - kind: other
        ref: "docs/MEASUREMENTS.md rows and reading paragraph (commit 45b8ed2a); target/measure/round-d-*.json (15 files)"
        status: pass
    human_judgment: false
  - id: D6
    description: "PLAY-01..05 Round D part: global volume, desktop focus sound, other-apps-silent sound, loop, engine-level pause"
    verification:
      - kind: manual_procedural
        ref: "V1 ok with a first-start level defect, V2 and V2b ok, V3 ok but 5-6 s, V4 ok with the same defect, V5 loop on loops and off stops, loop on again stays black"
        status: unknown
      - kind: manual_procedural
        ref: "Addendum 2026-11-30: V5 re-checked on the fixed build 98d0495f, loop on after the end played again from position 0.0 1.47 s and 1.26 s later, two cycles (target/round-d/Log)"
        status: pass
      - kind: manual_procedural
        ref: "Addendum 2026-11-30: V5 on CEF and WebView2: the follow-up check on the build with 98d0495f found the Video staying on its last frame after loop on (GIF players passed; target/v5-web-check-logs); re-checked on the fixed build dc133c6a, the video played again from its start and kept looping, CEF two cycles, WebView2 one (target/round-d/Log)"
        status: pass
    human_judgment: true
    rationale: "Partial in Round D; sound and loop behavior is judged by ear and eye and nothing is claimed here"
---

# Phase 04 Plan 71: Round D final check Summary

**Round D (performance rules, sound rules, Heavy pause) checked on the maintainer's machine and measured: the Focus, threshold, remote tool, virtual machine and data-group requirements pass (PERF-04, PERF-06, PERF-07, PERF-09, WAPI-03 Complete); Heavy pause freed 1028 MB on mpv and 74 MB on WebView2 but left a black screen on mpv and CEF after the resume, and the battery saver rule never fires.**

## Performance

- **Duration:** Task 1 about 15 min; Parts P..V..S from T0 21:57:16 local to about 22:47; unattended measurement 22:48:46 to about 23:14 local (logs are UTC, local is UTC+3)
- **Started:** 2026-11-29T21:57:16+03:00 (T0, Portal started with focus)
- **Completed:** 2026-11-29, close-out after the measurement
- **Tasks:** 3 (Task 1 proofs, Task 2 ready gate, Task 3 maintainer run, measurement, log checks)
- **Files modified:** 2 (docs/MEASUREMENTS.md, docs/FEATURES.md)

## Accomplishments

- Task 1 proved on HEAD fa9c96c3 that the release build carries Round D, that his settings migrate with the expected rules, and that 14 of 16 Round D ignored tests, the package tests, the graphics rule on the migrated adapter and the virtual rule on this machine pass (U0..U6 below).
- The maintainer ran Parts P, H, V (V2b added) and S on HEAD 2be13437 (two volume fixes landed between the gate and the run); the logs agree with his answers except where a defect is listed.
- PERF-04, PERF-06, PERF-07, PERF-09 and WAPI-03 pass every cell of the requirement-parts table.
- Measured (release, Rust only): a Light pause takes the CPU to nothing on mpv and the GIF renderer; a Heavy pause releases 1028 MB of mpv's private bytes (1084 to 56 MB), 22 MB on the GIF renderer and 74 MB on WebView2, and 0 MB on CEF (private bytes 20 MB above Light). Arming every counter costs about 12 MB working set and 0.2 percentage points of CPU against the module off.
- Five defects and several findings are recorded for /gsd-debug and /gsd-verify-work.

## Task 1 proofs (first executor, scratch under target/round-d-probe)

- **U0 build:** HEAD fa9c96c36c98299c3594e0a408f5f522e1e45cab (before the two volume fixes); SUMMARYs 04-57..04-70 committed; no build input changed; fetch-engines up to date (libmpv 0.42.0-38, CEF 156.0.31); release build exit 0; 137 GB free; laptop on AC at 100 %; no Sucrose process. After the gate the orchestrator rebuilt the release at 2be13437 (exit 0) and ran the full workspace tests: 2330 passed, 0 failed (the only flake was the known WebView2 exit-bound test, which passed on rerun).
- **U1 migration:** Lock, Sleep, Console and Session = Close, ScreenSaver = Pause, every other rule Resume, PausePerformanceType Light, PerformanceCounter true, VirtualPerformance Resume. NetworkAdapter is already the Intel Wi-Fi 6 AX201 and GraphicAdapter the NVIDIA GeForce RTX 3050 Laptop GPU. WallpaperVolume 100, VolumeDesktop and VolumeSilent off, the engine settings as migrated (values not quoted, T-04-152). As expected; no difference.
- **U2 library:** scratch library with the fixtures (tone-video, tone, tone-props, system-data and others), his selected video (folder qSf16gVIs0Alul6c2Y33YxTjx), his GIF (2AdWrgpGmvJevBTi8BfrxdyBO), the Web theme in library folder `Voxel Heat-1` and the Showcase theme folder `Simple System-1` (read-only copies); VolumeSilentSensitivity 2 in the scratch settings.
- **U3 tests (fa9c96c3):** 14 of the 16 ignored tests passed run alone (memory, rule change from the Portal, processor, graphics adapter, ping, upload, download, system data on CEF and on WebView2, Heavy on mpv, CEF and WebView2, global volume change, silent rule). The two tests the_global_volume_reaches_a_theme_with_its_own_properties_on_cef and _on_webview2 FAILED (reproduced three times: the master got SetVolume(100) although the saved volume was 50, because Fleet::new started at 100 when the service began with nothing selected). The maintainer asked for it to be fixed before the test ("ses hatasını testten önce düzelt"); the debug session engine-volume-ignored-on-empty-start fixed it in 844f02cc and a second bug in e5753ca1; both ignored tests pass after 844f02cc (orchestrator's rerun). cargo test -p sucrose passed except the known load-sensitive switching_web_themes_on_webview2_closes_each_renderer_cleanly (3 of 3 passed alone); -p sucrose-platform 172, -p sucrose-sysinfo 122, -p sucrose-core 115, -p sucrose-engine-gif 65 passed.
- **U4 graphics rule (PERF-06):** GraphicPerformance Pause, GraphicUsage 1, the migrated adapter: `graphics load sampled adapter=NVIDIA GeForce RTX 3050 Laptop GPU` lines, `rule active condition=Graphic action=Pause` about 6 s after start, tooltip "Paused: Graphics Usage", recovered and active again. One run was enough.
- **U5 virtual rule (PERF-09):** VirtualPerformance Pause: `virtual app matched name="vmms.exe"` (WSL2), `rule active condition=Virtual` after 5 s, tooltip "Paused: Virtualization". D-36 line of 04-60: `process start trace: denied subscribe: HResultError { hres: -2147217405 } (0x80041003)` on a medium-integrity session (S-1-16-8192), so the watcher snapshots the processes every 2 s.
- **U6 findings flagged by 04-57..04-70 and where they stand:** tray icon and tooltip (04-57): P2, passed. Adapter list and Wi-Fi adapter (04-63): the scratch settings carry the Wi-Fi adapter; the adapter popup (04-69): not checked, see P1. Read and Write swap in the Storage payload (04-64): no step covers it, still flagged for the maintainer. Held picture to the eye and resume (04-65, 04-66): H1..H4 (H1 and H3 failed). Duplicate follower and a second monitor under Heavy, Url, YouTube and generated pages under Heavy (04-65, 04-66): not covered. CEF really frozen and tone stops (04-66): not read, only the DevTools call is accepted. Tone really quieter by ear (04-67): V1 and V4 ok by ear. Mute across a reload or a killed renderer (04-67): not covered. Unmute after a real source stops (04-68): V3 (5-6 s). Lower Performance groups and the Counters note (04-69, 04-70): P1 ok (the note was fixed by fa9c96c3).

## Ready gate (Task 2)

- Gate reply (verbatim): "start v dahil" (EN: "start, V included"). The C# app was closed and the laptop on the charger.
- Earlier, after the gate text: "ses hatasını testten önce düzelt" (EN: "fix the volume bug before the test") and "ikinci hatayı da düzelt" (EN: "fix the second bug too"). Fixes: 844f02cc (a service started with nothing selected plays the saved Engine Volume, session doc 6c0e50ee) and e5753ca1 (a Use while a sound rule silences keeps the wallpaper silent, session doc 2be13437).
- T0 (Portal started with focus): 2026-11-29T18:57:06.807Z, local 21:57:16, data folder target/round-d.

## Task 3: the maintainer's run

### Replies (verbatim, with translations)

| Step | Reply (verbatim) | EN |
|---|---|---|
| P1 | "p1 ok" | P1 ok |
| P2 | "p2 ok ama seçili olmayanda use paused focus mode yazarken seçilide use selected yazıyor. duruma göre sen değerlendir ok mu değil mi" | P2 ok, but on the non-selected card it says Use (Paused) Focus Mode while on the selected one it says Use (Selected); judge from the situation whether that is ok |
| H1 | "h1 pause rule heavy iken paused olduğunda siyah ekran falan görmedim ama masaüstüne geçip paused ortadan kalktığında siyahlık gözle görünüyor, ardından da (2-3 saniye sonra) video tekrar oynamaya başlıyor" | H1 with Pause Rule Heavy: no black while paused, but when switching to the desktop and the pause lifts a visible black appears, then (2-3 s later) the video plays again |
| H2 | "h2 asus rog built in: ok" | H2 Asus ROG built-in: ok |
| H3 | "h3 voxel heat cef: paused sonrası siyah ekran gözüktü ve orada kaldı, görüntü yüklenmedi" | H3 Voxel Heat CEF: after the pause a black screen appeared and stayed, the picture did not load |
| H4 | "h4 voxel heat webview2: ok" | H4 Voxel Heat WebView2: ok |
| V1 | "v1 ok ama detayı v4de açıkladım. aynısı geçerli burada da" | V1 ok but see V4, same applies |
| V2 | "v2 ok" (V2b included) | V2 ok |
| V3 | "v3 tarayıcıdan ses çalınca hemen duruyor gibi ama tarayıcıdaki videoyu durdurduktan 5-6 saniye sonra geri geliyor 2 değil" | V3 the wallpaper stops almost at once when the browser plays, but comes back 5-6 s after the browser video is stopped, not 2 s |
| V4 | "v4 ok ama v1deki gibi ilk açılışta engine volume 100 olsa bile sesi kısıp tekrar 100 yapmadan ses seviyesi az geliyor niyeyse. düzelmesi için kısıp tekrar 100e getirmek gerekiyor" | V4 ok, but as in V1, on the first start the level is low even though Engine Volume is 100; it is right only after lowering the slider and bringing it back to 100 |
| V5 | "v5 loop mode true iken döngü çalışıyor. kapatınca duruyor. ama tekrar açınca siyah ekranda kalıp döngüyü başlatmıyor nedense" | V5 loop on loops, off stops at the end, but turning loop on again stays on a black screen and does not start the loop |
| H4 question | "h4 sorusu için galiba evet test için. ama test adımlarını sağlıklı yaptım." | H4 question: probably yes, for testing, but the test steps were done properly (the roughly 12 quick Use clicks at 19:15:46-51Z were deliberate) |
| S1 | "s1 ok" | S1 ok |
| S2 | "s2 ok" | S2 ok |
| S3 | "s3 ok" | S3 ok |
| S4 | "s4 battery saver pildeyken de fişteyken de açtım fakat duraklamadı duvar kağıdı" | S4 battery saver turned on both on battery and on the charger, the wallpaper did not pause |
| S5 | "s5 2dakika bekledim ekran koruyucu devre girsin diye ama girmedi. muhtemelen ya mpv ya da wsl engelliyor girmesini. tıpkı uyku moduna girmeyi engellediği gibi" | S5 waited 2 minutes, the screen saver did not start; probably mpv or WSL prevents it, as it prevents sleep |
| S6 | "s6 ok" | S6 ok |
| S7 | "s7 skip" | S7 skipped |
| S8 | "s8 skip" | S8 skipped |

(Apostrophes are dropped in the copy of the V and S replies that reached this SUMMARY.) Part V was not cut; V2b was added after the gate: with the desktop-focus sound rule on, Use "Sucrose fixture: tone" must start silent and play on a desktop click; it passed.

### What the logs show behind each answer (UTC)

- **P2:** `rule active condition=Focus` 19:00:16Z, tooltip "Paused: Focus Mode", `rule recovered` 19:02:16Z, then a second cycle 19:02:23-19:02:29Z (about 6 s). The selected card shows "Use (Selected)" instead of the rule reason by design (card.rs priority, unit-tested): P2 passed.
- **H1 mpv:** Heavy pause at frame fractions 0.361, 0.354 and 0.343 (picture held), `heavy resume position=...` with loop_file="inf" three times; the held frame is let go about 1 s after the resume while mpv's reload takes 2-3 s, hence the visible black gap. DEFECT.
- **H2 BuiltInGif:** three Heavy pauses with frame fractions about 0.027-0.030 (a dark GIF) and `gif heavy resume next_frame` matching each pause; the maintainer saw no black. Passed.
- **H3 CEF:** first Heavy pause frame=1.0, `heavy pause engine="Cef" frozen=true`, `heavy resume engine="Cef" frozen=true` at 19:14:47Z; the next pause at 19:15:02Z logged `heavy pause keeps the picture: no frame captured engine="Cef" frame=0.0`: the page stayed black after the first Heavy resume. DEFECT.
- **H4 WebView2:** frame=1.0 suspended=true twice, resume ok. Passed. The roughly 12 quick `theme used transition=Restart` lines at 19:15:46-51Z were the maintainer's deliberate Use clicks.
- **V1/V4:** `volume changed volume=30`, 0 and 100 at 19:19:29-36Z; `audio level applied sessions=1 level=0.19` 19:20:37Z and `level=0.30` 19:23:40Z, restored after. On the first start with Engine Volume 100 the level stays low until the slider is lowered and set back to 100: at 100 nothing is applied to the session, so a lower level Windows remembers for the executable from earlier test runs stays (hypothesis, unconfirmed). DEFECT.
- **V2/V2b:** `sound rules muted=true reason=desktop` and `muted=false` pairs from 19:19:06Z to 19:20:30Z; this also confirms the second debug fix (e5753ca1) by ear.
- **V3:** `sound rules muted=true reason=silent` 19:21:39Z, `muted=false` 19:21:59Z, again 19:22:08-19:22:20Z and 19:22:24-19:22:36Z: muted at once, unmuted 5-6 s after the browser video stopped (the scan period was 2 s); the browser probably keeps its audio session active a few seconds. Recorded as observed.
- **V5:** loop on loops, off stops at the end; turning loop on again after the end stays black and does not restart (the renderer logged `loop changed looping=true` and nothing else). DEFECT.
- **S1:** `rule active condition=Remote` 19:34:24Z (`remote tool matched name="mstsc.exe"`), recovered 19:34:42Z. **S2:** `rule active condition=Virtual` 19:34:59Z (`virtual app matched name="vmms.exe"`), recovered 19:35:06Z. **S3:** `condition=Battery` active 19:36:16Z and 19:36:38Z, recovered 19:36:31Z and 19:36:54Z, tooltip "Paused: Battery Power". All passed.
- **S4:** every `power sampled` line says saver=false while the maintainer had Energy Saver on (on battery and on AC); the rule never fired. FAILED. 04-62 reads the saver from the GetSystemPowerStatus flag, not from the legacy EnergySaverState registry value, which Windows 11's Energy Saver apparently does not set. DEFECT.
- **S5:** the screen saver never started in 2 minutes; Sucrose's mpv runs with stop-screensaver=no, so the blocker is likely another application. NOT CHECKED (environment).
- **S6:** `rule active condition=Lock action=Close` 19:43:57Z (tooltip "Closed: Session Lock"), `rule recovered` 19:45:58Z, a new `engine started engine="Mpv"` at 19:45:58Z. Passed.
- **S7, S8:** skipped by the maintainer: NOT CHECKED.

## Log findings (logs copied to target/round-d-logs; every check first confirmed the Service, Renderer and Portal logs exist and are not empty)

- **L1 panicked and ERROR:** 0 panicked. Two ERROR lines, both in the Portal log: `Geçersiz pencere işleci. (0x80070578)` at 19:25:48Z right after `editor placed` (the editor-close ERROR already flagged in 04-56) and `unable to get cursor position: Erişim engellendi. (0x80070005)` at 19:43:57Z, the second of the Lock rule (a locked session denies the cursor position; expected).
- **L2 rule lines:** in the order P2 (Focus cycles), H1..H4 (Focus cycles around each Heavy step), S1 Remote, S2 Virtual, S3 Battery (twice), S6 Lock; no Graphic, Memory, Network or Processor line, no BatterySaver line (S4), no ScreenSaver line (S5), no Sleep or Console line (S7, S8). The only Virtual line is S2's, so no step ran with the WSL processes counted by mistake.
- **L3 Heavy:** mpv frame 0.36/0.35/0.34, GIF 0.027-0.030, CEF 1.0 (frozen=true) then one `no frame captured` line (the H3 defect), WebView2 1.0 (suspended=true) twice.
- **L4 sound:** `sound rules`, `page muted`, `volume changed` and `audio level applied`/`restored` lines of Part V as listed above.
- **L5 matched names:** only `mstsc.exe` (remote tool) and `vmms.exe` (virtual app); no other process name.
- **L6 GPU process exited:** 0 in every log.
- **L7 engine started:** `engine="Mpv"`, "BuiltInGif", "Cef", "WebView2" after each engine change, matching H1..H4 and Part V.

## Unattended measurement (orchestrator, release 2be13437; local times)

Fifteen runs, 30 s warm-up and 60 s sample each, 22:48:46 to about 23:14 local. Every run printed its `engine started engine=` line (Mpv, BuiltInGif, Cef, WebView2); the playing and governor runs hold no `rule active` line and the Light and Heavy runs only `condition=Memory` (no Virtual line, no run discarded). The row tool refused the Light and Heavy results (a paused renderer has no GPU adapter evidence), so the four engine rows are written by hand from the result files in the tool's format; the governor row is the tool's output.

| Engine | playing | Light | Heavy |
|---|---|---|---|
| mpv (his video) | 307 MB, 1085 MB private, 0.83 % CPU | 311 MB, 1084 MB, 0.01 % | 90 MB, 56 MB, 0.00 % |
| built-in GIF | 150 MB, 164 MB, 2.91 % | 139 MB, 152 MB, 0.00 % | 118 MB, 130 MB, 0.01 % |
| CEF (Voxel Heat) | 590 MB, 674 MB, 13.99 % | 474 MB, 514 MB, 4.15 % | 454 MB, 534 MB, 0.09 % |
| WebView2 (Voxel Heat) | 809 MB, 563 MB, 13.97 % | 612 MB, 410 MB, 6.67 % | 99 MB (peak 414), 336 MB, 0.02 % |

| Governor | RAM | private | CPU |
|---|---|---|---|
| off (PerformanceCounter false) | 316 MB | 1095 MB | 0.83 % |
| his rules | 313 MB | 1095 MB | 0.74 % |
| every counter armed | 328 MB | 1102 MB | 1.03 % |

Outcome rule: CEF's Heavy private bytes (534 MB) are not below its Light ones (514 MB); recorded as found and flagged for /gsd-verify-work, nothing tuned. mpv, the GIF renderer and WebView2 are below Light.

## Requirement parts per engine, with each cell's outcome

| Requirement: part | mpv | built-in GIF | CEF | WebView2 |
|---|---|---|---|---|
| PERF-01: Close, Pause or Resume per condition | passed (U3, P2) | passed (U3) | passed (governor tests) | passed (governor tests) |
| PERF-01: 5 polls to trigger, 3 to recover, immediate conditions | passed (U3, P2 about 6 s) | engine-independent, passed | engine-independent, passed | engine-independent, passed |
| PERF-01: Light pause | passed (M light, CPU 0.01 %) | passed (M light) | passed (M light, CPU 4.15 %) | passed (M light) |
| PERF-01: Heavy pause | U3 passed, M passed, **H1 FAILED** (black gap after the resume) | passed (U3, H2, M) | U3 passed, M recorded (private above Light), **H3 FAILED** (black page after the resume) | passed (U3, H4, M) |
| PERF-02: lock | passed (S6) | - | - | - |
| PERF-02: sleep | **not checked** (S7 skipped) | - | - | - |
| PERF-02: user switch | **not checked** (S8 skipped) | - | - | - |
| PERF-02: log out | passed (U3, posted logoff code and fleet test) | - | - | - |
| PERF-03: screen saver | U3 passed, **S5 not checked** (the screen saver never started) | - | - | - |
| PERF-04: desktop focus | passed (P2, U3) | - | - | - |
| PERF-06: processor, memory thresholds | passed (U3) | - | - | - |
| PERF-06: per-adapter graphics threshold | passed (U4, U3) | - | - | - |
| PERF-07: ping, upload, download | passed (U3, three tests) | - | - | - |
| PERF-08: battery level | passed (U3, S3) | - | - | - |
| PERF-08: battery saver | U3 passed, **S4 FAILED** (saver=false) | - | - | - |
| PERF-09: remote desktop session | passed (U3, codes decoded and fleet test) | - | - | - |
| PERF-09: remote-control tool | passed (S1) | - | - | - |
| PERF-09: virtual machine or emulator | passed (S2, U5, U3) | - | - | - |
| WAPI-03: Graphic, Network, Storage, Battery | n/a | n/a | passed (U3 system_data) | passed (U3 system_data) |
| PLAY-01 (partial): loop through pauses | V5: loop on and off passed, **loop on again stays black (defect)** | existing GIF loop tests | not checked (shuffle is YouTube only) | not checked |
| PLAY-02 (partial): global volume | V1 ok, first-start level defect; U3 passed after 844f02cc | n/a | V4 ok with the same defect | U3 passed after 844f02cc |
| PLAY-03 (partial): desktop focus sound | V2, V2b ok | n/a | engine-independent | engine-independent |
| PLAY-04 (partial): other apps silent | V3 ok but unmute after 5-6 s | n/a | engine-independent | engine-independent |
| PLAY-05 (partial): engine-level pause | H1 failed (black gap) | H2 ok | H3 failed | H4 ok |

## Outcome by the Complete rule

- **Case 1 (listed):** PERF-04 (P2, U3), PERF-06 (U3, U4), PERF-07 (U3), PERF-09 (U3, U5, S1, S2), WAPI-03 (U3 on CEF and WebView2). Every cell passed.
- **Case 2 (run finished, left out of requirements-completed):** PERF-01 (H1 and H3 measured a FAIL), PERF-02 (S7 sleep and S8 user switch not checked), PERF-03 (S5 not checked), PERF-08 (S4 battery saver measured a FAIL).
- **PLAY-01..05:** partial in Round D, never listed.
- Case 3 does not apply: the run finished.

## Findings for /gsd-debug

1. **H1, mpv Heavy resume shows black:** the held frame is let go about 1 s after the heavy resume while mpv's reload takes 2-3 s; the hold should last until the first frame after the reload.
2. **H3, CEF stays black after a Heavy resume:** the first Heavy pause froze the page (frame 1.0, frozen=true) and resumed, the next pause captured no frame (frame=0.0) and the page stayed black.
3. **V1/V4, first-start level low with Engine Volume 100:** at 100 nothing is applied to the audio session, so a lower level Windows remembers for the executable may stay (hypothesis, unconfirmed); lowering and raising the slider fixes it.
4. **V5, loop switched back on after the end stays black:** the renderer logged `loop changed looping=true` and nothing else; the loop does not restart.
5. **S4, battery saver rule never fires:** every `power sampled` line says saver=false with Windows 11 Energy Saver on; the legacy EnergySaverState registry value should be re-checked (04-62 reads the GetSystemPowerStatus flag).

## Findings for /gsd-verify-work

- CEF Heavy private bytes (534 MB) above its Light ones (514 MB); CEF gets a freeze but no release (04-66).
- V3: the wallpaper comes back 5-6 s after the browser's video stops (scan period 2 s).
- Not checked: S5 (screen saver, environment), S7 (sleep) and S8 (user switch), both skipped by the maintainer; sleep and user switch also need a real machine run before PERF-02 can be listed.
- The Portal ERROR lines (invalid window handle after the editor, cursor position denied during the lock).
- Not covered by any step and still open from 04-63..04-66: the Storage Read/Write swap for the maintainer, a Duplicate follower and a second monitor under Heavy, Url, YouTube and generated pages under Heavy, CEF really frozen (only the DevTools call is accepted), a mute across a reload or a killed renderer, a web theme showing network data on the desktop (Simple System was prepared but no step reads it).
- Heavy pause resume: the black gap on mpv also applies to PLAY-05 (Round E re-check).
- 04-51 shared WebView2 audio session decision stays open.

## Task Commits

1. **Task 1: Prepare and prove Round D unattended** - no commit (scratch under target/ only; HEAD fa9c96c3)
2. **Task 2: Ready gate** - no commit
3. **Task 3: Maintainer run, measurement, log checks** - 45b8ed2a (docs: the five MEASUREMENTS rows and reading paragraph, the FEATURES statuses)

**Plan metadata:** the commit that adds this SUMMARY and the STATE, ROADMAP and REQUIREMENTS updates follows.

## Files Created/Modified

- docs/MEASUREMENTS.md - four "Round D pause levels" rows (mpv, built-in GIF, CEF, WebView2), the governor row and the paragraph "Round D pause levels and the performance governor, reading the numbers" (CRLF kept: i/lf w/crlf before and after)
- docs/FEATURES.md - Status ✅ for the Focus, CPU/memory/GPU, network, remote/virtual machine and system data rows; 🟨 with the open part named for lock/sleep/user switch, screen saver, battery, pause/resume and the three sound rows (CRLF kept, no final newline kept)
- Scratch, not committed: target/round-d, target/round-d-lib, target/round-d-probe, target/round-d-m-*, target/round-d-logs, target/measure/round-d-*.json

## Decisions Made

- The five requirements of case 1 are listed; PERF-01, PERF-02, PERF-03 and PERF-08 are not, and the measurement outcome rule is applied as found, not tuned.
- No new product decision; the open 04-51 audio-session decision is carried forward.

## Deviations from Plan

- **Orchestrator, after the gate:** the maintainer asked for the volume bug to be fixed before the test (844f02cc, session doc 6c0e50ee) and for the second bug the debugger found (e5753ca1, session doc 2be13437). HEAD for the run and the measurement is 2be13437; Task 1's proofs ran on fa9c96c3. The two volume cells that failed at the gate pass after 844f02cc.
- **Part V, V2b:** one step added after the gate (the Use of the tone fixture under the desktop-focus sound rule).
- **Maintainer:** S7 and S8 skipped; S5 could not be completed (the screen saver never started); no step was cut; the H4 clicks were deliberately quick.
- **Rule 3, measurement tool:** cargo xtask measure --rust-row refused the Light and Heavy results (no GPU adapter evidence for a paused renderer); the four engine rows were written by hand from the same result files in the tool's format.
- **Line endings:** docs/MEASUREMENTS.md and docs/FEATURES.md edited with a byte-level script, both stay CRLF (FEATURES keeps no final newline); .planning files are LF.

**Total deviations:** 1 auto-fixed (Rule 3) plus the orchestrator and maintainer notes. **Impact:** the verdicts above are on the fixed build; nothing else changed.

## Issues Encountered

- Five defects (H1, H3, V1/V4, V5, S4) and three unchecked steps (S5, S7, S8); nothing blocked the run.

## Known Stubs

None.

## Threat Flags

Corrected 2026-12-02 (04-90, T-04-152): as first written, this SUMMARY quoted a theme title and settings values beyond the rule and volume keys although this line said it did not; the title is now the theme's folder name and those values are removed (git history keeps the earlier text). Only matched process names (mstsc.exe, vmms.exe) and the adapters the rules watch appear; only target/ was written; the maintainer's data was read-only.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- Round D is closed with five requirements Complete. The defects above and the unchecked steps go to /gsd-debug and /gsd-verify-work; PERF-01, PERF-02, PERF-03 and PERF-08 can be listed after the fixes and a recheck of H1, H3, S4 and S5, S7, S8.
- Round E (libVLC, Media Foundation, Application wallpapers) is the next planned round. The C# app may be started again.

## Addendum (2026-11-30, PERF-08 after the battery saver fix)

After this plan, S4 went through /gsd-debug and was fixed on develop-rust:

- **S4 FAIL (the Battery saver rule never fired, saver=false in every `power sampled` line): fix `7c9018ed`**, session `.planning/debug/resolved/battery-saver-rule-never-fires.md`. Root cause: 04-62 took the saver state only from the `GetSystemPowerStatus` `SystemStatusFlag`, which the Windows 11 Energy Saver does not set. A read-only probe on the maintainer's build 26300 (nine toggles on AC) saw the `EnergySaverState` registry value and the `GUID_ENERGY_SAVER_STATUS` notification follow every toggle within the same second, while `SystemStatusFlag`, `GUID_POWER_SAVING_STATUS` and the WinRT `PowerManager.EnergySaverStatus` stayed off. The rule now counts the saver as on when the flag is 1 or `EnergySaverState` is 1 (the C# rule's source). New tests in power.rs, signals.rs and governor.rs; `cargo xtask ci` passed.

**Maintainer re-check of S4 on the fixed release build** (target/release/sucrose.exe built after the fix, `--no-portal`, scratch data `target/saver-check`, only Battery Saver = Pause armed, Energy Saver in Standard mode; Service log times are UTC):

| Run | Maintainer's answer | Service log |
|---|---|---|
| On AC at 100 % (2026-11-29 21:42Z), one toggle | "Durdu, devam etti" (translation: it paused, then resumed) | `saver=true` 21:42:32Z, `rule active condition=BatterySaver action=Pause` 21:42:37Z (4.9 s); `saver=false` 21:42:44Z, `rule recovered` 21:42:46Z (2.8 s) |
| On battery, `ac=false` at 99 % (2026-11-29 21:55Z), two toggles | "Durdu, devam etti" | `saver=true` 21:55:39Z, `rule active` 21:55:44Z (4.8 s); `saver=false` 21:55:46Z, `rule recovered` 21:55:49Z (2.7 s); `saver=true` 21:55:54Z, `rule active` 21:55:59Z (4.7 s); `saver=false` 21:56:02Z, `rule recovered` 21:56:05Z (2.5 s) |

No ERROR or panicked line in either run's logs (`target/saver-check/Log-ac` and `target/saver-check/Log`); `taskkill.exe` stopped the service after each run and `tasklist.exe` showed no Sucrose process.

**Maintainer decision (2026-11-30, after the debug session):** offered to mark PERF-08 on the AC check alone, the maintainer chose to check on battery as well first: "pil tasarrufun pilde de deneyelim böylelikle daha sağlıklı olur sonuç. ona göre de tamamlandı işaretleriz" (translation: let's also try the battery saver on battery, the result is sounder that way; then we mark it complete accordingly).

**Cells changed by this addendum:**

| Cell | Before | After |
|---|---|---|
| PERF-08: battery level | passed (U3, S3) | unchanged |
| PERF-08: battery saver | U3 passed, **S4 FAILED** (saver=false) | U3 passed; S4 on the fixed build: pass on AC and on battery |

**Complete rule re-applied (case 1):** every cell of PERF-08 (battery level, battery saver) has now passed, so **PERF-08 is listed in `requirements-completed`**. PERF-01, PERF-02 and PERF-03 stay open as recorded above; the re-check plan no longer needs S4.

## Addendum (2026-11-30, V5 after the mpv loop fix)

After this plan, V5 went through /gsd-debug and was fixed on develop-rust:

- **V5 DEFECT (loop switched on again after the end stays black): fix `98d0495f`**, session `.planning/debug/resolved/mpv-loop-reenable-stays-black.md`. Root cause: with `keep-open=no` and `idle=yes` (the legacy options, kept) mpv unloads a file that ends with the loop off, and `Player::set_looping` only wrote `loop-file=inf`, which acts on a loaded file only; the port had dropped the legacy SetLoop branch that reloads the source when `Remaining <= 0`. Turning the loop on now loads the source again from its start when mpv is idle and no Heavy pause released the file. The black screen at the end with the loop off is legacy parity and stays. Three new ignored real-engine tests in `crates/sucrose-engine-mpv/tests/options.rs`; `cargo xtask ci` passed.

**Maintainer re-check of V5 on the fixed release build** (target/release/sucrose.exe rebuilt from the fix on 2026-11-30 02:20 +03:00, Portal with focus, scratch data `target/round-d`, tone-video on mpv; log times are UTC):

| Cycle | Logs |
|---|---|
| 1 (2026-11-29 23:28Z) | Loop Mode change 23:28:51.372Z; Loop Mode change 23:29:07.636Z; `the file had played to its end, it starts again for the loop` 23:29:07.637Z; `playback started on the new source position=0.0` 23:29:09.107Z (1.47 s) |
| 2 (2026-11-29 23:29Z, after several Use clicks) | Loop Mode change 23:29:54.285Z; Loop Mode change 23:29:57.812Z; the reload line 23:29:57.812Z; `playback started on the new source position=0.0` 23:29:59.075Z (1.26 s) |

Asked whether the video started again from its start and kept looping when Loop Mode was turned on again, the maintainer answered "Evet, düzeldi" (translation: yes, it is fixed). No ERROR or panicked line in the Portal, Renderer-0 and Service logs (`target/round-d/Log`; the earlier logs moved to `target/round-d/Log-before-v5-check`); `taskkill.exe` stopped the Portal and the service and `tasklist.exe` showed no Sucrose process.

**Cells changed by this addendum:**

| Cell | Before | After |
|---|---|---|
| PLAY-01 (partial): loop through pauses | V5: loop on and off passed, **loop on again stays black (defect)** | V5 on the fixed build: loop on, off and on again after the end pass |

**No requirement marked:** PLAY-01..05 stay partial and are never listed (Round E); `requirements-completed` is unchanged. The re-check plan no longer needs V5.

### V5 on the web engines (CEF, WebView2)

V5 itself ran on mpv only, so its CEF and WebView2 cells were "not checked". Right after `98d0495f` the maintainer ran a follow-up check of Loop Mode off, end, Loop Mode on on the Video and GIF players (release build with `98d0495f`, Portal with focus, scratch data `target/round-d`, run started 2026-11-29T23:41:43Z; the session copy of its logs is in `target/v5-web-check-logs`; log times are UTC):

| Player | Logs | Seen |
|---|---|---|
| GIF on CEF | engine change 23:43:34.966Z; Loop Mode change 23:43:45.956Z, Loop Mode change 23:43:54.601Z | the GIF kept its last frame at the end and looped again on loop on |
| GIF on WebView2 | engine change 23:43:58.653Z; Loop Mode change 23:44:14.302Z, Loop Mode change 23:44:20.539Z | the same |
| GIF on mpv | engine change 23:44:23.311Z; Loop Mode change 23:44:44.838Z, Loop Mode change with `the file had played to its end, it starts again for the loop` 23:44:51.784Z | black at the end, started again on loop on |
| Video on WebView2 (qSf16gVIs0Alul6c2Y33YxTjx) | engine change 23:45:36.096Z; Loop Mode change 23:45:50.717Z, Loop Mode change 23:46:05.612Z | **stayed on its last frame and never started again (defect)** |
| Video on CEF (qSf16gVIs0Alul6c2Y33YxTjx) | engine change 23:46:37.282Z; Loop Mode change 23:47:33.061Z, Loop Mode change 23:47:49.131Z | **stayed on its last frame and never started again (defect)** |
| Video on mpv (qSf16gVIs0Alul6c2Y33YxTjx) | engine change 23:48:13.661Z; Loop Mode change 23:48:32.396Z, Loop Mode change with the reload line 23:48:43.319Z | black at the end, started again on loop on |

A cycle on the built-in GIF renderer (`XavierLive`, 23:45:04Z and 23:45:11Z) is in the logs too. The maintainer named only the web Video defect: "video için webview ve cef loop kapatılıp açıldıktan sonra tekrar başlamadı" (translation: for video, on WebView2 and CEF, after the loop was turned off and on again it did not start again). No ERROR or panicked line in that run's Service, Renderer and CEF logs.

- **V5 web DEFECT (loop on after the end stays on the last frame on CEF and WebView2): fix `dc133c6a`**, session `.planning/debug/resolved/web-video-loop-on-after-end.md`. Root cause: `SucroseLoopMode` in the generated `VideoContent.html` (04-33) set `video.loop = true` and only then read `video.ended`, and HTML reads `ended` as false while the loop attribute is set, so the page never played the ended clip; the legacy SetLoop compared `currentTime` with `duration` and called `play()`. `ended` is now read before the loop changes and an ended clip plays again (Chromium's `play()` starts it from its start); while the engine's Light pause holds the page its resume plays it. Two new ignored real-engine tests in `apps/sucrose/tests/portal.rs` (CEF, WebView2; the pages read through the developer port) fail on the old page and pass on the fixed one; `cargo xtask ci` passed.

**Maintainer re-check of V5 on the web engines on the fixed release build** (target/release/sucrose.exe rebuilt on 2026-11-30 03:14:59 +03:00 after the last source edit, Portal with focus started at 00:17:32Z, scratch data `target/round-d`, qSf16gVIs0Alul6c2Y33YxTjx; the earlier logs moved to `target/round-d/Log-v5-web-check`; log times are UTC):

| Engine and cycle | Logs |
|---|---|
| CEF, 1 | engine change 00:18:13.753Z, `playing (qSf16gVIs0Alul6c2Y33YxTjx)` 00:18:20.143Z; Loop Mode change 00:18:32.140Z; Loop Mode change 00:18:53.091Z |
| CEF, 2 | Loop Mode change 00:19:05.565Z; Loop Mode change 00:19:16.407Z |
| WebView2, 1 | engine change 00:19:21.578Z, `playing (qSf16gVIs0Alul6c2Y33YxTjx)` 00:19:34.087Z; Loop Mode change 00:19:50.740Z; Loop Mode change 00:20:07.633Z |

Each loop change is also logged as `loop changed` in the Renderer-0 log at the same time; the page itself writes no log, so the restart is the maintainer's observation. Asked whether on both engines the video started again from its start within about a second of Loop Mode on and kept looping, the maintainer answered "İkisinde de düzeldi" (translation: fixed on both). No ERROR or panicked line in the CefRenderer-0, Portal, Renderer-0 and Service logs (`target/round-d/Log`); `taskkill.exe` stopped the Portal and the service and `tasklist.exe` showed no Sucrose process.

**Cells changed by this extension:**

| Cell | Before | After |
|---|---|---|
| PLAY-01 (partial): loop through pauses, CEF | not checked (shuffle is YouTube only) | follow-up on the build with 98d0495f: GIF loop on, off and on again pass, Video loop on again after the end stays on the last frame (defect); on the fixed build `dc133c6a`: Video loop on, off and on again after the end pass |
| PLAY-01 (partial): loop through pauses, WebView2 | not checked | the same |

**No requirement marked:** PLAY-01..05 stay partial and are never listed (Round E); `requirements-completed` is unchanged. The re-check plan no longer needs V5 on mpv, CEF or WebView2.

## Addendum (2026-11-30, PERF-01 after the Heavy resume fixes)

After this plan, H1 and H3 went through /gsd-debug and were fixed on develop-rust:

- **H1 FAIL (mpv: a black gap after a Heavy resume): fix `db946390`**, session `.planning/debug/resolved/mpv-heavy-resume-black-gap.md`. Root cause: the Heavy step let go of the held frame a fixed 1 s after the resume, while mpv's resume is a reload (an exact seek from the previous keyframe) whose first frame came 2-4 s later for the 4K60 AV1 clip; the released surface showed its black background until then. The held frame now stays at least 1 s and then, for an engine with a clock (mpv), until the engine's first frame, at most 30 s. New desktop test `a_heavy_resume_on_mpv_keeps_the_held_frame_until_the_first_frame` in `apps/sucrose/tests/portal.rs`.
- **H3 FAIL (CEF: the page stays black after a Heavy resume): fixes `518d0a9d` and `7ccd28b5`**, session `.planning/debug/resolved/cef-heavy-resume-stays-black.md`. Root cause, part 1: the DevTools freeze (`Page.setWebLifecycleState` `frozen`) also hides the page in Chromium, and `active` only unfreezes it; showing the outer CEF browser window did not make Chromium show the page again, because Chromium follows its own widget window (`Chrome_WidgetWin_1`). The Heavy step now hides and shows that widget with the browser window. Part 2: on the first re-check the picture came back with a short black blink, because the held frame lay under CEF's opaque browser window, which is shown before Chromium's first frame after the freeze. On CEF only, the held frame is now shown in a layered child window above CEF's windows (no input, never activated) from the hold until the release: at least 1 s, then until the page answers a fixed DevTools promise that settles in its second animation frame, at most 30 s (D-044 amendment, approved by the maintainer on 2026-11-30). mpv, the built-in GIF renderer and WebView2 keep the frame below their windows. `a_heavy_pause_suspends_a_web_theme_on_cef` and `_on_webview2` now pause a second time after the resume and need a captured picture on every slot; on CEF the test also checks that the held frame is above the window before the freeze and the order of the release. `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` passed on the committed tree (2346 passed, 0 failed, 65 ignored).

**Maintainer re-checks on the fixed release builds** (`--no-portal`, scratch data `target/round-d`, Pause Rule Heavy with the Focus rule set to Pause, DISPLAY1; log times are UTC):

| Step | Build | Maintainer's answer | Renderer log |
|---|---|---|---|
| H1, mpv (qSf16gVIs0Alul6c2Y33YxTjx, 2026-11-30 02:30:26Z-02:32:24Z) | release build of the fix committed as `db946390` | "h1 ok" | three cycles: `heavy resume` at 02:30:53.500Z, 02:31:12.512Z and 02:32:03.509Z; mpv's first frame 2.2-3.1 s later; `held frame released` after_ms 2252, 3123 and 2870, 16-47 ms after the first frame (`target/round-d/Log-h1-check`) |
| H3 part 1, CEF (Voxel Heat, 03:31:37Z-03:33:36Z) | release build of 03:23Z, the fix committed as `518d0a9d` | "Geri geliyor, kısa siyah" (translation: it comes back, a short black) | five cycles: `heavy resume engine="Cef" frozen=true`, `held frame released` after_ms 990-1015, every later pause `heavy pause engine="Cef" frame=1.0`, no `no frame captured` (`target/round-d/Log-h3-check-1`) |
| H3 part 2, CEF (Voxel Heat, 04:33:15Z-04:34:24Z) | release build of 04:28:14Z, the source committed as `7ccd28b5` (only the test file portal.rs changed after the build) | Q1 "Hiç siyah yok" (translation: no black at all); Q2, the still second after each return: "Kabul" (accepted); Q3, the D-044 amendment: "Onaylıyorum" (I approve) | two full cycles and a third pause: `held frame above the engine`, `heavy pause engine="Cef" frame=1.0`, `frozen=true`; `heavy resume`, `the page produces frames again after the resume` 0.051 s and 0.016 s later, `held frame released` after_ms 997 and 1007 (`target/round-d/Log`) |

No ERROR, WARN or panicked line in the Renderer and Service logs of these runs. The first H3 start (03:30Z) showed the mpv theme that the scratch settings assign to DISPLAY1 (`Engine.DisplayAssignments`); it was stopped before any step and its logs are in `target/round-d/Log-h3-wrong-theme-start`. The logs that were in `target/round-d/Log` before H3 (the V5 web re-check) moved to `target/round-d/Log-before-h3-check`. After each run `taskkill.exe` stopped the service, `tasklist.exe` showed no Sucrose process and `Sucrose.json` was restored byte for byte.

`7ccd28b5` changed `apps/sucrose/src/render/heavy.rs` after the H1 eye check. For an engine that does not ask for the held frame above its windows the release rule is unchanged, and the H1 desktop test passed again on that code (mpv's first frame 3.500 s and 3.372 s, released 3.521 s and 3.396 s, gap 0); H1 was not checked by eye again on that build.

**Maintainer decision (2026-11-30):** after an explanation of PERF-01 and its cells, the maintainer chose to mark it: "tamam yap o halde" (translation: okay, do it then).

**Cells changed by this addendum:**

| Cell | Before | After |
|---|---|---|
| PERF-01: Heavy pause, mpv | U3 passed, M passed, **H1 FAILED** (black gap after the resume) | U3 and M passed; H1 on the fixed build: pass |
| PERF-01: Heavy pause, CEF | U3 passed, M recorded (private above Light), **H3 FAILED** (black page after the resume) | U3 passed, M recorded (private above Light, still flagged for /gsd-verify-work); H3 on the fixed builds: pass |
| PLAY-05 (partial): engine-level pause | H1 failed (black gap), H2 ok, H3 failed, H4 ok | H1 and H3 pass on the fixed builds, H2 and H4 ok; stays partial (Round E) |

**Complete rule re-applied (case 1):** every cell of PERF-01 (Close, Pause or Resume per condition; 5 polls to trigger and 3 to recover; Light pause; Heavy pause on mpv, the built-in GIF renderer, CEF and WebView2) has now passed, so **PERF-01 is listed in `requirements-completed`**. The CEF memory finding (Heavy private bytes above Light) was recorded, not failed, in this plan and stays for /gsd-verify-work. PERF-02 and PERF-03 stay open as recorded above; the re-check plan no longer needs H1 or H3.

## Self-Check: PASSED

- docs/MEASUREMENTS.md and docs/FEATURES.md present with the rows, the paragraph and the statuses; target/measure/round-d-*.json (15 files) and target/round-d-logs (Service, Renderer, Portal and CefRenderer logs, none empty) present.
- Commit 45b8ed2a is an ancestor of HEAD (measured: 1 commit since plan_head_before 2be13437); no Rust Sucrose process runs (tasklist.exe shows none).
- Addendum (2026-11-30) checked: the debug session is in `.planning/debug/resolved/` with `status: resolved`; `7c9018ed` is an ancestor of HEAD; both runs' logs exist in `target/saver-check/Log-ac` and `target/saver-check/Log`; `tasklist.exe` shows no Rust Sucrose process; the addendum is docs-only.
- Addendum (2026-11-30, V5) checked: the debug session is in `.planning/debug/resolved/` with `status: resolved`; `98d0495f` is an ancestor of HEAD; the run's logs exist in `target/round-d/Log`; `tasklist.exe` shows no Rust Sucrose process; the addendum is docs-only.
- Addendum (2026-11-30, V5 on the web engines) checked: the debug session is in `.planning/debug/resolved/` with `status: resolved`; `dc133c6a` is an ancestor of HEAD; the follow-up run's logs exist in `target/v5-web-check-logs` and the re-check's in `target/round-d/Log`; `tasklist.exe` shows no Rust Sucrose process; the extension is docs-only.
- Addendum (2026-11-30, PERF-01) checked: both debug sessions are in `.planning/debug/resolved/` with `status: resolved`; `db946390`, `518d0a9d` and `7ccd28b5` are ancestors of HEAD; the runs' logs exist in `target/round-d/Log-h1-check`, `target/round-d/Log-h3-check-1` and `target/round-d/Log`; `tasklist.exe` shows no Rust Sucrose process; the addendum is docs-only.
