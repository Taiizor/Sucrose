---
status: resolved
trigger: "V1/V4 (04-71): ilk açılışta ses, kaydırıcı oynatılıp aynı seviyeye dönüldükten sonrakinden kısık geliyor, günlükler target/vol-check-logs içinde — ayrıntılar 04-71-SUMMARY.md'de"
created: 2026-11-30T00:32:48.281Z
updated: 2026-11-30T01:35:15.839Z
---

## Current Focus
<!-- OVERWRITE on each update - always reflects NOW -->

hypothesis: CONFIRMED and fixed in 3c2c9a5f (see Resolution); confirmed fixed on objective measurement, at the maintainer's word (no by-ear confirmation exists)
test: none (session closed); the orchestrator's release-build measurement of 2026-11-30 is the final evidence (Evidence, 2026-11-30T01:35:15.839Z)
expecting: nothing pending
next_action: none, session resolved and archived to .planning/debug/resolved/first-start-volume-quieter.md; one OPEN follow-up stays in side_findings (mpv load_source on an in-place Use bypasses the PropertyApplier)
bug_class: Bohrbug (deterministic given the persisted state)
reasoning_checkpoint:
  hypothesis: "A first start plays below the saved Engine Volume because the session of the renderer's executable starts at a level Windows persisted from an earlier killed web renderer, and Sucrose never set a session to full volume when full volume was wanted (web at 100, every mpv renderer)"
  confirming_evidence:
    - "probe C: mpv master session level 0.600 at first start after run A's kill, unchanged through the round trip; probe run 1 with 1.0 persisted: 1.000 and identical peaks"
    - "probe B2: CEF at 100 first start 0.600, 1.000 only after 100 -&gt; 30 -&gt; 100 (audio level restored), the V4 report"
    - "registry PropertyStore entry per exe path: 1.0 -&gt; 0.60 after the kill in run A -&gt; 1.0 after B2's restore"
  falsification_test: "with the fix, a first start after a kill that left 0.60 shows a session level below the wanted level a few seconds after the master election (C2, B3 and the release check showed 1.000)"
  fix_rationale: "full volume becomes a level the controller applies, so every start overrides whatever Windows persisted; mpv renderers keep their own session at 1.0 while master; the persisted state cannot be cleaned at a kill, so the start must not depend on it"
  blind_spots: "the run60 report (mpv 60 louder after 100 -&gt; 60) was not reproduced by any measurement: mpv output and session level were identical before and after the round trip in every run, so that part may be perception of a near-threshold tone (-42 dBFS at 60 with the cubic softvol curve); WebView2 sessions (msedgewebview2.exe, shared with other apps) follow the same rule and pass their ignored tests but were not probed; a second session created later in a full-volume renderer is only caught by the backoff tries"
  candidate_causes:
    - "environment: Windows per-executable persisted session level (PropertyStore), shared by every sucrose.exe"
    - "code: audio_state left sessions alone at full volume and mpv renderers had no session handling"
    - "process: KILL_ON_JOB_CLOSE / taskkill /F skip AudioController::stop, leaving a level below 1.0 persisted"
    - "data/perception (eliminated as the measured cause): tone fixture loudness and mpv's cubic softvol"
  and_gate: "yes: a stale persisted level AND a start that does not set the level it wants; the fix removes the second"
tdd_checkpoint: null

## Symptoms
<!-- Written during gathering, then immutable -->

