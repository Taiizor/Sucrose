---
status: resolved
trigger: "H1 (04-71): mpv'de Heavy duraklatmadan dönüşte tutulan kare erken bırakılıyor, 1-2 sn siyah ekran görünüyor — ayrıntılar 04-71-SUMMARY.md'de"
created: 2026-11-30T01:46:06.224Z
updated: 2026-11-30T02:35:44.700Z
---

## Current Focus
<!-- OVERWRITE on each update - reflects NOW -->

bug_class: Bohrbug (deterministic once mpv's reload takes longer than 1 s)
hypothesis: CONFIRMED H-A and fixed in db946390 (see Resolution); confirmed by the maintainer's H1 eye check on the release
  build ("h1 ok", three Heavy cycles, held frame released 16-47 ms after mpv's first frame)
test: none (session closed); the H1 eye check of 2026-11-30 02:30:26Z-02:32:24Z is the final evidence (Evidence, 2026-11-30T02:35:44.700Z)
expecting: nothing pending
next_action: none, session resolved and archived to .planning/debug/resolved/mpv-heavy-resume-black-gap.md; one OPEN blind spot
  stays in Resolution.open_blind_spot (a new Heavy pause during the 2-4 s reload); H3 (CEF black after the first Heavy resume)
  is a separate open item, not touched here
reasoning_checkpoint:
  hypothesis: "The black gap on an mpv Heavy resume is caused by Step::on_timer (apps/sucrose/src/render/heavy.rs) letting go
    of the held frame RELEASE_DELAY_MS (1000 ms) after the resume regardless of the engine: mpv's resume is a reload
    (Player::restore, exact seek from the previous keyframe) whose first frame comes 2-4 s later for this clip, and the
    released surface paints its BLACK_BRUSH background until mpv presents"
  confirming_evidence:
    - "red-2: test failed, held frame released at +0.996 s, first frame at +4.043 s (slot 0) / +3.897 s (slot 1)"
    - "red-2 probe: PrintWindow lit fraction of our own surfaces 0.3407 until +1.014 s, 0.0000 from the release to +4.068 s"
    - "H1 logs: heavy resume -> playback started on the new source 2.13-2.92 s, vs the fixed 1 s hold"
    - "red-1 (reload 0.91-0.98 s < 1 s): no gap at all, so the gap appears exactly when the reload outlasts the timer"
  falsification_test: "with the release tied to mpv's first frame, the red-2 scenario must show released >= shown on every
    slot AND no 0-lit probe sample between the resume and the first frame; a black sample with the frame still held would
    falsify (then mpv's own window is black, H-B)"
  fix_rationale: "the held frame is meant to cover the time the engine has no picture; the only correct end of that time is
    the engine's own first frame. mpv already reports it (EngineClock::has_started is false from Player::restore until the
    first PLAYBACK_RESTART of the reload, which mpv sends after vo_wait_frame, i.e. once the frame is visible). The step
    keeps the 1 s minimum for every engine (engines without a clock - GIF, CEF, WebView2 - behave exactly as before) and
    then re-checks every 50 ms until an engine with a clock has started, with a 30 s cap and a warning"
  blind_spots: "PrintWindow (PW_RENDERFULLCONTENT) is our proxy for what DWM shows, the screen itself is not captured
    (desktop safety); only the maintainer's eye check confirms the screen. A new Heavy pause inside the 2-4 s reload now
    takes the Releasing->Held path (no new capture, mpv stopped again) and Player::release reads time-pos, which is None
    before the reload's demuxer opens (position lost -> next resume from 0); rules need several polls so this is unlikely.
    Release build and single monitor (H1 conditions): covered by the maintainer's eye check (h1 ok)."
  candidate_causes:
    - "code: fixed RELEASE_DELAY_MS timer not tied to the engine's first frame (CONFIRMED)"
    - "data: clip with 10 s keyframe interval at 4K60 AV1 makes the exact-seek reload decode 275-576 frames (trigger, inherent to an exact resume, D-044)"
    - "environment: two decoders at once / debug build lengthen the reload (red-2 4.0 s vs H1 2.1-2.9 s): amplifier only"
    - "engine: mpv's new window black before the first frame (H-B, ELIMINATED by red-1 probe)"
  and_gate: "yes - black needs the fixed 1 s timer AND a reload longer than 1 s (red-1 with a 0.9 s reload shows none). The
    reload length is the clip's property and the exact resume position is required (D-044, the 0.2 s check of
    a_heavy_pause_keeps_the_picture_and_releases_mpv), so the fix removes the code cause and covers any reload length"
tdd_checkpoint:
  test_file: "apps/sucrose/tests/portal.rs"
  test_name: "a_heavy_resume_on_mpv_keeps_the_held_frame_until_the_first_frame"
  status: "green"
  failure_output: "slot 0: the held frame went 0.996 s after the resume, mpv's first frame only came at 4.043 s, so the desktop was black for 3.046 s"

## Symptoms
<!-- Written during gathering, then immutable -->

expected: when a Heavy pause lifts (the maintainer switches back to the desktop), the held frame stays on screen until mpv shows its first frame after the reload; no black is visible
actual: no black while paused; when the pause lifts a visible black appears, then (2-3 s later) the video plays again. 04-71 log reading: the held frame is let go about 1 s after the heavy resume while mpv's reload takes 2-3 s, hence the black gap
errors: none (0 panicked, no ERROR line for this step). Renderer log target/round-d-logs/Renderer-0.2026-11-29.log, three cycles 19:07-19:11Z: "sucrose_engine_mpv::engine: heavy pause position=16.9", "sucrose::render::heavy: heavy pause engine=\"Mpv\" frame=0.3606312572956085", then "sucrose_engine_mpv::engine: heavy resume position=16.9 loop_file=\"inf\"" followed by "sucrose::render: pause changed paused=false level=Heavy" (likewise 19.6 / 0.354 and 4.583333 / 0.343)
timeline: first seen in the 04-71 Round D maintainer checkpoint (2026-11-29, release 2be13437, step H1). Heavy pause arrived in 04-65/04-66; mpv's Heavy resume had not been checked by eye before. H2 (built-in GIF) and H4 (WebView2) showed no black on resume
reproduction: mpv video wallpaper (Video MpvPlayerLive, the maintainer's video), Pause Rule Heavy (PausePerformanceType Heavy) with the Focus rule set to Pause; focus a window so the pause triggers, then switch back to the desktop so it lifts. The maintainer's verbatim H1 reply (04-71-SUMMARY.md): "h1 pause rule heavy iken paused olduğunda siyah ekran falan görmedim ama masaüstüne geçip paused ortadan kalktığında siyahlık gözle görünüyor, ardından da (2-3 saniye sonra) video tekrar oynamaya başlıyor"

## Eliminated
<!-- APPEND only - prevents re-investigating -->

- hypothesis: H-B, mpv's new video output window is black before its first frame and covers the held frame
  evidence: red-1 probe: the mpv child window existed from +0.23 s to the first frame (+0.91/0.98 s) while the frame was
    held, and the surface's PrintWindow lit fraction stayed at the held value (0.3583) the whole time; the black in
    red-2 starts at the release (+0.996 s), 0.7 s before mpv's window even exists. Re-checked on the green run over the
    whole 2-4 s reload.
  timestamp: 2026-11-30T01:59:47.765Z

## Evidence
<!-- APPEND only - facts discovered -->

- timestamp: 2026-11-30T01:52:56.842Z
  checked: knowledge base (.planning/debug/knowledge-base.md) for heavy/held/black/resume
  found: no entry about a Heavy resume; mpv-loop-reenable-stays-black (98d0495f) added Player.released, which only
    keeps set_looping from reloading a file a Heavy pause released
  implication: no known pattern; keep the three options.rs ignored tests passing

- timestamp: 2026-11-30T01:52:56.842Z
  checked: target/round-d-logs/Renderer-0.2026-11-29.log, H1 cycles
  found: heavy resume 19:09:47.198 -> playback started on the new source 19:09:49.519 (2.32 s, position 16.9);
    19:10:52.199 -> 19:10:55.122 (2.92 s, 19.6); 19:11:18.199 -> 19:11:20.333 (2.13 s, 4.58). The cold start of the
    renderer took 1.40 s (18:57:07.280 -> 18:57:08.685, hwdec=d3d11va). No line marks the release of the held frame.
  implication: mpv's reload after a Heavy resume takes 2.1-2.9 s for this clip, longer than the 1 s hold

- timestamp: 2026-11-30T01:52:56.842Z
  checked: apps/sucrose/src/render/heavy.rs Step::on_wake / on_timer
  found: on Request::Resumed in Held/Releasing the step arms RELEASE_TIMER with RELEASE_DELAY_MS = 1000 and calls
    surface.release_frame() when it fires; nothing waits for the engine's first frame after the resume. Heavy has a
    first_frame flag but it is set once (first start) and never reset for a resume.
  implication: the hold length is a guess ("the engine has restored its own picture by then"), wrong for mpv's reload

- timestamp: 2026-11-30T01:52:56.842Z
  checked: ffprobe of the H1 clip (target/round-d-lib/Library/qSf16gVIs0Alul6c2Y33YxTjx/s_4gtIrayuON-white-silk-samurai-live-wallpaper.mp4)
  found: AV1 Main 10-bit, 3840x2160, 60 fps, 20.08 s, keyframes at 0, 10.02 and 20.03 s only
  implication: Player::restore loads with start=<pos>,hr-seek=yes, so mpv decodes from the previous keyframe up to the
    position (414 frames for 16.9, 576 for 19.6, 275 for 4.58): matches 2.3/2.9/2.1 s. The reload length is data-dependent

- timestamp: 2026-11-30T01:52:56.842Z
  checked: crates/sucrose-engine-mpv/src/engine.rs set_paused(false) and player.rs release/restore/event_loop
  found: Heavy step = Player::release (command stop: file, decoder and video output go); resume = Player::restore
    (loadfile replace with start=pos,hr-seek=yes; counts as a new source: has_started false until the first
    PLAYBACK_RESTART after FILE_LOADED, then Started event + "playback started on the new source"), then pause=no
  implication: the mpv engine already knows the instant of its first frame after a resume (has_started / Started), the
    Heavy step just never asks

- timestamp: 2026-11-30T01:52:56.842Z
  checked: crates/sucrose-platform/src/os_windows/surface.rs held frame painting
  found: the surface class has a BLACK_BRUSH background and WS_CLIPCHILDREN; the held frame is painted by the surface
    itself on WM_ERASEBKGND/WM_PAINT; mpv's video window is a child of the surface
  implication: once released the surface is black; a visible mpv child window would cover the held frame (H-B)

- timestamp: 2026-11-30T01:59:47.765Z
  checked: E1 run red-1 (debug build, two slots DISPLAY1 + DISPLAY9, maintainer's clip via SUCROSE_TEST_VIDEO, pause at
    2.2 s of the clip; instrumentation "held frame released" added in heavy.rs RELEASE_TIMER branch; probe
    target/heavy-gap-probe/probe.ps1 sampling our own SucroseDesktopSurface HWNDs: child windows + PrintWindow lit fraction)
  found: reload took 0.98 s / 0.91 s; held frame released at 1.000 s, after the first frame: test passed. Probe: an
    mpv child window (class "mpv", visible, 1920x1080) appeared 0.23 s after the resume, and the surface's lit fraction
    stayed exactly at the held value (0.3583 / 0.3579) from then until the first frame
  implication: a reload shorter than 1 s shows no gap; mpv's new video window does NOT paint black over the held frame
    before its first frame (evidence against H-B)

- timestamp: 2026-11-30T01:59:47.765Z
  checked: E1 run red-2 (same, Memory rule turned to Pause after 3 s of playback, so the pause lands at 8.15 s, deep in
    the 0-10 s group of pictures). Logs target/heavy-gap-probe/red-2-logs, probe target/heavy-gap-probe/red-2.csv
  found: test FAILED as predicted: "slot 0: the held frame went 0.996 s after the resume, mpv's first frame only came at
    4.043 s, so the desktop was black for 3.046 s" (slot 1: first frame 3.897 s). Probe: lit fraction 0.3407 (held)
    until +1.014 s, then 0.0000 on both surfaces from the release (+0.996 s) until the first frame (+4.068 s: 0.3412).
    mpv's child window only appeared at +1.69 s, after the release
  implication: H-A CONFIRMED as the cause of the visible black: the black interval is exactly [release at 1 s, mpv's
    first frame]. The reload length (clip data: long GOP + exact seek; environment: two decoders) decides how long

- timestamp: 2026-11-30T02:12:10.507Z
  checked: fix applied (heavy.rs: after the 1 s RELEASE_DELAY_MS the step checks shows_picture(engine) =
    engine.clock().is_none_or(has_started) and re-arms RELEASE_TIMER every 50 ms until it is true, 30 s cap with a warning);
    green-1 with the probe (target/heavy-gap-probe/green-1.csv, green-1-logs)
  found: test passed: slot 0 first frame 6.220 s, released 6.260 s; slot 1 5.681 s / 5.711 s. Probe: 0 of 83 samples
    below 0.01 lit between the resume and the end of the run; the held fraction (0.3407/0.3394) stayed through mpv's child
    window existing from +3.34 s to the first frame, then changed with the playing video
  implication: no black over the whole reload; H-B stays eliminated over a 2.4-2.9 s pre-first-frame mpv window

- timestamp: 2026-11-30T02:12:10.507Z
  checked: revert-and-reconfirm and reload-time comparison without the probe: red-3..red-6 (fix reverted, instrumentation
    kept) alternating with green-2..green-6 (fix), pause at 8.12-8.18 s every time
  found: red 4/4 FAILED (gap 2.99-3.32 s: released 0.995-1.007 s, first frame 3.98-4.32 s); green 5/5 passed (released
    1-58 ms after the first frame). Reload (slot 0) red 3.98/4.01/4.11/4.32 s, green 3.63/3.79/4.31/4.36/4.68 s: no
    systematic change from holding the frame longer
  implication: this change is what removes the gap; it does not slow mpv's reload

- timestamp: 2026-11-30T02:12:10.507Z
  checked: sibling engines through the shared Heavy path, RUN with a temporary ignored test (removed again, not
    committed): BuiltInGif (gif-anim), WebView2 and CEF (tone fixture), two slots each, logs target/heavy-gap-probe/sibling-*-logs
  found: held frame released after_ms=1004 (GIF), 1013 (WebView2), 992 (CEF) on both slots, right after the first check,
    as before the fix; heavy pause/resume lines unchanged (gif heavy resume, suspended=true, frozen=true)
  implication: engines without a clock keep the one-second release

- timestamp: 2026-11-30T02:12:10.507Z
  checked: manual mutation of the fix site (Stryker does not apply to Rust), unit tests render::heavy::tests
  found: M2 is_none_or->is_some_and killed (an_engine_without_a_clock_shows_its_picture_at_once); M3 >= -> > killed
    (the_held_frame_goes_anyway_after_the_timeout); M4 "picture" forced true killed (2 tests); the revert mutant (no wait
    for the picture) killed by the ignored real test (red-3..6)
  implication: the tests assert the release condition, not only the symptom

- timestamp: 2026-11-30T02:12:10.507Z
  checked: adjacent tests: crates/sucrose-engine-mpv/tests/options.rs --ignored (14, with the three loop tests of
    98d0495f) and apps/sucrose/tests/portal.rs a_heavy_pause_keeps_the_picture_and_releases_mpv (tone video)
  found: all pass; the tone video's Heavy resume reload took 0.24 s and resumed within 0.07 s of the saved position
  implication: no regression in the mpv release/resume path

- timestamp: 2026-11-30T02:35:44.700Z
  checked: maintainer H1 eye check on the release build of the uncommitted fix over d59664b3 (scratch data target/round-d,
    sucrose.exe --no-portal, Engine.Video MpvPlayerLive, PausePerformanceType Heavy, FocusPerformance Pause, one monitor),
    2026-11-30 02:30:26Z-02:32:24Z, collected by the orchestrator; logs target/round-d/Log-h1-check/
    (Renderer-0.2026-11-30.log, Service.2026-11-30.log)
  found: maintainer: "h1 ok". engine started engine="Mpv" at 02:30:26.616Z; three full cycles, each in the expected order
    heavy resume -> playback started on the new source -> held frame released:
    resume 02:30:53.500 position=2.95 -> first frame 02:30:55.707 -> released after_ms=2252 at 02:30:55.754 (47 ms after);
    resume 02:31:12.512 position=9.766667 -> 02:31:15.621 -> after_ms=3123 at 02:31:15.638 (16 ms);
    resume 02:32:03.509 position=7.566667 -> 02:32:06.352 -> after_ms=2870 at 02:32:06.382 (30 ms).
    A fourth Heavy pause (02:32:12.853, frame=0.343) was still active at the stop (the maintainer had focused the terminal).
    No "the engine shows no picture after the resume" warning, 0 ERROR, 0 panicked. Service log: rule active
    condition=Focus / rule recovered pairs per cycle, monitors=["\\.\DISPLAY1"] only. Stopped with taskkill /PID
    <service> /T /F, no sucrose.exe left; the scratch Sucrose.json was restored to Light / Resume. Desktop-safety scan of the
    debugger and manager transcripts: no CopyFromScreen/MinimizeAll/SendInput/SetForegroundWindow in any tool input
  implication: on the maintainer's screen (release build, one monitor, the H1 conditions) the held frame stays through the
    2.2-3.1 s reload and goes one poll after mpv's first frame; the original symptom is gone

- timestamp: 2026-11-30T02:35:44.700Z
  checked: maintainer decision on the D-044 amendment (docs/DECISIONS.md, "Amended 2026-11-30" line)
  found: "Eki onayla" (approve the amendment): kept as written
  implication: the decision record is signed off; committed with the fix in db946390

## Resolution
<!-- OVERWRITE as understanding evolves -->

root_cause: apps/sucrose/src/render/heavy.rs let go of the held frame on a fixed 1 s timer (RELEASE_DELAY_MS) after a
  Heavy resume, whatever the engine; mpv's Heavy resume is a reload with an exact seek (Player::restore) whose first frame
  comes 2-4 s later on a long-GOP clip (AND-gate: the clip's reload outlasting the timer), so the released surface showed
  its black background until mpv's first frame
fix: apps/sucrose/src/render/heavy.rs - the RELEASE_TIMER check lets go of the held frame only when the engine shows its own
  picture again (shows_picture: an engine with a clock once EngineClock::has_started is true again, i.e. mpv's first frame
  after the reload; an engine without one at once), re-checking every 50 ms (RELEASE_POLL_MS) after the first second and
  giving up with a warning after 30 s (RELEASE_TIMEOUT); "held frame released engine= after_ms=" is logged. Docs: D-044
  amendment, FEATURES.md Pause / resume row. Proof: ignored real test
  a_heavy_resume_on_mpv_keeps_the_held_frame_until_the_first_frame (portal.rs) + unit tests render::heavy::tests
oracle_type: specified (D-044 / symptoms: the held frame stays until mpv's first frame; asserted as released >= shown per
  slot from the renderer log timestamps)
verification:
  target_test: { result: pass, runs: "green-1..green-6 (6/6), red before the fix 5/5 (red-2..red-6)" }
  mutation_check: { result: pass, reason_if_skipped: "Stryker does not apply to Rust: manual mutants", mutant_killed: "M2, M3, M4 by render::heavy::tests; revert mutant by the ignored real test" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: n/a (the diff adds a wait-and-recheck, removes nothing) }
  adjacent_tests: { result: pass, suites_run: ["cargo xtask ci (fmt, clippy -D warnings, workspace tests)", "sucrose-engine-mpv options.rs --ignored (14)", "portal.rs a_heavy_pause_keeps_the_picture_and_releases_mpv", "temporary sibling run BuiltInGif/WebView2/CEF (release after_ms 1004/1013/992)"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true }
  release_build: "cargo build --release --workspace on the working tree over d59664b3 (uncommitted fix, committed as db946390)"
  summary: "ignored real test a_heavy_resume_on_mpv_keeps_the_held_frame_until_the_first_frame red without the fix (red-2..red-6,
    gap 2.99-3.32 s) and green with it (green-1..green-6); sibling engines RUN through the shared Heavy path (BuiltInGif,
    WebView2, CEF: after_ms 1004/1013/992, about 1 s, unchanged); cargo xtask ci (fmt, clippy -D warnings, workspace tests)
    passes; maintainer eye check on the release build: h1 ok"
  human_verify: { result: pass, response: "h1 ok", build: release, cycles: 3, after_ms: [2252, 3123, 2870], released_after_first_frame_ms: [47, 16, 30], warnings: 0, errors: 0, panics: 0 }
  guardrail_verdict: accepted
decision: D-044 amendment ("Amended 2026-11-30" line in docs/DECISIONS.md) approved by the maintainer as written ("Eki onayla")
open_blind_spot: a new Heavy pause that lands during the 2-4 s reload now takes the Releasing->Held path (no new capture, mpv
  stopped again), and Player::release may read no time-pos before the reload's demuxer opens, so the next resume could start
  from 0 instead of the saved position; the pause rules need several polls, so this is unlikely and was not reproduced
commit: db946390 fix(04-65): a Heavy resume on mpv keeps the held frame until mpv's first frame
files_changed: [apps/sucrose/src/render/heavy.rs, apps/sucrose/tests/portal.rs, docs/DECISIONS.md, docs/FEATURES.md]
perf01_note: this check re-proves 04-71 step H1 on the fixed build; together with H3 (cef-heavy-resume-stays-black) it let the maintainer mark PERF-01 Complete in the 04-71 SUMMARY addendum (2026-11-30)
