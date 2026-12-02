---
status: complete
phase: 04-m3-engines-and-the-wallpaper-api
source: [04-VERIFICATION.md]
started: 2026-12-01T23:04:56.688Z
updated: 2026-12-02T00:27:46.833Z
---

## Current Test

[testing complete]

## Tests

### 1. Stretch-square first placement: Use stretch-square on DISPLAY1 and read the 'wallpaper placed' lines
expected: One rectangle [0, 0, 1920, 1080] (or the working area if that mode is chosen) and no 1032-high rectangle shortly before it
result: pass
note: "Release build of 09af7516, scratch target/uat-04 (logs in target/uat-04-logs). One 'wallpaper placed' line, DISPLAY1 rect=[0, 0, 1920, 1080], at the start (theme video-file). The maintainer's Use of stretch-square and five more Uses ran in place (transition=LoadSource, no new placement; every 'video fitted' dest [0, 0, 1920, 1080]). Two engine changes (libVLC, mpv) and five kind changes restarted the renderer, each Hello answered with rect=[0, 0, 1920, 1080]. No 1032-high rectangle in the whole run. Reply: 'garip bir şey yok gibi' (nothing odd, it seems)."

### 2. 04-83 K1 and K2: re-confirm the four stretch modes and the Heavy pause with Fill on the built-in player with a described reply
expected: None centred, Fill stretched to the whole surface, Uniform centred with bars, Uniform to Fill covering; Heavy pause keeps the picture
result: pass
note: "Reply 'k1 done' / 'k2 done' to instructions that described each mode; recorded as 'all four modes and K2 looked as described', the maintainer was told and did not correct it. Logs: stretch changed None dest [600,180,1320,900], Fill [0,0,1920,1080] with the whole 720x720 source, Uniform [420,0,1500,1080], UniformToFill [0,0,1920,1080] src [0,157.5,720,562.5]; two Heavy pauses with Fill (rule Focus), heavy pause frame=1.0, resume at the same position, held frame released after_ms=992 and 1006."

### 3. Finding F-91-1: Use a libVLC theme while another libVLC theme plays and watch the switch
expected: Decide: accept about 1 to 2 s of black before the new first frame (recorded, no seamless claim is made), or file it for /gsd-debug
result: pass
decision: accepted
reported: "siyahlık var, kabul edelim ama notlarda da yazsın. zaten gsd kendisi yazar heralde kabul edildi diye"
note: "The maintainer saw the black again on libVLC and accepted F-91-1: recorded, no seamless claim for a libVLC Use in place (translation: 'there is black, let's accept it, but the notes should say so too'). 13 libVLC Uses in place (transition=LoadSource, no restart); vlc first frame elapsed_ms 311-1554. deferred-items.md F-91-1 and the FEATURES.md Video row note are updated to 'accepted'."

### 4. Carried findings from 04-39, 04-56 and 04-71: D13 occasional duplicate mousedown on web pages; CEF Heavy private bytes above Light; first editor window 4 px off; D5 a (no video theme with sound was available)
expected: Each either reproduced and filed for /gsd-debug, or accepted and recorded
result: pass
reported: "1 debug 2 kabul 3 debug 4 kabul 5 debug 6 debug (bununla ilgili gpui reposuna issue ya da ilgili issueye yorum attım galiba)"
note: "Decisions (kabul = accept and record, debug = file for /gsd-debug): (1) D13 occasional duplicate mousedown on web pages: debug. (2) CEF Heavy private bytes above Light (534 against 514 MB, 04-71): accepted. (3) first property editor window 4 px off: reproduced in this run (first 'editor placed' bounds y=532 against 536, agree=false; later windows agree=true): debug. (4) D5 a, one sound in Duplicate: accepted on the machine proofs (04-74 and 04-81 U4a audio probes, one audible session per Duplicate group on all four engines). (5) new: the first CEF start on a fresh profile shows 5 to 12 s of black before the page loads (8.9 s in this run; later starts about 0.5 s): debug. (6) new: one Portal 'ERROR : Geçersiz pencere işleci. (0x80070578)' when a Use happened while a property window was open: debug; the maintainer recalls reporting it upstream (related: zed-industries/zed#66369, longbridge/gpui-kit#3795). All six are recorded in deferred-items.md."

### 5. Decide on code review warnings WR-27 and WR-28 (both open, found by the incremental review of the gap round)
expected: Fix now (a small /gsd-quick each) or defer with the WR-02..WR-26 round
result: pass

### 6. Optional, low priority: the in-place LoadSource catch-up of WR-27, WR-29 and WR-31 on a real renderer. Start a Web theme on CEF or WebView2, edit one of its properties at once (the first editor flush creates the working copy while the renderer starts), then read the renderer log
expected: No 'the new source cannot be loaded, the renderer exits as a failed start' line and no renderer restart; where the catch-up ran, the line 'the source already plays, only its property set is applied' appears. The same edit on an mpv video theme keeps the video running.
result: pass
note: "First try: the maintainer opened Customize but changed no value, so no working copy was written; repeated. Rerun: Use of 'Sucrose fixture: all controls' on CEF (page loaded 0.5 s after the Use), editor edits 2.6 s after the Use applied live ('property applied key=amount/enabled/mode'), working copy all-controlsBase written; Use of video-file on mpv, brightness and hue edits applied live while playing, working copy video-fileMpvPlayer written. No 'the new source cannot be loaded' line and no renderer restart apart from the kind changes. The catch-up line did not appear: each start finished before the first edit, so the Hello race window was not hit by hand (the catch-up stays proven by unit tests only). Reply: 'tamam sorun yok gibi'. Side observations moved to test 4: the first CEF start on the fresh profile showed about 9 s of black (engine started +1.3 s, page loaded +8.9 s); one Portal 'ERROR : Geçersiz pencere işleci. (0x80070578)' (invalid window handle) at 00:15:47Z, 1.5 s after a Use while a property window was open."

## Summary

total: 6
passed: 6
issues: 0
pending: 0
skipped: 0
blocked: 0

## Gaps
