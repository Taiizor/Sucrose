---
status: resolved
trigger: "Web motorlarında (CEF, WebView2) videonun Loop Mode açılınca yeniden başlamaması (translation: on the web engines, CEF and WebView2, the video does not start again when Loop Mode is turned back on after its end); found in the follow-up check of V5 (04-71) after the mpv fix 98d0495f"
created: 2026-11-29T23:52:29.936Z
updated: 2026-11-30T00:26:38.041Z
---

## Current Focus
<!-- OVERWRITE on each update - always reflects NOW -->

bug_class: Bohrbug
hypothesis: CONFIRMED H1, fixed (dc133c6a) and verified by the maintainer on CEF and WebView2 — SucroseLoopMode read video.ended after setting video.loop = true (ended is false while loop is set), so SucrosePlay() never ran
test: maintainer desktop check on the rebuilt release build: one Video theme on CEF and on WebView2, Loop Mode off, let it end, Loop Mode on
expecting: on both engines the video starts again from its start within about a second of Loop Mode on and keeps looping; no ERROR or panicked line
next_action: none — resolved: fix dc133c6a, session archived to .planning/debug/resolved/, knowledge base entry appended, the 04-71 V5 addendum extended with the web engines
reasoning_checkpoint:
  hypothesis: "On CEF and WebView2 the Video page stays on its last frame after Loop Mode is turned on again because SucroseLoopMode sets video.loop = true before it reads video.ended, and HTMLMediaElement.ended is false whenever the loop attribute is set, so the guarded SucrosePlay() never runs"
  confirming_evidence:
    - "Real-engine test on both engines (red-cef.txt, red-webview2.txt): after loop-on every page reports loop=true, paused=true, ended=false with currentTime == duration == 3"
    - "The same pages restart at once on a plain play() through CDP (3.0 -> 0.44/0.51 s), so neither the call path (loop is true) nor the autoplay policy blocks it"
    - "Legacy SetLoop (CefSharp/WebView Helper/Video.cs) used a loop-independent end test (currentTime string == duration string) and then play(); the port's video.ended after the loop write is the regression"
  falsification_test: "With ended read before the loop write the test still fails on either engine, or reverting the fix leaves the test green"
  fix_rationale: "Reading ended before the loop changes restores a loop-independent 'played to its end' test, as the legacy SetLoop had; play() then starts the clip from its start on both Chromium engines with the loop set (a plain play() through CDP went from 3.0 s to 0.44/0.51 s on the ended pages), and the legacy SetLoop also called play() without a rewind, so no explicit rewind (currentTime = 0) is added; leaving the clip paused while the engine's Light pause holds the page keeps a pause a pause (its resume plays it)"
  blind_spots: "macOS/Linux web engines are not built yet: the fix relies on Chromium's play() starting a clip that sits at its end with the loop set from its start; HTML promises that seek only for a clip that has ended without the loop attribute, so a spec-strict engine (WKWebView, WebKitGTK) may need an explicit rewind (currentTime = 0) before play(), to be checked when those engines land; the D-043 group sync seeks a restarted clip to the shared time (expected, not a defect); a Heavy pause on CEF freezes the page, the call then runs on the thaw before the resume (not run here)"
  candidate_causes:
    - "code: ended read after loop=true in SucroseLoopMode (confirmed)"
    - "config/IPC: the loop call never reaching the page (eliminated: loop=true on the page)"
    - "environment: autoplay policy refusing play() without a gesture (eliminated: a plain play() restarts)"
  and_gate: "no — one condition (the read order) is enough on both engines; the call path and play() were shown to work"
tdd_checkpoint:
  test_file: "apps/sucrose/tests/portal.rs"
  test_name: "a_loop_turned_on_after_the_end_plays_the_web_video_again_on_cef / _on_webview2"
  status: "green"
  failure_output: "every page had to play its clip again after Loop Mode was turned on, seen {9360: {loop: true, paused: true, ended: false, time: 3, duration: 3}, ...}"

## Symptoms
<!-- Written during gathering, then immutable -->