expected: when a wallpaper starts (first Use after the service starts), it plays at the saved Engine Volume (Engine.WallpaperVolume, Settings > General > Sound > Engine Volume) and sounds exactly as loud as after the slider is moved away and brought back to the same value (PLAY-02, global volume; legacy C# behavior: the wallpaper volume is the Engine Volume from the first frame)
actual: on the first start the sound is clearly quieter than after moving the slider to 100 and back to the same value. At a saved 60 the first start is quieter than 60 after 100 -> 60; at a saved 30 nothing was audible at first start (audible only after the slider went to 100); with a saved 100 the first start is also low and becomes right only after lowering the slider and setting it back to 100. Seen on mpv (04-71 V1, tone-video fixture) and on CEF (04-71 V4, tone fixture), so it looks engine-independent. Maintainer's words (verbatim): V4 "v4 ok ama v1deki gibi ilk açılışta engine volume 100 olsa bile sesi kısıp tekrar 100 yapmadan ses seviyesi az geliyor niyeyse. düzelmesi için kısıp tekrar 100e getirmek gerekiyor"; post-resolution check of engine-volume-ignored-on-empty-start: "ilk açılıştaki yani 60 seviyesindeki ses 100e çekip tekrar 60 yapıncaki sesden daha az geliyor"
errors: none. The Renderer-0 log shows "volume changed volume=60" (or 30) at the master election right after "playback started", then the slider's values (100, then 60 or 30); no ERROR line; nothing in the logs distinguishes the first-start level from the later one
reproduction: scratch data folder (SUCROSE_DATA_DIR) with no theme selected, no display assignment, Engine.WallpaperVolume 60 (or 30), every performance and sound rule Resume/off, release build; start the Portal with focus (it starts the service), Use the tone-video fixture (mpv) and listen; move Engine Volume to 100, then back to 60: louder than before. Same with the tone fixture on CEF (Web Engine = CEF). The earlier repro data folder was target/vol-check (release build 9fffcc24)
started: seen in the 04-71 maintainer run on 2026-11-29 (HEAD 2be13437, V1 and V4) and again in the post-resolution check of debug session engine-volume-ignored-on-empty-start (build 9fffcc24, target/vol-check). Not known to have ever worked; the 04-71 SUMMARY's hypothesis ("at 100 nothing is applied to the session, so a lower level Windows remembers for the executable stays") is unconfirmed and does not explain the 60 and 30 cases, where a value below 100 is applied at start

## Eliminated
<!-- APPEND only - prevents re-investigating -->

- hypothesis: the renderer gets a different volume number at the first start than after the slider round trip (service or renderer plumbing)
  evidence: logs show the same SetVolume values; the mpv applier writes volume=60 at start, at the election and after 100 -&gt; 60; probe run 1 measured identical mpv output peaks (0.00763) at first start and after the round trip
  timestamp: 2026-11-30T00:53:30.686Z

- hypothesis: mpv applies its software volume differently at the ao creation (aid=auto at the master election) than on a later volume change
  evidence: mpv v0.42.0 player/audio.c audio_get_gain is the same cubic gain at init and on change; ao_wasapi touches the session volume only through ao-volume; probe run 1 peaks equal before and after
  timestamp: 2026-11-30T00:53:30.686Z

## Evidence
<!-- APPEND only - facts discovered -->

- timestamp: 2026-11-30T00:32:48.281Z
  checked: target/vol-check-logs (first try at saved 30, 20:35Z) and target/vol-check-logs/run60 (saved 60, 20:38Z), Service, Renderer-0 and Portal logs (copied by the orchestrator from the post-resolution check of engine-volume-ignored-on-empty-start)
  found: Service "settings loaded ... volume=30" (run60: volume=60), "no wallpaper, the service waits in the tray", "module off name=\"sound\"" and "module off name=\"performance\""; after the Use: renderer "playback started hwdec=no", "role role=Master", "volume changed volume=30" (run60: 60) within ~50 ms; later "setting changed setting=WallpaperVolume(100)" -> renderer "volume changed volume=100", then WallpaperVolume(30|60) -> "volume changed volume=30|60". No "audio level applied" line in these runs (the sound module is off). Engine mpv, libmpv 2.6, "mpv properties applied controls=13 written=16 failed=0 refused=0", tone-video has its own SucroseProperties ("properties opened folder=tone-video bytes=2524")
  implication: the same volume value reaches the renderer at first start and after the slider round trip, so the difference must be in how or when the renderer/engine applies it (or in another gain stage applied only at start or only on a change), not in the value the service sends. Starting points: 04-71-SUMMARY.md (.planning/phases/04-m3-engines-and-the-wallpaper-api/, V1/V4 rows and defect 3), .planning/debug/resolved/engine-volume-ignored-on-empty-start.md (post-resolution check), KB entries sound-rule-silence-lost-on-use and engine-volume-ignored-on-empty-start

- timestamp: 2026-11-30T00:39:14.982Z
  checked: code path of the volume at start vs after a change (apps/sucrose/src/render.rs run/apply_role/SetVolume, render/audio.rs AudioController, crates/sucrose-engine-mpv engine.rs, properties.rs PropertyApplier, config.rs generated_options, player.rs)
  found: mpv renderer has no AudioController (is_web only); at start mpv gets option volume=60, then apply_set of the built-in set (13 controls, volume slider 100, 16 writes, so volume=effective_level(60,100)=60 twice), then at the election apply_role -&gt; set_audio(true) (aid=auto) and set_volume(60) -&gt; applier.set_global -&gt; volume=60; the round trip writes volume=100 then volume=60 the same way. Nothing in Sucrose writes ao-volume or a session level for mpv. For CEF the AudioController applies session level global/100 (0.60) every 2 s, and at 100 sets nothing (session None); the worker only restores 1.0 when it had set a level before (changed=true)
  implication: the number mpv gets is identical at first start and after the round trip; for mpv the difference is not in Sucrose's volume value. For CEF at 100, a session level below 1.0 left from before would stay until a lower level and then 100 make the worker restore 1.0 (matches V4 at 100), but CEF at 60 and mpv at 60 need another explanation or the session level itself must be read

- timestamp: 2026-11-30T00:45:06.959Z
  checked: objective probe run 1 (temporary ignored test zz_probe_first_start_volume in apps/sucrose/tests/portal.rs + target/probe/audio-probe; debug build of HEAD 5a47717f; scratch target/tmp/portal/probe-volume-mpv; mpv, tone-video, WallpaperVolume 60, nothing selected, Use, 3 s settle per step)
  found: the master renderer's session (sucrose.exe, id sucrose.exe%b{GUID_NULL}) had level 1.000, channels [1.0, 1.0], peak 0.00763 at first start, 0.03535 at 100, 0.00763 again after 100 -&gt; 60 (twice each). 0.00763/0.03535 = 0.216 = 0.6^3 (mpv softvol is cubic, player/audio.c audio_get_gain); the tone is 0.05 mono, 0.035 after the stereo upmix
  implication: with the session at 1.0, mpv's first start and the round trip are identical to the sample; nothing in Sucrose or mpv makes the first application of 60 quieter. mpv touches the session volume only through ao-volume (ao_wasapi.c thread_control_shared), never at init or on a volume change (checked in mpv v0.42.0 source)

- timestamp: 2026-11-30T00:45:06.959Z
  checked: Windows per-application audio store, read only (reg query HKCU\Software\Microsoft\Internet Explorer\LowRegistry\Audio\PolicyConfig\PropertyStore, /f sucrose)
  found: one entry per executable path: target\release\sucrose.exe, target\debug\sucrose.exe, target\gpu-exp\bin-manifest\sucrose.exe, test executables of sucrose-platform, the legacy Sucrose.Live.MpvPlayer/VlcPlayer; each keyed "&lt;endpoint&gt;|&lt;exe path&gt;%b{session GUID}"; for release and debug now: {219ED5A0-...}\3 = VT_R4 1.0 (session level), \4 = [1.0, 1.0] (channels), \5 = VT_BOOL false (mute)
  implication: Windows keeps one persisted session level per executable path (GUID_NULL sessions), so every sucrose.exe process (the mpv renderer itself and the CEF subprocesses, which are sucrose.exe --type=...) starts its session at the level last left for that path. Today it is 1.0 for both builds, which is why probe run 1 showed no defect; the V4 restore (19:23:42Z) would have set it to 1.0 in the 04-71 run

- timestamp: 2026-11-30T00:45:06.959Z
  checked: 04-71 logs (target/round-d-logs) for V1..V5 and crates/sucrose-platform/src/os_windows/job.rs
  found: V1 mpv first start at 100 19:18:43Z; V4 CEF first start at 100 19:23:22Z with page muted=false and no level line, then 30 -&gt; "audio level applied level=0.30", 100 -&gt; "audio level restored sessions=1" (19:23:42Z). Renderers and CEF subprocesses are in a job with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: a service that is killed (test drop, taskkill /F, crash) ends them without AudioController::stop, so a level the controller set stays persisted for the executable
  implication: matches V4: CEF at 100 sets nothing (session None, changed=false), so a persisted level below 1.0 stays until a lower value and then 100 make the worker restore 1.0. To be proven: a hard kill while CEF holds a level leaves it for the next start of the same exe, on CEF and on mpv

- timestamp: 2026-11-30T00:53:30.685Z
  checked: probe run A (CEF, tone, WallpaperVolume 60, first start, 100, 60, then the test's hard kill of the service) and the registry value after it
  found: session level 0.600 at first start and 0.600 after 100 -&gt; 60 (1.000 at 100), "audio level applied level=0.60" at 00:45:12.996Z, 0.6 s after the master election. The session meter reads 0.02000 at every level (the page's own gain): the session peak meter is taken before the session volume. After the kill the debug exe's persisted level is 0x3F19999A = 0.60
  implication: on CEF at 60 the first start equals the round trip (the controller sets 0.60 both times), and a killed tree (KILL_ON_JOB_CLOSE, no AudioController::stop) leaves its level persisted for the executable

- timestamp: 2026-11-30T00:53:30.685Z
  checked: probe run C (mpv, tone-video, WallpaperVolume 60) right after run A, same debug exe
  found: the mpv master's own session (sucrose.exe) started at level 0.600 and stayed 0.600 at 100 and after 100 -&gt; 60 (peaks 0.00763 / 0.03535 / 0.00763, as in run 1); persisted level still 0.60 after the run
  implication: CONFIRMED: an mpv renderer inherits the level a killed CEF renderer left for sucrose.exe and plays at 0.6 of its Engine Volume for the whole run; nothing in the mpv path (or the slider) ever sets it back

- timestamp: 2026-11-30T00:53:30.685Z
  checked: probe run B2 (CEF, tone, WallpaperVolume 100, first start, 30, back to 100) with the 0.60 still persisted (run B before it did not change the value: PROBE_MID was lost because the REPL file write turned portal.rs to LF and the CRLF anchors missed; rerun after fixing the probe test)
  found: session level 0.600 at first start (no "audio level applied" line, page muted=false), 0.300 at 30 ("audio level applied level=0.30"), 1.000 after back to 100 ("audio level restored sessions=1"); persisted level back to 1.0 after the run
  implication: CONFIRMED V4 exactly: at a first start with Engine Volume 100 the controller sets nothing (session None, changed=false), so the stale level plays until a lower value and then 100 make the worker restore 1.0. The probe cleaned the debug exe back to 1.0

- timestamp: 2026-11-30T01:11:38.932Z
  checked: fix applied (AudioController: full volume is a session level; quick first retries 0.25 s doubling, up to 2 s below full and 64 s at full; AudioController::for_player for mpv renderers, which keeps the own session at 1.0 while master); unit tests in apps/sucrose/src/render/audio.rs
  found: the updated and new tests failed on the old code (7 failed of 20: full volume tests, generated page, follower, no-session retries) and pass with the fix (23 passed)
  implication: the regression tests pin the new rule; red on revert, green on reapply

- timestamp: 2026-11-30T01:11:38.932Z
  checked: probe sequence on the fixed debug build: A2 (CEF 60, kill: 0.60 persisted), C2 (mpv 60), A3 (CEF 60, kill: 0.60 again), B3 (CEF 100, 30, 100)
  found: C2 mpv first start session level 1.000 (was 0.600 in C), "audio level applied sessions=1 level=1.00" 0.27 s after the master election (00:59:41.830 -&gt; 00:59:42.100), peaks 0.00763 / 0.03535 / 0.00763 as before; B3 CEF at 100 first start 1.000 (was 0.600 in B2), applied 0.02 s after the election; 30 -&gt; 0.300, back to 100 -&gt; 1.000; debug exe persisted level back to 1.0
  implication: CONFIRMED fixed on both engines: a stale level no longer plays at a first start; a first fix attempt with the 2 s period applied 1.0 only 2.0 s after the election (C1), which is why the first retries were made short

- timestamp: 2026-11-30T01:11:38.932Z
  checked: release build of the fix (target/release/sucrose.exe, commit 3c2c9a5f tree): target/vol-check-stale (CEF tone at 30, DISPLAY1 assigned, tray hidden) killed with taskkill /F /T, then target/vol-check-auto (mpv tone-video at 60); registry key 6ec44d59_0 (target\release\sucrose.exe)
  found: after the kill the release exe's persisted level was 0x3E99999A = 0.30; the mpv first start then showed session level 1.000, "audio level applied sessions=1 level=1.00" 0.27 s after the election (01:09:50.114 -&gt; 01:09:50.386); persisted level 1.0 after the run
  implication: the release build gives a first start its wanted level whatever Windows kept for the executable

- timestamp: 2026-11-30T01:11:38.932Z
  checked: cargo xtask ci (fmt, clippy -D warnings, tests) on the fix; ignored desktop tests run alone: a_level_left_by_a_killed_web_renderer_does_not_lower_the_next_start (new), the_sucrose_volume_of_a_web_theme_without_properties_reaches_its_audio_sessions_on_cef/_on_webview2, the_global_volume_reaches_a_theme_with_its_own_properties_on_cef/_on_webview2, a_volume_change_reaches_the_running_wallpaper, the_silent_rule_mutes_while_another_application_plays
  found: xtask ci exit 0 (0 failed); 7 of 7 ignored tests passed; the new ignored test failed on the old code at the mpv step ("the renderer logs never held audio level applied sessions=1 level=1.00") and passes with the fix
  implication: no neighbor broke; the desktop regression test reproduces the defect

- timestamp: 2026-11-30T01:35:15.839Z
  checked: the orchestrator's human-verify run on the release build of 3c2c9a5f (rebuilt at HEAD 3c2c9a5f, exit 0); full text, logs and probe samples in target/vol-check-fix/measurements.txt, logs in target/vol-check-fix/Log (mpv) and target/vol-check-cef/Log (CEF); earlier aborted and tone runs in target/vol-check-fix/Log-A-tone and target/vol-check-fix/Log-A2-aborted
  found: before each run a CEF tone renderer at 30 (target/vol-check-stale) was killed with taskkill /F /T, so Windows stored 0.30 for target\release\sucrose.exe (reg value 3 = ...9A99993E...). mpv: scratch Video theme "Volume check: Tic Tic Tac (video)" (a copy of the maintainer's own video with real audio, target/round-d-lib/Library/vol-check-tictac), nothing selected, no display assignment, Engine Volume 60; the maintainer clicked Use and moved the slider 60 -> 100 -> 60: renderer "role role=Master" 01:25:54.293Z, "volume changed volume=60", "audio level applied sessions=1 level=1.00" 01:25:54.566Z; probe session level 1.000 in every sample; session peak about 0.23-0.24 at the first start (01:25:56-01:26:10Z), about 1.10 at 100, about 0.24-0.26 after back to 60 (01:26:28-01:27:13Z). CEF: scratch Web theme "Volume check: Tic Tic Tac (web page)" (target/round-d-lib/Library/vol-check-tictac-web, the same audio as Opus WebM in an audio element with autoplay and loop, no SucroseProperties.json), Engine Volume 100, started with --no-portal: "role role=Master" 01:29:54.609Z, "audio level applied sessions=1 level=1.00" 01:29:54.628Z; probe level 1.000 in all 12 samples over 25 s; the stored level was back at 1.0 after the run. No ERROR or panicked line in either run. Every Sucrose process was stopped with taskkill.exe; tasklist showed none. On the way: the mp4 itself (H.264/AAC) does not play in this CEF build ("PipelineStatus::DEMUXER_ERROR_NO_SUPPORTED_STREAMS"), so a Web theme with an mp4 has no sound on CEF (not a Sucrose defect, see side_findings)
  implication: with a stale 0.30 persisted for the release executable, the mpv first start plays at the same level as after the slider round trip (session 1.000 0.27 s after the master election, first-start peaks equal to the peaks after 100 -> 60) and CEF at Engine Volume 100 has its session at full level from 0.02 s after the election; the fix holds on real media with real audio on both engines. This measurement is the basis of the maintainer's "Evet, kapat"

## Resolution
<!-- OVERWRITE as understanding evolves -->

root_cause: "AND-gate of three: (1) environment: Windows keeps one persisted audio session level per executable path (HKCU ...\\Audio\\PolicyConfig\\PropertyStore), shared by every sucrose.exe process: the mpv renderer plays in its own process and the CEF subprocesses (audio service included) are sucrose.exe --type=...; (2) process: the AudioController sets a level below 1.0 on a web renderer's sessions, and a tree ended with its service (KILL_ON_JOB_CLOSE when the service is killed, taskkill /F, a crash) never runs AudioController::stop, so that level stays persisted; (3) code: nothing gave a session full volume when full volume was wanted: audio_state returned session None at full volume (its comment assumed sessions start at full volume), the worker restored 1.0 only after setting a lower level itself, and an mpv renderer had no session handling. So the next start played at the stale level: CEF at Engine Volume 100 until the slider went lower and back (04-71 V4), mpv for the whole run (V1)."
fix: "apps/sucrose/src/render/audio.rs: audio_state gives the sessions their level at full volume too (Some(1.0)), and a page that applies the volume itself has its sessions at 1.0; the worker sets a level below 1.0 every 2 s once a session has it (as before), sets full volume until a session has it and then stops, and while no session has the level retries 0.25 s after a change and then twice as far apart (up to 2 s below full, up to 64 s at full); new AudioController::for_player (no engine, starts as a follower) and controls_engine(). apps/sucrose/src/render.rs: an mpv renderer gets AudioController::for_player, which receives the role (only the master's session is set); SetVolume and apply_role still drive mpv's own volume. Docs: D-045 amended, FEATURES Global volume row, ARCHITECTURE audio session paragraph. Commit 3c2c9a5f."
verification:
  target_test: { result: pass, tests: "apps/sucrose/src/render/audio.rs render::audio::tests (23 passed; 7 of them red on the old code), apps/sucrose/tests/portal.rs a_level_left_by_a_killed_web_renderer_does_not_lower_the_next_start (ignored; red on the old code at the mpv step, green with the fix)" }
  mutation_check: { result: skipped, reason_if_skipped: "no Stryker for Rust and cargo-mutants is not installed; manual mutant: the old audio_state condition (!page_applies && level < 1.0) is killed by 3 unit tests and the controller tests (the red run), the old render.rs wiring (no player controller) by the ignored desktop test", mutant_killed: true }
  no_op_deletion: { result: pass, deletion_justified_by_rca: true, note: "the diff adds behavior (full volume applied, a player controller); the only removed rule is 'nothing is set at full volume', which the RCA names as cause (3)" }
  adjacent_tests: { result: pass, suites_run: ["cargo xtask ci (fmt, clippy -D warnings, workspace tests, 0 failed)", "7 ignored audio desktop tests on CEF, WebView2 and mpv run alone (7 passed)"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, note: "unit tests 7 red / 23 green; desktop test red / green; probe: C 0.600 -&gt; C2 1.000, B2 0.600 -&gt; B3 1.000; release build after a 0.30 stale level: 1.000" }
  guardrail_verdict: accepted
  human_verification:
    verdict: "confirmed fixed on objective measurement, at the maintainer's word"
    by_ear: "NONE. No by-ear confirmation exists: the maintainer could not tell the levels apart by ear (neither with the tone-video fixture nor with the Tic Tic Tac video) and asked for a measurement instead; the verdict rests on the orchestrator's measurement (Evidence 2026-11-30T01:35:15.839Z) and the maintainer's acceptance of it"
    build: "release build of 3c2c9a5f (rebuilt at HEAD 3c2c9a5f, exit 0)"
    maintainer_answers:
      - question: "D-045 amendment"
        answer_verbatim: 'Kabul'
        translation: "accepted as written"
      - question: "Step A with the tone-video fixture"
        answer_verbatim: 'ses kontrolünü "C:\Users\Taiizor\Desktop\Tic Tic Tac.mp4" videosuyla yapabilir miyiz? ses örnek temada anlaşılmıyor bence'
        translation: "can we do the sound check with the Tic Tic Tac.mp4 video? the sound in the sample theme cannot be made out"
      - question: "Step A with the Tic Tic Tac video"
        answer_verbatim: 'ya yine anlayamıyorum. sen bu ses seviyesini ölçemiyor musun kendin test yapıp? ne gerekiyor ölçebilmen için?'
        translation: "I still cannot tell. Can't you measure this level yourself? What do you need to measure it?"
      - question: "after being shown the measurements"
        answer_verbatim: 'Evet, kapat'
        translation: "yes, close it"
    d045_amendment: "accepted by the maintainer ('Kabul', as written). docs/DECISIONS.md was not changed at the close-out: the D-045 entry reads 'Status: Accepted (2026-11-29)' and 'Amended 2026-11-30 (debug session first-start-volume-quieter): ...' and nothing in it marks the amendment as awaiting the maintainer's confirmation"
files_changed: [apps/sucrose/src/render/audio.rs, apps/sucrose/src/render.rs, apps/sucrose/tests/portal.rs, docs/DECISIONS.md, docs/FEATURES.md, docs/ARCHITECTURE.md]
side_findings:
  - "OPEN follow-up (not fixed, not part of this defect, still to be handled): crates/sucrose-engine-mpv player.rs load_source (in-place Use) writes volume = settings.volume directly through runtime_properties, bypassing PropertyApplier (the set's volume slider and the applier's global are not used); with the built-in set (volume 100) it plays right, but a theme whose set volume is below 100 would play at the global alone after an in-place Use (not checked, outside this defect)"
  - "CEF codecs (not a Sucrose defect, nothing changed): in the human-verify run the maintainer's mp4 (H.264/AAC) did not play on CEF ('PipelineStatus::DEMUXER_ERROR_NO_SUPPORTED_STREAMS'), so a Web theme with an mp4 has no sound on CEF. Already recorded in docs/FEATURES.md, the 'Web (local HTML)' row (line 15): 'H.264 and AAC do not play on CEF (the CEF build has no proprietary codecs, as legacy CefSharp); VP8, VP9 and AV1 do.' No further note needed"
  - "the probe and scratch folders stay under target/: target/probe/audio-probe (read-only session probe), target/vol-check-fix, target/vol-check-stale, target/vol-check-auto, target/vol-check-cef, and the scratch themes target/round-d-lib/Library/vol-check-tictac and vol-check-tictac-web"