expected: a Video theme on CEF or WebView2 (the generated VideoContent.html page): after Loop Mode was turned off and the video stopped at its end, turning Loop Mode on again plays the video from its start and keeps looping, as mpv does after 98d0495f and as the GIF players do
actual: on CEF and on WebView2 the video stays on its last frame after Loop Mode is turned on again and never starts. With Loop Mode off the end shows the last frame (not black). In the same check the GIF players behaved: on CEF and WebView2 the GIF kept its last frame at the end and looped again when Loop Mode was turned on; mpv (Video and Gif Player) turned black at the end and started again on loop-on (the 98d0495f fix logged "the file had played to its end, it starts again for the loop").
errors: none. 0 ERROR and 0 panicked lines in the Service, Renderer and CEF logs of the run (copied to target/v5-web-check-logs; run started 2026-11-29T23:41:43Z with SUCROSE_DATA_DIR=target/round-d, release build with 98d0495f). The renderer logged the loop change and nothing else: WebView2 Video (qSf16gVIs0Alul6c2Y33YxTjx) "loop changed looping=false" 23:45:50.718Z, "looping=true" 23:46:05.613Z; CEF Video (qSf16gVIs0Alul6c2Y33YxTjx) "looping=false" 23:47:33.061Z, "looping=true" 23:47:49.131Z. The same video on mpv ended within 11 s (loop off 23:48:32Z, "had played to its end" at loop-on 23:48:43Z), so on CEF and WebView2 it had ended before loop-on.
reproduction: Settings → Wallpaper → "Video Player" = CEF (or WebView2); Use a short Video theme (qSf16gVIs0Alul6c2Y33YxTjx or "Media fixture (tone-video)"); "Loop Mode" off; let the video reach its end (the last frame stays); "Loop Mode" on: the video stays on its last frame.
started: found 2026-11-29 about 23:46-23:48Z UTC by the maintainer in a follow-up check of V5 (04-71), right after the mpv fix 98d0495f; V5 itself had only been run on mpv, and the CEF/WebView2 cells of V5 were "not checked" in 04-71. The loop-on-after-end branch of VideoContent.html came with 04-33 (e5d2f64a) and was never checked by hand. Maintainer's words: "video için webview ve cef loop kapatılıp açıldıktan sonra tekrar başlamadı" (translation: for video, on WebView2 and CEF, after the loop was turned off and on again it did not start again).

## Eliminated

- hypothesis: H2 — the loop call never reaches the Video page on a live change
  evidence: after loop-on the page reports video.loop === true on both CEF slots (red-cef.txt), so SucroseLoopMode(true) ran
  timestamp: 2026-11-30T00:00:07.886Z

- hypothesis: H3 — play() after the end is refused (autoplay policy without a user gesture)
  evidence: a plain video.play() through CDP on the same ended pages resolved and playback went from 3.0 s to 0.44/0.51 s within 500 ms (red-cef.txt)
  timestamp: 2026-11-30T00:00:07.886Z

## Evidence

- timestamp: 2026-11-29T23:55:47.050Z
  checked: crates/sucrose-engine-web/src/pages/VideoContent.html:97-100 SucroseLoopMode
  found: "video.loop = Boolean(on); if (video.loop && video.ended) { SucrosePlay(); }" — ended is read after loop was set to true. SucrosePlay (line 89-92) is a bare video.play() with a swallowed rejection, no guard of its own
  implication: if ended is loop-dependent (HTML: "ended ... true if ... the media element does not have a loop attribute specified"), the branch is dead code for every live loop-on

- timestamp: 2026-11-29T23:55:47.050Z
  checked: legacy C# src/Shared/Engine/Sucrose.Shared.Engine.{CefSharp,WebView}/Helper/Video.cs SetLoop
  found: legacy sets "video.loop = <state>" and, when on, GetEnd() compares the currentTime string with the duration string and calls play() when they are equal. It never reads video.ended. The legacy VideoContent page (Source.cs GetVideoContent) has no loop function at all; the engine code drives the element directly
  implication: the legacy app restarted a Web Video at loop-on after the end (the end test is loop-independent); the Rust page's port of that check to video.ended is the regression, so the fix restores parity and needs no FEATURES.md behavior-change entry beyond the fix note

- timestamp: 2026-11-29T23:55:47.050Z
  checked: crates/sucrose-engine-cef/src/engine.rs:578-585 and crates/sucrose-engine-webview2/src/engine.rs:621-628 Command::Loop
  found: a generated page gets PageCall { key: "loop", script: pages::loop_script(page, on) } = "SucroseLoopMode(true);" on both engines
  implication: the call path to the page exists on both engines; whether it ran is to be read from video.loop on the real page (H2)

- timestamp: 2026-11-29T23:55:47.050Z
  checked: existing real-engine test infrastructure (apps/sucrose/tests/portal.rs SYSTEM_DATA_PROBE, read_system_data, system_data_reaches_a_web_theme)
  found: an ignored test can set Engine.DeveloperPort, and a Bun script reads page state through CDP Runtime.evaluate on port+slot for both CEF and WebView2. The tone-video fixture is an AVI (Chromium cannot play it); the maintainer's qSf16gVIs0Alul6c2Y33YxTjx is a 20 s AV1 MP4. ffmpeg (Linux) is available with libvpx-vp9
  implication: a 3 s VP9 MP4 made with ffmpeg plus a CDP probe can show the page state before and after the loop-on on the real engines

- timestamp: 2026-11-30T00:00:07.886Z
  checked: new ignored test a_loop_turned_on_after_the_end_plays_the_web_video_again_on_cef (apps/sucrose/tests/portal.rs), release build, before any fix; clip target/web-loop-video/clip.mp4 (VP9 3.0 s); two slots (DISPLAY1 + DISPLAY9), DeveloperPort 9360/9361; output target/web-loop-video/red-cef.txt
  found: loop off: both pages {"loop":false,"paused":true,"ended":true,"time":3,"duration":3}. After WallpaperLoop on ("loop changed looping=true" logged) for 10 s both pages stayed {"loop":true,"paused":true,"ended":false,"time":3,"duration":3} — test FAILED (RED). A plain play() through CDP then gave {"from":3,"paused":false,"time":0.4356} and {"from":3,"paused":false,"time":0.5052}
  implication: H1 confirmed on CEF — the SucroseLoopMode call ran (loop is true), ended reads false at time == duration once loop is set, so the guard skips SucrosePlay. H2 (call never reaches the page) eliminated: loop became true. H3 (play() refused after the end) eliminated: a plain play() restarts from 0 at once

- timestamp: 2026-11-30T00:26:38.041Z
  checked: maintainer desktop check on the fixed release build (target/release/sucrose.exe 2026-11-30 03:14:59 +03:00, after the last source edit 03:09:46); Portal started with focus at 00:17:32Z with SUCROSE_DATA_DIR=target/round-d (the earlier logs moved to target/round-d/Log-v5-web-check, nothing deleted), qSf16gVIs0Alul6c2Y33YxTjx; logs target/round-d/Log (UTC)
  found: CEF (VideoEngine(CefSharpLive) 00:18:13.753Z, "playing (qSf16gVIs0Alul6c2Y33YxTjx)" 00:18:20.143Z) two cycles, WallpaperLoop(false) 00:18:32.140Z / (true) 00:18:53.091Z and (false) 00:19:05.565Z / (true) 00:19:16.407Z; WebView2 (VideoEngine(WebViewLive) 00:19:21.578Z, "playing (qSf16gVIs0Alul6c2Y33YxTjx)" 00:19:34.087Z) one cycle, (false) 00:19:50.740Z / (true) 00:20:07.633Z; each with "loop changed" in Renderer-0 at the same time. Asked whether the video started again from its start within about a second of Loop Mode on and kept looping on both engines, the maintainer answered "İkisinde de düzeldi" (translation: fixed on both). 0 ERROR and 0 panicked lines in CefRenderer-0, Portal, Renderer-0 and Service; taskkill.exe stopped the Portal and the service, tasklist.exe shows no Sucrose process; the scratch Engine.Video was set back to MpvPlayerLive
  implication: the fix holds on the real desktop on both Chromium engines; 04-71 V5 on the web engines passes on the fixed build

## Resolution

root_cause: SucroseLoopMode in crates/sucrose-engine-web/src/pages/VideoContent.html (04-33, e5d2f64a) sets video.loop = true and only then reads video.ended; HTMLMediaElement.ended is false whenever the loop attribute is set, so the "played to its end" branch is dead and SucrosePlay() never runs; the clip stays paused on its last frame on both Chromium engines. The legacy SetLoop used a loop-independent end test (currentTime == duration) and played.
fix: VideoContent.html SucroseLoopMode reads video.ended before it writes video.loop; when the loop is turned on and the clip had ended it calls SucrosePlay() (Chromium's play() starts an ended clip from 0 with the loop set or not), except while the engine's Light pause holds the page (window.__sucroseLight.hidden), whose resume plays it. Regression test: two ignored real-engine tests in apps/sucrose/tests/portal.rs (CEF, WebView2) with two boundary neighbours (loop change while playing does not rewind; loop-on after the end during a Light pause stays paused until the resume)
verification:
  target_test: { result: pass, tests: [a_loop_turned_on_after_the_end_plays_the_web_video_again_on_cef, a_loop_turned_on_after_the_end_plays_the_web_video_again_on_webview2], runs: "3 of 3 per engine on the release build" }
  mutation_check: { result: pass, tool: "manual (Stryker does not apply to an embedded HTML page)", mutant_killed: ["revert to HEAD page (root cause)", "pause guard removed"], equivalent_mutant: "ended condition removed: play() on a playing element is a no-op and every engine pause sets window.__sucroseLight.hidden, so no reachable state differs" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: n/a (the diff adds a read before the write and a pause guard; nothing removed but the dead guard) }
  adjacent_tests: { result: pass, suites_run: ["cargo xtask ci (fmt, clippy, cargo test --workspace incl. sucrose-engine-web tests/pages.rs and js.rs)"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true (CEF and WebView2), fixed_on_reapply: true }
  oracle_type: specified (HTML media element: ended is false with loop set; play() of an ended clip restarts it; the legacy SetLoop contract: loop on after the end plays again)
  boundary_neighbours: ["loop off/on while the clip plays mid-way: no rewind", "loop on after the end during the Light pause: stays paused, the resume plays it"]
  guardrail_verdict: accepted
  maintainer_check: pass
  desktop_check: { result: pass, build: "release, rebuilt 2026-11-30 03:14:59 +03:00 after the last source edit (03:09:46)", theme: "qSf16gVIs0Alul6c2Y33YxTjx", cycles: "CEF WallpaperLoop(true) 00:18:53.091Z and 00:19:16.407Z; WebView2 WallpaperLoop(true) 00:20:07.633Z", errors: "0 ERROR, 0 panicked (CefRenderer-0, Portal, Renderer-0, Service)", maintainer: "İkisinde de düzeldi" }
files_changed: [crates/sucrose-engine-web/src/pages/VideoContent.html, apps/sucrose/tests/portal.rs, docs/FEATURES.md]
human_verification: passed - maintainer check on the fixed release build (2026-11-30T00:17Z-00:20Z, local 03:17-03:20, qSf16gVIs0Alul6c2Y33YxTjx, two cycles of Loop Mode off, end, Loop Mode on on CEF and one on WebView2): "İkisinde de düzeldi" (fixed on both); the video started again from its start and kept looping; no ERROR or panicked line
commit: dc133c6a (fix(04-33): Loop Mode turned on after the end plays the web video again)
docs: docs/FEATURES.md Video row: on the web engines the last frame stays at the end with the loop off, loop on after the end plays again from the start and loops (legacy SetLoop parity), loop on while playing changes nothing, an engine pause leaves the play to its resume; the fix and the maintainer's re-check; status stays 🟨. No DECISIONS entry: the change restores the legacy SetLoop behavior
v5_note: this check re-proves 04-71 step V5 on CEF and WebView2 (the 04-71 SUMMARY V5 addendum is extended with the web engines); PLAY-01 stays partial for Round E, no requirement is marked
blind_spot: the fix relies on Chromium's play() from the end with the loop set; a spec-strict web engine (WKWebView, WebKitGTK, later) may need currentTime = 0 before play(); two-monitor groups were covered by the ignored tests (two slots) but not by the desktop check

## Prevention

whys:
  - branch: code
    why_1: "turning Loop Mode on after the end left the web video on its last frame: SucroseLoopMode guarded SucrosePlay() with video.ended, read after video.loop = true"
    why_2: "HTML defines ended as false while the loop attribute is set, so the guard could never be true on a live loop-on"
    why_3: "04-33 ported the legacy SetLoop end test (currentTime string == duration string, independent of the loop) as video.ended, a test that depends on the attribute the same function had just written"
    actionable: "read a media state that depends on loop before writing loop; SucroseLoopMode now reads ended first and leaves an engine pause to its resume"
  - branch: test
    why_1: "no test played the generated Video page in Chromium and changed its loop: the sucrose-engine-web tests (tests/pages.rs, tests/js.rs) check the generated page and the call text (loop_script gives SucroseLoopMode(true);), not an HTMLMediaElement"
    why_2: "04-71 V5 ran on mpv only and left the CEF and WebView2 cells not checked; the follow-up check after 98d0495f was the first hand check of loop on after the end on the web engines"
    actionable: "two ignored real-engine tests in apps/sucrose/tests/portal.rs drive loop off, end, loop on through the service and read the page through the developer port on CEF and WebView2, with two boundary neighbours"
why_not_caught: "no gate existed for this class: no test played the generated Video page on a real engine and changed its loop, review did not see that video.ended depends on the loop attribute written one line before, and 04-71 V5 checked mpv only (CEF and WebView2 not checked)"
recurrence_guard: "apps/sucrose/tests/portal.rs a_loop_turned_on_after_the_end_plays_the_web_video_again_on_cef and _on_webview2 (fail on the HEAD page on both engines; the boundary neighbours: a loop change while the clip plays does not rewind it, loop on after the end during a Light pause stays paused until the resume, which kills the 'pause guard removed' mutant); KB pattern: HTMLMediaElement.ended is false while the loop attribute is set (HTML: playback has ended needs no loop attribute), so read ended, or compare currentTime with duration, before writing loop; Chromium's play() restarts a clip at its end with the loop set, a spec-strict engine may need currentTime = 0 first"
